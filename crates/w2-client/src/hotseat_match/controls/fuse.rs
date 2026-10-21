//! Original403db0 first-output admission for the4134b0 direct40e producer.
use super::super::CheckedHotseatSetup;

/// Class1/2 enters the timer checks only for6c==2. Class3 checks its
/// primaryD0 and, when124==1, secondary184 through4040d0. Prepared bodies
/// retain those same descriptor timers before launch substitutes actor290.
/// Class4 never offers the numeric fuse producer.
pub(in crate::hotseat_match) fn selectable(
    configuration: &CheckedHotseatSetup,
    selected: usize,
) -> bool {
    let weapon = configuration.weapons[selected];
    let [kind, _, mode] = configuration.weapon_discriminators[weapon.id.index()];
    match kind {
        1 | 2 if mode == 2 => {}
        3 => {}
        _ => return false,
    }
    weapon.ballistic.primary_fuse_ms == 0
        || weapon
            .children
            .is_some_and(|child| child.ballistic.primary_fuse_ms == 0)
}

///403ee9..403ef4 sets the eighth output for class2 with nonzero68,
///before the later6c test.4134b0's cc branch consumes this only when the
///first (fuse) output was false.40f owns the separate selected298 quantity.
pub(in crate::hotseat_match) fn quantity_selectable(
    configuration: &CheckedHotseatSetup,
    selected: usize,
) -> bool {
    let weapon = configuration.weapons[selected];
    let [kind, subkind, _] = configuration.weapon_discriminators[weapon.id.index()];
    kind == 2 && subkind != 0
}
