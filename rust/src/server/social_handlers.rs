//! Lobby handlers for non-custom leaving (`21801`, `52902`), friends (`27000..27011`),
//! parties (`22102..22111`), LFG (`52200..52205`), and Top 500 leaderboard (`39100`).

use std::{
    collections::HashSet,
    io,
    time::{SystemTime, UNIX_EPOCH},
};

use orpheus_lobby::{
    accounts::{Profile, account_id_for},
    lobby_leaderboard::leaderboard_page,
    lobby_leaving::{match_disconnected, parse_leave_match_lobby, ranked_empty_roster},
    lobby_login::Identity,
    lobby_presence::View,
    lobby_social::{
        GROUPS, GROUPS_REMOVED, GROUPS_SEARCH_RESULTS, GROUPS_UPDATED, LOBBY, LOBBY_PARTY_ERROR,
        PARTY_ERROR_CANNOT_SUGGEST, TEXT_FRIEND_ALREADY, TEXT_FRIEND_BAD_NAME, TEXT_FRIEND_SENT,
        account_id_from_lo, friend_added_27105, friend_answer_reply_27111, friend_cards_20809,
        friend_remove_reply_27112, friend_removed_27106, friend_request_clear_27108,
        friend_request_incoming_27107, friend_request_reply_27110, presence_update_27113,
        read_id16, request_record, whisper_ack_27116, whisper_received_27117,
    },
    lobby_transport::LobbyMessage,
    match_handoff::{general_channel, join_chat_channel, leave_chat_channel},
};
use orpheus_macro::recv;
use orpheus_wire::jam_codec::{
    Fields,
    Value::{self, Array, Bool, Signed, Struct, Unsigned},
    id16,
};

use super::{
    LobbyCtx,
    router::Opcode,
    social::{
        broadcast_party_state, notify_friends_of_account, push_to_peer, resolve_account_lo_by_name,
    },
};

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn read_u64_field(fields: &Fields, key: u32) -> u64 {
    match fields.get(&key) {
        Some(Unsigned(v)) => *v,
        Some(Signed(v)) if *v >= 0 => *v as u64,
        _ => 0,
    }
}

fn read_str_field(fields: &Fields, key: u32) -> Option<String> {
    match fields.get(&key) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

#[recv(ReqLeavingGame)]
fn handle_leaving_game(ctx: &mut LobbyCtx<'_, '_>, _m: &LobbyMessage) -> Result<(), io::Error> {
    if let Some(seat) = ctx.lease.seat.take() {
        let _ = ctx.lobby.game.release_seat(&seat.handoff);
        let old = ctx.lease.channel();
        ctx.lease.set_seat(None);
        ctx.session.send(&leave_chat_channel(old))?;
        ctx.session.send(&join_chat_channel(general_channel()))?;
    }
    Ok(())
}

/// Handle `52902` (`REQ_LEAVE_MATCH_LOBBY`) when the player has an active non-custom match lobby.
/// Returns `Ok(true)` if handled as non-custom, `Ok(false)` if custom-room handler should process it.
pub(super) fn handle_non_custom_leave_lobby(
    ctx: &mut LobbyCtx<'_, '_>,
    m: &LobbyMessage,
) -> Result<bool, io::Error> {
    let Some(req) = parse_leave_match_lobby(m) else {
        return Ok(false);
    };
    let me_lo = ctx.login.identity.account_lo;
    let active_non_custom = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        social.clear_non_custom_for_account(me_lo)
    };
    let Some(info) = active_non_custom else {
        return Ok(false);
    };
    if let Some(seat) = ctx.lease.seat.take() {
        let _ = ctx.lobby.game.release_seat(&seat.handoff);
        ctx.lease.set_seat(None);
    }
    let id = if req.match_lobby_id != [0, 0] {
        req.match_lobby_id
    } else {
        info.match_lobby_id
    };
    ctx.session.send(&match_disconnected(id))?;
    if info.ranked {
        ctx.session.send(&ranked_empty_roster())?;
    }
    Ok(true)
}

