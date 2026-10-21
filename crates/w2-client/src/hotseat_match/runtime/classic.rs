//! Original4134b0 category order, borrowed from the authoritative stock menu.
use super::*;
use crate::desktop::Shortcut;

impl NormalHotseatRuntime {
    pub(super) fn classic_attached(&self) -> bool {
        self.core
            .turn
            .active
            .map(physical_slot)
            .and_then(|slot| self.core.movement().actors()[slot].as_ref())
            .is_some_and(|actor| {
                matches!(
                    actor.words().body.contact.landing.entry.word_8c,
                    0x78..=0x7a
                )
            })
    }
    fn category_selection(
        &self,
        category: u32,
        current: Option<usize>,
    ) -> Result<Option<usize>, String> {
        let active = self
            .core
            .turn
            .active
            .ok_or("There is no active weapon owner.")?;
        let menu = self
            .core
            .controls
            .weapon_menu(&self.core.configuration, physical_slot(active) / 8)
            .map_err(|error| format!("Weapon menu is unavailable: {error:?}"))?;
        let mut candidates = menu.entries().filter(|entry| {
            entry.selectable()
                && super::super::controls::inventory::menu::category(entry.id) == category
        });
        let Some(first) = candidates.next().map(|entry| entry.id) else {
            return Ok(None);
        };
        let current = current.map(|index| self.core.configuration.weapons[index].id);
        let mut next = first;
        let mut found = current == Some(first);
        for entry in candidates {
            if found {
                next = entry.id;
                break;
            }
            found = current == Some(entry.id);
        }
        //41358a scans physical IDs, advances after the current member and
        //wraps to the first candidate. No guessed family list or array order.
        Ok(self
            .core
            .configuration
            .weapons
            .iter()
            .position(|weapon| weapon.id == next))
    }

    pub(super) fn selection_before(&self, receipt: Option<u64>) -> Result<Option<usize>, String> {
        let Some(active) = self.core.turn.active else {
            return Ok(None);
        };
        let slot = physical_slot(active);
        let mut selected = self.core.controls.selected_profile(slot);
        let menu = self
            .core
            .controls
            .weapon_menu(&self.core.configuration, slot / 8)
            .map_err(|error| format!("Weapon menu is unavailable: {error:?}"))?;
        for command in &self.pending {
            if receipt.is_some_and(|receipt| command.receipt >= receipt) {
                break;
            }
            match command.action {
                AcceptedMatchAction::Hud(HotseatAction::SelectWeapon(id))
                    if menu.selectable(id) =>
                {
                    selected = self
                        .core
                        .configuration
                        .weapons
                        .iter()
                        .position(|weapon| weapon.id == id);
                }
                AcceptedMatchAction::Input(GameInput::Press(
                    Control::PreviousWeapon | Control::NextWeapon,
                )) => {
                    if let Some(id) =
                        menu.next(selected.map(|index| self.core.configuration.weapons[index].id))
                    {
                        selected = self
                            .core
                            .configuration
                            .weapons
                            .iter()
                            .position(|weapon| weapon.id == id);
                    }
                }
                AcceptedMatchAction::Input(GameInput::Shortcut(shortcut)) => {
                    if let Some(category) = shortcut.category()
                        && let Some(next) = self.category_selection(category, selected)?
                    {
                        selected = Some(next);
                    }
                }
                _ => {}
            }
        }
        Ok(selected)
    }

    pub(super) fn classic_action(
        &self,
        shortcut: Shortcut,
        receipt: u64,
    ) -> Result<Option<MatchAction>, String> {
        if let Some(fuse) = shortcut.fuse() {
            let selected = self
                .selection_before(Some(receipt))?
                .ok_or("Select a weapon before using a number key.")?;
            return Ok(Some(
                if super::super::controls::fuse::selectable(&self.core.configuration, selected) {
                    MatchAction::SetFuse(fuse)
                } else {
                    MatchAction::SetQuantity(fuse + 1)
                },
            ));
        }
        if let Some(category) = shortcut.category() {
            return Ok(self
                .category_selection(category, self.selection_before(Some(receipt))?)?
                .map(MatchAction::SelectWeapon));
        }
        if matches!(shortcut, Shortcut::PlacementLeft | Shortcut::PlacementRight) {
            let slot = self
                .core
                .turn
                .active
                .map(physical_slot)
                .ok_or("There is no active Girder owner.")?;
            let selected = self
                .selection_before(Some(receipt))?
                .ok_or("Select a placement weapon first.")?;
            if self.core.configuration.weapons[selected].strike.is_some() {
                //412b97..412bff: c4 chooses the direction branch first.
                return Ok(Some(MatchAction::SetStrikeDirection(
                    if shortcut == Shortcut::PlacementLeft {
                        -1
                    } else {
                        1
                    },
                )));
            }
            let mut variant = self.core.controls.girder_variant[slot];
            for command in &self.pending {
                if command.receipt >= receipt {
                    break;
                }
                match command.action {
                    AcceptedMatchAction::Hud(HotseatAction::SetGirderVariant(value)) => {
                        variant = value
                    }
                    AcceptedMatchAction::Input(GameInput::Shortcut(Shortcut::PlacementLeft)) => {
                        variant = (variant + 17) % 18
                    }
                    AcceptedMatchAction::Input(GameInput::Shortcut(Shortcut::PlacementRight)) => {
                        variant = (variant + 1) % 18
                    }
                    _ => {}
                }
            }
            //412c2c..412c80: decrement wraps0->17; increment wraps17->0.
            return Ok(Some(MatchAction::SetGirderVariant(
                if shortcut == Shortcut::PlacementLeft {
                    (variant + 17) % 18
                } else {
                    (variant + 1) % 18
                },
            )));
        }
        Ok(match shortcut {
            Shortcut::CycleWorm => Some(MatchAction::CycleWorm),
            Shortcut::AttachedWeapon => Some(MatchAction::Movement(0x405)),
            _ => None,
        })
    }

