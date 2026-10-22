//! Projectile construction, collision footprints and launch forces.
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn launch_into(
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; 48],
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    terrain_override: Option<w2_sim::terrain::MonoMask<'_>>,
    weapon: usize,
    packet: [u32; 11],
    journal: &mut request_journal::MatchRequestJournal,
) -> Result<usize, String> {
    if configuration
        .weapons
        .get(weapon)
        .is_some_and(|profile| profile.terrain_tool.is_some())
    {
        return Err(
            "A terrain tool uses the authoritative actor, not a ballistic child.".to_owned(),
        );
    }
    let profile = homing::profile(configuration, weapon, packet[8] != 0)?;
    let slot = projectiles.free_slot().ok_or(POOL_BOUND)?;
    let next_sequence = sequence
        .checked_add(1)
        .ok_or("The projectile sequence is exhausted.")?;
    let strike_payload = profile.strike.map(|settings| settings.payload);
    let mine_profile = profile.placed.and_then(|settings| match settings.body {
        placed_explosives::PlacedBodyProfile::Mine(profile) => Some(profile),
        _ => None,
    });
    if let Some(mine_profile) = mine_profile {
        let mut probe =
            BallisticBody::new_with_mode(packet, profile.ballistic, configuration.friction_byte, 2);
        probe.collision_mask = 0x40000;
        let mut collision = contacts_on_terrain(
            resources,
            actors,
            terrain_override.unwrap_or_else(|| resources.terrain.mask()),
        )?;
        let clear = collision
            .query(&probe, probe.position)
            .expect("infallible checked mine origin")
            .is_none();
        let init = w2_sim::placed_explosives::mine_body(
            mine_profile,
            packet,
            configuration.friction_byte,
            clear,
        );
        journal.register_projectile(
            slot,
            *sequence,
            common_registry::RegistrationKind::PhysicalFront,
            request_journal::MatchRequestJournal::source_actor(&packet),
        )?;
        projectiles[slot] = Some(MatchProjectile {
            body: init.body,
            weapon,
            world: None,
            packet,
            order: *sequence,
            mine: Some(w2_sim::placed_explosives::MineState::new(mine_profile, 1)),
            mine_word_9c: init.word_9c,
            physical_rank: projectiles.iter().flatten().count() as u32,
            blast_damage: 0,
            constructor_pending: false,
            team_task_notification: false,
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            trail: w2_sim::cluster_weapons::ClusterTrailState::default(),
            dragon_ball: None,
            flame: None,
            fire_spark: None,
            common_debris: None,
            animal: None,
            animal_loop: None,
            strike_carrier: None,
            strike_payload: false,
            strike_sprite: None,
        });
        *sequence = next_sequence;
        return Ok(slot);
    }

    let (mut body, animal) = if let Some(payload) = strike_payload {
        (
            payload.initialize_body(packet, configuration.friction_byte),
            None,
        )
    } else if let Some(settings) = profile.animal {
        let (body, state) = settings.initialize_body(packet, configuration.friction_byte);
        (body, Some(state))
    } else {
        (
            BallisticBody::new_with_mode(
                packet,
                profile.ballistic,
                configuration.friction_byte,
                profile.body_mode,
            ),
            None,
        )
    };
    body.collision_mask = profile.ballistic.impact_detonation_mask | 0x40000;
    let mut collision = contacts_on_terrain(
        resources,
        actors,
        terrain_override.unwrap_or_else(|| resources.terrain.mask()),
    )?;
    if let Some(payload) = strike_payload {
        let holder = resources.projectile_footprint(payload.visual().footprint_selector)?;
        collision
            .set_projectile(holder.mask(), holder.offset)
            .map_err(|error| format!("Strike constructor footprint is unavailable: {error:?}"))?;
    }
    //Not reconstructed from the original: a body thrown from its thrower's
    //own position (kind2: the Petrol Bomb) must leave that worm, as the
    //in-flight baseline lets a grenade leave it, rather than detonating on it.
    if let Some(source) = request_journal::MatchRequestJournal::source_actor(&packet)
        && actors
            .get(source)
            .and_then(Option::as_ref)
            .is_some_and(|actor| actor.words().body.contact.landing.position == body.position)
    {
        collision.exclude(source);
    }
    if collision
        .query(&body, body.position)
        .expect("infallible checked contacts")
        .is_some()
    {
        body.enabled = false;
        body.detonation_requested = true;
    }
    body.collision_mask = profile.ballistic.collision_mask;
    journal.register_projectile(
        slot,
        *sequence,
        common_registry::RegistrationKind::PhysicalAppend,
        request_journal::MatchRequestJournal::source_actor(&packet),
    )?;
    projectiles[slot] = Some(MatchProjectile {
        body,
        weapon,
        world: None,
        packet,
        order: *sequence,
        blast_damage: 0,
        team_task_notification: packet[0] != 0,
        constructor_pending: !body.enabled
            && (profile.strike.is_some()
                || profile.animal.is_some()
                || matches!(profile.id.value(), 2..=4 | 6..=8 | 17 | 33 | 34 | 38 | 48)),
        remote: profile.remote,
        trail: w2_sim::cluster_weapons::ClusterTrailState::default(),
        dragon_ball: None,
        flame: None,
        fire_spark: None,
        common_debris: None,
        mine: None,
        mine_word_9c: 0,
        physical_rank: projectiles.iter().flatten().count() as u32,
        animal,
        animal_loop: common_audio::constructor_sounds(
            journal,
            slot,
            *sequence,
            profile.id.value(),
            packet,
        )?,
        strike_carrier: None,
        strike_payload: strike_payload.is_some(),
        strike_sprite: if strike_payload.is_some() || matches!(profile.id.value(), 38 | 48) {
            Some(w2_sim::air_strikes::StrikeSpriteState::new(packet))
        } else {
            None
        },
        homing: profile.homing.map(|homing| {
            w2_sim::homing_weapons::HomingState::new(
                GroundPosition::new(packet[6] as i32, packet[7] as i32),
                homing,
            )
        }),
    });
    *sequence = next_sequence;
    Ok(slot)
}