#[recv(ReqLeaderboard)]
fn handle_leaderboard(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let names = ctx.lobby.accounts.all_saved()?;
    let mut loaded: Vec<(String, Profile, Identity)> = Vec::new();
    for name in names {
        let id = account_id_for(&name);
        if let Ok(Some(acc)) = ctx.lobby.accounts.by_id(id) {
            let p = acc.profile().clone();
            loaded.push((acc.name.clone(), p, Identity::for_account(acc.account_lo)));
        }
    }
    let players: Vec<(&str, &Profile, Identity)> = loaded
        .iter()
        .map(|(n, p, id)| (n.as_str(), p, *id))
        .collect();
    let me_profile = ctx.login.account.profile();
    let friends_lower: HashSet<String> = me_profile
        .friends
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let page = leaderboard_page(
        &m.2,
        &ctx.lobby.ranked,
        &ctx.lobby.collection,
        &ctx.login.account.name,
        &me_profile,
        &players,
        &friends_lower,
        now_secs(),
    )?;
    ctx.session.send(&page)?;
    Ok(())
}

#[recv(ReqFriendSend)]
fn handle_friend_send(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let token = read_u64_field(&m.2, 0x78);
    let target_name = read_str_field(&m.2, 0x80)
        .or_else(|| read_str_field(&m.2, 0x88))
        .unwrap_or_default();
    let Some(target_lo) = resolve_account_lo_by_name(&ctx.lobby.accounts, &target_name) else {
        ctx.session
            .send(&friend_request_reply_27110(token, TEXT_FRIEND_BAD_NAME, 1))?;
        return Ok(());
    };
    let me_lo = ctx.login.identity.account_lo;
    if target_lo == me_lo {
        ctx.session
            .send(&friend_request_reply_27110(token, TEXT_FRIEND_BAD_NAME, 1))?;
        return Ok(());
    }
    let target_acc = ctx.lobby.accounts.by_id(target_lo)?;
    let Some(target_acc) = target_acc else {
        ctx.session
            .send(&friend_request_reply_27110(token, TEXT_FRIEND_BAD_NAME, 1))?;
        return Ok(());
    };
    let already = {
        let p = ctx.login.account.profile();
        p.friends
            .iter()
            .any(|f| f.eq_ignore_ascii_case(&target_acc.name))
    };
    if already {
        ctx.session
            .send(&friend_request_reply_27110(token, TEXT_FRIEND_ALREADY, 1))?;
        return Ok(());
    }

    ctx.session
        .send(&friend_request_reply_27110(token, TEXT_FRIEND_SENT, 0))?;
    let me_btag = ctx.login.account.battle_tag();
    let target_btag = target_acc.battle_tag();
    let rec = request_record(
        account_id_from_lo(me_lo),
        me_lo,
        &me_btag,
        account_id_from_lo(target_lo),
        &target_btag,
    );
    let _ = push_to_peer(ctx.lobby, target_lo, friend_request_incoming_27107(rec));
    Ok(())
}

#[recv(ReqFriendAnswer)]
fn handle_friend_answer(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let token = read_u64_field(&m.2, 0x78);
    let inviter_lo =
        m.2.get(&0x80)
            .and_then(read_id16)
            .map(|id| id[0] as u32)
            .unwrap_or(0);
    let accept = matches!(m.2.get(&0x90), Some(Bool(true)));
    let me_lo = ctx.login.identity.account_lo;
    let now = now_secs();

    ctx.session.send(&friend_answer_reply_27111(token, 0))?;
    if inviter_lo != 0 {
        ctx.session
            .send(&friend_request_clear_27108(account_id_from_lo(inviter_lo)))?;
    }
    if accept {
        if let Ok(Some(inviter_acc)) = ctx.lobby.accounts.by_id(inviter_lo) {
            {
                let mut my_profile = ctx.login.account.profile();
                if !my_profile
                    .friends
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&inviter_acc.name))
                {
                    my_profile.friends.push(inviter_acc.name.clone());
                }
            }
            ctx.login.account.save()?;
            {
                let mut their_profile = inviter_acc.profile();
                if !their_profile
                    .friends
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&ctx.login.account.name))
                {
                    their_profile.friends.push(ctx.login.account.name.clone());
                }
            }
            inviter_acc.save()?;

            let inv_id = Identity::for_account(inviter_lo);
            let my_id = Identity::for_account(me_lo);
            let inv_p = inviter_acc.profile();
            let my_p = ctx.login.account.profile();
            ctx.session.send(&friend_added_27105(inv_id.account_id()))?;
            ctx.session.send(&friend_cards_20809(
                &[(&inv_p, inv_id, ctx.lobby.collection.portrait_frame(&inv_p))],
                now,
            ))?;
            let _ = push_to_peer(
                ctx.lobby,
                inviter_lo,
                friend_added_27105(my_id.account_id()),
            );
            let _ = push_to_peer(
                ctx.lobby,
                inviter_lo,
                friend_cards_20809(
                    &[(&my_p, my_id, ctx.lobby.collection.portrait_frame(&my_p))],
                    now,
                ),
            );
        }
    }
    Ok(())
}

