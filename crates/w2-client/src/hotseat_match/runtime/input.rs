//! Admission of typed input and targeted HUD actions before command recording.

use super::*;

impl NormalHotseatRuntime {
    pub fn submit_input(&mut self, command: InputCommand) -> Result<(), String> {
        if command.tick != self.core.movement().next_tick()
            || command.epoch != self.epoch
            || self
                .input_ordinal
                .is_some_and(|ordinal| command.ordinal <= ordinal)
        {
            return Err("Match input has a stale tick, owner or order.".to_owned());
        }
        if matches!(command.input, GameInput::PointerAim(direction) if !(-1..=1).contains(&direction))
        {
            return Err("Pointer aim is up, down or released.".to_owned());
        }
        if self.paused()
            && (matches!(command.input, GameInput::Press(control) if control != Control::Pause)
                || matches!(command.input, GameInput::PointerAim(direction) if direction != 0)
                || command.input == GameInput::ClassicFire(true))
        {
            return Err("The match is paused.".to_owned());
        }
        //A controller3fa Fire (439c80/3ec) is consumed before the outgoing
        //worm's weapon admission; advance_one routes it to the crates.
        let controller_fire = self.core.parachute_release_available();
        if command.input == GameInput::Press(Control::Fire) && !controller_fire {
            self.check_fire_target()?;
        }
        if (command.input == GameInput::ClassicFire(true)
            && !self.classic_attached()
            && !controller_fire)
            || (command.input == GameInput::Shortcut(crate::desktop::Shortcut::AttachedWeapon)
                && self.classic_attached())
        {
            self.check_fire_target()?;
        }
        if let GameInput::Shortcut(shortcut) = command.input {
            self.validate_classic(shortcut)?;
        }
        self.accept(
            AcceptedMatchAction::Input(command.input),
            Some(command.ordinal),
        )?;
        self.input_ordinal = Some(command.ordinal);
        if matches!(
            command.input,
            GameInput::Press(Control::PreviousWeapon | Control::NextWeapon)
        ) || matches!(
            command.input,
            GameInput::Shortcut(shortcut) if shortcut.category().is_some()
        ) {
            self.presentation.arm_target_cursor();
        }
        Ok(())
    }

    fn checked_target(
        &self,
        request: MatchTargetRequest,
    ) -> Result<w2_sim::homing_weapons::WorldTarget, String> {
        self.checked_target_bounds(request, false)
    }

    ///The map producer may return a signed sky/search point outside the
    ///image. Numeric host requests remain strict; this records the same411.
    ///A click that also fires (412e74) follows it with Fire press/release
    ///(407/408); a refused Fire keeps the target for a later Space.
    pub(in crate::hotseat_match) fn action_clicked_target(
        &mut self,
        position: w2_sim::ground_step::GroundPosition,
    ) -> Result<(), String> {
        let fires = self.clicked_target_fires();
        let request = self.clicked_target_request(position)?;
        self.action_clicked_target_request(request)?;
        if fires && self.action(HotseatAction::BeginCharge).is_ok() {
            self.action(HotseatAction::ReleaseFire)?;
        }
        Ok(())
    }

    ///412e74: after the clicked411, the original sends Fire press and
    ///release (407/408) when the selection's403db0 click-fire output (team
    ///d0) is set and the worm (4159a0) holds the weapon out (67) or hangs
    ///attached (78..7a).
    pub(crate) fn clicked_target_fires(&self) -> bool {
        let Some(slot) = self.core.turn.active.map(physical_slot) else {
            return false;
        };
        let Some(weapon) = self.core.controls.selected_profile(slot) else {
            return false;
        };
        let id = self.core.configuration.weapons[weapon].id;
        let [kind, subkind, _] = self.core.configuration.weapon_discriminators[id.index()];
        click_fires(kind, subkind)
            && self.core.movement().actors()[slot]
                .as_ref()
                .is_some_and(|actor| {
                    matches!(
                        actor.words().body.contact.landing.entry.word_8c,
                        0x67 | 0x78..=0x7a
                    )
                })
    }

