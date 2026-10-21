//!The actual4161a0 ->41ea92 stock handoff, without a result file or second
//!live inventory. The terminal owner snapshots the SAME signed stock cells;
//!the frontend retains their LOW BYTE before its existing replenishment merge.
use super::{Ammunition, MatchWeapon};
use w2_formats::game_weapon_dispatch::GAME_WEAPON_SLOTS;
use w2_sim::worm_movement::MovementSessionError;

///The immutable checked initial physical arrays preserve unprepared cells
///such as legitimate utility45/46 stock. Prepared profiles overwrite only
///their own physical cell from the sole live stock authority. Negative words
///are not normalized toff: -128 becomes80 and -2 becomesfe, exactly as41ea92.
pub(in crate::hotseat_match) fn terminal_bytes<const N: usize>(
    stock: &Ammunition,
    weapons: &[MatchWeapon],
    initial: &[[u8; GAME_WEAPON_SLOTS]; N],
) -> Result<[[u8; GAME_WEAPON_SLOTS]; N], MovementSessionError> {
    if N > 6 || weapons.len() > GAME_WEAPON_SLOTS {
        return Err(MovementSessionError::Bounds("terminal inventory capacity"));
    }
    let mut present = [false; GAME_WEAPON_SLOTS];
    for weapon in weapons {
        if weapon.id.index() == 0 || core::mem::replace(&mut present[weapon.id.index()], true) {
            return Err(MovementSessionError::Bounds(
                "terminal inventory physical identity",
            ));
        }
    }
    let mut output = *initial;
    for (index, weapon) in weapons.iter().enumerate() {
        for team in 0..N {
            output[team][weapon.id.index()] = stock[index][team] as u8;
        }
    }
    Ok(output)
}
