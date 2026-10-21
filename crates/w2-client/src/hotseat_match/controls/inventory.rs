//! The installed controls' inventory/selection operations.
//!
//! The parent retains the sole ammunition, selected-profile and shot-debit
//! cells. These functions borrow those cells; there is no inventory mirror,
//! random stream, command queue or action scheduler here.
use super::super::MatchWeapon;
use w2_formats::game_weapon_dispatch::{GAME_WEAPON_SLOTS, GameWeaponId};
use w2_sim::{hotseat_match::ShootingState, worm_movement::MovementSessionError};

pub(in crate::hotseat_match) mod activation;
pub(in crate::hotseat_match) mod carryover;
pub(in crate::hotseat_match) mod delays;
pub(in crate::hotseat_match) mod intelligent_selection;
pub(in crate::hotseat_match) mod manual_selection;
pub(in crate::hotseat_match) mod menu;
pub(in crate::hotseat_match) mod selection;
pub(in crate::hotseat_match) mod utility;
pub(in crate::hotseat_match) mod utility_action;

pub(in crate::hotseat_match) type Ammunition = [[i32; 6]; GAME_WEAPON_SLOTS];

impl super::MatchControls {
    ///Capture41a540 from the same actor principal that supplied2f8/16c.
    ///The caller emits it only at a real selection/configuration/413 visit;
    ///a read-only HUD poll must not manufacture another42d caption.
    pub(in crate::hotseat_match) fn actor_status(
        &self,
        configuration: &super::super::CheckedHotseatSetup,
        slot: usize,
    ) -> Option<super::actor_draw::ActorStatus> {
        let cells = self.animal_actor.get(slot)?;
        if cells.selected_168 == 0 {
            return None;
        }
        let selected = configuration
            .weapons
            .iter()
            .position(|weapon| weapon.id.value() == cells.selected_168)?;
        let shooting = self.shooting.get(slot)?;
        Some(super::actor_draw::ActorStatus::from_retained(
            cells.selected_168,
            self.selected_quantity_16c[slot],
            i32::from(shooting.fuse),
            u32::from(shooting.high_bounce),
            cells.quantity_298,
            [
                super::fuse::selectable(configuration, selected),
                super::bounce::selectable(configuration, selected),
                super::fuse::quantity_selectable(configuration, selected),
            ],
        ))
    }
}

///415540 sign-extends every stored GAME byte, rather than recognizing onlyff.
///Profiles remain in their prepared order; unused capacity stays zero.
pub(super) fn initialize(weapons: &[MatchWeapon]) -> Ammunition {
    core::array::from_fn(|index| {
        weapons
            .get(index)
            .map_or([0; 6], |weapon| weapon.ammo.map(signed_stock))
    })
}

pub(super) const fn signed_stock(raw: u8) -> i32 {
    raw as i8 as i32
}

///406cd0 scans physical1..48, not the prepared vector order. This is only
///constructor selection; it does not authorize guessing later menu cycling or
///delay scheduling. Physical0 fallback is represented as None, never a weapon.
///Unmapped descriptors retain their checked initializer's zero48; no positive
///flag is manufactured for a copied special profile or crate capability.
pub(in crate::hotseat_match) fn selection_words(
    settings: &w2_formats::game_weapon_settings::GameWeaponSettings,
) -> [u32; GAME_WEAPON_SLOTS] {
    use w2_formats::game_weapon_settings::WeaponSettingTarget;
    //The ordinary initializer's unmapped slots have zero48 in every retained
    //checked preparation; they are not filled from copied family templates.
    core::array::from_fn(|raw| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset: 0x48,
            })
            .unwrap_or(0)
    })
}

///42cde0's full descriptor50 initialization: selector0 is0, Shotgun9 is2,
///all remaining physical1..48 are1. The five copied animal templates copy
///that field from19 too. Checked mapped overrides take precedence verbatim.
pub(in crate::hotseat_match) fn action_limits(
    settings: &w2_formats::game_weapon_settings::GameWeaponSettings,
) -> [i32; GAME_WEAPON_SLOTS] {
    use w2_formats::game_weapon_settings::WeaponSettingTarget;
    core::array::from_fn(|raw| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset: 0x50,
            })
            .unwrap_or(match raw {
                0 => 0,
                9 => 2,
                _ => 1,
            }) as i32
    })
}