#[recv(ReqFriendRemove)]
fn handle_friend_remove(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let token = read_u64_field(&m.2, 0x78);
    let target_lo =
        m.2.get(&0x80)
            .and_then(read_id16)
            .map(|id| id[0] as u32)
            .unwrap_or(0);
    let me_lo = ctx.login.identity.account_lo;
    ctx.session.send(&friend_remove_reply_27112(token, 0))?;
    if let Ok(Some(target_acc)) = ctx.lobby.accounts.by_id(target_lo) {
        {
            let mut my_p = ctx.login.account.profile();
            my_p.friends
                .retain(|f| !f.eq_ignore_ascii_case(&target_acc.name));
        }
        ctx.login.account.save()?;
        {
            let mut their_p = target_acc.profile();
            their_p
                .friends
                .retain(|f| !f.eq_ignore_ascii_case(&ctx.login.account.name));
        }
        target_acc.save()?;
        ctx.session
            .send(&friend_removed_27106(account_id_from_lo(target_lo)))?;
        let _ = push_to_peer(
            ctx.lobby,
            target_lo,
            friend_removed_27106(account_id_from_lo(me_lo)),
        );
    }
    Ok(())
}

#[recv(ReqWhisper)]
fn handle_whisper(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let token = read_u64_field(&m.2, 0x78);
    let target_lo =
        m.2.get(&0x80)
            .and_then(read_id16)
            .map(|id| id[0] as u32)
            .unwrap_or(0);
    let text = read_str_field(&m.2, 0x90).unwrap_or_default();
    ctx.session.send(&whisper_ack_27116(token))?;
    if target_lo != 0 {
        let sender = account_id_from_lo(ctx.login.identity.account_lo);
        let _ = push_to_peer(ctx.lobby, target_lo, whisper_received_27117(sender, &text));
    }
    Ok(())
}

#[recv(ReqPresenceStatus)]
fn handle_presence_status(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let status = read_u64_field(&m.2, 0x78) as u8;
    ctx.login.account.set_status(status);
    let now = now_secs();
    let me_lo = ctx.login.identity.account_lo;
    let my_p = ctx.login.account.profile();
    let records = ctx.lobby.presence.records(
        &my_p,
        me_lo,
        status.max(1),
        my_p.last_online,
        now,
        View::Friend,
    )?;
    ctx.session.send(&presence_update_27113(records))?;
    drop(my_p);
    notify_friends_of_account(ctx.lobby, me_lo, true, now);
    Ok(())
}

