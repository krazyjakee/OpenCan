//! Weapon selection, inventory restoration, idle weapon-out, and CPU target reception.

use super::super::{CheckedHotseatSetup, PreparedMatchResources};
use super::poses::aim_pose;
use super::{MatchAction, MatchCommand, MatchControls, inventory, physical_slot};
use w2_sim::hotseat_match::{ShotPhase, TurnPhase, TurnState};
use w2_sim::worm_movement::{
    MovementMatchServices, MovementSessionError, MovementTerrain, PreparedControl,
};

impl MatchControls {
    ///407420 saves the remembered-or-fallback physical selector before
    ///emitting its ordinary412 principal. Keep that order on the same cells;
    ///a rejected actor principal cannot invent a second memory or stock bank.
    pub(in crate::hotseat_match) fn restore_inventory_selection(
        &mut self,
        slot: usize,
        turn: &mut TurnState,
        services: &mut MovementMatchServices<'_, 48>,
        terrain: MovementTerrain<'_>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<(), MovementSessionError> {
        services.actor(slot)?;
        let remembered = self.remembered_weapons[slot]
            .map(|id| {
                configuration
                    .weapons
                    .iter()
                    .position(|weapon| weapon.id == id)
                    .ok_or(MovementSessionError::Bounds(
                        "remembered physical capability",
                    ))
            })
            .transpose()?;
        let next = inventory::activation_profile(
            remembered,
            &self.ammunition,
            &configuration.weapons,
            &configuration.weapon_selection_words,
            slot / 8,
        )?;
        self.remembered_weapons[slot] = next.map(|index| configuration.weapons[index].id);
        self.selection_present[slot] = next.is_some();
        if let Some(next) = next {
            self.selected_weapons[slot] = next;
            self.apply_from(
                (
                    MatchCommand {
                        actor_slot: slot,
                        action: MatchAction::SelectWeapon(next),
                    },
                    inventory::selection::SelectionEntry::Activation,
                ),
                turn,
                services,
                terrain,
                resources,
                configuration,
            )?;
        }
        Ok(())
    }

