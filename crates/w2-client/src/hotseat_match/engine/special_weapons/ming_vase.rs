use super::{ClusterProjectileSettings, Settings, SpecialProjectileSettings};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::GameWeaponSettings;
use w2_sim::cluster_weapons::{Fragmentation, RemoteSelector};
use w2_sim::homing_weapons::MortarChildren;
use w2_sim::hotseat_match::BallisticProfile;

/// Deployment is the55 producer.59 owns the checked secondary descriptor and
/// invokes the already accepted synchronous436bb0 composer through its host.
pub(super) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<SpecialProjectileSettings, String> {
    if id.value() != 38 || settings.discriminators(id) != [2, 0, 2] {
        return Err("Ming Vase requires its complete class2/mode2 dispatch.".to_owned());
    }
    let s = Settings { settings, id };
    let primary = super::super::placed_explosives::prepare(settings, id)?;
    let super::super::placed_explosives::PlacedBodyProfile::Shared(primary_body) = primary.body
    else {
        return Err("Ming Vase requires the checked shared deployment body.".to_owned());
    };
    if s.word(0x114, 1) != 1 || s.word(0x18c, 3) != 3 {
        return Err("Ming Vase has an unsupported secondary body selector.".to_owned());
    }
    //42cde0 initializes these secondary words before any GAME/WEP overrides.
    //Physical38 has no projected secondary settings: unlike the configurable
    //cluster families, its fixed three fragments cannot be patched via WEP17.
    let count = u8::try_from(s.word(0x11c, 3))
        .map_err(|_| "Ming Vase has an unsupported fragment count.".to_owned())?;
    let impact = s.word(0x130, 0x845e00);
    Ok(SpecialProjectileSettings {
        primary: ClusterProjectileSettings {
            ballistic: primary_body.ballistic,
            body_mode: primary_body.body_mode,
            blast_power: primary_body.blast_power,
            blast_variation_percent: primary_body.blast_variation_percent,
            impulse_percent: primary_body.impulse_percent,
            blast_y_offset_percent: primary_body.blast_y_offset_percent,
            remote: RemoteSelector::None,
            homing: None,
        },
        secondary: Some(ClusterProjectileSettings {
            ballistic: BallisticProfile {
                force_velocity_percent: s.word(0x160, 100) as i32,
                force_wind_percent: s.word(0x164, 0) as i32,
                force_random_percent: s.word(0x168, 0) as i32,
                force_gravity_percent: s.word(0x16c, 100) as i32,
                bounce_percent: s.word(0x194, 30) as i32,
                friction_percent: s.word(0x198, 0) as i32,
                collision_mask: impact | s.word(0x190, 0xe44e00),
                impact_detonation_mask: impact,
                primary_fuse_ms: s.word(0x174, 9000) as i32,
                secondary_fuse_ms: s.word(0x184, 0) as i32,
                late_fuse_notice: false,
            },
            body_mode: 3,
            blast_power: s.word(0x13c, 75) as i32,
            blast_variation_percent: s.word(0x140, 0) as i32,
            impulse_percent: s.word(0x138, 100) as i32,
            blast_y_offset_percent: s.word(0x134, 20) as i32,
            remote: RemoteSelector::None,
            homing: None,
        }),
        fragmentation: Some(Fragmentation {
            children: MortarChildren {
                count,
                power_percent: s.word(0x120, 45) as i32,
                power_variation_percent: s.word(0x124, 30) as i32,
                angle_degrees: s.word(0x128, 0) as i32,
                spread_degrees: s.word(0x12c, 30) as i32,
            },
        }),
        fixed_power_percent: primary
            .shared_fixed_power_percent
            .ok_or("Ming Vase deployment power is missing.")?,
        actions: primary.manual_actions,
        retreat_ms: primary.retire_ms,
    })
}
