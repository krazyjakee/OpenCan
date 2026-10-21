use super::{ClusterProjectileSettings, Settings};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::GameWeaponSettings;
use w2_sim::{
    cluster_weapons::RemoteSelector,
    hotseat_match::{BallisticProfile, ProjectileContactState},
    special_weapons::{DonkeyContactProfile, SpecialId},
};

/// Consumed by58's actual433150/4334a0 carrier. This is its projectile payload,
/// not another carrier, registry or guessed substitute spawn from human Fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SpecialStrikePayload {
    pub id: SpecialId,
    pub body_key: u32,
    pub projectile: ClusterProjectileSettings,
    ///4363a0 mode3 reversal/countdown BEFORE the ordinary414600 response.
    pub contact: ProjectileContactState,
    ///Mode3 virtual48 positional cue BEFORE414600. Zero suppresses it.
    pub contact_cue: u32,
    pub contact_blast: Option<DonkeyContactProfile>,
}

pub(in crate::hotseat_match) fn prepare_strike_payload(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<SpecialStrikePayload, String> {
    let family = SpecialId::from_raw(id.value())
        .ok_or("The selected descriptor is not a special strike payload.")?;
    if !matches!(family, SpecialId::MbBomb | SpecialId::ConcreteDonkey)
        || settings.discriminators(id) != family.dispatch_words()
    {
        return Err(
            "The selected special strike has an unsupported full-word dispatch.".to_owned(),
        );
    }
    let s = Settings { settings, id };
    let donkey = family == SpecialId::ConcreteDonkey;
    //4251e6 copies descriptor+68 into task8c.4334a0 then supplies task+a4
    //to435b40: this payload record begins at descriptor80, sixteen bytes
    //after the ordinary direct-launch record. Do not reinterpret its fields
    //at70 or narrow MB's subkind260 to a four-byte family number.
    let impact = s.word(0x8c, if donkey { 0 } else { 0xa45e00 });
    let mode = s.word(0xe8, 3);
    if mode != 3 {
        return Err("The special strike payload requires its checked mode3 body.".to_owned());
    }
    Ok(SpecialStrikePayload {
        id: family,
        body_key: s.word(0x80, if donkey { 5 } else { 3 }),
        projectile: ClusterProjectileSettings {
            ballistic: BallisticProfile {
                force_velocity_percent: s.word(0xbc, if donkey { 100 } else { 90 }) as i32,
                force_wind_percent: s.word(0xc0, if donkey { 0 } else { 70 }) as i32,
                force_random_percent: s.word(0xc4, if donkey { 0 } else { 100 }) as i32,
                force_gravity_percent: s.word(0xc8, if donkey { 200 } else { 100 }) as i32,
                bounce_percent: s.word(0xf0, if donkey { 70 } else { 1 }) as i32,
                friction_percent: s.word(0xf4, 0) as i32,
                collision_mask: impact | s.word(0xec, if donkey { 0x41a00 } else { 0x400000 }),
                impact_detonation_mask: impact,
                primary_fuse_ms: s.word(0xd0, if donkey { 16000 } else { 9000 }) as i32,
                secondary_fuse_ms: s.word(0xe0, 0) as i32,
                late_fuse_notice: s.word(0x88, if donkey { 0 } else { 1 }) != 0,
            },
            body_mode: mode,
            blast_power: s.word(0x98, 100) as i32,
            blast_variation_percent: s.word(0x9c, 0) as i32,
            impulse_percent: s.word(0x94, 100) as i32,
            blast_y_offset_percent: s.word(0x90, if donkey { 100 } else { 0 }) as i32,
            remote: RemoteSelector::from_word(s.word(0xe4, 0))
                .ok_or("The special strike payload has an unsupported remote selector.")?,
            homing: None,
        },
        contact: ProjectileContactState {
            edge_mask: s.word(0xfc, 8),
            reverse_percent: s.word(0x100, 0) as i32,
            remaining: s.word(0x114, 0) as i32,
        },
        contact_cue: s.word(0xf8, if donkey { 70 } else { 0 }),
        contact_blast: donkey.then_some(DonkeyContactProfile {
            edge_mask: s.word(0xfc, 8),
            impulse_percent: s.word(0x108, 100) as i32,
            power: s.word(0x10c, 100) as i32,
            variation_percent: s.word(0x110, 0) as i32,
        }),
    })
}
