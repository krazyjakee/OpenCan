//! Per-weapon descriptor builders from checked GAME weapon settings.

use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::homing_weapons::{HomingProfile, MortarChildren};
use w2_sim::hotseat_match::BallisticProfile;

use super::{MatchWeapon, SecondaryWeapon};
use crate::StringErr;

fn ammo_for<const N: usize>(id: GameWeaponId, inventories: [[u8; 49]; N]) -> [u8; 6] {
    core::array::from_fn(|team| {
        inventories
            .get(team)
            .map_or(0, |inventory| inventory[id.index()])
    })
}

///Non-ballistic tools retain their checked family settings. The common
///ballistic fields below are inactive storage, never a template projectile or
///permission for deferred construction of a tool's already-dispatched packet.
pub(super) fn tool_weapon<const N: usize>(
    settings: &GameWeaponSettings,
    raw: u32,
    inventories: [[u8; 49]; N],
    options: &w2_formats::option_projection::OptionProjection,
) -> Result<MatchWeapon, String> {
    let id = GameWeaponId::new(raw).string_err()?;
    let (rope, mobility, retirement, selection) = if raw == 29 {
        let profile = super::super::engine::ninja_rope::prepare(settings, id, options)?;
        if settings
            .value(WeaponSettingTarget::Delay { selector: 29 })
            .is_none()
        {
            return Err("The selected rope is missing its initial inventory delay setting.".into());
        }
        (Some(profile), None, profile.retirement_ms, 0)
    } else {
        let profile = super::super::engine::mobility_tools::prepare(settings, id)?;
        (
            None,
            Some(profile),
            profile.retreat_ms,
            profile.selection_word as u8,
        )
    };
    Ok(MatchWeapon {
        rope,
        mobility,
        fire_retreat_ms: retirement,
        fire_selection_word: selection,
        ..MatchWeapon::base(id, ammo_for(id, inventories))
    })
}

