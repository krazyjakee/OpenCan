//! Fire56 settings and host delegates for the existing normal MatchCore.
//!
//! The parent owns module installation, entities, action/terrain/health/turn,
//! resources and replay. No second body loop, registry or random state is kept.
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::fire_hazards::PetrolFire;
use w2_sim::hotseat_match::BallisticProfile;

pub(in crate::hotseat_match) mod presentation;
pub(in crate::hotseat_match) mod resources;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct PetrolSettings {
    /// Original selection scan reads the current descriptor48 word.
    pub selection_word: u8,
    pub retreat_ms: i32,
    pub ballistic: BallisticProfile,
    pub body_mode: u32,
    pub blast_power: i32,
    pub blast_variation_percent: i32,
    pub impulse_percent: i32,
    pub blast_y_offset_percent: i32,
    pub fire: PetrolFire,
}

/// Symbolic37 constants are retained42cde0 assignments, not generic defaults.
/// The eight variable values come from explicit checked GAME/WEP stores.
/// Napalm23 is a separate strike producer; it must not be admitted as a
/// Petrol launch merely because its eventual payload also creates fire.
pub(in crate::hotseat_match) fn prepare_petrol(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<PetrolSettings, String> {
    if id.value() != 37 || settings.discriminators(id) != [1, 2, 2] {
        return Err("This fire profile requires the physical Petrol Bomb dispatch.".to_owned());
    }
    let value = |offset, fallback| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: 37,
                offset,
            })
            .unwrap_or(fallback) as i32
    };
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: 37,
                offset,
            })
            .map(|v| v as i32)
            .ok_or_else(|| format!("Petrol Bomb is missing checked setting {offset:#x}."))
    };
    if value(0x114, 2) != 2 || value(0xd8, 3) != 3 {
        return Err(
            "Petrol Bomb requires its retained fire-emission/body-mode profile.".to_owned(),
        );
    }
    let flame_count = u8::try_from(required(0x11c)?)
        .map_err(|_| "Petrol Bomb flame count exceeds its original byte profile.".to_owned())?;
    let flame_spread = required(0x120)?;
    let flame_decay_span = required(0x124)?;
    // Inverse10000 has already diagnosed a zero source divisor. The original
    // constructor's span*50 division also cannot be fabricated as a duration.
    //436e70 always constructs the root flame, including generation-setting0.
    if flame_spread <= 0 || flame_decay_span <= 0 {
        return Err("Petrol Bomb has an unavailable zero fire-spread/lifetime profile.".to_owned());
    }
    Ok(PetrolSettings {
        selection_word: u8::try_from(required(0x48)?)
            .map_err(|_| "Petrol Bomb selection exceeds its original byte profile.".to_owned())?,
        retreat_ms: required(0x58)?,
        ballistic: BallisticProfile {
            force_velocity_percent: value(0xac, 100),
            force_wind_percent: value(0xb0, 0),
            force_random_percent: value(0xb4, 0),
            force_gravity_percent: value(0xb8, 100),
            bounce_percent: value(0xe0, 1),
            friction_percent: value(0xe4, 100),
            collision_mask: value(0x7c, 0x845e00) as u32 | value(0xdc, 0x600000) as u32,
            impact_detonation_mask: value(0x7c, 0x845e00) as u32,
            primary_fuse_ms: value(0xc0, 9000),
            secondary_fuse_ms: value(0xd0, 0),
            late_fuse_notice: value(0x78, 1) != 0,
        },
        body_mode: value(0xd8, 3) as u32,
        blast_power: required(0x88)?,
        blast_variation_percent: value(0x8c, 0),
        impulse_percent: required(0x84)?,
        blast_y_offset_percent: required(0x80)?,
        fire: PetrolFire {
            generation_setting: flame_count,
            child_delay_ms: flame_spread,
            decay_span: flame_decay_span,
        },
    })
}
