//! Role-queue matchmaking, priority passes, role-check (`44103..44107`, `52903`),
//! queue cancel (`44102`), and multi-party VERSUS (`53001`/`53002`) dispatch.

use std::{
    collections::BTreeMap,
    io,
    time::{SystemTime, UNIX_EPOCH},
};

use orpheus_lobby::{
    lobby_matchmaker::{QueueTicket, TicketPlayer, build_roster, versus_messages},
    lobby_queue::{
        PICKING, SEARCHING, STARTING, parse_lobby_answer, parse_role_list, wait_times_56200,
    },
    lobby_ranked::MatchRank,
    lobby_social::PartyRoleState,
    lobby_transport::LobbyMessage,
    match_handoff::queue_popped,
};
use orpheus_macro::recv;
use orpheus_wire::jam_codec::Fields;

use super::{
    LobbyCtx,
    launcher::{self, MatchLaunchSpec},
    match_id,
    social::{broadcast_party_state, push_to_peer},
};
use crate::{lobby_practice, server::router::Opcode};

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(super) fn handle_queue_request(
    ctx: &mut LobbyCtx<'_, '_>,
    m: &LobbyMessage,
) -> Result<(), io::Error> {
    let Some((card, key)) = lobby_practice::matchmake_queue(m) else {
        return Ok(());
    };
    let me_lo = ctx.login.identity.account_lo;
    let now = now_secs();

    let (party_members, pid, is_role_queue) = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        let pid = social.state.ensure_solo_party(me_lo, true);
        let has_roles = ctx
            .lobby
            .queues
            .card(card)
            .is_some_and(|c| !c.role_slots.is_empty());
        let members = social
            .state
            .parties
            .get(&pid)
            .map(|p| p.members.clone())
            .unwrap_or_else(|| vec![me_lo]);
        if has_roles {
            if let Some(party) = social.state.parties.get_mut(&pid) {
                party.queue_key = Some(key.clone());
                party.queue_state = u64::from(if members.len() > 1 {
                    PICKING
                } else {
                    SEARCHING
                });
                party.role_states.clear();
                party.role_states.insert(
                    me_lo,
                    PartyRoleState {
                        picked_roles: Vec::new(),
                        accepted: true,
                        ready: members.len() == 1,
                        pass_role: None,
                    },
                );
            }
        }
        (members, pid, has_roles)
    };

    if is_role_queue {
        let waits = wait_times_56200();
        for &member_lo in &party_members {
            let _ = push_to_peer(ctx.lobby, member_lo, waits.clone());
        }
        broadcast_party_state(ctx.lobby, pid, now);
    }

    // If the party has multiple players, wait for role-check / multi-party matchmaking.
    if party_members.len() > 1 {
        enqueue_party_ticket(ctx, pid, card, key, now);
        try_matchmake_card(ctx, card, now)?;
        return Ok(());
    }

    // Check if other tickets are already queued for this card; if so, matchmake together.
    let other_waiting = {
        let social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        social
            .queue_tickets
            .get(&card)
            .is_some_and(|list| !list.is_empty())
    };
    if other_waiting {
        enqueue_party_ticket(ctx, pid, card, key.clone(), now);
        if try_matchmake_card(ctx, card, now)? {
            return Ok(());
        }
    }

    // Solo fallback: launch immediately via unified launcher so Practice / Solo QP works seamlessly.
    if ctx.lobby.seat_is_active(ctx.lease)? {
        return Ok(());
    }
    ctx.lobby
        .leave_custom_room_before_launch(ctx.lease, ctx.session)?;
    let ranked = ctx.lobby.queues.card(card).is_some_and(|c| c.competitive);
    let seat = launcher::launch_solo_match(
        ctx.lobby,
        ctx.login,
        MatchLaunchSpec::Queue {
            card,
            key: key.clone(),
            wall_time: ctx.wall_time,
            events: ctx.events,
        },
        ctx.session.local_ipv4(),
        ctx.session.peer_ipv4(),
        |message| ctx.session.send(message),
    )?;
    if let Some(seat) = seat {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        social.register_non_custom_lobby(seat.handoff.conn, me_lo, seat.handoff.match_id, ranked);
        drop(social);
        ctx.lease.set_seat(Some(seat));
    }
    Ok(())
}