    pub(crate) fn clicked_target_request(
        &self,
        position: w2_sim::ground_step::GroundPosition,
    ) -> Result<MatchTargetRequest, String> {
        let (team, worm) = self
            .core
            .turn
            .active
            .ok_or("There is no active target owner.")?;
        let request = MatchTargetRequest {
            tick: self.core.movement().next_tick(),
            epoch: self.epoch,
            owner: [u32::from(team), u32::from(worm)],
            position,
        };
        self.checked_target_bounds(request, true)?;
        Ok(request)
    }

    pub(crate) fn action_clicked_target_request(
        &mut self,
        request: MatchTargetRequest,
    ) -> Result<(), String> {
        self.checked_target_bounds(request, true)?;
        self.accept(
            AcceptedMatchAction::Hud(HotseatAction::SetTarget(request)),
            None,
        )
    }

    fn checked_target_bounds(
        &self,
        request: MatchTargetRequest,
        clicked: bool,
    ) -> Result<w2_sim::homing_weapons::WorldTarget, String> {
        let active = self
            .core
            .turn
            .active
            .ok_or("There is no active target owner.")?;
        let slot = physical_slot(active);
        if request.tick != self.core.movement().next_tick()
            || request.epoch != self.epoch
            || request.owner != [u32::from(active.0), u32::from(active.1)]
        {
            return Err("The target belongs to an earlier tick or worm.".to_owned());
        }
        if self.paused()
            || self.core.turn.phase != TurnPhase::Active
            || self.core.controls.shooting[slot].phase != w2_sim::hotseat_match::ShotPhase::Aiming
            || !self.core.controls.mobility[slot].can_change_weapon()
            || self.core.movement().actors()[slot]
                .as_ref()
                .is_none_or(|actor| actor.health().is_none_or(|h| h.current <= 0))
        {
            return Err("Choose a target during the active worm's aiming phase.".to_owned());
        }
        let weapon = self
            .core
            .controls
            .selected_profile(slot)
            .ok_or("Select an available weapon before choosing a target.")?;
        if self.core.configuration.weapons[weapon].id.value() == 27
            && !self.core.controls.terrain_tools[slot].can_change_weapon()
        {
            return Err("The Girder placement is already committed for this use.".to_owned());
        }
        if (!matches!(
            self.core.configuration.weapons[weapon].id.value(),
            2 | 4 | 8 | 32 | 48
        ) && self.core.configuration.weapons[weapon].strike.is_none()
            && self.core.configuration.weapons[weapon].id.value() != 27)
            || self.core.controls.ammunition[weapon][slot / 8] == 0
        {
            return Err(
                "Select an available targeted weapon before choosing its target.".to_owned(),
            );
        }
        if self.pending.iter().any(|queued| {
            matches!(
                queued.action,
                AcceptedMatchAction::Hud(
                    HotseatAction::SelectWeapon(_)
                        | HotseatAction::BeginCharge
                        | HotseatAction::Skip
                        | HotseatAction::Surrender
                ) | AcceptedMatchAction::Input(GameInput::ClassicFire(true))
                    | AcceptedMatchAction::Input(GameInput::Press(
                    Control::PreviousWeapon | Control::NextWeapon | Control::Fire | Control::Skip
                ))
            ) || matches!(queued.action,
                AcceptedMatchAction::Input(GameInput::Shortcut(shortcut)) if shortcut.category().is_some())
        }) {
            return Err(
                "Wait for the pending weapon or action change before choosing a target.".to_owned(),
            );
        }
        let image = self.core.resources.terrain.mask().layout();
        (if clicked {
            self.core.checked_human_target(request.position)
        } else {
            w2_sim::homing_weapons::WorldTarget::checked(
                request.position,
                image.width(),
                image.height(),
            )
        })
        .ok_or_else(|| "Choose a target inside the landscape.".to_owned())
    }

