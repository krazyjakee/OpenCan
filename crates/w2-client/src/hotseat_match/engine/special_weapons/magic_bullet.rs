use super::{ClusterProjectileSettings, Settings, SpecialProjectileSettings};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::GameWeaponSettings;
use w2_sim::cluster_weapons::RemoteSelector;
use w2_sim::homing_weapons::HomingProfile;
use w2_sim::hotseat_match::BallisticProfile;

pub(super) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<SpecialProjectileSettings, String> {
    if id.value() != 48 || settings.discriminators(id) != [1, 7, 2] {
        return Err(
            "Magic Bullet requires its complete kind1/subkind7/mode2 descriptor.".to_owned(),
        );
    }
    let s = Settings { settings, id };
    let homing = HomingProfile {
        kind: s.word(0xf8, 2),
        delay_ms: s.word(0xfc, 100) as i32,
        duration_ms: s.word(0x100, 9900) as i32,
    };
    if !matches!(homing.kind, 1 | 2) || homing.delay_ms < 0 || homing.duration_ms < 0 {
        return Err("Magic Bullet has an unsupported steering profile.".to_owned());
    }
    if s.word(0xd8, 2) != 2 {
        return Err("Magic Bullet has an unsupported body mode.".to_owned());
    }
    // The original mode2 union uses e0/e4 for presentation, not mode3
    // bounce/friction. Reuse accepted437730 steering and shared body physics.
    Ok(SpecialProjectileSettings {
        primary: ClusterProjectileSettings {
            ballistic: BallisticProfile {
                force_velocity_percent: s.word(0xac, 100) as i32,
                force_wind_percent: s.word(0xb0, 0) as i32,
                force_random_percent: s.word(0xb4, 0) as i32,
                force_gravity_percent: s.word(0xb8, 100) as i32,
                bounce_percent: 0,
                friction_percent: 0,
                collision_mask: s.word(0x7c, 0xa45e00),
                impact_detonation_mask: s.word(0x7c, 0xa45e00),
                primary_fuse_ms: s.word(0xc0, 10000) as i32,
                secondary_fuse_ms: s.word(0xd0, 0) as i32,
                late_fuse_notice: s.word(0x78, 0) != 0,
            },
            body_mode: s.word(0xd8, 2),
            blast_power: s.word(0x88, 100) as i32,
            blast_variation_percent: s.word(0x8c, 0) as i32,
            impulse_percent: s.word(0x84, 100) as i32,
            blast_y_offset_percent: s.word(0x80, 0) as i32,
            remote: RemoteSelector::from_word(s.word(0xd4, 0))
                .ok_or("Magic Bullet has an unsupported remote selector.")?,
            homing: Some(homing),
        },
        secondary: None,
        fragmentation: None,
        fixed_power_percent: s.word(0x74, 66) as i32,
        actions: s.word(0x50, 1) as i32,
        retreat_ms: s.word(0x58, 0) as i32,
    })
}