pub(super) fn handle_cancel_request(
    ctx: &LobbyCtx<'_, '_>,
    _m: &LobbyMessage,
) -> Result<(), io::Error> {
    let me_lo = ctx.login.identity.account_lo;
    let now = now_secs();
    let (pid, cancelled_key, members) = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        let pid = social.state.ensure_solo_party(me_lo, true);
        for tickets in social.queue_tickets.values_mut() {
            tickets.retain(|t| t.party_id != pid);
        }
        let mut key = None;
        let mut members = vec![me_lo];
        if let Some(party) = social.state.parties.get_mut(&pid) {
            key = party.queue_key.take();
            party.queue_state = 0;
            party.role_states.clear();
            members = party.members.clone();
        }
        (pid, key, members)
    };
    if let Some(key) = cancelled_key {
        let cancel_msg = queue_popped(key);
        for &member_lo in &members {
            let _ = push_to_peer(ctx.lobby, member_lo, cancel_msg.clone());
        }
    }
    broadcast_party_state(ctx.lobby, pid, now);
    Ok(())
}

#[recv(ReqSetRoles)]
fn handle_set_roles(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let me_lo = ctx.login.identity.account_lo;
    let roles = parse_role_list(&m.2);
    let now = now_secs();
    let pid_opt = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        let pid = social.state.ensure_solo_party(me_lo, true);
        if let Some(party) = social.state.parties.get_mut(&pid) {
            let entry = party.role_states.entry(me_lo).or_insert(PartyRoleState {
                picked_roles: Vec::new(),
                accepted: true,
                ready: false,
                pass_role: None,
            });
            entry.picked_roles = roles;
            entry.accepted = true;
            entry.ready = !entry.picked_roles.is_empty();
            if party
                .members
                .iter()
                .all(|m_lo| party.role_states.get(m_lo).is_some_and(|r| r.ready))
            {
                party.queue_state = u64::from(SEARCHING);
            } else {
                party.queue_state = u64::from(STARTING);
            }
        }
        Some(pid)
    };
    if let Some(pid) = pid_opt {
        broadcast_party_state(ctx.lobby, pid, now);
    }
    Ok(())
}

#[recv(ReqAcceptRoleCheck, ReqDeclineRoleCheck)]
fn handle_role_check_answer(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let me_lo = ctx.login.identity.account_lo;
    let accept = m.1 == 44104;
    let now = now_secs();
    if !accept {
        return handle_cancel_request(ctx, m);
    }
    let pid_opt = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        let pid = social.state.ensure_solo_party(me_lo, true);
        if let Some(party) = social.state.parties.get_mut(&pid) {
            let entry = party.role_states.entry(me_lo).or_insert(PartyRoleState {
                picked_roles: Vec::new(),
                accepted: true,
                ready: false,
                pass_role: None,
            });
            entry.accepted = true;
        }
        Some(pid)
    };
    if let Some(pid) = pid_opt {
        broadcast_party_state(ctx.lobby, pid, now);
    }
    Ok(())
}

#[recv(ReqPassRole)]
fn handle_pass_role(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let me_lo = ctx.login.identity.account_lo;
    let pass_roles = parse_role_list(&m.2);
    let pass_role = pass_roles.first().copied();
    let now = now_secs();
    let pid_opt = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        let pid = social.state.ensure_solo_party(me_lo, true);
        if let Some(party) = social.state.parties.get_mut(&pid) {
            if let Some(entry) = party.role_states.get_mut(&me_lo) {
                entry.pass_role = pass_role;
            }
        }
        Some(pid)
    };
    if let Some(pid) = pid_opt {
        broadcast_party_state(ctx.lobby, pid, now);
    }
    Ok(())
}