    ///41d80b's virtual80(67) from the controlled idle actor. 4194f0 runs
    ///420060 with old mode65, the SAME lnk-then-aim entry an Aim press makes
    ///from idle; no aim, charge or fuse input is synthesized. The caller has
    ///already applied engine::idle_pose::weapon_out and owns the rope family.
    pub(in crate::hotseat_match) fn take_weapon_out(
        &mut self,
        services: &mut MovementMatchServices<'_, 48>,
        slot: usize,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<(), MovementSessionError> {
        let physical = configuration
            .weapons
            .get(self.selected_weapons[slot])
            .ok_or(MovementSessionError::Bounds("idle weapon selection"))?
            .id
            .value();
        if physical == 32 {
            //420060's21c/240/23c writes, as the Teleport selection entry.
            self.shooting[slot].charge = 0;
            self.rope[slot].word_240 = 0;
            self.rope[slot].word_23c = 0;
        }
        aim_pose(services, slot, resources, physical, true)
    }

    ///Original41a9a0/411 copies the packed signed point and2b8 after the
    ///matching owner, controlled13c and2a0 guards. Readiness/selected family/
    ///shooting phase are human-producer constraints, absent from this receiver.
    ///The recovered4577f0 CPU producer always supplies zero2bc; other fourth
    ///words stay explicit unsupported input rather than being silently dropped.
    fn receive_cpu_target_packet(
        &mut self,
        slot: usize,
        actor: &PreparedControl,
        packet: [u32; 5],
    ) -> Result<bool, MovementSessionError> {
        if slot >= self.targets.len() {
            return Err(MovementSessionError::Bounds("CPU target actor slot"));
        }
        let words = actor.words();
        let entry = words.body.contact.landing.entry;
        if packet[0] != entry.word_134
            || packet[1] != entry.word_138
            || words.control.word_13c == 0
            || entry.word_2a0 != 0
        {
            return Ok(false);
        }
        if packet[4] != 0 {
            return Err(MovementSessionError::Bounds(
                "unrecovered CPU411 fourth word",
            ));
        }
        self.targets[slot] = Some(w2_sim::homing_weapons::WorldTarget::from_original_packet(
            packet[2],
        ));
        self.strike_direction[slot] = packet[3] as i32;
        Ok(true)
    }

    /// Preserve the original CPU411 admission/store result for committed
    /// view consumers. False packets still retain the original422 chronology.
    pub(in crate::hotseat_match) fn apply_cpu_target_from(
        &mut self,
        turn: &mut TurnState,
        slot: usize,
        actor: &PreparedControl,
        packet: [u32; 5],
        origin: inventory::selection::SelectionEntry,
    ) -> Result<bool, MovementSessionError> {
        if !matches!(turn.phase, TurnPhase::Active | TurnPhase::Retreat)
            || turn.active.map(physical_slot) != Some(slot)
            || actor.health().is_none_or(|health| health.current <= 0)
        {
            return Ok(false);
        }
        if origin != inventory::selection::SelectionEntry::Cpu {
            return Err(MovementSessionError::Bounds("CPU target input origin"));
        }
        self.record_manual_selection_input(turn, slot, actor, MatchAction::CpuTarget(packet));
        self.receive_cpu_target_packet(slot, actor, packet)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_select_weapon(
        &mut self,
        slot: usize,
        weapon: usize,
        entry: inventory::selection::SelectionEntry,
        menu_admitted: bool,
        shooting_allowed: bool,
        mode: u32,
        actor: &PreparedControl,
        services: &mut MovementMatchServices<'_, 48>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<bool, MovementSessionError> {
        if weapon >= configuration.weapons.len() {
            return Err(MovementSessionError::Bounds("selected match weapon"));
        }
        if entry == inventory::selection::SelectionEntry::Activation {
            //407420 sends412 with payloadword3=0.422ae0 stores the
            //principal after these four native guards, before testing
            //that flag for any aim/provider refresh at422c04.
            if inventory::selection::principal_admitted(
                actor,
                self.animal_actor[slot].uses_258 as i32,
            ) {
                inventory::selection::retain_principal(
                    &mut self.animal_actor[slot],
                    &mut self.selected_quantity_16c[slot],
                    &mut self.rope[slot].word_23c,
                    self.ammunition[weapon][slot / 8],
                    inventory::selection::SelectionDescriptor {
                        physical: configuration.weapons[weapon].id.value(),
                        bounded_quantity: inventory::selection::bounded_quantity(
                            configuration.weapons[weapon].id,
                        ),
                        action_limit: configuration.weapon_action_limits
                            [configuration.weapons[weapon].id.index()],
                    },
                );
            }
            return Ok(false);
        }
        let state = &mut self.shooting[slot];
        let selected = &mut self.selected_weapons[slot];
        if menu_admitted
            && shooting_allowed
            && state.phase == ShotPhase::Aiming
            && inventory::selection::principal_admitted(
                actor,
                self.animal_actor[slot].uses_258 as i32,
            )
            && actor.words().body.contact.landing.entry.word_2a0 == 0
            && self.firearms[slot].can_change_weapon()
            && self.melee[slot].can_change_weapon()
            && self.terrain_tools[slot].can_change_weapon()
            && self.mobility[slot].can_change_weapon()
        {
            inventory::selection::remember(
                &mut self.remembered_weapons[slot],
                configuration.weapons[weapon].id,
                self.ammunition[weapon][slot / 8],
                configuration.weapon_selection_words[configuration.weapons[weapon].id.index()],
            );
            inventory::select(selected, state, &configuration.weapons, weapon)?;
            self.selection_present[slot] = true;
            //Team412 (0x4084cd) clamps its retained cursor with
            //0x412740 when the selected physical weapon is Girder.
            if configuration.weapons[weapon].id.value() == 27
                && let Some(target) = self.targets[slot]
                && let Some(variant) =
                    w2_sim::terrain_tools::GirderVariant::checked(self.girder_variant[slot], 18)
                && let Ok(image) = resources.girder_image(variant)
            {
                let point = target.point();
                let [x, y] =
                    w2_sim::terrain_tools::clamp_girder_cursor([point.x, point.y], image.size());
                let bounds = resources.terrain.mask().layout();
                if let Some(clamped) = w2_sim::homing_weapons::WorldTarget::checked(
                    w2_sim::ground_step::GroundPosition { x, y },
                    bounds.width(),
                    bounds.height(),
                ) {
                    self.targets[slot] = Some(clamped);
                }
            }
            inventory::selection::retain_principal(
                &mut self.animal_actor[slot],
                &mut self.selected_quantity_16c[slot],
                &mut self.rope[slot].word_23c,
                self.ammunition[weapon][slot / 8],
                inventory::selection::SelectionDescriptor {
                    physical: configuration.weapons[weapon].id.value(),
                    bounded_quantity: inventory::selection::bounded_quantity(
                        configuration.weapons[weapon].id,
                    ),
                    action_limit: configuration.weapon_action_limits
                        [configuration.weapons[weapon].id.index()],
                },
            );
            if configuration.weapons[weapon].id.value() == 47
                || self.animal_actor[slot].selected_168 == 47
            {
                self.animal_actor[slot].selected_168 = if configuration.weapons[weapon].id.value()
                    == 47
                    && self.ammunition[weapon][slot / 8] != 0
                {
                    47
                } else {
                    0
                };
                if configuration.weapons[weapon].id.value() == 47 {
                    self.animal_actor[slot].limit_25c = configuration.nuclear.actions;
                }
            }
            if let Some(tool) = configuration.weapons[weapon].terrain_tool {
                self.animal_actor[slot].selected_168 = tool.behavior.id().raw();
            }
            //0x422c04's refresh arm needs descriptor64, controlled13c,
            //input260 and mode65/67: it enters67 immediately for every weapon
            //except Rope, Bungee and Parachute (422c20..422c7c), then419470
            //clears the cursor target300.
            let status_requested = configuration.weapon_discriminators
                [configuration.weapons[weapon].id.index()][0]
                != 0
                && actor.words().control.word_13c != 0
                && self.animal_actor[slot].input_260 != 0;
            if matches!(mode, 0x65 | 0x67)
                && status_requested
                && configuration.weapons[weapon].rope.is_none()
                && !matches!(configuration.weapons[weapon].id.value(), 30 | 31)
            {
                if configuration.weapons[weapon].id.value() == 32 {
                    state.charge = 0;
                    self.rope[slot].word_240 = 0;
                    self.rope[slot].word_23c = 0;
                }
                aim_pose(
                    services,
                    slot,
                    resources,
                    configuration.weapons[weapon].id.value(),
                    mode == 0x65,
                )?;
            }
            if matches!(mode, 0x65 | 0x67) && status_requested {
                self.actor_draw[slot].target_cursor_300 = 0;
            }
            return Ok(status_requested);
        }
        Ok(false)
    }
}
