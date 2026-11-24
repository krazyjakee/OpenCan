//! Physical projectile/grave sweep and deferred projectile/grave event settlement.

use super::super::terrain_changes::LazyStagedTerrain;
use super::super::{
    MAX_MATCH_PROJECTILES, MAX_PROJECTILE_POOL, MatchBlast, animal_host, camera_regions,
    common_registry, contacts, fire_host, forces, grave_key, homing, launch_into, melee,
    melee_host, mode3_contact_cue, placed_explosives, placed_host, projectile_key,
    settle_registered_blast, special_weapons, strike_host, terrain_changes, water, world_objects,
};
use super::{TickEntities, TickTransaction};
use crate::StringErr;
use std::cell::RefCell;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::motion_step::MotionVelocity;
use w2_sim::worm_movement::{
    MovementMatchServices, MovementSessionError, PreparedMovementSession, WorldContactEffects,
};

pub(super) fn step_physical_bodies<'world>(
    tx: &TickTransaction<'world>,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    entities: &mut TickEntities,
    changes: &mut terrain_changes::TerrainChanges,
    marker: &mut [u32; 5],
    contacts_view: &mut animal_host::StagedContacts<'world>,
    world_contact_effects: &RefCell<WorldContactEffects>,
) -> Result<(), MovementSessionError> {
    let configuration = tx.configuration;
    let resources = tx.resources;
    let registry_counter = tx.registry_counter;
    let removal_y = tx.removal_y;
    let projectiles = &mut entities.projectiles;
    let sequence = &mut entities.sequence;
    let graves = &mut entities.graves;

    for &(slot, velocity) in world_contact_effects.borrow().entries() {
        if let Some(Some(entry)) = projectiles.get_mut(slot) {
            entry.body.velocity = velocity;
        }
    }

    for slot in 0..MAX_PROJECTILE_POOL {
        //A constructor in this visit may extend the pool; later slots are
        //visited in the same pass exactly as later prefix slots were.
        if slot >= projectiles.len() {
            break;
        }
        let Some(mut projectile) = projectiles[slot] else {
            continue;
        };
        if projectile.common_debris.is_some() || projectile.fire_spark.is_some() {
            //These address5 tasks receive3ed after physical bodies, in retained order.
            continue;
        }
        let selector = if let Some(world) = projectile.world {
            world.footprint_selector()
        } else if projectile.strike_payload {
            configuration.weapons[projectile.weapon]
                .strike
                .expect("checked registered strike")
                .payload
                .visual()
                .footprint_selector
        } else {
            3
        };
        let holder = resources
            .projectile_footprint(selector)
            .map_err(|_| MovementSessionError::Bounds("projectile footprint selection"))?;
        contacts_view.world = world_objects::WorldContactView::new(projectiles, slot, selector);
        contacts_view
            .inner
            .set_projectile(holder.mask(), holder.offset)
            .map_err(|_| MovementSessionError::Bounds("projectile footprint preparation"))?;
        if projectile.dragon_ball.is_some()
            || projectile.flame.is_some()
            || projectile.strike_carrier.is_some()
        {
            continue;
        }
        let force = forces(
            configuration,
            services.environment().force_x,
            registry_counter,
            slot,
            [services.environment().waterline, removal_y],
        );
        if let Some(state) = projectile.mine {
            placed_explosives::normal_mine_physics(
                &mut projectile.body,
                &state,
                force,
                contacts_view,
                |[cue, x, y, last]| {
                    tx.journal
                        .borrow_mut()
                        .retain_entity_effect(
                            projectile_key(slot),
                            projectile.order,
                            [projectile.packet[0], projectile.packet[1]],
                            [cue, 0, x, y, last],
                        )
                        .string_err()
                },
            )
            .map_err(|_| MovementSessionError::Bounds("mine shared physics/contact"))?;
        } else if let Some(mut state) = projectile.animal {
            let settings =
                if projectile.world == Some(world_objects::WorldObjectState::BreakupSheep) {
                    world_objects::breakup_settings()
                } else {
                    configuration.weapons[projectile.weapon]
                        .animal
                        .ok_or(MovementSessionError::Bounds("animal checked profile"))?
                };
            projectile
                .body
                .advance_physics_with_contact(force, contacts_view, |body, contacts, hit, edge| {
                    let mut host = animal_host::NormalAnimalContext {
                        scene_tasks: &mut tx.scene_tasks.borrow_mut(),
                        configuration,
                        effects: fire_host::CommonEffects {
                            sequence,
                            state: &mut tx.fire_state.borrow_mut(),
                        },
                        services,
                        resources,
                        controls: &mut tx.controls.borrow_mut(),
                        turn: &mut tx.turn.borrow_mut(),
                        projectiles,
                        graves,
                        changes,
                        journal: &mut tx.journal.borrow_mut(),
                        marker,
                        body,
                        contacts,
                        packet: projectile.packet,
                        order: projectile.order,
                        loop_cue: &mut projectile.animal_loop,
                        registry_slot: slot,
                    };
                    super::super::animals::NormalAnimalBody {
                        settings: &settings,
                        state: &mut state,
                        packet_owner: projectile.packet[0],
                    }
                    .contact(hit, edge, &mut host)
                })
                .map_err(|_| MovementSessionError::Bounds("animal shared physics/contact"))?;
            projectile.animal = Some(state);
        } else if matches!(
            projectile.world,
            Some(world_objects::WorldObjectState::Crate(_))
        ) {
            world_objects::normal_crate_physics(
                &mut projectile.body,
                force,
                contacts_view,
                |[cue, x, y, last]| {
                    tx.journal
                        .borrow_mut()
                        .retain_entity_effect(
                            48 + slot,
                            projectile.order,
                            [0, 0],
                            [cue, 0, x, y, last],
                        )
                        .string_err()
                },
            )
            .map_err(|_| MovementSessionError::Bounds("crate shared physics/contact"))?;
        } else if matches!(
            projectile.world,
            Some(world_objects::WorldObjectState::OilDrum(_))
        ) {
            //40ac30: virtual48 MineImpact49 at the contact velocity, then414600.
            let mut heard = Vec::new();
            services.with_random(|random| {
                projectile
                    .body
                    .advance_physics_with_contact(
                        force,
                        contacts_view,
                        |body, contacts, hit, edge| {
                            heard.push(world_objects::contact_sound(0x49, body.velocity));
                            Ok(body.respond_to_contact(hit, edge, random, contacts))
                        },
                    )
                    .map_err(|_| MovementSessionError::Bounds("world shared physics/contact"))
            })?;
            for [cue, x, y, last] in heard {
                let mut journal = tx.journal.borrow_mut();
                journal.flush(services)?;
                journal.retain_entity_effect(
                    projectile_key(slot),
                    projectile.order,
                    [0, 0],
                    [cue, 0, x, y, last],
                )?;
            }
        } else if projectile.world.is_some() {
            services.with_random(|random| {
                projectile
                    .body
                    .advance_physics(force, random, contacts_view)
                    .map_err(|_| MovementSessionError::Bounds("world shared physics/contact"))
            })?;
        } else if configuration.weapons[projectile.weapon].id.value() == 38 {
            projectile
                .body
                .advance_physics_with_contact(force, contacts_view, |body, contacts, hit, edge| {
                    special_weapons::ming_contact(
                        services,
                        body,
                        contacts,
                        &mut tx.journal.borrow_mut(),
                        slot,
                        projectile.order,
                        projectile.packet,
                        hit,
                        edge,
                    )
                })
                .map_err(|_| MovementSessionError::Bounds("Ming synchronous physics/contact"))?;
        } else if projectile.strike_payload {
            projectile
                .body
                .advance_physics_with_contact(force, contacts_view, |body, contacts, hit, edge| {
                    strike_host::contact(
                        services,
                        resources,
                        configuration,
                        &mut tx.controls.borrow_mut(),
                        &mut tx.turn.borrow_mut(),
                        projectiles,
                        fire_host::CommonEffects {
                            sequence,
                            state: &mut tx.fire_state.borrow_mut(),
                        },
                        &mut tx.scene_tasks.borrow_mut(),
                        graves,
                        changes,
                        &mut tx.journal.borrow_mut(),
                        marker,
                        body,
                        contacts,
                        projectile.packet,
                        projectile.order,
                        slot,
                        projectile.weapon,
                        hit,
                        edge,
                    )
                })
                .map_err(|_| MovementSessionError::Bounds("strike synchronous physics/contact"))?;
        } else {
            //4363a0 mode3 (descriptor d8) plays descriptor e8 through
            //virtual48 after the continuation, before base414600.
            //6/7/33 copy their primary e8 into the child record unchanged;
            //only the Holy Grenade's cue belongs to its primary alone.
            let physical = configuration.weapons[projectile.weapon].id.value();
            let bounce = (configuration.weapons[projectile.weapon].body_mode == 3
                && (projectile.packet[8] == 0 || physical != 34))
                .then(|| mode3_contact_cue(physical))
                .flatten();
            let mut heard = Vec::new();
            let motion_trail = projectile.body.profile.collision_mask & 0x0100_0000 != 0;
            services.with_random(|random| {
                match bounce {
                    None if !motion_trail => {
                        projectile
                            .body
                            .advance_physics(force, random, contacts_view)
                    }
                    _ => projectile.body.advance_physics_with_contact(
                        force,
                        contacts_view,
                        |body, contacts, hit, edge| {
                            //4363a0 adds the incoming speed before every contact guard.
                            //The immutable descriptor retains this bit after submersion.
                            if motion_trail {
                                projectile.trail.motion.add_contact(body.velocity);
                            }
                            Ok(body.respond_to_contact_with_cue(
                                hit,
                                edge,
                                random,
                                contacts,
                                |velocity| {
                                    if bounce.is_some() {
                                        heard.push(velocity);
                                    }
                                },
                            ))
                        },
                    ),
                }
                .map_err(|error| {
                    use w2_sim::{
                        fixed_word::FixedDivError, hotseat_match::BallisticError,
                        motion_step::MotionStepError,
                    };
                    MovementSessionError::Bounds(match error {
                        BallisticError::AlreadyRemoved => {
                            "match projectile physics: already removed body"
                        }
                        BallisticError::UnsupportedCategory(_) => {
                            "match projectile physics: unsupported contact category"
                        }
                        BallisticError::Contact(_) => {
                            "match projectile physics: contact preparation or force query"
                        }
                        BallisticError::Sweep(MotionStepError::RemainingOutOfRange { .. }) => {
                            "match projectile physics: sweep remaining fraction"
                        }
                        BallisticError::Sweep(MotionStepError::DisplacementExceeded { .. }) => {
                            "match projectile physics: sweep displacement bound"
                        }
                        BallisticError::Sweep(MotionStepError::SignedMagnitudeOverflow) => {
                            "match projectile physics: sweep signed magnitude overflow"
                        }
                        BallisticError::Sweep(MotionStepError::CoordinateOverflow) => {
                            "match projectile physics: sweep coordinate overflow"
                        }
                        BallisticError::Sweep(MotionStepError::Contact(_)) => {
                            "match projectile physics: sweep contact query"
                        }
                        BallisticError::Angular(FixedDivError::DivideByZero) => {
                            "match projectile physics: angular zero divisor"
                        }
                        BallisticError::Angular(FixedDivError::QuotientOverflow) => {
                            "match projectile physics: angular quotient overflow"
                        }
                    })
                })
            })?;
            if let Some(cue) = bounce {
                for velocity in heard {
                    //436537..55b: wrapping absolute values, sum, signed/5;
                    //413c00 replaces the body's retained12c handle.
                    let gain = velocity
                        .x
                        .wrapping_abs()
                        .wrapping_add(velocity.y.wrapping_abs())
                        / 5;
                    let mut journal = tx.journal.borrow_mut();
                    journal.flush(services)?;
                    journal.retain_entity_effect(
                        projectile_key(slot),
                        projectile.order,
                        [projectile.packet[0], projectile.packet[1]],
                        [cue, 0, 0x10000, gain as u32, 0],
                    )?;
                }
            }
        }
        //3ed follows the physical pre-event and precedes the
        //actor3ea principal; presentation polls stay readonly.
        if let Some(world_objects::WorldObjectState::Crate(mut state)) = projectile.world {
            state.advance_animation();
            projectile.world = Some(world_objects::WorldObjectState::Crate(state));
        }
        contacts_view.world.commit_velocities(projectiles);
        projectiles[slot] = Some(projectile);
    }

    contacts_view.world = world_objects::WorldContactView::new(projectiles, usize::MAX, 3);
    contacts_view
        .inner
        .set_projectile(resources.projectile.mask(), resources.projectile.offset)
        .map_err(|_| MovementSessionError::Bounds("grave footprint preparation"))?;
    for (slot, grave) in graves.iter_mut().enumerate() {
        if let Some(grave) = grave {
            let force = forces(
                configuration,
                0,
                registry_counter,
                48 + MAX_MATCH_PROJECTILES + slot,
                [services.environment().waterline, removal_y],
            );
            //42c1a0: virtual48 CrossImpact4b at the contact velocity,
            //then414600; the grave owns its retained12c handle.
            let mut heard = Vec::new();
            services.with_random(|random| {
                grave
                    .body
                    .advance_physics_with_contact(
                        force,
                        contacts_view,
                        |body, contacts, hit, edge| {
                            heard.push(world_objects::contact_sound(0x4b, body.velocity));
                            Ok(body.respond_to_contact(hit, edge, random, contacts))
                        },
                    )
                    .map_err(|_| MovementSessionError::Bounds("match grave physics"))
            })?;
            for [cue, x, y, last] in heard {
                let mut journal = tx.journal.borrow_mut();
                journal.flush(services)?;
                journal.retain_entity_effect(grave_key(slot), 0, [0, 0], [cue, 0, x, y, last])?;
            }
        }
    }
    contacts_view.world.commit_velocities(projectiles);
    for (slot, body) in contacts_view.inner.actors.iter().enumerate() {
        if let Some(body) = body {
            let current = services.actor(slot)?.words().body.contact.landing;
            let previous = MotionVelocity::new(current.velocity_x, current.entry.velocity_y);
            if body.velocity != previous {
                services.set_motion(slot, body.velocity, 1)?;
            }
        }
    }
    Ok(())
}