    pub(super) fn validate_classic(&self, shortcut: Shortcut) -> Result<(), String> {
        if !shortcut.gameplay() {
            return Err(
                "Presentation shortcuts cannot enter the authoritative match command stream."
                    .into(),
            );
        }
        if self.paused()
            || !(self.core.turn.phase == TurnPhase::Active
                || (shortcut == Shortcut::AttachedWeapon
                    && self.core.turn.phase == TurnPhase::Retreat))
        {
            return Err("Use this shortcut during the active live turn.".into());
        }
        let slot = self
            .core
            .turn
            .active
            .map(physical_slot)
            .ok_or("There is no active shortcut owner.")?;
        let actor = self.core.movement().actors()[slot]
            .as_ref()
            .ok_or("The shortcut owner is unavailable.")?;
        if actor.health().is_none_or(|health| health.current <= 0) {
            return Err("The shortcut owner is no longer alive.".into());
        }
        if shortcut == Shortcut::CycleWorm && !self.manual_worm_selection_available() {
            return Err("Manual worm selection is unavailable after movement or action.".into());
        }
        if matches!(shortcut, Shortcut::PlacementLeft | Shortcut::PlacementRight) {
            let selected = self
                .selection_before(None)?
                .ok_or("Select a Girder or strike first.")?;
            let weapon = self.core.configuration.weapons[selected];
            if (weapon.id.value() != 27
                && !weapon
                    .strike
                    .is_some_and(|strike| strike.carrier.horizontal_percent != 0))
                || self.core.controls.shooting[slot].phase
                    != w2_sim::hotseat_match::ShotPhase::Aiming
                || !self.core.controls.terrain_tools[slot].can_change_weapon()
                || self.core.controls.ammunition[selected][slot / 8] == 0
            {
                return Err("Choose an available Girder or strike during its aiming phase before setting its direction.".into());
            }
        }
        if let Some(category) = shortcut.category() {
            let controls = &self.core.controls;
            if controls.shooting[slot].phase != w2_sim::hotseat_match::ShotPhase::Aiming
                || !super::super::controls::inventory::selection::principal_admitted(
                    actor,
                    controls.animal_actor[slot].uses_258 as i32,
                )
                || actor.words().body.contact.landing.entry.word_2a0 != 0
                || !controls.firearms[slot].can_change_weapon()
                || !controls.melee[slot].can_change_weapon()
                || !controls.terrain_tools[slot].can_change_weapon()
                || !controls.mobility[slot].can_change_weapon()
            {
                return Err("Select a weapon before committing an action.".into());
            }
            if self
                .category_selection(category, self.selection_before(None)?)?
                .is_none()
            {
                return Err(format!(
                    "F{category} has no available weapon in the current stock menu."
                ));
            }
        }
        if shortcut.fuse().is_some() {
            let selected = self
                .selection_before(None)?
                .ok_or("Select a weapon before choosing its fuse.")?;
            let controls = &self.core.controls;
            if (!super::super::controls::fuse::selectable(&self.core.configuration, selected)
                && !super::super::controls::fuse::quantity_selectable(
                    &self.core.configuration,
                    selected,
                ))
                || actor.words().body.contact.landing.entry.word_2a0 != 0
                || !matches!(
                    controls.shooting[slot].phase,
                    w2_sim::hotseat_match::ShotPhase::Aiming
                        | w2_sim::hotseat_match::ShotPhase::Charging
                        | w2_sim::hotseat_match::ShotPhase::BeforeLaunch
                )
                || controls.ammunition[selected][slot / 8] == 0
                || !controls.firearms[slot].can_change_weapon()
                || !controls.melee[slot].can_change_weapon()
                || !controls.terrain_tools[slot].can_change_weapon()
                || !controls.mobility[slot].can_change_weapon()
                || self.pending.iter().any(|command| {
                    matches!(
                        command.action,
                        AcceptedMatchAction::Input(GameInput::Press(Control::Fire | Control::Skip))
                            | AcceptedMatchAction::Input(GameInput::ClassicFire(true))
                            | AcceptedMatchAction::Hud(
                                HotseatAction::BeginCharge
                                    | HotseatAction::Skip
                                    | HotseatAction::Surrender
                            )
                    )
                })
            {
                return Err("Use number keys before launch with an available variable-timer or quantity-selectable weapon.".into());
            }
        }
        Ok(())
    }
}
