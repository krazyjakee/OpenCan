//! Per-tick shooting control progression, turn action lifecycle, and ammunition settlement.

use super::super::{CheckedHotseatSetup, PreparedMatchResources};
use super::poses::{aim_resources, phase_mode};
use super::{ControlVisit, MatchControls, class1_launch_cues, inventory, uses_generic_shooting};
use w2_sim::hotseat_match::{ShotEffect, ShotPhase};
use w2_sim::random::GameRandomStreams;
use w2_sim::worm_movement::{MovementSessionError, PreparedControl};

impl MatchControls {
    /// Returns a pending constructor packet. The caller dispatches it after
    /// physical entity controls, before the deferred projectile event stage.
    pub fn control(
        &mut self,
        slot: usize,
        actor: &mut PreparedControl,
        random: &mut GameRandomStreams,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<ControlVisit, MovementSessionError> {
        if !self.selection_present[slot] {
            return Ok((false, None, false));
        }
        let mode = actor.words().body.contact.landing.entry.word_8c;
        if !matches!(mode, 0x67..=0x6b) {
            return Ok((false, None, false));
        }
        if !uses_generic_shooting(configuration.weapons[self.selected_weapons[slot]]) {
            return Ok((true, None, false));
        }
        let state = &mut self.shooting[slot];
        let previous = state.phase;
        let weapon = self.selected_weapons[slot];
        let raw_weapon = configuration.weapons[weapon].id.value();
        let landing = actor.words().body.contact.landing;
        let effect = state.advance_weapon(
            raw_weapon,
            self.targets[slot]
                .map(|target| target.packet_words())
                .unwrap_or([0; 2]),
            landing.position,
            actor.words().body.contact.word_1a0 as i32,
            [landing.entry.word_134, landing.entry.word_138],
            random,
        );
        if state.phase != previous {
            let target = if effect == ShotEffect::Finished {
                0x65
            } else {
                phase_mode(state.phase)
            };
            let (clear, poses) = if effect == ShotEffect::Finished {
                super::super::engine::idle_pose::entry(actor, &self.surrendered, resources)?
            } else if state.phase == ShotPhase::AfterLaunch
                && matches!(raw_weapon, 5..=8 | 33 | 34 | 37)
            {
                (
                    true,
                    vec![
                        resources
                            .pose(0x87, actor.words().provider.current.phase_c)
                            .map_err(|_| MovementSessionError::Bounds("grenade throw sprite"))?,
                    ],
                )
            } else {
                (false, Vec::new())
            };
            actor
                .enter_match_pose(target, clear, &poses)
                .map_err(|error| MovementSessionError::Actor { slot, error })?;
            if state.phase == ShotPhase::BeforeLaunch {
                let pose = aim_resources(raw_weapon).1;
                if actor.words().provider.current.resource_8 == pose {
                    actor.set_match_phase(state.aim as u32);
                } else {
                    let pose = resources
                        .pose(pose, state.aim as u32)
                        .map_err(|_| MovementSessionError::Bounds("weapon prefire sprite"))?;
                    actor
                        .enter_match_pose(0x69, true, &[pose])
                        .map_err(|error| MovementSessionError::Actor { slot, error })?;
                }
            }
        }
        match effect {
            ShotEffect::Launch(packet) => {
                //423b70 class1 after its411fb0 launch: subtype2 queues
                //ThrowRelease29, subtypes3/7 RocketRelease2b (45c000 priority3,
                //unity words), then41d090 stops the retained314 powerup.
                if let Some([_, release]) = class1_launch_cues(configuration, raw_weapon) {
                    actor
                        .emit_match_effect_kind(release, 3)
                        .and_then(|()| actor.emit_match_tool_stop())
                        .map_err(|error| MovementSessionError::Actor { slot, error })?;
                }
                self.ammo_pending[slot] = true;
                Ok((true, Some((weapon, packet)), false))
            }
            ShotEffect::Finished => {
                self.finish_ammunition(slot);
                Ok((true, None, true))
            }
            ShotEffect::None => Ok((true, None, false)),
        }
    }

    ///Rearm the per-action tool continuations at the actual team activation,
    ///after the active worm's selection is restored. A prior416/Skip may have
    ///retired them. Every worm of the team is rearmed here, so one a later
    ///manual41e hands the turn to has no spent action from an earlier turn
    ///(#59); 41e itself rearms nothing. Its416 ends a part-used action
    ///instead (`retire_between_actions`). No turn/delay/random state is
    ///resampled here.
    pub(in crate::hotseat_match) fn rearm_turn_actions(
        &mut self,
        slot: usize,
        configuration: &CheckedHotseatSetup,
        mobility_installed: bool,
    ) {
        let team = slot / 8 * 8;
        for worm in team..team + 8 {
            self.firearms[worm] = w2_sim::firearms::FirearmAction::default();
            self.firearm_loop[worm] = false;
            self.melee[worm] = w2_sim::melee::MeleeAction::default();
            self.terrain_tools[worm] = w2_sim::terrain_tools::TerrainToolAction::default();
            if mobility_installed {
                self.mobility[worm].reset_turn();
            }
        }
        if mobility_installed
            && let Some(index) = self.selected_profile(slot)
            && configuration.weapons[index].terrain_tool.is_none()
            && configuration.weapons[index].id.value() != 47
        {
            self.animal_actor[slot].selected_168 = if self.ammunition[index][slot / 8] != 0 {
                configuration.weapons[index].id.value()
            } else {
                0
            };
        }
    }

    ///Actor416 (41baef) tests actor258, which423490 increments on every
    ///Fire and419480 zeroes once the action completes. The firearm, melee
    ///and terrain-tool continuations keep that count as `actions_used`, so
    ///an action waiting for its next trigger (the Shotgun's second shot) is
    ///258 != 0: 416 then sends425 and the shot is acknowledged. Retire it
    ///here so that this worm's later416 sends no second425. A CPU that
    ///changes worm between Shotgun shots (41e/407500) thus ends its turn, as
    ///the original does, instead of the next worm firing two more (#106).
    pub(in crate::hotseat_match) fn retire_between_actions(&mut self, slot: usize) -> bool {
        use w2_sim::{firearms::FirearmPhase, melee::MeleePhase, terrain_tools::TerrainToolPhase};
        let mut used = false;
        if self.firearms[slot].phase == FirearmPhase::Aiming && self.firearms[slot].actions_used > 0
        {
            self.firearms[slot].interrupt();
            self.firearm_loop[slot] = false;
            used = true;
        }
        if self.melee[slot].phase == MeleePhase::Aiming && self.melee[slot].actions_used > 0 {
            self.melee[slot].interrupt();
            used = true;
        }
        if self.terrain_tools[slot].phase == TerrainToolPhase::Aiming
            && self.terrain_tools[slot].actions_used > 0
        {
            self.terrain_tools[slot].interrupt();
            used = true;
        }
        used
    }

    pub(in crate::hotseat_match) fn finish_ammunition(&mut self, slot: usize) {
        if self.ammo_pending[slot] {
            //4095f0 debits TEAM98 even if a later actor selection principal
            //refused that selector. Keep physical and prepared indices distinct.
            let physical = self.inventory_team_weapons[slot / 8] as usize;
            if let Some(index) = self
                .inventory_physical_profiles
                .get(physical)
                .copied()
                .flatten()
            {
                inventory::finish(
                    &mut self.ammunition[index][slot / 8],
                    &mut self.ammo_pending[slot],
                );
            } else {
                //Physical0 has no usable prepared stock; the acknowledgement
                //still consumes its arm. Positive team selectors are checked.
                self.ammo_pending[slot] = false;
            }
        }
    }

    ///TEAM407e67/424's immediate herd-member arm: 415cc0(team, TEAM98, -1)
    ///beside the shared pending word. The same physical/profile resolution as
    ///4095f0; unlimited negative stock is unchanged by `inventory::adjust`.
    pub(in crate::hotseat_match) fn debit_herd_member(&mut self, slot: usize) {
        let physical = self.inventory_team_weapons[slot / 8] as usize;
        if let Some(index) = self
            .inventory_physical_profiles
            .get(physical)
            .copied()
            .flatten()
        {
            inventory::adjust(&mut self.ammunition[index][slot / 8], -1);
        }
    }
}