pub(in crate::hotseat_match) fn weapon<const N: usize>(
    settings: &GameWeaponSettings,
    raw: u32,
    inventories: [[u8; 49]; N],
) -> Result<MatchWeapon, String> {
    let id = GameWeaponId::new(raw).expect("named original weapon selector");
    let ammo = ammo_for(id, inventories);
    if matches!(raw, 38 | 48) {
        return super::super::engine::special_weapons::prepare_match_weapon(settings, id, ammo);
    }
    if matches!(raw, 45 | 46) {
        let utility = super::super::controls::inventory::utility_action::prepare(settings, id)?;
        //Class4/13,14 are actor factories. Inactive ballistic fields cannot
        //reach launch_into; the same normal utility actor consumes them.
        return Ok(MatchWeapon {
            fire_retreat_ms: utility.retirement_ms,
            ..MatchWeapon::base(id, ammo)
        });
    }
    if raw == 47 {
        let nuclear = super::super::engine::special_weapons::prepare_nuclear(settings, id)?;
        //Kind4/subkind15 constructs no projectile. These inactive common
        //fields cannot be used by launch_into; the normal actor adapter owns it.
        return Ok(MatchWeapon {
            fire_retreat_ms: nuclear.retirement_ms,
            ..MatchWeapon::base(id, ammo)
        });
    }
    if w2_sim::terrain_tools::TerrainToolId::from_raw(raw).is_some() {
        let tool = super::super::engine::terrain_tools::profile(settings, raw)?;
        return Ok(MatchWeapon {
            terrain_tool: Some(tool),
            ..MatchWeapon::base(id, ammo)
        });
    }
    if matches!(raw, 17 | 18 | 34) {
        let placed = super::super::engine::placed_explosives::prepare(settings, id)?;
        if settings
            .value(WeaponSettingTarget::Delay {
                selector: raw as u8,
            })
            .is_none()
        {
            return Err(
                "The selected placed explosive is missing its initial inventory delay setting."
                    .into(),
            );
        }
        let (
            ballistic,
            body_mode,
            blast_power,
            blast_variation_percent,
            impulse_percent,
            blast_y_offset_percent,
        ) = match placed.body {
            super::super::engine::placed_explosives::PlacedBodyProfile::Shared(profile) => (
                profile.ballistic,
                profile.body_mode,
                profile.blast_power,
                profile.blast_variation_percent,
                profile.impulse_percent,
                profile.blast_y_offset_percent,
            ),
            super::super::engine::placed_explosives::PlacedBodyProfile::Mine(profile) => {
                //451cb0 owns its actual constructor. This projection is solely
                //the shared force profile, not a435b40/mode3 factory alias.
                let init = w2_sim::placed_explosives::mine_body(profile, [0; 11], 0, true);
                (init.body.profile, 2, profile.blast_power, 0, 100, 0)
            }
        };
        return Ok(MatchWeapon {
            placed: Some(placed),
            fire_retreat_ms: placed.retire_ms,
            ballistic,
            body_mode,
            blast_power,
            blast_variation_percent,
            impulse_percent,
            blast_y_offset_percent,
            fixed_power_percent: placed.shared_fixed_power_percent.unwrap_or(0),
            ..MatchWeapon::base(id, ammo)
        });
    }
    if w2_sim::air_strikes::StrikeId::from_physical(raw).is_some() {
        let strike = super::super::engine::air_strikes::prepare(settings, id)?;
        if (21..=24).contains(&raw)
            && settings
                .value(WeaponSettingTarget::Delay {
                    selector: raw as u8,
                })
                .is_none()
        {
            return Err(
                "The selected strike is missing its initial inventory delay setting.".into(),
            );
        }
        let payload = strike.payload.projectile();
        return Ok(MatchWeapon {
            strike: Some(strike),
            fire_retreat_ms: strike.retreat_ms,
            fire_selection_word: strike.selection_word,
            ballistic: payload.ballistic,
            body_mode: payload.body_mode,
            blast_power: payload.blast_power,
            blast_variation_percent: payload.blast_variation_percent,
            impulse_percent: payload.impulse_percent,
            blast_y_offset_percent: payload.blast_y_offset_percent,
            homing: payload.homing,
            remote: payload.remote,
            ..MatchWeapon::base(id, ammo)
        });
    }
    if matches!(raw, 19 | 20 | 35 | 41 | 42 | 43) {
        // Descriptor preparation is independent of positive stock. Start can
        // prepare35/43 for the checked crate catalog with unchanged zero stock.
        let animal = super::super::engine::animals::prepare(settings, id)?;
        if !matches!(raw, 35 | 43)
            && settings
                .value(WeaponSettingTarget::Delay {
                    selector: raw as u8,
                })
                .is_none()
        {
            return Err(
                "The selected animal is missing its initial inventory delay setting.".to_owned(),
            );
        }
        return Ok(MatchWeapon {
            animal: Some(animal),
            fire_retreat_ms: if matches!(raw, 35 | 43) {
                0
            } else {
                settings
                    .value(WeaponSettingTarget::Descriptor {
                        selector: raw as u8,
                        offset: 0x58,
                    })
                    .ok_or("The animal retirement setting is missing.")? as i32
            },
            ballistic: animal.ballistic,
            blast_power: animal.blast_power,
            blast_variation_percent: animal.blast_variation_percent,
            impulse_percent: animal.impulse_percent,
            blast_y_offset_percent: animal.blast_y_offset_percent,
            fixed_power_percent: animal.launch_power_percent,
            body_mode: 4,
            remote: animal.remote,
            children: animal.offspring.map(|child| SecondaryWeapon {
                launch: child.fragmentation.children,
                ballistic: child.ballistic,
                body_mode: 3,
                blast_power: child.blast_power,
                blast_variation_percent: child.blast_variation_percent,
                impulse_percent: child.impulse_percent,
                blast_y_offset_percent: child.blast_y_offset_percent,
                homing: None,
                remote: child.remote,
            }),
            ..MatchWeapon::base(id, ammo)
        });
    }
    if (9..=12).contains(&raw) {
        let firearm = super::super::engine::firearms::profile(settings, raw)?;
        return Ok(MatchWeapon {
            firearm: Some(firearm),
            ..MatchWeapon::base(id, ammo)
        });
    }
    if w2_sim::melee::MeleeId::from_raw(raw).is_some() {
        let melee = super::super::engine::melee::profile(settings, raw)?;
        let required = |offset| {
            settings
                .value(WeaponSettingTarget::Descriptor {
                    selector: raw as u8,
                    offset,
                })
                .map(|word| word as i32)
                .ok_or_else(|| {
                    format!(
                        "{} is missing an action or retirement setting.",
                        melee.id().label()
                    )
                })
        };
        // Kind4 owns an actor action or an ordered task, never a ballistic
        // launch. These unused descriptor fields cannot create a body.
        return Ok(MatchWeapon {
            melee: Some(melee),
            melee_actions: melee.id().initial_actions(),
            melee_retreat_ms: required(0x58)?,
            ..MatchWeapon::base(id, ammo)
        });
    }
    if settings
        .value(WeaponSettingTarget::Delay {
            selector: raw as u8,
        })
        .is_none()
    {
        return Err(format!(
            "{} is missing its initial inventory delay setting.",
            id.metadata().short_label.unwrap()
        ));
    }
    if settings.discriminators(id)
        != [
            1,
            match raw {
                1 | 3 => 3,
                2 | 4 => 7,
                _ => 2,
            },
            2,
        ]
    {
        return Err(format!(
            "{} uses an unsupported projectile profile.",
            id.metadata().short_label.unwrap()
        ));
    }
    if raw == 37 {
        let profile = super::super::engine::fire_hazards::prepare_petrol(settings, id)?;
        return Ok(MatchWeapon {
            fire: Some(profile.fire),
            fire_retreat_ms: profile.retreat_ms,
            fire_selection_word: profile.selection_word,
            ballistic: profile.ballistic,
            blast_power: profile.blast_power,
            blast_variation_percent: profile.blast_variation_percent,
            impulse_percent: profile.impulse_percent,
            blast_y_offset_percent: profile.blast_y_offset_percent,
            body_mode: profile.body_mode,
            ..MatchWeapon::base(id, ammo)
        });
    }
    // Selected symbolic defaults from original42cde0, supplemented exclusively
    // by the retained GAME setting projection. No original data table is shipped.
    let value = |offset, fallback| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .unwrap_or(fallback) as i32
    };
    if matches!(raw, 1 | 3 | 5..=8 | 33) {
        checked_contact_template(settings, raw, false)?;
    }
    if matches!(raw, 3 | 6 | 7 | 33) {
        checked_contact_template(settings, raw, true)?;
    }
    if matches!(raw, 6..=8 | 33) {
        let profile = super::super::engine::clusters::prepare(settings, id)?;
        let primary = profile.primary;
        let child = profile.secondary;
        return Ok(MatchWeapon {
            fire_retreat_ms: value(0x58, 0),
            ballistic: primary.ballistic,
            blast_power: primary.blast_power,
            blast_variation_percent: primary.blast_variation_percent,
            impulse_percent: primary.impulse_percent,
            blast_y_offset_percent: primary.blast_y_offset_percent,
            fixed_power_percent: value(0x74, 0),
            body_mode: primary.body_mode,
            homing: primary.homing,
            remote: primary.remote,
            children: Some(SecondaryWeapon {
                launch: profile.fragmentation.children,
                ballistic: child.ballistic,
                body_mode: child.body_mode,
                blast_power: child.blast_power,
                blast_variation_percent: child.blast_variation_percent,
                impulse_percent: child.impulse_percent,
                blast_y_offset_percent: child.blast_y_offset_percent,
                homing: child.homing,
                remote: child.remote,
            }),
            ..MatchWeapon::base(id, ammo)
        });
    }
    let grenade = raw == 5;
    let targeted = matches!(raw, 2 | 4);
    let impact_mask = if grenade {
        0
    } else if raw == 4 {
        0xe45e00
    } else {
        0xa45e00
    };
    let body_mode = if targeted { 2 } else { 3 };
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .map(|value| value as i32)
            .ok_or_else(|| {
                format!(
                    "{} is missing a required projectile setting.",
                    id.metadata().short_label.unwrap()
                )
            })
    };
    let homing = if targeted {
        Some(HomingProfile {
            kind: value(0xf8, if raw == 4 { 2 } else { 1 }) as u32,
            delay_ms: required(0xfc)?,
            duration_ms: required(0x100)?,
        })
    } else {
        None
    };
    if homing.is_some_and(|profile| {
        !matches!(profile.kind, 1 | 2) || profile.delay_ms < 0 || profile.duration_ms < 0
    }) {
        return Err(format!(
            "{} has an unsupported target steering profile.",
            id.metadata().short_label.unwrap()
        ));
    }
    let blast_power = value(0x88, 50);
    let blast_variation_percent = value(0x8c, 0);
    //The normal Factory prepares the indexed/material planes used by the
    //same417040 composition path, already admitted for0..=255 in other families.
    if !(0..=255).contains(&blast_power) || blast_variation_percent != 0 {
        return Err(format!(
            "{} requires a blast profile that is not available yet.",
            id.metadata().short_label.unwrap()
        ));
    }
    Ok(MatchWeapon {
        fire_retreat_ms: required(0x58)?,
        ballistic: BallisticProfile {
            force_velocity_percent: value(0xac, 100),
            force_wind_percent: value(0xb0, if grenade || targeted { 0 } else { 100 }),
            force_random_percent: value(0xb4, 0),
            force_gravity_percent: value(0xb8, 100),
            bounce_percent: value(0xe0, if grenade { 0 } else { 1 }),
            friction_percent: value(0xe4, if grenade { 100 } else { 0 }),
            collision_mask: impact_mask
                | if grenade {
                    0xe44e00
                } else if targeted {
                    0
                } else {
                    0x400000
                },
            impact_detonation_mask: impact_mask,
            primary_fuse_ms: value(
                0xc0,
                if grenade {
                    5000
                } else if targeted {
                    10000
                } else {
                    9000
                },
            ),
            secondary_fuse_ms: value(0xd0, 0),
            late_fuse_notice: grenade,
        },
        blast_power,
        blast_variation_percent,
        impulse_percent: value(0x84, 100),
        blast_y_offset_percent: value(0x80, 0),
        fixed_power_percent: value(
            0x74,
            match raw {
                3 => 100,
                4 => 33,
                _ => 0,
            },
        ),
        body_mode,
        homing,
        children: if raw == 3 {
            Some(secondary(settings, raw)?)
        } else {
            None
        },
        ..MatchWeapon::base(id, ammo)
    })
}

