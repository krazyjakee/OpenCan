//! Logical command application for active actors inside the movement transaction.

use super::super::{CheckedHotseatSetup, PreparedMatchResources};
use super::poses::{aim_pose, phase_mode, prefire_pose, selected_aim};
use super::{
    MatchAction, MatchCommand, MatchControls, actor_draw, bounce, class1_launch_cues, enter_idle,
    fuse, inventory, physical_slot, ready, uses_generic_shooting,
};
use w2_sim::hotseat_match::{ShotPhase, TurnPhase, TurnState};
use w2_sim::worm_movement::{MovementMatchServices, MovementSessionError, MovementTerrain};

impl MatchControls {
    pub fn apply(
        &mut self,
        command: MatchCommand,
        turn: &mut TurnState,
        services: &mut MovementMatchServices<'_, 48>,
        terrain: MovementTerrain<'_>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<(), MovementSessionError> {
        self.apply_from(
            (command, inventory::selection::SelectionEntry::Human),
            turn,
            services,
            terrain,
            resources,
            configuration,
        )
    }

    pub(in crate::hotseat_match) fn apply_from(
        &mut self,
        (command, entry): (MatchCommand, inventory::selection::SelectionEntry),
        turn: &mut TurnState,
        services: &mut MovementMatchServices<'_, 48>,
        terrain: MovementTerrain<'_>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<(), MovementSessionError> {
        self.apply_status_from(
            (command, entry),
            turn,
            services,
            terrain,
            resources,
            configuration,
        )
        .map(|_| ())
    }