    fn check_fire_target(&self) -> Result<(), String> {
        if self.core.turn.phase != TurnPhase::Active {
            return Ok(());
        }
        if let Some(active) = self.core.turn.active {
            let slot = physical_slot(active);
            let mut selected = self.core.controls.selected_profile(slot);
            let menu = self
                .core
                .controls
                .weapon_menu(&self.core.configuration, slot / 8)
                .map_err(|error| format!("Weapon menu is unavailable: {error:?}"))?;
            if self.core.turn.phase == TurnPhase::Active
                && self.core.controls.shooting[slot].phase
                    == w2_sim::hotseat_match::ShotPhase::Aiming
                && self.core.controls.firearms[slot].can_change_weapon()
                && self.core.controls.melee[slot].can_change_weapon()
                && self.core.controls.terrain_tools[slot].can_change_weapon()
                && self.core.controls.mobility[slot].can_change_weapon()
                && self.core.movement().actors()[slot]
                    .as_ref()
                    .is_some_and(|actor| {
                        actor.words().body.contact.landing.entry.word_2a0 == 0
                            && super::super::controls::inventory::selection::principal_admitted(
                                actor,
                                self.core.controls.animal_actor[slot].uses_258 as i32,
                            )
                    })
            {
                for command in &self.pending {
                    match command.action {
                        AcceptedMatchAction::Hud(HotseatAction::SelectWeapon(id)) => {
                            if menu.selectable(id)
                                && let Some(index) = self
                                    .core
                                    .configuration
                                    .weapons
                                    .iter()
                                    .position(|weapon| weapon.id == id)
                            {
                                selected = Some(index);
                            }
                        }
                        AcceptedMatchAction::Input(GameInput::Press(
                            Control::PreviousWeapon | Control::NextWeapon,
                        )) => {
                            if let Some(id) = menu.next(
                                selected.map(|index| self.core.configuration.weapons[index].id),
                            ) {
                                selected = self
                                    .core
                                    .configuration
                                    .weapons
                                    .iter()
                                    .position(|weapon| weapon.id == id);
                            }
                        }
                        _ => {}
                    }
                }
                if self.pending.iter().any(|command| matches!(command.action,
                    AcceptedMatchAction::Input(GameInput::Shortcut(shortcut)) if shortcut.category().is_some())) {
                    selected = self.selection_before(None)?;
                }
            }
            let selected = selected.ok_or("Select an available weapon before firing.")?;
            if self.core.configuration.weapons[selected].rope.is_some()
                && self.core.controls.ammunition[selected][slot / 8] == 0
                && self.core.movement().actors()[slot].is_some_and(|actor| {
                    let landing = actor.words().body.contact.landing;
                    landing.word_224 == 0 && landing.entry.word_8c != 0x78
                })
            {
                return Err("This weapon has no ammunition for the active team.".to_owned());
            }
            if self.core.configuration.weapons[selected].rope.is_none()
                && self.core.controls.ammunition[selected][slot / 8] == 0
                && !self.core.remote_fire_available(slot)
            {
                return Err("This weapon has no ammunition for the active team.".to_owned());
            }
            let pending_target = self.pending.iter().any(|command| {
                matches!(command.action,
                    AcceptedMatchAction::Hud(HotseatAction::SetTarget(request))
                        if request.owner == [u32::from(active.0), u32::from(active.1)])
            });
            if (matches!(
                self.core.configuration.weapons[selected].id.value(),
                2 | 4 | 8 | 27 | 32 | 48
            ) || self.core.configuration.weapons[selected].strike.is_some())
                && !self.core.remote_fire_available(slot)
                && self.core.controls.targets[slot].is_none()
                && !pending_target
            {
                return Err("Choose a world target before firing this weapon.".to_owned());
            }
            if self.core.configuration.weapons[selected]
                .strike
                .is_some_and(|strike| strike.carrier.horizontal_percent != 0)
                && self.core.controls.strike_direction[slot] == 0
                && !pending_target
                && !self.pending.iter().any(|command| {
                    matches!(
                        command.action,
                        AcceptedMatchAction::Hud(HotseatAction::SetStrikeDirection(-1 | 1))
                            | AcceptedMatchAction::Input(GameInput::Shortcut(
                                crate::desktop::Shortcut::PlacementLeft
                                    | crate::desktop::Shortcut::PlacementRight
                            ))
                    )
                })
            {
                return Err("Choose the strike's flight direction before firing.".into());
            }
        }
        Ok(())
    }