pub(super) fn contacts<'a>(
    resources: &'a PreparedMatchResources,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; 48],
) -> Result<MatchContacts<'a, 48>, String> {
    contacts_on_terrain(resources, actors, resources.terrain.mask())
}

fn contacts_on_terrain<'a>(
    resources: &'a PreparedMatchResources,
    actors: &[Option<w2_sim::worm_movement::PreparedControl>; 48],
    terrain: w2_sim::terrain::MonoMask<'a>,
) -> Result<MatchContacts<'a, 48>, String> {
    MatchContacts::new(
        terrain,
        resources.worm.mask(),
        resources.worm.offset,
        resources.projectile.mask(),
        resources.projectile.offset,
        core::array::from_fn(|slot| {
            actors[slot].map(|actor| {
                let body = actor.words().body;
                CollisionActor {
                    position: body.contact.landing.position,
                    velocity: MotionVelocity::new(
                        body.contact.landing.velocity_x,
                        body.contact.landing.entry.velocity_y,
                    ),
                    category: body.contact.landing.entry.word_78 as u8,
                    enabled: body.word_84 != 0,
                    mode_8c: body.contact.landing.entry.word_8c,
                    mass_94: actor.words().control.word_94,
                    tangent_bc: body.contact.parameters.tangent_scale,
                }
            })
        }),
    )
    .map_err(|error| format!("The checked collision footprints are unavailable: {error}"))
}

pub(super) fn forces(
    configuration: &CheckedHotseatSetup,
    wind: i32,
    counter: i32,
    slot: usize,
    boundaries: [i32; 2],
) -> ProjectileForces {
    ProjectileForces {
        vertical: configuration.gravity,
        horizontal: wind,
        friction_byte: configuration.friction_byte,
        registry_counter: counter,
        registry_slot: slot as i32,
        dry_boundary: boundaries[0],
        deletion_boundary: boundaries[1],
    }
}

///42cde0's built-in mode3 contact cue (descriptor e8; no GAME override
///reads it): GrenadeImpact4f, BananaImpact4d and HolyGrenadeImpact48. Other
///mode3 descriptors store zero, so they make no contact sound.
pub(in crate::hotseat_match) const fn mode3_contact_cue(physical: u32) -> Option<u32> {
    match physical {
        5 | 6 | 8 | 17 | 37 | 38 => Some(0x4f),
        7 | 33 => Some(0x4d),
        34 => Some(0x48),
        _ => None,
    }
}
