//! Read-only debug snapshots for pets, barriers, and recent explosions.

use super::RoomSimulation;
use crate::game_debug::{
    DebugBarrier, DebugExplosion, DebugPet, MAX_DEBUG_BARRIERS, MAX_DEBUG_PETS,
};

impl RoomSimulation {
    pub fn record_debug_explosion(&self, tick: u32, owner: u32, position: [f64; 3], radius: f64) {
        if !position.iter().all(|v| v.is_finite()) || !radius.is_finite() {
            return;
        }
        self.spatial().debug_explosions.push(DebugExplosion {
            tick,
            owner,
            position,
            radius,
        });
    }

    pub fn debug_explosions(&self) -> Vec<DebugExplosion> {
        self.spatial().debug_explosions.snapshot()
    }

    pub fn debug_pets(&self) -> Vec<DebugPet> {
        let mut pets: Vec<DebugPet> = self
            .iter_pets()
            .map(|(entity, pet)| DebugPet {
                entity,
                definition: pet.definition,
                owner: pet.pet_owner().unwrap_or(pet.owner),
                position: pet.position,
                velocity: pet.velocity,
                yaw: pet.yaw,
                attached_to: pet.attach,
                possessed_by: pet.control_mover.is_some().then_some(pet.owner),
            })
            .collect();
        pets.sort_unstable_by_key(|p| p.entity);
        pets.truncate(MAX_DEBUG_PETS);
        pets
    }

    pub fn debug_barriers(&self) -> Vec<DebugBarrier> {
        let mut barriers = Vec::new();
        for (wire, pet) in self.iter_pets() {
            let Some(vitals) = pet.vitals.as_ref() else {
                continue;
            };
            if vitals.death().is_some() {
                continue;
            }
            let max_health = vitals.maximum();
            let health = vitals.total();
            let attached_barrier = pet.attach.is_some() && max_health >= 200.0;
            if !attached_barrier && pet.receiver.is_none() && max_health < 200.0 {
                continue;
            }
            let center = if attached_barrier {
                let yaw = f64::from(pet.yaw) * std::f64::consts::TAU / 65_536.0;
                let (sin_y, cos_y) = yaw.sin_cos();
                let offset = pet.local_offset.unwrap_or([0.0, 1.15, 1.1]);
                let fwd_dist = if pet.receiver.is_some() {
                    offset[2]
                } else {
                    offset[2].max(0.85)
                };
                [
                    pet.position[0] + cos_y * offset[0] + sin_y * fwd_dist,
                    pet.position[1] + offset[1],
                    pet.position[2] - sin_y * offset[0] + cos_y * fwd_dist,
                ]
            } else {
                pet.position
            };
            barriers.push(DebugBarrier {
                entity: wire,
                owner: pet.pet_owner().unwrap_or(pet.owner),
                center,
                yaw: pet.yaw,
                pitch: pet.pitch,
                health,
                max_health,
            });
        }
        for (wire, dep) in self.iter_deployables() {
            let Some(vitals) = dep.vitals.as_ref() else {
                continue;
            };
            if vitals.death().is_some() || dep.receiver.is_none() {
                continue;
            }
            barriers.push(DebugBarrier {
                entity: wire,
                owner: dep.owner,
                center: dep.position,
                yaw: dep.yaw,
                pitch: 0,
                health: vitals.total(),
                max_health: vitals.maximum(),
            });
        }
        barriers.sort_unstable_by_key(|b| b.entity);
        barriers.truncate(MAX_DEBUG_BARRIERS);
        barriers
    }
}
