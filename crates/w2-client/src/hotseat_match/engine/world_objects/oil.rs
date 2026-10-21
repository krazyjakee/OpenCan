//!40ae80 at the existing ordered physical-family visit, after one4509f0.
use super::super::*;
use super::*;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    random::GameRandomStream,
    world_objects::{OilDrumState, OilDrumUpdateHost, advance_oil_drum},
    worm_movement::MovementMatchServices,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldWaterEffect {
    pub slot: usize,
    pub appearance: u64,
    pub position: GroundPosition,
    pub count: u32,
}

struct OilVisit<'a, 's> {
    fire: fire_host::NormalFireContext<'a, 's>,
    active: &'a mut MatchProjectile,
    activity: &'a mut placed_host::RegistryActivity,
    water: &'a mut Vec<WorldWaterEffect>,
    slot: usize,
}
impl OilDrumUpdateHost for OilVisit<'_, '_> {
    type Error = String;
    fn position(&self) -> GroundPosition {
        self.active.body.position
    }
    fn wet_f4(&mut self) -> Result<bool, String> {
        Ok(self.active.body.wet_word != 0)
    }
    fn physically_active_f0(&mut self) -> Result<bool, String> {
        let body = &self.active.body;
        Ok(body.velocity.x != 0
            || body.velocity.y != 0
            || body.active_force != 0
            || body.wet_word != 0)
    }
    fn refresh_rank_and_activity(&mut self, position: GroundPosition) -> Result<(), String> {
        self.fire.journal.promote_entity(
            super::super::common_registry::RegistryEntity::Projectile {
                slot: self.slot as u16,
                order: self.active.order,
            },
        )?;
        let old = self.active.physical_rank;
        if old != 0 {
            for entry in self.fire.projectiles.iter_mut().flatten() {
                if entry.order != self.active.order && entry.physical_rank < old {
                    entry.physical_rank = entry.physical_rank.wrapping_add(1);
                }
            }
            self.active.physical_rank = 0;
        }
        //40ae80 supplies group12. Keep the common45caa0 range producer,
        //not a private per-oil activity clock or projectile-pending count.
        let region = &mut self.activity.focus[12];
        if region[0] == 0 {
            *region = [
                1,
                position.x as u32,
                position.y as u32,
                position.x as u32,
                position.y as u32,
            ];
        } else {
            region[1] = (region[1] as i32).min(position.x) as u32;
            region[2] = (region[2] as i32).min(position.y) as u32;
            region[3] = (region[3] as i32).max(position.x) as u32;
            region[4] = (region[4] as i32).max(position.y) as u32;
        }
        self.activity.pending_278 = 12;
        Ok(())
    }
    fn draw_113c(&mut self) -> u32 {
        self.fire
            .services
            .with_random(|random| Ok::<_, String>(random.next_u32(GameRandomStream::State113c)))
            .expect("infallible selected world-effect draw")
    }
    fn water_effect(&mut self, position: GroundPosition, count: u32) -> Result<(), String> {
        if self.water.len() < super::super::request_journal::MAX_PRESENTATION_RECEIPTS {
            self.water.push(WorldWaterEffect {
                slot: super::super::projectile_key(self.slot),
                appearance: self.active.order,
                position,
                count,
            });
        }
        Ok(())
    }
    fn set_query_mask(&mut self, mask: u32) -> Result<(), String> {
        self.active.body.collision_mask = mask;
        Ok(())
    }
    fn breakup(&mut self, state: &mut OilDrumState) -> Result<(), String> {
        //Retain the actual mode/guard before synchronous3fd.40ac90 does
        //not invent a new134 latch; the wet prefix owns that word. The common
        //blast dispatch and all resulting children remain in this live visit.
        self.active.world = Some(WorldObjectState::OilDrum(*state));
        self.fire.projectiles[self.slot] = Some(*self.active);
        self.fire.ignite_oil(None, self.active.body.position)
    }
    fn remove(&mut self) -> Result<(), String> {
        self.active.body.removed = true;
        let old = self.active.physical_rank;
        for entry in self.fire.projectiles.iter_mut().flatten() {
            if entry.order != self.active.order && entry.physical_rank > old {
                entry.physical_rank = entry.physical_rank.wrapping_sub(1);
            }
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::hotseat_match::engine) fn visit_oil(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    controls: &mut MatchControls,
    turn: &mut TurnState,
    entries: &mut ProjectilePool,
    sequence: &mut u64,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &mut terrain_changes::TerrainChanges,
    terrain: &mut homing::StagedTerrain,
    journal: &mut request_journal::MatchRequestJournal,
    fire_state: &mut fire_host::FireRegistryState,
    activity: &mut placed_host::RegistryActivity,
    water: &mut Vec<WorldWaterEffect>,
    slot: usize,
    active: &mut MatchProjectile,
    removal_y: i32,
) -> Result<(), String> {
    let Some(WorldObjectState::OilDrum(mut state)) = active.world else {
        return Err("The world event has no retained oil receiver.".into());
    };
    let fire = fire_host::NormalFireContext {
        services,
        resources,
        configuration,
        controls,
        turn,
        projectiles: entries,
        sequence,
        graves,
        changes,
        terrain,
        journal,
        state: fire_state,
        weapon: active.weapon,
        packet: active.packet,
        current_slot: Some(slot),
        failure: None,
    };
    let mut host = OilVisit {
        fire,
        active,
        activity,
        water,
        slot,
    };
    advance_oil_drum(&mut state, removal_y, &mut host)?;
    host.active.world = Some(WorldObjectState::OilDrum(state));
    host.fire.finish()
}

///40b191 does NOT invoke base413e50/426 or add a second impulse. Only the
///kind1 accumulator is thresholded; every other kind requests mode1 directly.
pub(in crate::hotseat_match::engine) fn receive_oil_contact(
    entry: &mut MatchProjectile,
    hit: super::super::direct_contact::DirectHit,
) -> Result<(), String> {
    let Some(WorldObjectState::OilDrum(state)) = &mut entry.world else {
        return Err("The physical contact has no retained oil receiver.".into());
    };
    if state.direct_hit(hit.kind, hit.damage) {
        state.mode = 1;
    }
    Ok(())
}
