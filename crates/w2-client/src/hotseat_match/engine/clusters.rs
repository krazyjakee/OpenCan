//! Cluster descriptor adoption for the existing normal-match projectile owner.
//!
//! This child does not step bodies or keep another registry. The parent adopts
//! the checked settings below into its ordinary MatchWeapon/SecondaryWeapon
//! records and delegates fragmentation to w2_sim's synchronous producer.

use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::cluster_weapons::{ClusterFamily, Fragmentation, RemoteSelector};
use w2_sim::homing_weapons::{HomingProfile, MortarChildren};
use w2_sim::hotseat_match::BallisticProfile;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct ClusterProjectileSettings {
    pub ballistic: BallisticProfile,
    pub body_mode: u32,
    pub blast_power: i32,
    pub blast_variation_percent: i32,
    pub impulse_percent: i32,
    pub blast_y_offset_percent: i32,
    pub remote: RemoteSelector,
    pub homing: Option<HomingProfile>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct ClusterSettings {
    pub family: ClusterFamily,
    pub primary: ClusterProjectileSettings,
    pub secondary: ClusterProjectileSettings,
    pub fragmentation: Fragmentation,
}

/// The symbolic descriptor constants are bound to original42cde0 and the
/// accepted14 prepared-descriptor captures. User settings come exclusively
/// from the checked GAME projection; no original table is embedded here.
pub(in crate::hotseat_match) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<ClusterSettings, String> {
    let family = ClusterFamily::from_physical_id(id.value() as u8)
        .ok_or_else(|| "The selected weapon is not a cluster-family projectile.".to_owned())?;
    let label = id.metadata().short_label.unwrap_or("Cluster weapon");
    if settings.discriminators(id) != [1, 2, 2] {
        return Err(format!("{label} uses an unsupported projectile dispatch."));
    }
    let value = |offset, fallback| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: family.physical_id(),
                offset,
            })
            .unwrap_or(fallback) as i32
    };
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: family.physical_id(),
                offset,
            })
            .map(|word| word as i32)
            .ok_or_else(|| format!("{label} is missing setting {offset:#x}."))
    };
    let banana = matches!(family, ClusterFamily::Banana | ClusterFamily::SuperBanana);
    let super_banana = family == ClusterFamily::SuperBanana;
    let homing = if family.needs_world_target() {
        Some(HomingProfile {
            kind: value(0x1ac, 1) as u32,
            delay_ms: required(0x1b0)?,
            duration_ms: required(0x1b4)?,
        })
    } else {
        None
    };
    if homing
        .is_some_and(|profile| profile.kind != 1 || profile.delay_ms < 0 || profile.duration_ms < 0)
    {
        return Err(format!(
            "{label} uses an unsupported child steering profile."
        ));
    }
    let primary = ClusterProjectileSettings {
        ballistic: BallisticProfile {
            force_velocity_percent: value(0xac, 100),
            force_wind_percent: value(0xb0, if family.needs_world_target() { 0 } else { 100 }),
            force_random_percent: value(0xb4, 0),
            force_gravity_percent: value(0xb8, 100),
            bounce_percent: value(0xe0, if banana { 60 } else { 0 }),
            friction_percent: value(0xe4, 100),
            collision_mask: value(0x7c, 0) as u32
                | value(0xdc, if super_banana { 0xe45e00 } else { 0xe44e00 }) as u32,
            impact_detonation_mask: value(0x7c, 0) as u32,
            primary_fuse_ms: if super_banana {
                value(0xc0, 10000)
            } else {
                required(0xc0)?
            },
            secondary_fuse_ms: value(0xd0, 0),
            late_fuse_notice: !super_banana,
        },
        body_mode: 3,
        blast_power: required(0x88)?,
        blast_variation_percent: value(0x8c, 0),
        impulse_percent: required(0x84)?,
        blast_y_offset_percent: required(0x80)?,
        remote: family.remote_selector(),
        homing: None,
    };
    let secondary_impact = value(0x130, if super_banana { 0 } else { 0x845e00 }) as u32;
    let secondary = ClusterProjectileSettings {
        ballistic: BallisticProfile {
            force_velocity_percent: value(0x160, 100),
            force_wind_percent: value(0x164, 0),
            force_random_percent: value(0x168, 0),
            force_gravity_percent: value(0x16c, 100),
            // The mode2 body does not consume mode3's bounce/friction words.
            bounce_percent: if homing.is_some() {
                0
            } else {
                value(0x194, if banana { 60 } else { 0 })
            },
            friction_percent: if homing.is_some() {
                0
            } else {
                value(0x198, 100)
            },
            collision_mask: secondary_impact
                | if homing.is_some() {
                    0
                } else {
                    value(0x190, if super_banana { 0xe45e00 } else { 0xe44e00 }) as u32
                },
            impact_detonation_mask: secondary_impact,
            primary_fuse_ms: value(0x174, 9000),
            secondary_fuse_ms: value(0x184, 0),
            late_fuse_notice: false,
        },
        body_mode: family.child_body_mode(),
        blast_power: required(0x13c)?,
        blast_variation_percent: value(0x140, 0),
        impulse_percent: value(0x138, 100),
        blast_y_offset_percent: value(0x134, 0),
        remote: family.remote_selector(),
        homing,
    };
    let count = u8::try_from(required(0x11c)?)
        .map_err(|_| format!("{label} has an invalid fragment count."))?;
    Ok(ClusterSettings {
        family,
        primary,
        secondary,
        fragmentation: Fragmentation {
            children: MortarChildren {
                count,
                power_percent: required(0x120)?,
                power_variation_percent: value(0x124, 30),
                angle_degrees: value(0x128, 0),
                spread_degrees: required(0x12c)?,
            },
        },
    })
}

#[cfg(test)]
pub(in crate::hotseat_match) mod tests;