pub(super) fn advance_projectile_events(
    movement: &mut PreparedMovementSession<MATCH_WORMS>,
    tx: &mut TickTransaction<'_>,
) -> Result<(), String> {
    let configuration = tx.configuration;
    let resources = tx.resources;
    let removal_y = tx.removal_y;
    let registry_counter = tx.registry_counter;
    let env_left = tx.environment_controller.get_mut().left_fixed;
    let env_top = tx.environment_controller.get_mut().top_fixed;

    //Input439210 precedes43aa40's interpolation. A later controller
    //death/timeout retirement is recorded separately after that stage.
    tx.clock = super::super::ClockWork {
        hide_before: matches!(
            tx.initial_turn_phase,
            w2_sim::hotseat_match::TurnPhase::Active | w2_sim::hotseat_match::TurnPhase::Retreat
        ) && tx.turn.get_mut().phase == w2_sim::hotseat_match::TurnPhase::Resolving,
        ..super::super::ClockWork::default()
    };

    {
        let entities = tx.entities.get_mut();
        let mobility_dispatched = tx.mobility_dispatched.get_mut();
        let launches = tx.launches.get_mut();
        let journal = tx.journal.get_mut();
        for (receipt, (weapon, packet)) in launches.iter().enumerate() {
            if mobility_dispatched.contains(&receipt)
                || configuration.weapons[*weapon].mobility.is_some()
                || configuration.weapons[*weapon].animal.is_some()
                || configuration.weapons[*weapon].strike.is_some()
            {
                continue;
            }
            launch_into(
                configuration,
                resources,
                movement.actors(),
                &mut entities.projectiles,
                &mut entities.sequence,
                None,
                *weapon,
                *packet,
                journal,
            )?;
        }
    }

    movement.transact_match(|services| {
        let entities = tx.entities.get_mut();
        homing::finish_constructors_with_context(homing::ConstructorContext {
            configuration,
            resources,
            services,
            controls: tx.controls.get_mut(),
            turn: tx.turn.get_mut(),
            projectiles: &mut entities.projectiles,
            sequence: &mut entities.sequence,
            graves: &mut entities.graves,
            changes: tx.blasts.get_mut(),
            journal: tx.journal.get_mut(),
            fire: Some(tx.fire_state.get_mut()),
            missing_fire_error: "The deferred constructor lost its fire owner.",
        })
    })?;

    let constructor_blasts = tx.blasts.get_mut().len();

    movement.transact_match(|services| {
        let entities = tx.entities.get_mut();
        let projectiles = &mut entities.projectiles;
        let projectile_sequence = &mut entities.sequence;
        let graves = &mut entities.graves;
        let blasts = tx.blasts.get_mut();
        let death = tx.death.get_mut();
        let turn = tx.turn.get_mut();
        let controls = &tx.controls;
        let fire_state = &tx.fire_state;
        let scene_tasks = &tx.scene_tasks;
        let registry_activity = &tx.registry_activity;
        let kamikaze_started = &tx.kamikaze_started;
        let mine_deck = &tx.mine_deck;
        let mine_busy = &tx.mine_busy;
        let world = &tx.world;
        let world_water_effects = &tx.world_water_effects;
        let world_pickups = &tx.world_pickups;
        let focus_marker = &tx.focus_marker;
        let strike_focus = tx.strike_focus.get_mut();
        let carrier_busy = tx.carrier_busy.get_mut();
        let journal_cell = RefCell::new(tx.journal.get_mut());

        journal_cell.borrow_mut().flush(services).string_err()?;
        for slot in &death.drowned {
            journal_cell
                .borrow_mut()
                .remove_entity(common_registry::RegistryEntity::Actor { slot: *slot as u8 })?;
            services.remove_actor(*slot).string_err()?;
            death.water_bubbles[*slot] = 0;
            if death.requested == Some(*slot) {
                death.requested = None;
            }
            if death.animation.is_some_and(|current| current.slot == *slot) {
                death.animation = None;
            }
        }
        for (slot, grave) in graves.iter_mut().enumerate() {
            let Some(active) = grave else { continue };
            let identity = common_registry::RegistryEntity::Grave {
                slot: slot as u16,
                order: 0,
            };
            if active.active() {
                journal_cell.borrow_mut().promote_entity(identity)?;
                //42c295..42c303: the same active receiver submits group13
                //BEFORE its removal boundary/phase/bubble event suffix.
                camera_regions::point(
                    &mut registry_activity.borrow_mut().camera_grave,
                    active.body.position,
                );
            }
            let event = services
                .with_random(|random| Ok::<_, String>(active.advance_event(removal_y, random)))?;
            water::emit_grave_bubble(
                active,
                event,
                &mut scene_tasks.borrow_mut(),
                services.environment().waterline,
                &mut journal_cell.borrow_mut(),
            )?;
            if let Some(position) = event.explosion {
                blasts.push(MatchBlast {
                    position,
                    power: 20,
                    impulse_percent: 100,
                    percentage_notice: false,
                });
            }
            if event.removed {
                journal_cell.borrow_mut().remove_entity(identity)?;
                *grave = None;
            }
        }
        if let Some(slot) = death.completed_death {
            death.water_bubbles[slot] = 0;
            let actor = *services.actor(slot).string_err()?;
            let words = actor.words();
            let landing = words.body.contact.landing;
            let position = landing.position;
            //Its power30 emission was already settled synchronously at
            //the completing physical visit; never emit/debit it twice.
            journal_cell.borrow_mut().register_entity_at(
                common_registry::RegistryEntity::Grave {
                    slot: slot as u16,
                    order: 0,
                },
                common_registry::RegistrationKind::PhysicalFront,
                Some(slot),
                Some([2, (slot / 8 + 1) as u32]),
            )?;
            graves[slot] = Some(w2_sim::hotseat_match::Grave::new(
                position,
                landing.entry.word_134,
                words.body.contact.word_1a0 as i32,
                configuration.friction_byte,
            ));
            journal_cell
                .borrow_mut()
                .remove_entity(common_registry::RegistryEntity::Actor { slot: slot as u8 })?;
            services.remove_actor(slot).string_err()?;
            death.animation = None;
        }
        // Constructor3fd was settled synchronously. Grave/death producers
        // now deliver their own emissions before projectile event visits.
        for blast in &blasts[constructor_blasts..] {
            settle_registered_blast(
                *blast,
                services,
                resources,
                resources.terrain.mask().rows(),
                &mut controls.borrow_mut(),
                turn,
                graves,
                &mut journal_cell.borrow_mut(),
                configuration,
                projectiles,
            )?;
            homing::receive_projectile_blast(
                projectiles,
                *blast,
                None,
                &mut journal_cell.borrow_mut().blast_tiers,
            )?;
        }
        let shared = RefCell::new((turn, graves));
        let mut homing_latch = controls.borrow().homing_announced_9c;
        homing::advance_events(
            configuration,
            resources,
            services,
            projectiles,
            projectile_sequence,
            registry_counter,
            removal_y,
            blasts,
            &mut |services, blast, rows, projectiles| {
                let mut shared = shared.borrow_mut();
                let (turn, graves) = &mut *shared;
                settle_registered_blast(
                    blast,
                    services,
                    resources,
                    rows,
                    &mut controls.borrow_mut(),
                    turn,
                    graves,
                    &mut journal_cell.borrow_mut(),
                    configuration,
                    projectiles,
                )
            },
            &mut |services, projectiles, sequence, changes, source, owner, task| {
                let mut shared = shared.borrow_mut();
                let (turn, graves) = &mut *shared;
                melee::normal_task_visit(
                    &mut melee_host::NormalMeleeContext {
                        services,
                        resources,
                        configuration,
                        controls: &mut controls.borrow_mut(),
                        turn,
                        projectiles,
                        graves,
                        changes,
                        journal: &mut journal_cell.borrow_mut(),
                        effects: fire_host::CommonEffects {
                            sequence,
                            state: &mut fire_state.borrow_mut(),
                        },
                        kamikaze_started: &mut kamikaze_started.borrow_mut(),
                        task_source: Some((source, owner)),
                    },
                    source,
                    task,
                )
            },
            &mut |services, projectiles, sequence, changes, terrain, event| {
                if let fire_host::FireEvent::SceneBubble { packet } = &event {
                    scene_tasks.borrow_mut().emit_recorded(
                        *packet,
                        services.environment().waterline,
                        &mut journal_cell.borrow_mut(),
                    )?;
                    return Ok(false);
                }
                let mut shared = shared.borrow_mut();
                let (turn, graves) = &mut *shared;
                fire_host::dispatch(
                    services,
                    resources,
                    configuration,
                    &mut controls.borrow_mut(),
                    turn,
                    projectiles,
                    sequence,
                    graves,
                    changes,
                    terrain,
                    &mut journal_cell.borrow_mut(),
                    &mut fire_state.borrow_mut(),
                    event,
                )
            },
            &mut |services, projectiles, sequence, changes, terrain, slot, active| {
                let mut shared = shared.borrow_mut();
                let (turn, graves) = &mut *shared;
                let state = active.animal.take().expect("selected animal event");
                let stage = RefCell::new(std::mem::take(terrain));
                let mut contacts = animal_host::StagedContacts {
                    inner: contacts(resources, services.actors())?,
                    stage: &stage,
                    resources,
                    world: world_objects::WorldContactView::new(projectiles, slot, 3),
                };
                let mut marker = *focus_marker.borrow();
                let result = animal_host::visit(
                    &mut animal_host::NormalAnimalContext {
                        scene_tasks: &mut scene_tasks.borrow_mut(),
                        configuration,
                        effects: fire_host::CommonEffects {
                            sequence,
                            state: &mut fire_state.borrow_mut(),
                        },
                        services,
                        resources,
                        controls: &mut controls.borrow_mut(),
                        turn,
                        projectiles,
                        graves,
                        changes,
                        journal: &mut journal_cell.borrow_mut(),
                        marker: &mut marker,
                        body: &mut active.body,
                        contacts: &mut contacts,
                        packet: active.packet,
                        order: active.order,
                        registry_slot: slot,
                        loop_cue: &mut active.animal_loop,
                    },
                    configuration.weapons[active.weapon]
                        .animal
                        .expect("checked animal profile"),
                    state,
                    &mut active.remote,
                    &mut active.trail,
                    removal_y,
                    |ctx| {
                        world_objects::animal_pickup(
                            ctx,
                            &mut world.borrow_mut(),
                            &mut world_pickups.borrow_mut(),
                        )
                    },
                );
                contacts.world.commit_velocities(projectiles);
                *terrain = stage.into_inner();
                *focus_marker.borrow_mut() = marker;
                active.animal = Some(result?);
                Ok(())
            },
            &mut |services, projectiles, sequence, changes, terrain, slot, active| {
                let mut shared = shared.borrow_mut();
                let (turn, graves) = &mut *shared;
                strike_host::carrier_visit(
                    services,
                    resources,
                    configuration,
                    &mut controls.borrow_mut(),
                    turn,
                    projectiles,
                    sequence,
                    graves,
                    changes,
                    terrain,
                    &mut journal_cell.borrow_mut(),
                    &mut fire_state.borrow_mut(),
                    strike_focus,
                    carrier_busy,
                    slot,
                    active,
                    false,
                )
            },
            &mut |services, projectiles, sequence, changes, terrain, slot, active| {
                let mut shared = shared.borrow_mut();
                let (turn, graves) = &mut *shared;
                if matches!(
                    active.world,
                    Some(world_objects::WorldObjectState::Crate(_))
                ) {
                    return world_objects::visit_crate(
                        services,
                        resources,
                        configuration,
                        &mut controls.borrow_mut(),
                        turn,
                        projectiles,
                        sequence,
                        graves,
                        changes,
                        terrain,
                        &mut journal_cell.borrow_mut(),
                        &mut fire_state.borrow_mut(),
                        &mut registry_activity.borrow_mut(),
                        &mut world_water_effects.borrow_mut(),
                        &mut world.borrow_mut().registry,
                        slot,
                        active,
                        removal_y,
                    );
                }
                if active.world == Some(world_objects::WorldObjectState::BreakupSheep) {
                    return world_objects::visit_breakup_sheep(
                        services,
                        resources,
                        configuration,
                        &mut controls.borrow_mut(),
                        turn,
                        projectiles,
                        sequence,
                        graves,
                        changes,
                        terrain,
                        &mut journal_cell.borrow_mut(),
                        &mut fire_state.borrow_mut(),
                        &mut scene_tasks.borrow_mut(),
                        &mut focus_marker.borrow_mut(),
                        slot,
                        active,
                        removal_y,
                    );
                }
                if matches!(
                    active.world,
                    Some(world_objects::WorldObjectState::OilDrum(_))
                ) {
                    return world_objects::visit_oil(
                        services,
                        resources,
                        configuration,
                        &mut controls.borrow_mut(),
                        turn,
                        projectiles,
                        sequence,
                        graves,
                        changes,
                        terrain,
                        &mut journal_cell.borrow_mut(),
                        &mut fire_state.borrow_mut(),
                        &mut registry_activity.borrow_mut(),
                        &mut world_water_effects.borrow_mut(),
                        slot,
                        active,
                        removal_y,
                    );
                }
                placed_host::visit(
                    services,
                    resources,
                    configuration,
                    &mut controls.borrow_mut(),
                    turn,
                    projectiles,
                    fire_host::CommonEffects {
                        sequence,
                        state: &mut fire_state.borrow_mut(),
                    },
                    graves,
                    changes,
                    terrain,
                    &mut journal_cell.borrow_mut(),
                    &mut mine_deck.borrow_mut(),
                    &mut mine_busy.borrow_mut(),
                    &mut registry_activity.borrow_mut(),
                    slot,
                    active,
                    removal_y,
                )
            },
            &mut |position, wet| {
                camera_regions::projectile(
                    &mut registry_activity.borrow_mut().focus,
                    [env_left, (1920_i32 << 16).wrapping_sub(env_left), env_top],
                    position,
                    wet,
                )
            },
            &mut homing_latch,
            &journal_cell,
        )?;
        controls.borrow_mut().homing_announced_9c = homing_latch;
        Ok::<_, String>(())
    })?;

    //4151a0 posts each collected crate's text in its pickup order.
    for notice in tx.world_pickups.get_mut().iter() {
        if let Some(text) = resources.root_captions.format_pickup(notice.contents)? {
            let private = !matches!(
                notice.contents,
                w2_sim::world_objects::CratePickupNotice::Health(_)
            );
            tx.root_hud
                .get_mut()
                .pickup_42d(notice.collector[0], &text, private);
        }
    }

    // Core3ea forwards its real children before428540/426c80. Compose the
    // preceding ordered mutations once, then clear water rows in these
    // same retained planes. Any failure still precedes the match commit.
    tx.final_terrain = LazyStagedTerrain::from_changes(resources, tx.blasts.get_mut())?;
    Ok(())
}