    pub(in crate::hotseat_match) fn apply_status_from(
        &mut self,
        (command, entry): (MatchCommand, inventory::selection::SelectionEntry),
        turn: &mut TurnState,
        services: &mut MovementMatchServices<'_, 48>,
        terrain: MovementTerrain<'_>,
        resources: &PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
    ) -> Result<Option<actor_draw::ActorStatus>, MovementSessionError> {
        let mut status_requested = false;
        let slot = command.actor_slot;
        let actor = *services.actor(slot)?;
        if !matches!(turn.phase, TurnPhase::Active | TurnPhase::Retreat)
            || turn.active.map(physical_slot) != Some(slot)
            || actor.health().is_none_or(|health| health.current <= 0)
        {
            return Ok(None);
        }
        if let MatchAction::CpuTarget(packet) = command.action {
            return self
                .apply_cpu_target_from(turn, slot, &actor, packet, entry)
                .map(|_| None);
        }
        self.record_manual_selection_input(turn, slot, &actor, command.action);
        let command = MatchCommand {
            action: command.action.pointer_as_aim(),
            ..command
        };
        if !self.selection_present[slot]
            && !matches!(
                command.action,
                MatchAction::Movement(_)
                    | MatchAction::SelectWeapon(_)
                    | MatchAction::CycleWeapon
                    | MatchAction::Cancel
                    | MatchAction::Skip
                    | MatchAction::Surrender
            )
        {
            return Ok(None);
        }
        //Normalize application cycling to the SAME explicit selection branch.
        //Its menu result is a physical ID; a profile index is resolved only
        //afterwards. Disabled/empty menus keep the current selection unchanged.
        let action = if command.action == MatchAction::CycleWeapon {
            let current = self
                .selected_profile(slot)
                .map(|index| {
                    configuration
                        .weapons
                        .get(index)
                        .map(|weapon| weapon.id)
                        .ok_or(MovementSessionError::Bounds(
                            "current match weapon selection",
                        ))
                })
                .transpose()?;
            let Some(id) = self.weapon_menu(configuration, slot / 8)?.next(current) else {
                return Ok(None);
            };
            let index = configuration
                .weapons
                .iter()
                .position(|weapon| weapon.id == id)
                .ok_or(MovementSessionError::Bounds("menu physical capability"))?;
            MatchAction::SelectWeapon(index)
        } else {
            command.action
        };
        let menu_admitted = if let MatchAction::SelectWeapon(index) = action {
            let id = configuration
                .weapons
                .get(index)
                .ok_or(MovementSessionError::Bounds("selected match weapon"))?
                .id;
            match entry {
                inventory::selection::SelectionEntry::Activation => true,
                inventory::selection::SelectionEntry::Cpu => self.ammunition[index][slot / 8] != 0,
                inventory::selection::SelectionEntry::Human => {
                    self.weapon_menu(configuration, slot / 8)?.selectable(id)
                }
            }
        } else {
            true
        };
        //TEAM412 runs before forwarding the actor principal. Its query word98
        //must survive later f00/140/signed258 refusal, but not its own22c,
        //stock, owner or414 gates. A human menu still owns delay admission.
        if let MatchAction::SelectWeapon(index) = action {
            if !menu_admitted
                || turn.controls_ended
                || self.inventory_active_worms[slot / 8]
                    != u32::from(turn.active.expect("checked owner").1)
                || actor.words().body.contact.landing.entry.word_22c != 0
                || actor.tools().roster_f00 != 0
                || self.ammunition[index][slot / 8] == 0
            {
                return Ok(None);
            }
            self.inventory_team_weapons[slot / 8] = configuration.weapons[index].id.value();
        }
        let mode = actor.words().body.contact.landing.entry.word_8c;
        let shooting_allowed = turn.phase == TurnPhase::Active;
        //The same live attached actor can select a targeted family before
        //422ef0; its ordinary standing-ready predicate does not apply.
        let attached_targeting = matches!(mode, 0x78..=0x7a);
        if let MatchAction::SelectWeapon(weapon) = action {
            status_requested = self.apply_select_weapon(
                slot,
                weapon,
                entry,
                menu_admitted,
                shooting_allowed,
                mode,
                &actor,
                services,
                resources,
                configuration,
            )?;
            return Ok(status_requested
                .then(|| self.actor_status(configuration, slot))
                .flatten());
        }
        let state = &mut self.shooting[slot];
        let selected = &mut self.selected_weapons[slot];
        match action {
            MatchAction::SetQuantity(quantity) => {
                if (1..=5).contains(&quantity)
                    && fuse::quantity_selectable(configuration, *selected)
                    && shooting_allowed
                    && actor.words().body.contact.landing.entry.word_2a0 == 0
                    && matches!(
                        state.phase,
                        ShotPhase::Aiming | ShotPhase::Charging | ShotPhase::BeforeLaunch
                    )
                    && self.firearms[slot].can_change_weapon()
                    && self.melee[slot].can_change_weapon()
                    && self.terrain_tools[slot].can_change_weapon()
                    && self.mobility[slot].can_change_weapon()
                    && inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                {
                    //40f retains payload2 at298, capped only by positive16c.
                    //This is a human choice, not a selection/turn reset.
                    let requested = i32::from(quantity);
                    let stock = self.selected_quantity_16c[slot];
                    self.animal_actor[slot].quantity_298 = if stock > 0 {
                        requested.min(stock)
                    } else {
                        requested
                    };
                    status_requested = actor.words().control.word_13c != 0;
                }
            }
            MatchAction::SetFuse(fuse) => {
                //The original40e receiver retains payload2 at290. Its
                //keyboard producer's descriptor admission is checked before
                //recording; the receiver changes no charge/fuse deadline.
                if fuse < 5
                    && fuse::selectable(configuration, *selected)
                    && shooting_allowed
                    && actor.words().body.contact.landing.entry.word_2a0 == 0
                    && matches!(
                        state.phase,
                        ShotPhase::Aiming | ShotPhase::Charging | ShotPhase::BeforeLaunch
                    )
                    && self.firearms[slot].can_change_weapon()
                    && self.melee[slot].can_change_weapon()
                    && self.terrain_tools[slot].can_change_weapon()
                    && self.mobility[slot].can_change_weapon()
                    && inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                {
                    state.fuse = fuse;
                    status_requested = actor.words().control.word_13c != 0;
                }
            }
            MatchAction::SetBounce(high) => {
                //Only the retained294 choice changes. Shared owner/health/
                //turn guards above still apply; no input/launch/debit follows.
                if shooting_allowed
                    && matches!(mode, 0x65..=0x69)
                    && ready(&actor)
                    && actor.words().body.contact.landing.entry.word_2a0 == 0
                    && self.firearms[slot].can_change_weapon()
                    && self.melee[slot].can_change_weapon()
                    && self.terrain_tools[slot].can_change_weapon()
                    && self.mobility[slot].can_change_weapon()
                    && inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                {
                    let admitted = bounce::selectable(configuration, *selected);
                    bounce::set(state, admitted, high);
                    status_requested = admitted && actor.words().control.word_13c != 0;
                }
            }
            MatchAction::SetGirderVariant(variant) => {
                if !shooting_allowed
                    || state.phase != ShotPhase::Aiming
                    || !self.terrain_tools[slot].can_change_weapon()
                    || configuration.weapons[*selected].id.value() != 27
                    || self.ammunition[*selected][slot / 8] == 0
                    || w2_sim::terrain_tools::GirderVariant::checked(variant, 18).is_none()
                {
                    return Err(MovementSessionError::Bounds("Girder orientation context"));
                }
                self.girder_variant[slot] = variant;
            }
            MatchAction::SetStrikeDirection(direction) => {
                if !matches!(direction, -1 | 1)
                    || configuration.weapons[*selected].strike.is_none()
                    || !(shooting_allowed || attached_targeting)
                    || state.phase != ShotPhase::Aiming
                    || !(ready(&actor) || attached_targeting)
                {
                    return Err(MovementSessionError::Bounds("strike direction admission"));
                }
                self.strike_direction[slot] = direction;
            }
            MatchAction::SetTarget(target) => {
                let bounds = resources.terrain.mask().layout();
                if !(shooting_allowed || attached_targeting)
                    || state.phase != ShotPhase::Aiming
                    || (configuration.weapons[*selected].id.value() == 27
                        && !self.terrain_tools[slot].can_change_weapon())
                    || (!matches!(configuration.weapons[*selected].id.value(), 2 | 4 | 8 | 48)
                        && configuration.weapons[*selected].strike.is_none()
                        && configuration.weapons[*selected].id.value() != 27)
                    || !inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                    || (entry != inventory::selection::SelectionEntry::Cpu
                        && w2_sim::homing_weapons::WorldTarget::checked(
                            target.point(),
                            bounds.width(),
                            bounds.height(),
                        ) != Some(target))
                {
                    return Err(MovementSessionError::Bounds(
                        "match target context or world bounds",
                    ));
                }
                self.targets[slot] = Some(target);
                // 41b8a6 copies the target packet's nonzero2b8. MB Bomb and
                // Donkey have no horizontal carrier and offer no direction
                // control, yet their carrier only retires once moving: +1.
                if configuration.weapons[*selected]
                    .strike
                    .is_some_and(|strike| strike.carrier.horizontal_percent == 0)
                    && self.strike_direction[slot] == 0
                {
                    self.strike_direction[slot] = 1;
                }
            }
            MatchAction::Movement(tag) => {
                // Original movement from a weapon pose first returns to idle.
                // Action phases68..6b ignore locomotion rather than cancelling
                // an accepted shot. Facing-only edges retain their own guards.
                if mode == 0x67 && matches!(tag, 0x3ff | 0x400 | 0x405 | 0x406) {
                    enter_idle(&self.surrendered, services, slot, resources)?;
                }
                if matches!(mode, 0x68..=0x6e | 0x71) && !matches!(tag, 0x403 | 0x404) {
                    return Ok(None);
                }
                services.apply_input(slot, terrain, tag)?;
            }
            MatchAction::Aim { up, down }
                if shooting_allowed && matches!(mode, 0x65..=0x67) && ready(&actor) =>
            {
                if up != down {
                    if let Some(profile) = configuration.weapons[*selected].melee {
                        let mut common = *actor.common();
                        state.aim = profile
                            .id()
                            .adjust_aim(state.aim, up, down, &mut common)
                            .map_err(|_| MovementSessionError::Bounds("melee held aim"))?;
                        services.set_common(slot, common)?;
                    } else {
                        state.aim(up, down);
                        state.aim = selected_aim(configuration.weapons[*selected], state.aim);
                    }
                    if mode != 0x67 {
                        aim_pose(
                            services,
                            slot,
                            resources,
                            configuration.weapons[*selected].id.value(),
                            mode == 0x65,
                        )?;
                    }
                    services.set_match_phase(slot, state.aim as u32)?;
                }
            }
            MatchAction::CycleFuse if shooting_allowed && state.phase == ShotPhase::Aiming => {
                if fuse::selectable(configuration, *selected) {
                    state.fuse = (state.fuse + 1) % 5;
                    status_requested = actor.words().control.word_13c != 0;
                }
            }
            MatchAction::BeginCharge
                if shooting_allowed
                    && ready(&actor)
                    && matches!(mode, 0x65..=0x67)
                    && inventory::has_stock(
                        &self.ammunition,
                        &configuration.weapons,
                        configuration.weapons[*selected].id,
                        slot / 8,
                    )
                    && (!matches!(configuration.weapons[*selected].id.value(), 2 | 4 | 8 | 48)
                        || self.targets[slot].is_some()) =>
            {
                if state.phase != ShotPhase::Aiming {
                    return Ok(None);
                }
                if inventory::utility_action::UtilityAction::from_physical(
                    configuration.weapons[*selected].id.value(),
                )
                .is_some()
                {
                    //The normal engine's borrowed class4 receiver owns Fire.
                    //Never fall through to class1 charge/voice/projectile work.
                    return Ok(None);
                }
                state.aim = selected_aim(configuration.weapons[*selected], state.aim);
                if mode != 0x67 {
                    aim_pose(
                        services,
                        slot,
                        resources,
                        configuration.weapons[*selected].id.value(),
                        mode == 0x65,
                    )?;
                }
                if let Some(profile) = configuration.weapons[*selected].firearm {
                    if !self.firearms[slot].begin(profile) {
                        return Ok(None);
                    }
                    let before = if profile.id == w2_sim::firearms::FirearmId::Shotgun {
                        0x18c
                    } else {
                        profile.aim_resource()
                    };
                    let pose = resources
                        .pose(before, state.aim as u32)
                        .map_err(|_| MovementSessionError::Bounds("firearm prefire sprite"))?;
                    services.enter_match_pose(slot, 0x69, true, &[pose])?;
                    return Ok(None);
                }
                if let Some(profile) = configuration.weapons[*selected].melee {
                    if !self.melee[slot].begin(configuration.weapons[*selected].melee_actions) {
                        return Ok(None);
                    }
                    if let Some(cue) = profile.id().before_bank_cue() {
                        services.emit_match_queued_cue(slot, cue, 3, true)?;
                    }
                    let before_phase =
                        if matches!(profile.id(), w2_sim::melee::MeleeId::BaseballBat) {
                            state.aim as u32
                        } else {
                            0
                        };
                    let poses = profile
                        .id()
                        .before_resource()
                        .map(|resource| {
                            resources
                                .pose(resource, before_phase)
                                .map_err(|_| MovementSessionError::Bounds("melee before sprite"))
                        })
                        .transpose()?
                        .into_iter()
                        .collect::<Vec<_>>();
                    services.enter_match_pose(slot, 0x69, profile.id().before_clears(), &poses)?;
                    return Ok(None);
                }
                if !uses_generic_shooting(configuration.weapons[*selected]) {
                    return Ok(None);
                }
                let cue = services.with_random(|random| {
                    Ok::<_, MovementSessionError>(state.begin_with_voice(
                        configuration.weapons[*selected].fixed_power_percent,
                        random,
                    ))
                })?;
                if let Some(cue) = cue {
                    services.emit_match_voice(slot, cue)?;
                }
                if state.phase == ShotPhase::BeforeLaunch {
                    prefire_pose(
                        services,
                        slot,
                        resources,
                        configuration.weapons[*selected].id.value(),
                        state.aim,
                    )?;
                } else {
                    services.enter_match_pose(slot, phase_mode(state.phase), false, &[])?;
                }
                //423490 class1, after its voice and69/68 entry (42366c):
                //subtype2 ThrowPowerup28, subtypes3/7 RocketPowerup2a through
                //41d050, replacing the actor's retained314 sound.
                if let Some([powerup, _]) =
                    class1_launch_cues(configuration, configuration.weapons[*selected].id.value())
                {
                    services.emit_match_tool_cue(slot, powerup)?;
                }
            }
            MatchAction::ReleaseFire
                if shooting_allowed && uses_generic_shooting(configuration.weapons[*selected]) =>
            {
                if state.release() {
                    prefire_pose(
                        services,
                        slot,
                        resources,
                        configuration.weapons[*selected].id.value(),
                        state.aim,
                    )?;
                }
            }
            MatchAction::Cancel => {
                let was_charging = state.phase == ShotPhase::Charging;
                state.cancel();
                if was_charging {
                    services.enter_match_pose(slot, 0x67, false, &[])?;
                }
                services.set_common(
                    slot,
                    w2_sim::movement_common::CommonControlWords {
                        word_1c4: 0,
                        word_1c8: 0,
                        word_1d0: 0,
                        ..*services.actor(slot)?.common()
                    },
                )?;
            }
            MatchAction::Skip | MatchAction::Surrender => {
                if command.action == MatchAction::Surrender {
                    inventory::utility::surrender(&mut self.surrendered, (slot / 8 + 1) as u32)?;
                }
                if self.selection_present[slot]
                    && configuration.weapons[*selected].firearm.is_some()
                {
                    self.firearms[slot].interrupt();
                    self.firearm_loop[slot] = false;
                    self.finish_ammunition(slot);
                    if matches!(mode, 0x67..=0x6b) {
                        enter_idle(&self.surrendered, services, slot, resources)?;
                    }
                }
                if self.selection_present[slot]
                    && configuration.weapons[self.selected_weapons[slot]]
                        .melee
                        .is_some()
                {
                    self.melee[slot].interrupt();
                    self.finish_ammunition(slot);
                    if matches!(mode, 0x67..=0x6b) {
                        enter_idle(&self.surrendered, services, slot, resources)?;
                    }
                }
                //409 ->439210 ->416 clears this team's actual retained
                //active-worm word; it does not discard per-worm selection.
                inventory::selection::retain_active_worm(
                    &mut self.inventory_active_worms,
                    (slot / 8 + 1) as u32,
                    0,
                )?;
                turn.skip();
            }
            _ => {}
        }
        Ok(status_requested
            .then(|| self.actor_status(configuration, slot))
            .flatten())
    }
}
