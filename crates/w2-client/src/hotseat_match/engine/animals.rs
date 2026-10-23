//! Checked animal descriptors and the normal owner's borrowed adapter.
//!
//! No second registry, tick, physics provider, target store or RNG is created.

use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::animal_weapons::AnimalId;
use w2_sim::cluster_weapons::{ClusterTrailProfile, RemoteSelector};
use w2_sim::hotseat_match::BallisticProfile;

mod actor;
mod normal_actor;
mod normal_world;
mod presentation;
pub(in crate::hotseat_match::engine) use actor::NormalAnimalActor;
pub(in crate::hotseat_match::engine) use normal_actor::{
    normal_actor_after_suffix, normal_actor_control, normal_airborne_launch,
};
pub(in crate::hotseat_match::engine) use normal_world::NormalAnimalBody;
pub(in crate::hotseat_match) use presentation::animal_presentation;
mod offspring;
mod strike;
pub(in crate::hotseat_match) use strike::{ConfusedSheepPayloadSettings, confused_sheep_payload};

pub(in crate::hotseat_match) use offspring::AnimalOffspring;

/// Primary mode4 words are independent from the ordinary mode3 bounce union.
/// Their individual walking/flight interpretation belongs to this adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct AnimalSettings {
    pub id: AnimalId,
    pub ballistic: BallisticProfile,
    pub blast_power: i32,
    pub blast_variation_percent: i32,
    pub impulse_percent: i32,
    pub blast_y_offset_percent: i32,
    pub remote: RemoteSelector,
    pub mode4_words: [i32; 9],
    pub flight_words: [u32; 4],
    pub offspring: Option<AnimalOffspring>,
    pub secondary_requires_rest: bool,
    pub secondary_fuse_cue: u32,
    pub trail: ClusterTrailProfile,
    pub trail_lifetime_percent: i32,
    /// Copied to body32c; selector2 clears it before replacing the primary fuse.
    pub control_word_bc: i32,
    pub launch_power_percent: i32,
    ///435b40 passes descriptor70 to the shared physical constructor. Animal
    ///footprint3 binds the existing checked seven-by-five projectile holder.
    pub footprint_selector: u32,
    pub sprite: u32,
    pub sprite_kind: u32,
    pub extra_sprite: u32,
}

impl AnimalSettings {
    ///Selected common435b40 numeric initialization. ROOT performs the same
    ///resource/registration/placement/audio constructor stages around this;
    ///there is no independent allocation or simulation visit here.
    pub fn initialize_body(
        self,
        packet: [u32; 11],
        friction_byte: u8,
    ) -> (
        w2_sim::hotseat_match::BallisticBody,
        w2_sim::animal_weapons::AnimalState,
    ) {
        let body = w2_sim::hotseat_match::BallisticBody::new_with_mode(
            packet,
            self.ballistic,
            friction_byte,
            4,
        );
        let state = w2_sim::animal_weapons::AnimalState::at(
            body.position,
            body.velocity,
            self.control_word_bc,
        );
        (body, state)
    }
}

