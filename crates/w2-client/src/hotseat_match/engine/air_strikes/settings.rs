use super::*;

struct Words<'a> {
    settings: &'a GameWeaponSettings,
    id: GameWeaponId,
}
impl Words<'_> {
    fn word(&self, offset: u16, initialized: u32) -> u32 {
        self.settings
            .value(WeaponSettingTarget::Descriptor {
                selector: self.id.value() as u8,
                offset,
            })
            .unwrap_or(initialized)
    }
    fn required(&self, offset: u16) -> Result<u32, String> {
        self.settings
            .value(WeaponSettingTarget::Descriptor {
                selector: self.id.value() as u8,
                offset,
            })
            .ok_or_else(|| {
                format!(
                    "Strike {} is missing checked GAME word {offset:#x}.",
                    self.id.value()
                )
            })
    }
}

/// Retained42cde0 constants and actual359 checked GAME stores. Payload offset
///80 is bound by433150 task8c/a4, not another template's70 or Main8e5c copy.
pub(in crate::hotseat_match) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<StrikeSettings, String> {
    let family = StrikeId::from_physical(id.value())
        .ok_or("The selected descriptor is not a verified strike.")?;
    if settings.discriminators(id) != family.dispatch() {
        return Err("The strike's complete dispatch words are unsupported.".to_owned());
    }
    let s = Words { settings, id };
    let ordinary_row = matches!(
        family,
        StrikeId::Air | StrikeId::Homing | StrikeId::Napalm | StrikeId::Mail
    );
    let count = if ordinary_row {
        s.required(0x70)?
    } else {
        s.word(
            0x70,
            if matches!(family, StrikeId::Mb | StrikeId::Donkey) {
                1
            } else {
                5
            },
        )
    };
    //70 comes from an unsigned original byte. Keep a diagnostic rather than
    //narrowing a future incompatible full word or changing emission count.
    let count =
        u8::try_from(count).map_err(|_| "Strike count exceeds its original byte profile.")?;
    let selection_word = u8::try_from(if ordinary_row {
        s.required(0x48)?
    } else {
        s.word(0x48, 0)
    })
    .map_err(|_| "Strike selection exceeds its original byte profile.")?;
    let carrier = CarrierProfile {
        sprite: family.dispatch()[2],
        count: i32::from(count),
        spacing: s.word(
            0x74,
            if family == StrikeId::Napalm {
                48
            } else if matches!(family, StrikeId::Mb | StrikeId::Donkey) {
                0
            } else {
                32
            },
        ) as i32,
        horizontal_percent: s.word(
            0x78,
            if matches!(family, StrikeId::Mb | StrikeId::Donkey) {
                0
            } else {
                100
            },
        ) as i32,
        constructor_cue: s.word(
            0x7c,
            if family == StrikeId::Donkey {
                69
            } else if family == StrikeId::Mb {
                0
            } else {
                20
            },
        ),
        fixed_radius: s.word(
            0xc0,
            if matches!(family, StrikeId::Mail | StrikeId::Mb) {
                70
            } else {
                0
            },
        ) != 0,
    };
    let payload = match family {
        StrikeId::ConfusedSheep => StrikePayload::Sheep(confused_sheep_payload(settings, id)?),
        StrikeId::Mb | StrikeId::Donkey => {
            StrikePayload::Special(prepare_strike_payload(settings, id)?)
        }
        _ => StrikePayload::Ordinary(ordinary(&s, family)?),
    };
    Ok(StrikeSettings {
        id: family,
        descriptor_4c: s.word(0x4c, 0),
        selection_word,
        retreat_ms: if ordinary_row {
            s.required(0x58)? as i32
        } else {
            s.word(0x58, 0) as i32
        },
        carrier,
        payload,
    })
}