    pub fn action(&mut self, action: HotseatAction) -> Result<(), String> {
        if self.paused()
            && !matches!(
                action,
                HotseatAction::SetPaused(_)
                    | HotseatAction::ForceDraw
                    | HotseatAction::RequestSuddenDeath
            )
        {
            return Err("The match is paused.".to_owned());
        }
        if action == HotseatAction::CycleWorm && !self.manual_worm_selection_available() {
            return Err("Select a worm before movement or action, while the manual selection window is open.".into());
        }
        if action == HotseatAction::Surrender {
            let active = self
                .core
                .turn
                .active
                .ok_or("There is no active team to surrender.")?;
            let slot = physical_slot(active);
            if !matches!(self.core.turn.phase, TurnPhase::Active | TurnPhase::Retreat)
                || self.core.movement().actors()[slot]
                    .as_ref()
                    .is_none_or(|actor| actor.health().is_none_or(|health| health.current <= 0))
            {
                return Err("Only the actual living turn owner can surrender its team.".to_owned());
            }
            // A repeated activation before the same fixed tick is an
            // acknowledgement of the pending team request, not another40a
            // dispatch, replay command or Coward speech. Owner/phase and the
            // human/CPU ingress guard remain authoritative for admission.
            if self.pending.iter().any(|command| {
                command.epoch == self.epoch
                    && command.action == AcceptedMatchAction::Hud(HotseatAction::Surrender)
            }) {
                return Ok(());
            }
        }
        if let HotseatAction::SelectWeapon(id) = action
            && let Some(weapon) = self
                .core
                .configuration
                .weapons
                .iter()
                .find(|weapon| weapon.id == id)
            && weapon.strike.is_some_and(|settings| {
                !w2_sim::air_strikes::environment_allows(
                    self.core.resources.terrain.opaque_scalar(),
                    settings.descriptor_4c,
                )
            })
        {
            return Err("This strike is unavailable for the selected landscape.".into());
        }
        if let HotseatAction::SelectWeapon(id) = action
            && !self
                .core
                .configuration
                .weapons
                .iter()
                .any(|weapon| weapon.id == id)
        {
            return Err("This weapon is unavailable in the current match profile.".to_owned());
        }
        if let HotseatAction::SelectWeapon(id) = action {
            let active = self
                .core
                .turn
                .active
                .ok_or("There is no active weapon-menu owner.")?;
            let menu = self
                .core
                .controls
                .weapon_menu(&self.core.configuration, physical_slot(active) / 8)
                .map_err(|error| format!("Weapon menu is unavailable: {error:?}"))?;
            if !menu.selectable(id) {
                return Err(
                    "This weapon is absent from the current stock menu or its delay has not ended."
                        .to_owned(),
                );
            }
        }
        if matches!(action, HotseatAction::SelectWeapon(_))
            && self
                .core
                .turn
                .active
                .map(physical_slot)
                .is_some_and(|slot| !self.core.controls.mobility[slot].can_change_weapon())
        {
            return Err("Finish the current Teleport before selecting another weapon.".to_owned());
        }
        if let HotseatAction::SetTarget(request) = action {
            self.checked_target(request)?;
        }
        if matches!(action, HotseatAction::SetBounce(_)) {
            let slot = self
                .core
                .turn
                .active
                .map(physical_slot)
                .ok_or("There is no active bounce-choice owner.")?;
            let selected = self
                .core
                .controls
                .selected_profile(slot)
                .ok_or("Select an available weapon before choosing bounce.")?;
            let actor = self.core.movement().actors()[slot]
                .as_ref()
                .ok_or("The bounce-choice owner is unavailable.")?;
            if self.core.turn.phase != TurnPhase::Active
                || !super::super::controls::bounce::selectable(&self.core.configuration, selected)
                || !matches!(
                    self.core.controls.shooting[slot].phase,
                    w2_sim::hotseat_match::ShotPhase::Aiming
                        | w2_sim::hotseat_match::ShotPhase::Charging
                        | w2_sim::hotseat_match::ShotPhase::BeforeLaunch
                )
                || self.core.controls.ammunition[selected][slot / 8] == 0
                || !super::super::controls::ready(actor)
                || !matches!(
                    actor.words().body.contact.landing.entry.word_8c,
                    0x65..=0x69
                )
                || actor.words().body.contact.landing.entry.word_2a0 != 0
                || !self.core.controls.firearms[slot].can_change_weapon()
                || !self.core.controls.melee[slot].can_change_weapon()
                || !self.core.controls.terrain_tools[slot].can_change_weapon()
                || !self.core.controls.mobility[slot].can_change_weapon()
                || actor.health().is_none_or(|health| health.current <= 0)
            {
                return Err(
                    "Choose bounce before launch with an available variable-bounce weapon."
                        .to_owned(),
                );
            }
            if self.pending.iter().any(|command| {
                matches!(
                    command.action,
                    AcceptedMatchAction::Hud(
                        HotseatAction::SelectWeapon(_)
                            | HotseatAction::BeginCharge
                            | HotseatAction::Skip
                            | HotseatAction::Surrender
                    ) | AcceptedMatchAction::Input(GameInput::ClassicFire(true))
                        | AcceptedMatchAction::Input(GameInput::Press(
                        Control::PreviousWeapon
                            | Control::NextWeapon
                            | Control::Fire
                            | Control::Skip
                    ))
                ) || matches!(command.action,
                    AcceptedMatchAction::Input(GameInput::Shortcut(shortcut)) if shortcut.category().is_some())
            }) {
                return Err(
                    "Wait for the pending weapon or action change before choosing bounce."
                        .to_owned(),
                );
            }
        }
        if let HotseatAction::SetGirderVariant(variant) = action {
            let active = self
                .core
                .turn
                .active
                .ok_or("There is no active Girder owner.")?;
            let slot = physical_slot(active);
            let selected = self
                .core
                .controls
                .selected_profile(slot)
                .ok_or("Select an available Girder before choosing its variant.")?;
            if self.core.configuration.weapons[selected].id.value() != 27
                || !self.core.controls.terrain_tools[slot].can_change_weapon()
                || self.core.controls.ammunition[selected][slot / 8] == 0
                || self.core.turn.phase != TurnPhase::Active
                || w2_sim::terrain_tools::GirderVariant::checked(variant, 18).is_none()
            {
                return Err(
                    "Choose a Girder size and orientation during its aiming phase.".to_owned(),
                );
            }
        }
        if let HotseatAction::SetStrikeDirection(direction) = action {
            let active = self
                .core
                .turn
                .active
                .ok_or("There is no active strike owner.")?;
            let slot = physical_slot(active);
            let weapon = self
                .core
                .controls
                .selected_profile(slot)
                .ok_or("Select an available strike before choosing its direction.")?;
            if !matches!(direction, -1 | 1)
                || !self.core.configuration.weapons[weapon]
                    .strike
                    .is_some_and(|strike| strike.carrier.horizontal_percent != 0)
                || self.core.controls.ammunition[weapon][slot / 8] == 0
                || self.core.turn.phase != TurnPhase::Active
                || self.core.controls.shooting[slot].phase
                    != w2_sim::hotseat_match::ShotPhase::Aiming
            {
                return Err(
                    "Choose left or right during an available horizontal strike's aiming phase."
                        .into(),
                );
            }
        }
        if action == HotseatAction::BeginCharge && !self.core.parachute_release_available() {
            self.check_fire_target()?;
        }
        self.accept(AcceptedMatchAction::Hud(action), None)?;
        if matches!(action, HotseatAction::SelectWeapon(_)) {
            self.presentation.arm_target_cursor();
        }
        Ok(())
    }
}

///403db0's click-fire output (team d0): every kind3 strike, and kind4
///subkinds the 4040bc table sends to 404088 (9, 10 Teleport) or above 15
///(16 Girder).
fn click_fires(kind: u32, subkind: u32) -> bool {
    kind == 3 || (kind == 4 && !matches!(subkind, 1..=8 | 11..=15))
}

#[cfg(test)]
mod tests {
    use w2_formats::game_weapon_dispatch::GameWeaponId;

    #[test]
    fn a_click_fires_teleport_girder_and_strikes_only() {
        for (weapon, fires) in [
            (32, true),  // Teleport
            (27, true),  // Girder
            (21, true),  // Air Strike
            (44, true),  // Donkey
            (2, false),  // Homing Missile
            (48, false), // Magic Bullet
            (16, false), // Prod
            (29, false), // Ninja Rope
            (45, false), // Skip Go
        ] {
            let metadata = GameWeaponId::new(weapon).unwrap().metadata();
            assert_eq!(
                super::click_fires(metadata.kind, metadata.subkind),
                fires,
                "weapon {weapon}"
            );
        }
    }
}