fn secondary(settings: &GameWeaponSettings, raw: u32) -> Result<SecondaryWeapon, String> {
    let value = |offset, fallback| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .unwrap_or(fallback) as i32
    };
    if value(0x114, 1) != 1 || value(0x18c, 3) != 3 {
        return Err("Mortar requires the supported impact-child profile.".to_owned());
    }
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .map(|value| value as i32)
            .ok_or_else(|| "Mortar is missing a required child setting.".to_owned())
    };
    let blast_power = required(0x13c)?;
    let variation = value(0x140, 0);
    //The normal Factory prepares the indexed/material planes used by the
    //same417040 composition path, already admitted for0..=255 in other families.
    if !(0..=255).contains(&blast_power) || variation != 0 {
        return Err("Mortar children require an unavailable terrain blast profile.".to_owned());
    }
    Ok(SecondaryWeapon {
        launch: MortarChildren {
            count: required(0x11c)? as u8,
            power_percent: required(0x120)?,
            power_variation_percent: value(0x124, 30),
            angle_degrees: value(0x128, (-1_i32) as u32),
            spread_degrees: required(0x12c)?,
        },
        ballistic: BallisticProfile {
            force_velocity_percent: value(0x160, 100),
            force_wind_percent: value(0x164, 0),
            force_random_percent: value(0x168, 0),
            force_gravity_percent: value(0x16c, 100),
            bounce_percent: value(0x194, 1),
            friction_percent: value(0x198, 0),
            collision_mask: 0x845e00 | 0x400000,
            impact_detonation_mask: 0x845e00,
            primary_fuse_ms: value(0x174, 9000),
            secondary_fuse_ms: value(0x184, 0),
            late_fuse_notice: false,
        },
        body_mode: 3,
        blast_power,
        blast_variation_percent: variation,
        homing: None,
        remote: w2_sim::cluster_weapons::RemoteSelector::None,
        impulse_percent: value(0x138, 100),
        blast_y_offset_percent: value(0x134, 0),
    })
}

///4363a0 consumes EC/F0/104 for mode3 only. The admitted families have the
///proved8/0/0 template; an unmodeled contact-triggered secondary blast remains
///diagnostic instead of being silently omitted. Homing mode2 skips this union.
fn checked_contact_template(
    settings: &GameWeaponSettings,
    raw: u32,
    secondary: bool,
) -> Result<(), String> {
    let base = if secondary { 0xb4 } else { 0 };
    for (offset, expected) in [(0xec, 8), (0xf0, 0), (0xfc, 0), (0x104, 0)] {
        let actual = settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset: offset + base,
            })
            .unwrap_or(expected);
        if actual != expected {
            return Err(format!(
                "Weapon{raw} requires an unavailable mode3 contact setting {:#x}; previous setup retained.",
                offset + base
            ));
        }
    }
    Ok(())
}
