//!458d40 in the existing live3ea visitor; no family-private loop or RNG.
use super::super::*;
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    world_objects::{CrateState, CrateUpdateHost, advance_crate, emit_crate_breakup},
    worm_movement::MovementMatchServices,
};

struct CrateVisit<'a, 's> {
    fire: fire_host::NormalFireContext<'a, 's>,
    active: &'a mut MatchProjectile,
    activity: &'a mut placed_host::RegistryActivity,
    water: &'a mut Vec<WorldWaterEffect>,
    registry: &'a mut WorldRegistryState,
    slot: usize,
}
impl CrateUpdateHost for CrateVisit<'_, '_> {
    type Error = String;
    fn position(&self) -> GroundPosition {
        self.active.body.position
    }
    fn physically_active_f0(&mut self) -> Result<bool, String> {
        Ok(super::physically_active_f0(&self.active.body))
    }
    fn refresh_rank_and_activity(&mut self, position: GroundPosition) -> Result<(), String> {
        super::refresh_rank_and_activity(
            &mut self.fire,
            self.active,
            self.activity,
            self.slot,
            position,
        )
    }
    fn wet_f4(&mut self) -> Result<bool, String> {
        Ok(self.active.body.wet_word != 0)
    }
    fn enter_mode(&mut self, state: &mut CrateState, mode: u32) -> Result<(), String> {
        if let Some(effect) = state.enter_mode(&mut self.active.body, mode) {
            self.fire
                .journal
                .retain_queued_entity_effect(
                    super::super::projectile_key(self.slot),
                    self.active.order,
                    [0, 0],
                    effect,
                )
                .string_err()?;
        }
        Ok(())
    }
    fn probe_f8(&mut self, position: GroundPosition) -> Result<bool, String> {
        use w2_sim::hotseat_match::ProjectileContacts;
        let resources = self.fire.resources;
        let body = &self.active.body;
        let holder = resources.projectile_footprint(4)?;
        let mut ordinary = super::super::contacts(resources, self.fire.services.actors())?;
        ordinary
            .set_projectile(holder.mask(), holder.offset)
            .string_err()?;
        ordinary
            .prepare(body)
            .unwrap_or_else(|never| match never {});
        let terrain = w2_sim::terrain::MonoMask::new(
            resources.terrain.mask().layout(),
            self.fire.terrain.collision(resources),
        )
        .string_err()?;
        let hit = ordinary
            .query_on(body, position, terrain)
            .unwrap_or_else(|never| match never {});
        let mut world = WorldContactView::new(self.fire.projectiles, self.slot, 4);
        world.prepare(body, resources)?;
        Ok(world.query(body, position, resources, hit)?.is_some())
    }
    fn draw_113c(&mut self) -> u32 {
        super::draw_113c(self.fire.services)
    }
    fn water_effect(&mut self, position: GroundPosition, count: u32) -> Result<(), String> {
        super::record_water_effect(self.water, self.slot, self.active.order, position, count);
        Ok(())
    }
    fn breakup(&mut self, state: &mut CrateState) -> Result<(), String> {
        //4586b9 publishes134 before synchronous3fd. Retain the same word
        //before any receiver can observe the exploding crate.
        state.word_134 = 1;
        self.active.world = Some(WorldObjectState::Crate(*state));
        self.fire.projectiles[self.slot] = Some(*self.active);
        emit_crate_breakup(
            self.active.body.position,
            state.contents.selector,
            //458680 reads shared1144 (typed word3) beside the selector.
            self.registry.priority_1144,
            &mut self.registry.direction,
            &mut self.fire,
        )?;
        self.fire.finish()
    }
    fn remove(&mut self) -> Result<(), String> {
        super::remove_world_object(self.fire.projectiles, self.active);
        self.registry.removed_crate();
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::hotseat_match::engine) fn visit_crate(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    controls: &mut MatchControls,
    turn: &mut TurnState,
    entries: &mut ProjectilePool,
    sequence: &mut u64,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &mut terrain_changes::TerrainChanges,
    terrain: &mut terrain_changes::LazyStagedTerrain,
    journal: &mut request_journal::MatchRequestJournal,
    fire_state: &mut fire_host::FireRegistryState,
    activity: &mut placed_host::RegistryActivity,
    water: &mut Vec<WorldWaterEffect>,
    registry: &mut WorldRegistryState,
    slot: usize,
    active: &mut MatchProjectile,
    removal_y: i32,
) -> Result<(), String> {
    let Some(WorldObjectState::Crate(mut state)) = active.world else {
        return Err("The world event has no retained crate receiver.".into());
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
        weapon: usize::MAX,
        packet: active.packet,
        current_slot: Some(slot),
        failure: None,
    };
    let mut host = CrateVisit {
        fire,
        active,
        activity,
        water,
        registry,
        slot,
    };
    advance_crate(&mut state, removal_y, &mut host)?;
    host.active.world = Some(WorldObjectState::Crate(state));
    host.fire.finish()
}

///426 delegates base virtual114 impulse, then unconditionally enters67.
///It does not copy the direct-hit amount into base118 (3fd owns that word).
pub(in crate::hotseat_match::engine) fn receive_crate_contact(
    entry: &mut MatchProjectile,
    hit: direct_contact::DirectHit,
) -> Result<(), String> {
    let Some(WorldObjectState::Crate(state)) = &mut entry.world else {
        return Err("The physical contact has no retained crate receiver.".into());
    };
    entry.body.add_impulse(hit.impulse, 0);
    let _ = state.enter_mode(&mut entry.body, 0x67);
    Ok(())
}

impl MatchCore {
    ///439c80/3ec at439d4d..e11 queues3fa for Fire only offline(311c zero),
    ///while a turn-crate drop is in progress(4f0) and the controller, not a
    ///worm, is the top input consumer. The spent4ec drop latch is the4f0
    ///window; its settle-time clear only follows the crate's landing68.
    pub(in crate::hotseat_match) fn parachute_release_available(&self) -> bool {
        self.configuration.match_menu_scope != crate::hotseat_match::MatchMenuScope::Network
            && matches!(
                self.turn.phase,
                w2_sim::hotseat_match::TurnPhase::Selecting
                    | w2_sim::hotseat_match::TurnPhase::Resolving
            )
            && !self.world.registry.drop_due
    }
    ///The queued3fa reaches every crate before the next live dispatch.
    pub(in crate::hotseat_match) fn release_crate_parachutes(&mut self) -> bool {
        if !self.parachute_release_available() {
            return false;
        }
        let mut released = false;
        for entry in self.projectiles.iter_mut().flatten() {
            if let Some(WorldObjectState::Crate(state)) = &mut entry.world {
                released |= state.release_parachute(&mut entry.body);
            }
        }
        released
    }
}
