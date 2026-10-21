//! Readonly original454240 menu projection and454680 selection result.
//! Stock and delays are borrowed from the sole controls authority. The grid
//! is an observation; opening/drawing it cannot consume stock, time or RNG.
use super::{Ammunition, MatchWeapon, delays::Delays, stock_for};
use w2_formats::game_weapon_dispatch::{GAME_WEAPON_SLOTS, GameWeaponId};
use w2_sim::worm_movement::MovementSessionError;

///The complete42cde0 initializer's descriptor44 words, including the explicit
///category stores AFTER copying the five animal descriptors. These are menu
///metadata, not the unrelated403db0 class/quantity classification.
const CATEGORIES: [u32; GAME_WEAPON_SLOTS] = [
    0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7, 8, 8, 8,
    8, 9, 9, 9, 9, 10, 10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct MenuEntry {
    pub id: GameWeaponId,
    pub stock: i32,
    pub delay: i32,
}

impl MenuEntry {
    ///454680 uses unsigned CMP delay,1 / SBB, not a signed <=0 test.
    ///The grid already omits stock==0 AND delay==0. A negative delay stays
    ///visible and disabled just like every other nonzero full-word delay.
    pub const fn selectable(self) -> bool {
        self.delay == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct MenuRow {
    pub category: u32,
    pub entries: [Option<MenuEntry>; 4],
}

impl MenuRow {
    const EMPTY: Self = Self {
        category: 0,
        entries: [None; 4],
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct WeaponMenu {
    rows: [MenuRow; 12],
    count: usize,
}

impl WeaponMenu {
    pub fn rows(&self) -> &[MenuRow] {
        &self.rows[..self.count]
    }

    pub fn entries(&self) -> impl Iterator<Item = MenuEntry> + '_ {
        self.rows()
            .iter()
            .flat_map(|row| row.entries.iter().copied().flatten())
    }

    pub fn selectable(&self, id: GameWeaponId) -> bool {
        self.entries()
            .any(|entry| entry.id == id && entry.selectable())
    }

    ///The application's existing cycle routes through the same selectable
    ///entries as its menu. This supplies deterministic application navigation;
    ///the original keyboard direction/gesture is not proved by menu geometry.
    pub fn next(&self, current: Option<GameWeaponId>) -> Option<GameWeaponId> {
        let first = self.entries().find(|entry| entry.selectable())?.id;
        let mut after_current = false;
        for entry in self.entries() {
            if after_current && entry.selectable() {
                return Some(entry.id);
            }
            after_current |= Some(entry.id) == current;
        }
        Some(first)
    }
}

///No configuration alias is substituted for descriptor44. The checked WEP
///setting projection has no44 override; these fixed words are recovered from
///the complete initializer, not inferred from labels or copied class values.
pub(in crate::hotseat_match) const fn category(id: GameWeaponId) -> u32 {
    CATEGORIES[id.index()]
}

///454240 scans physical1..48 separately for each category1..12, retains the
///first four visible entries, and compresses empty rows. Missing prepared
///profiles have no stock, but the full physical delay table is still read.
pub(in crate::hotseat_match) fn snapshot(
    stock: &Ammunition,
    weapons: &[MatchWeapon],
    delays: &Delays,
    team: usize,
) -> Result<WeaponMenu, MovementSessionError> {
    if team >= 6 || weapons.len() > GAME_WEAPON_SLOTS {
        return Err(MovementSessionError::Bounds("weapon menu inventory domain"));
    }
    let mut present = [false; GAME_WEAPON_SLOTS];
    for weapon in weapons {
        if weapon.id.index() == 0 || core::mem::replace(&mut present[weapon.id.index()], true) {
            return Err(MovementSessionError::Bounds(
                "weapon menu physical capability",
            ));
        }
    }
    Ok(from_words(
        |id| stock_for(stock, weapons, id, team).unwrap_or(0),
        |id| delays[id.index()][team],
    ))
}

fn from_words(
    stock: impl Fn(GameWeaponId) -> i32,
    delay: impl Fn(GameWeaponId) -> i32,
) -> WeaponMenu {
    let mut menu = WeaponMenu {
        rows: [MenuRow::EMPTY; 12],
        count: 0,
    };
    for group in 1..=12 {
        let mut row = MenuRow {
            category: group,
            ..MenuRow::EMPTY
        };
        let mut count = 0;
        for id in GameWeaponId::iter().skip(1) {
            if count == 4 {
                break;
            }
            let stock = stock(id);
            let delay = delay(id);
            if (stock != 0 || delay != 0) && category(id) == group {
                row.entries[count] = Some(MenuEntry { id, stock, delay });
                count += 1;
            }
        }
        if count != 0 {
            menu.rows[menu.count] = row;
            menu.count += 1;
        }
    }
    menu
}
