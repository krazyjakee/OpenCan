//! Firearm-specific GAME admission and synchronous normal MatchCore delegate.
//!
//! Common selection/control/turn/HUD/replay registration belongs to the parent
//! owner. The world passed here borrows that owner's actual staged services.

use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::firearms::{FirearmId, FirearmProfile, FirearmShot, FirearmShotReceipt, FirearmWorld};

pub(in crate::hotseat_match) mod resources;

/// Apply only proved GAME destinations over symbolic42cde0 initialization.
/// Canonical selection is by physical ID; labels never select another mechanic.
pub(in crate::hotseat_match) fn profile(
    settings: &GameWeaponSettings,
    raw: u32,
) -> Result<FirearmProfile, String> {
    let firearm = FirearmId::from_raw(raw).ok_or("The selected physical ID is not a firearm.")?;
    let id = GameWeaponId::new(raw).expect("checked physical firearm descriptor");
    let mut profile = FirearmProfile::initialized(firearm);
    let value = |offset, initialized: i32| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .map(|word| word as i32)
            .unwrap_or(initialized)
    };
    profile.actions = value(0x50, profile.actions);
    profile.retreat_ms = value(0x58, profile.retreat_ms);
    profile.shots = value(0x70, profile.shots);
    profile.repeat_delay_ms = value(0x74, profile.repeat_delay_ms);
    profile.trigger_spread_degrees = value(0x78, profile.trigger_spread_degrees);
    profile.rays = value(0x7c, profile.rays);
    profile.ray_spread_degrees = value(0x80, profile.ray_spread_degrees);
    profile.collision_mask = value(0x84, profile.collision_mask as i32) as u32;
    profile.impulse_percent = value(0x8c, profile.impulse_percent);
    profile.damage = value(0x90, profile.damage);
    profile.damage_variation_percent = value(0x94, profile.damage_variation_percent);
    profile.effect_word = value(0x98, profile.effect_word as i32) as u32;
    profile.range_pixels = value(0x9c, profile.range_pixels);
    if settings
        .value(WeaponSettingTarget::Delay {
            selector: raw as u8,
        })
        .is_none()
    {
        return Err(format!(
            "{} is missing its initial inventory delay setting.",
            firearm.label()
        ));
    }
    profile
        .checked(settings.discriminators(id))
        .map_err(|error| {
            format!(
                "{} has an unsupported firearm setting: {error:?}. Previous setup retained.",
                firearm.label()
            )
        })
}

/// The parent calls this at the actual actor firing point, inside its single
/// staged tick. `before_rays` delivers424 and the admitted original shot prelude;
/// `world.impact` commits neither a future queue nor a detached health model.
pub(super) fn fire<W: FirearmWorld>(
    profile: FirearmProfile,
    shot: FirearmShot,
    world: &mut W,
    before_rays: impl FnOnce(&mut W) -> Result<(), W::Error>,
) -> Result<FirearmShotReceipt, W::Error> {
    w2_sim::firearms::fire_shot(profile, shot, world, before_rays)
}