#[recv(
    ReqPartyInvite,
    ReqPartyJoinGroup,
    ReqPartyInviteGroup,
    ReqPartyKick,
    ReqPartyPromote,
    ReqPartyLeave,
    ReqPartyAccept,
    ReqPartyDecline,
    ReqPartyAcceptMerge,
    ReqPartyDeclineMerge
)]
fn handle_party(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let me_lo = ctx.login.identity.account_lo;
    let now = now_secs();
    let target_lo =
        m.2.get(&0x78)
            .and_then(read_id16)
            .map(|id| id[0] as u32)
            .unwrap_or(0);

    let pid_to_broadcast: Option<[u64; 2]> = {
        let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
        let may_invite = ctx
            .login
            .account
            .profile()
            .settings
            .get("+0x10D")
            .and_then(|s| s.get("+0x0"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true);
        social.state.ensure_solo_party(me_lo, may_invite);

        match m.1 {
            22102 | 22104 => {
                if target_lo == 0 {
                    None
                } else if social.state.invite_player(me_lo, target_lo, now).is_some() {
                    social.state.party_for(me_lo).map(|p| p.party_id)
                } else {
                    let err = (
                        LOBBY,
                        LOBBY_PARTY_ERROR,
                        Fields::from([(0x78, Unsigned(PARTY_ERROR_CANNOT_SUGGEST))]),
                    );
                    let _ = push_to_peer(ctx.lobby, me_lo, err);
                    None
                }
            }
            22105 => social
                .state
                .kick_or_cancel(me_lo, target_lo)
                .map(|(pid, _)| pid),
            22106 => social.state.promote_leader(me_lo, target_lo),
            22107 => social.state.leave_party(me_lo),
            22108 => social.state.accept_invite(me_lo, target_lo, now),
            22109 => social.state.decline_invite(me_lo, target_lo),
            22103 | 22110 | 22111 => social.state.party_for(me_lo).map(|p| p.party_id),
            _ => None,
        }
    };

    if let Some(pid) = pid_to_broadcast {
        broadcast_party_state(ctx.lobby, pid, now);
    }
    Ok(())
}

#[recv(
    ReqGroupSearch,
    ReqGroupList,
    ReqGroupStop,
    ReqGroupSlots,
    ReqGroupWatch,
    ReqGroupUnwatch
)]
fn handle_group_finder(ctx: &mut LobbyCtx<'_, '_>, m: &LobbyMessage) -> Result<(), io::Error> {
    let me_lo = ctx.login.identity.account_lo;
    let now = now_secs();
    match m.1 {
        52200 => {
            let token = read_u64_field(&m.2, 0x78);
            let social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
            let pids = social.state.search_listed_parties();
            let _ = pids;
            ctx.session.send(&(
                GROUPS,
                GROUPS_SEARCH_RESULTS,
                Fields::from([(0x78, Unsigned(token)), (0x80, Array(Vec::new()))]),
            ))?;
            let _ = social.state.party_for(me_lo);
        }
        52201 => {
            let pid_opt = {
                let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
                let pid = social.state.ensure_solo_party(me_lo, true);
                if let Some(party) = social.state.parties.get_mut(&pid) {
                    party.listing = Some(m.2.clone());
                    party.searching = true;
                }
                Some(pid)
            };
            if let Some(pid) = pid_opt {
                broadcast_party_state(ctx.lobby, pid, now);
            }
        }
        52202 => {
            let (pid_opt, watchers) = {
                let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
                let pid = social.state.ensure_solo_party(me_lo, true);
                if let Some(party) = social.state.parties.get_mut(&pid) {
                    party.listing = None;
                    party.searching = false;
                }
                let watchers = social.state.watchers_for(pid);
                (Some(pid), watchers)
            };
            if let Some(pid) = pid_opt {
                broadcast_party_state(ctx.lobby, pid, now);
                let removed = (
                    GROUPS,
                    GROUPS_REMOVED,
                    Fields::from([(0x78, Array(vec![Struct(id16(pid[0], pid[1]))]))]),
                );
                for w in watchers {
                    let _ = push_to_peer(ctx.lobby, w, removed.clone());
                }
            }
        }
        52203 => {
            let slots: Vec<u8> = match m.2.get(&0x78) {
                Some(Array(arr)) => arr
                    .iter()
                    .filter_map(|v| match v {
                        Unsigned(n) => u8::try_from(*n).ok(),
                        _ => None,
                    })
                    .collect(),
                _ => vec![1],
            };
            let (pid_opt, watchers) = {
                let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
                let pid = social.state.ensure_solo_party(me_lo, true);
                if let Some(party) = social.state.parties.get_mut(&pid) {
                    party.lfg_slots.insert(me_lo, slots);
                }
                let watchers = social.state.watchers_for(pid);
                (Some(pid), watchers)
            };
            if let Some(pid) = pid_opt {
                broadcast_party_state(ctx.lobby, pid, now);
                if !watchers.is_empty() {
                    let upd = (
                        GROUPS,
                        GROUPS_UPDATED,
                        Fields::from([(0x78, Array(Vec::new()))]),
                    );
                    for w in watchers {
                        let _ = push_to_peer(ctx.lobby, w, upd.clone());
                    }
                }
            }
        }
        52204 | 52205 => {
            let pids: Vec<[u64; 2]> = match m.2.get(&0x78) {
                Some(Array(arr)) => arr.iter().filter_map(read_id16).collect(),
                _ => Vec::new(),
            };
            let mut social = ctx.lobby.social.lock().unwrap_or_else(|e| e.into_inner());
            social.state.set_watch(me_lo, &pids, m.1 == 52204);
        }
        _ => {}
    }
    Ok(())
}