pub(super) fn first_profile(
    ammunition: &Ammunition,
    weapons: &[MatchWeapon],
    words: &[u32; GAME_WEAPON_SLOTS],
    team: usize,
) -> Option<usize> {
    activation_profile(None, ammunition, weapons, words, team)
        .ok()
        .flatten()
}

///407420 first keeps the actual worm's remembered selector when stock!=0.
///That branch does NOT test descriptor48. Only its fallback scans numeric
///physical1..48 and tests both stock and48. No delay, aim or fuse is read.
///The caller retains the result in the same per-worm selection cells.
///A missing prepared capability is a transaction error, never vector0.
pub(in crate::hotseat_match) fn activation_profile(
    remembered: Option<usize>,
    ammunition: &Ammunition,
    weapons: &[MatchWeapon],
    words: &[u32; GAME_WEAPON_SLOTS],
    team: usize,
) -> Result<Option<usize>, MovementSessionError> {
    if team >= 6 || weapons.len() > GAME_WEAPON_SLOTS {
        return Err(MovementSessionError::Bounds("activation inventory domain"));
    }
    if let Some(index) = remembered {
        let weapon = weapons.get(index).ok_or(MovementSessionError::Bounds(
            "remembered physical capability",
        ))?;
        if weapon.id.index() == 0 {
            return Err(MovementSessionError::Bounds("remembered selector zero"));
        }
        if ammunition[index][team] != 0 {
            return Ok(Some(index));
        }
    }
    Ok(weapons
        .iter()
        .enumerate()
        .filter(|(index, weapon)| {
            weapon.id.index() != 0 && words[weapon.id.index()] != 0 && ammunition[*index][team] != 0
        })
        .min_by_key(|(_, weapon)| weapon.id.value())
        .map(|(index, _)| index))
}

///Physical dispatch IDs and prepared profile indices are distinct domains.
///This observation reads the existing table without creating retained stock.
pub(in crate::hotseat_match) fn stock_for(
    ammunition: &Ammunition,
    weapons: &[MatchWeapon],
    id: GameWeaponId,
    team: usize,
) -> Option<i32> {
    let index = weapons.iter().position(|weapon| weapon.id == id)?;
    ammunition.get(index)?.get(team).copied()
}

pub(super) fn has_stock(
    ammunition: &Ammunition,
    weapons: &[MatchWeapon],
    id: GameWeaponId,
    team: usize,
) -> bool {
    stock_for(ammunition, weapons, id, team).is_some_and(available)
}

pub(super) const fn available(stock: i32) -> bool {
    stock != 0
}

///415cc0 tests the CURRENT signed DWORD and adds the full signed delta with
///32-bit wrapping only for nonnegative stock. It does not narrow the result
///back to a GAME byte or clamp a grant at127/255. Callers must resolve the
///actual team/physical profile before borrowing this sole stock cell.
pub(in crate::hotseat_match) fn adjust(stock: &mut i32, delta: i32) {
    if *stock >= 0 {
        *stock = stock.wrapping_add(delta);
    }
}

///The common ordinary424 arm remains pending across all manual/burst shots.
///425/interruption consumes it once. Every negative full word is unlimited;
///no per-frame, per-fragment, charge, or cancelled-input debit belongs here.
///Rope's verified immediate ordinal debit stays with its existing action owner.
pub(super) fn finish(stock: &mut i32, pending: &mut bool) {
    if *pending {
        adjust(stock, -1);
        *pending = false;
    }
}

///The parent checks actor/turn/action admission before this operation. Only
///selection and its existing family aim adaptation change. Fuse and other
///shooting words stay on the same actor, including selection of zero stock.
pub(super) fn select(
    selected: &mut usize,
    state: &mut ShootingState,
    weapons: &[MatchWeapon],
    next: usize,
) -> Result<(), MovementSessionError> {
    let weapon = *weapons
        .get(next)
        .ok_or(MovementSessionError::Bounds("selected match weapon"))?;
    let aim = super::selected_aim(weapon, state.aim);
    *selected = next;
    state.aim = aim;
    Ok(())
}