/// This prepares behavior, not availability. Stock0, missing WEP rows and a
/// copied descriptor never establish global unreachability or an alias.
pub(in crate::hotseat_match) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<AnimalSettings, String> {
    let family = AnimalId::from_physical_id(id.value())
        .ok_or_else(|| "The selected weapon is not an animal-family entry.".to_owned())?;
    if settings.discriminators(id) != family.dispatch() {
        return Err("The animal dispatch discriminators are unsupported.".to_owned());
    }
    if family == AnimalId::ConfusedSheepStrike {
        return Err(
            "Confused Sheep Strike must be admitted through the shared strike carrier.".to_owned(),
        );
    }
    let value = |offset, fallback| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: id.value() as u8,
                offset,
            })
            .map_or(fallback, |word| word as i32)
    };
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: id.value() as u8,
                offset,
            })
            .map(|word| word as i32)
            .ok_or_else(|| format!("The selected animal is missing setting {offset:#x}."))
    };
    let bound = family.wep_row().is_some();
    let power = if bound {
        required(0x88)?
    } else {
        value(0x88, 75)
    };
    let impulse = if bound {
        required(0x84)?
    } else {
        value(0x84, 100)
    };
    let offset = if bound {
        required(0x80)?
    } else {
        value(0x80, 0)
    };
    let timer = if matches!(
        family,
        AnimalId::Sheep | AnimalId::SuperSheep | AnimalId::OldWoman
    ) {
        required(0xc0)?
    } else {
        value(
            0xc0,
            if family == AnimalId::ClonedSheep {
                20000
            } else {
                10000
            },
        )
    };
    let slow = matches!(family, AnimalId::OldWoman | AnimalId::SalvationArmy);
    let secondary_cue = if matches!(
        family,
        AnimalId::MadCow | AnimalId::OldWoman | AnimalId::SalvationArmy
    ) {
        45
    } else {
        0
    };
    let remote = if family == AnimalId::ClonedSheep {
        2
    } else if matches!(family, AnimalId::MadCow | AnimalId::OldWoman) {
        0
    } else {
        1
    };
    Ok(AnimalSettings {
        id: family,
        ballistic: BallisticProfile {
            force_velocity_percent: value(0xac, 100),
            force_wind_percent: value(0xb0, 0),
            force_random_percent: value(0xb4, 0),
            force_gravity_percent: value(0xb8, 100),
            //435b40 mode4 sets ordinary contact coefficients to zero; these
            //must not reinterpret the e0/e4 walking words as bounce/friction.
            bounce_percent: 0,
            friction_percent: 0,
            collision_mask: value(0x7c, 0x200000) as u32 | value(0xdc, 0xe45e00) as u32,
            impact_detonation_mask: value(0x7c, 0x200000) as u32,
            primary_fuse_ms: timer,
            secondary_fuse_ms: value(0xd0, 0),
            late_fuse_notice: false,
        },
        blast_power: power,
        blast_variation_percent: value(0x8c, 0),
        impulse_percent: impulse,
        blast_y_offset_percent: offset,
        remote: RemoteSelector::from_word(value(0xd4, remote) as u32)
            .ok_or("The animal remote selector is unsupported.")?,
        mode4_words: [
            value(0xe0, if slow { 33 } else { 100 }),
            value(0xe4, 4),
            value(0xe8, secondary_cue),
            value(0xec, if secondary_cue != 0 { 25 } else { 0 }),
            value(0xf0, if family == AnimalId::MadCow { 17 } else { 0 }),
            value(
                0xf4,
                if family == AnimalId::MadCow {
                    -1
                } else if slow {
                    0
                } else {
                    25
                },
            ),
            value(0xf8, 100),
            value(0xfc, 18),
            value(
                0x100,
                if family == AnimalId::OldWoman {
                    0
                } else if slow {
                    -8
                } else {
                    -10
                },
            ),
        ],
        flight_words: if family == AnimalId::SuperSheep {
            [466, 467, 44, 0x1002d]
        } else {
            [0; 4]
        },
        offspring: (family == AnimalId::SalvationArmy).then(AnimalOffspring::salvation_army),
        secondary_requires_rest: value(0xc8, 0) != 0,
        secondary_fuse_cue: value(0xcc, 0) as u32,
        trail: ClusterTrailProfile {
            dry_rate: value(0xa0, 0),
            wet_rate: value(0xa8, 50),
        },
        //42cde0 initializes descriptor a4 to100; checked GAME overrides use
        //the same scalar accessor as the surrounding common constructor words.
        trail_lifetime_percent: value(0xa4, 100),
        control_word_bc: value(0xbc, 5000),
        launch_power_percent: value(0x74, 5),
        footprint_selector: 3,
        sprite: match family {
            AnimalId::MadCow => 456,
            AnimalId::SalvationArmy => 458,
            AnimalId::OldWoman => 459,
            AnimalId::ClonedSheep => 461,
            _ => 460,
        },
        sprite_kind: 6,
        extra_sprite: 629,
    })
}