fn ordinary(s: &Words<'_>, family: StrikeId) -> Result<OrdinaryStrikePayload, String> {
    let homing = family == StrikeId::Homing;
    let carpet = family == StrikeId::Carpet;
    let mail = family == StrikeId::Mail;
    let napalm = family == StrikeId::Napalm;
    let impact = s.word(0x8c, if carpet { 0 } else { 0xa45e00 });
    let mode = s.word(0xe8, if homing { 2 } else { 3 });
    if mode != if homing { 2 } else { 3 } {
        return Err("Strike payload has an unsupported retained physics mode.".to_owned());
    }
    let steering = if homing {
        Some(HomingProfile {
            kind: s.word(0x108, 1),
            delay_ms: s.required(0x10c)? as i32,
            duration_ms: s.required(0x110)? as i32,
        })
    } else {
        None
    };
    if steering.is_some_and(|p| p.kind != 1 || p.delay_ms < 0 || p.duration_ms < 0) {
        return Err("Homing Strike steering settings are unsupported.".to_owned());
    }
    let fire = if napalm {
        if s.word(0x124, 2) != 2 {
            return Err("Napalm requires the retained fire-emission selector.".to_owned());
        }
        let generation_setting = u8::try_from(s.required(0x12c)?)
            .map_err(|_| "Napalm flame count exceeds its original byte profile.")?;
        let child_delay_ms = s.required(0x130)? as i32;
        let decay_span = s.required(0x134)? as i32;
        if child_delay_ms <= 0 || decay_span <= 0 {
            return Err("Napalm has an unavailable zero fire-spread/lifetime profile.".to_owned());
        }
        Some(w2_sim::fire_hazards::PetrolFire {
            generation_setting,
            child_delay_ms,
            decay_span,
        })
    } else {
        None
    };
    let value = |offset, default| s.word(offset, default) as i32;
    //All four WEP-mapped payload powers/impulses/offsets are actual stores;
    //Carpet is a distinct unbound initializer, not an alias to row18.
    let power = if carpet {
        value(0x98, 30)
    } else {
        s.required(0x98)? as i32
    };
    let impulse = if carpet {
        value(0x94, 100)
    } else {
        s.required(0x94)? as i32
    };
    let y_offset = if carpet {
        value(0x90, 0)
    } else {
        s.required(0x90)? as i32
    };
    let sprite = if homing {
        s.word(0xf0, 479)
    } else {
        s.word(
            0xa4,
            if carpet {
                512
            } else if mail {
                480
            } else {
                478
            },
        )
    };
    Ok(OrdinaryStrikePayload {
        footprint_selector: s.word(0x80, 3),
        projectile: ClusterProjectileSettings {
            body_mode: mode,
            ballistic: BallisticProfile {
                force_velocity_percent: value(0xbc, if mail { 90 } else { 100 }),
                force_wind_percent: value(0xc0, if mail { 70 } else { 0 }),
                force_random_percent: value(0xc4, if mail { 100 } else { 0 }),
                force_gravity_percent: value(0xc8, 100),
                bounce_percent: if homing {
                    0
                } else {
                    value(0xf0, if carpet { 70 } else { 1 })
                },
                friction_percent: if homing {
                    0
                } else {
                    value(0xf4, if carpet { 30 } else { 0 })
                },
                collision_mask: impact
                    | if homing {
                        0
                    } else {
                        s.word(0xec, if carpet { 0x441e00 } else { 0x400000 })
                    },
                impact_detonation_mask: impact,
                primary_fuse_ms: value(
                    0xd0,
                    if napalm {
                        1000
                    } else if mail {
                        20000
                    } else {
                        9000
                    },
                ),
                secondary_fuse_ms: value(0xe0, 0),
                late_fuse_notice: s.word(0x88, 0) != 0,
            },
            blast_power: power,
            blast_variation_percent: value(0x9c, 0),
            impulse_percent: impulse,
            blast_y_offset_percent: y_offset,
            remote: RemoteSelector::from_word(s.word(0xe4, 0))
                .ok_or("Unsupported strike remote selector.")?,
            homing: steering,
        },
        contact: (!homing).then(|| ProjectileContactState {
            edge_mask: s.word(0xfc, 8),
            reverse_percent: value(0x100, if carpet { 50 } else { 0 }),
            remaining: value(0x114, if carpet { 5 } else { 0 }),
        }),
        contact_power: if homing {
            0
        } else {
            value(0x10c, if carpet { 30 } else { 0 })
        },
        contact_variation: if homing { 0 } else { value(0x110, 0) },
        contact_impulse: if homing {
            0
        } else {
            value(0x108, if carpet { 100 } else { 0 })
        },
        contact_cue: if homing { 0 } else { s.word(0xf8, 0) },
        sprite,
        sprite_kind: s.word(
            if homing { 0xf4 } else { 0xa8 },
            if carpet {
                6
            } else if mail {
                5
            } else {
                2
            },
        ),
        extra_sprite: s.word(if homing { 0xf8 } else { 0xac }, 629),
        trail_lifetime_percent: value(if homing { 0x100 } else { 0xb4 }, 100),
        trail: ClusterTrailProfile {
            dry_rate: value(
                if homing { 0xfc } else { 0xb0 },
                if homing {
                    30
                } else if mail || carpet {
                    0
                } else {
                    10
                },
            ),
            wet_rate: value(if homing { 0x104 } else { 0xb8 }, 50),
        },
        fire,
    })
}
