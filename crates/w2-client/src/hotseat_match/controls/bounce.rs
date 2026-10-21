//! Original403db0 second-output admission and direct410 actor294 selection.
use super::super::{CheckedHotseatSetup, MatchWeapon};
use w2_sim::hotseat_match::{ShootingState, ShotPhase};

/// The same prepared primary/secondary body modes and full bounce overrides
/// consumed by launch.403db0 classes1/2 require descriptor6c==2; class3
/// uses its primary E8/F0 and enabled secondary19c/1a4 via4040d0.
/// Class4 never sets the second output. Fixed descriptors do not offer choice.
pub(in crate::hotseat_match) fn selectable(
    configuration: &CheckedHotseatSetup,
    selected: usize,
) -> bool {
    let weapon = configuration.weapons[selected];
    let [kind, _, mode] = configuration.weapon_discriminators[weapon.id.index()];
    match kind {
        1 | 2 if mode == 2 => body_selectable(weapon),
        3 => body_selectable(weapon),
        _ => false,
    }
}

fn body_selectable(weapon: MatchWeapon) -> bool {
    (weapon.body_mode == 3 && weapon.ballistic.bounce_percent == 0)
        || weapon
            .children
            .is_some_and(|child| child.body_mode == 3 && child.ballistic.bounce_percent == 0)
}

/// The original producer4134b0 accepts the unblocked current owner before
/// any notifying projectile exists.410 does not inspect charge or reset it:
/// it stores payload[2] directly at41b834 while2a0==0. Keep the choice mutable
/// through the prelaunch visit, before423b70 consumes it in packet word9.
pub(super) fn set(state: &mut ShootingState, selectable: bool, high: bool) -> bool {
    if !selectable
        || !matches!(
            state.phase,
            ShotPhase::Aiming | ShotPhase::Charging | ShotPhase::BeforeLaunch
        )
    {
        return false;
    }
    state.high_bounce = high;
    true
}

pub(in crate::hotseat_match) const fn label(high: bool) -> &'static str {
    if high { "High bounce" } else { "Low bounce" }
}