#[recv(ReqChangeRole)]
fn handle_change_role(ctx: &mut LobbyCtx<'_, '_>, _m: &LobbyMessage) -> Result<(), io::Error> {
    let me_lo = ctx.login.identity.account_lo;
    let now = now_secs();
    let pid_opt = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        let pid = social.state.ensure_solo_party(me_lo, true);
        if let Some(party) = social.state.parties.get_mut(&pid) {
            if let Some(entry) = party.role_states.get_mut(&me_lo) {
                entry.ready = false;
            }
            party.queue_state = u64::from(PICKING);
        }
        Some(pid)
    };
    if let Some(pid) = pid_opt {
        broadcast_party_state(ctx.lobby, pid, now);
    }
    Ok(())
}

#[recv(ReqMatchLobbyAnswer)]
fn handle_match_lobby_answer(
    ctx: &mut LobbyCtx<'_, '_>,
    m: &LobbyMessage,
) -> Result<(), io::Error> {
    let accepted = parse_lobby_answer(&m.2);
    if !accepted {
        return handle_cancel_request(ctx, m);
    }
    Ok(())
}

fn enqueue_party_ticket(
    ctx: &LobbyCtx<'_, '_>,
    party_id: [u64; 2],
    card_guid: u64,
    queue_key: Fields,
    now_secs: u64,
) {
    let members: Vec<u32> = {
        let social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        social
            .state
            .parties
            .get(&party_id)
            .map(|p| p.members.clone())
            .unwrap_or_default()
    };
    let mut players = Vec::new();
    for lo in members {
        if let Ok(Some(acc)) = ctx.lobby.accounts.by_id(lo) {
            let p = acc.profile().clone();
            let frame = ctx.lobby.collection.portrait_frame(&p);
            let roles = {
                let social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
                social
                    .state
                    .parties
                    .get(&party_id)
                    .and_then(|party| party.role_states.get(&lo))
                    .map(|rs| rs.picked_roles.clone())
                    .unwrap_or_default()
            };
            players.push(TicketPlayer {
                account_lo: lo,
                party_id,
                roles,
                skill_rating: 2500,
                match_rank: MatchRank::default(),
                profile: p,
                identity: orpheus_lobby::lobby_login::Identity::for_account(lo),
                portrait_frame: frame,
            });
        }
    }
    if players.is_empty() {
        return;
    }
    let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
    let ticket_id = social.next_ticket_id;
    social.next_ticket_id = social.next_ticket_id.saturating_add(1);
    let list = social.queue_tickets.entry(card_guid).or_default();
    list.retain(|t| t.party_id != party_id);
    list.push(QueueTicket {
        ticket_id,
        party_id,
        card_guid,
        queue_key,
        players,
        enqueued_at_ms: now_secs.saturating_mul(1000),
    });
}

fn try_matchmake_card(
    ctx: &LobbyCtx<'_, '_>,
    card_guid: u64,
    wall_time: u64,
) -> Result<bool, io::Error> {
    let Some(card) = ctx.lobby.queues.card(card_guid) else {
        return Ok(false);
    };
    let Some(ruleset) = card.rulesets.first() else {
        return Ok(false);
    };
    let role_slots: BTreeMap<u8, u8> = card.role_slots.clone();
    let roster = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        let tickets = social
            .queue_tickets
            .get(&card_guid)
            .cloned()
            .unwrap_or_default();
        let matched = build_roster(
            &tickets,
            &ruleset.team_sizes,
            &role_slots,
            ruleset.free_for_all,
        );
        if let Some(ref roster) = matched {
            if let Some(list) = social.queue_tickets.get_mut(&card_guid) {
                list.retain(|t| !roster.ticket_ids.contains(&t.ticket_id));
            }
        }
        matched
    };
    let Some(roster) = roster else {
        return Ok(false);
    };

    let mid = match_id()?;
    let versus = versus_messages(mid, &roster, wall_time);
    for team in &roster.teams {
        for member in team {
            for msg in &versus {
                let _ = push_to_peer(ctx.lobby, member.player.account_lo, msg.clone());
            }
        }
    }
    Ok(true)
}
