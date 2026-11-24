//! Per-actor movement prefix, water/death checks, weapon principals, and suffix observation.

mod principals;

use super::super::terrain_changes::{LazyStagedTerrain, TerrainChanges};
use super::super::{
    camera_regions, common_registry, death, fire_host, idle_pose, ninja_rope, physical_slot,
    rope_host, surrender_pose, terrain_tools, water, world_objects,
};
use super::TickTransaction;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::random::GameRandomStreams;
use w2_sim::worm_movement::{
    MovementMatchServices, MovementSessionError, MovementTerrain, PreparedControl,
};

fn finish_actor_control(
    tx: &TickTransaction<'_>,
    slot: usize,
    actor: &mut PreparedControl,
    terrain: MovementTerrain<'_>,
    random: &mut GameRandomStreams,
) -> Result<(), MovementSessionError> {
    actor
        .finish_match_control_observed(terrain, random, |current| {
            tx.camera_suffix.borrow_mut()[slot] = Some(*current);
        })
        .map_err(|error| MovementSessionError::Actor { slot, error })
}

fn finish_observed(
    tx: &TickTransaction<'_>,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
    terrain: MovementTerrain<'_>,
) -> Result<(), MovementSessionError> {
    services.with_actor(slot, |actor, random| {
        finish_actor_control(tx, slot, actor, terrain, random)
    })
}

fn complete_mobility_and_clear(
    slot: usize,
    actor: &mut PreparedControl,
    actor_terrain: MovementTerrain<'_>,
    mobility_fast_fall: bool,
) -> Result<(), MovementSessionError> {
    if actor
        .complete_mobility_prefix(actor_terrain, mobility_fast_fall)
        .map_err(|error| MovementSessionError::Actor { slot, error })?
    {
        actor.clear_mobility_inputs();
    }
    Ok(())
}

fn has_dedicated_principal(weapon: crate::hotseat_match::configuration::MatchWeapon) -> bool {
    matches!(weapon.id.value(), 45..=47)
        || weapon.terrain_tool.is_some()
        || weapon.melee.is_some()
        || weapon.animal.is_some()
        || weapon.strike.is_some()
        || weapon.placed.is_some_and(|settings| {
            settings.family != w2_sim::placed_explosives::PlacedFamily::HolyGrenade
        })
}

fn run_default_actor_control(
    tx: &TickTransaction<'_>,
    slot: usize,
    actor: &mut PreparedControl,
    actor_terrain: MovementTerrain<'_>,
    random: &mut GameRandomStreams,
) -> Result<(), MovementSessionError> {
    let configuration = tx.configuration;
    let (consumed, launch, finished) =
        tx.controls
            .borrow_mut()
            .control(slot, actor, random, tx.resources, configuration)?;
    if let Some(launch) = launch {
        tx.journal.borrow_mut().retain_detached(
            slot,
            w2_sim::worm_movement::MovementRequest {
                tag: 0x424,
                words: [
                    launch.1[0],
                    launch.1[1],
                    configuration.weapons[launch.0].id.value(),
                ],
            },
        )?;
        let weapon = configuration.weapons[launch.0];
        let eligible = tx.turn.borrow().active.map(physical_slot) == Some(slot)
            && actor.health().is_some_and(|health| health.current > 0);
        let mut turn = tx.turn.borrow_mut();
        turn.record_firing_sequence(1, 1, weapon.counts_attack());
        turn.record_weapon_retirement(weapon.retirement_bound(), eligible);
        tx.launches.borrow_mut().push(launch);
    }
    if finished {
        let entry = actor.words().body.contact.landing.entry;
        tx.journal.borrow_mut().retain_detached(
            slot,
            w2_sim::worm_movement::MovementRequest {
                tag: 0x425,
                words: [
                    entry.word_134,
                    entry.word_138,
                    configuration.weapons[tx.controls.borrow().selected_weapons[slot]]
                        .id
                        .value(),
                ],
            },
        )?;
    }
    tx.record_shot_finished(finished);
    if !consumed {
        finish_actor_control(tx, slot, actor, actor_terrain, random)?;
    }
    Ok(())
}

fn finish_actor_suffix(
    tx: &TickTransaction<'_>,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    changes: &TerrainChanges,
    slot: usize,
    terrain_label: &'static str,
    rows_label: &'static str,
) -> Result<(), MovementSessionError> {
    let collision = tx.map_action(changes.collision(tx.resources), terrain_label)?;
    let mask = w2_sim::terrain::MonoMask::new(tx.resources.terrain.mask().layout(), &collision)
        .map_err(|_| MovementSessionError::Bounds(rows_label))?;
    let terrain = MovementTerrain::new(
        mask,
        tx.resources.worm.mask(),
        tx.resources.worm.offset.0,
        tx.resources.worm.offset.1,
    );
    finish_observed(tx, services, slot, terrain)
}

pub(super) fn step_actor(
    tx: &TickTransaction<'_>,
    slot: usize,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
) -> Result<bool, MovementSessionError> {
    let configuration = tx.configuration;
    let resources = tx.resources;
    let removal_y = tx.removal_y;
    let mobility_installed = tx.mobility_installed;

    let sampled_water_position = services.actor(slot)?.words().body.contact.landing.position;
    tx.round_statistics.borrow_mut().results.visit(
        slot,
        services.actor(slot)?,
        tx.controls.borrow().surrendered[slot / 8],
        tx.active_elapsed_ms,
    );
    let mut blasts = tx.blasts.borrow_mut();
    //Later physical actors read terrain already mutated by earlier synchronous
    //firearm rays in this accepted tick. An empty timeline is the checked base
    //mask itself; once any earlier operation exists, copy only collision rows.
    let actor_rows = if blasts.changed() {
        Some(
            blasts
                .collision(resources)
                .map_err(|_| MovementSessionError::Bounds("actor current terrain"))?
                .to_vec(),
        )
    } else {
        None
    };
    let actor_mask = if let Some(rows) = &actor_rows {
        w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(), rows)
            .map_err(|_| MovementSessionError::Bounds("actor current terrain rows"))?
    } else {
        resources.terrain.mask()
    };
    let actor_terrain = MovementTerrain::new(
        actor_mask,
        resources.worm.mask(),
        resources.worm.offset.0,
        resources.worm.offset.1,
    );
    //44ff60 acceptance consults the other worms and the world
    //bodies' current state under this worm's own mask.
    let actor_world = {
        let entities = tx.entities.borrow();
        world_objects::worm_obstacles(&entities.projectiles, resources)
    }
    .map_err(|e| tx.fail(e, "actor registry obstacles"))?;
    let actor_obstacles = w2_sim::worm_movement::registry_obstacles(
        actor_terrain,
        services.actors(),
        Some(slot),
        &actor_world,
    )?;
    let actor_terrain = {
        let words = services.actor(slot)?.words();
        actor_terrain.with_obstacles(
            actor_obstacles.as_slice(),
            words.body.word_7c,
            words.body.contact.landing.position,
        )
    };
    let mut mobility_fast_fall = false;
    let waterline = services.environment().waterline;
    services.with_actor(slot, |actor, random| {
        surrender_pose::bind(actor, &tx.controls.borrow())?;
        actor.advance_match_health_notice();
        water::prefix(
            actor,
            &mut tx.death.borrow_mut().water_bubbles[slot],
            random,
            |packet| {
                tx.scene_tasks
                    .borrow_mut()
                    .emit_recorded(packet, waterline, &mut tx.journal.borrow_mut())
                    .map_err(|e| tx.fail(e, "drowning scene emission"))
            },
        )?;
        //41d81f clears BEFORE418a80, before provider51e. The
        //controlled ready65->67 arm changes none of418a80's
        //position/f0/team/control inputs and never chooses mode.
        if tx
            .registry_activity
            .borrow_mut()
            .take_actor_camera_refresh(slot)
        {
            camera_regions::observe_actor(
                &mut tx.registry_activity.borrow_mut(),
                configuration,
                slot,
                actor,
                tx.camera_bounds,
            );
        }
        //0x41d150 at41d832: standing fidgets follow41d81f/418a80 and
        //precede provider51e; 0x41fdb0 supplies the appended base idle.
        //The fidget also promotes the actor's common rank (288+808).
        if resources.fidgets_prepared() {
            let mut countdown = tx.controls.borrow().actor_draw[slot].fidget_288;
            if let Some(fidget) = actor.advance_match_fidget(&mut countdown, random) {
                for resource in [fidget.fidget, fidget.base] {
                    let pose = resources
                        .pose(resource, 0)
                        .map_err(|_| MovementSessionError::Bounds("idle fidget resource"))?;
                    actor
                        .enqueue_match_pose(pose)
                        .map_err(|error| MovementSessionError::Actor { slot, error })?;
                }
                tx.journal
                    .borrow_mut()
                    .promote_entity(common_registry::RegistryEntity::Actor { slot: slot as u8 })
                    .map_err(|_| MovementSessionError::Bounds("idle fidget rank"))?;
            }
            tx.controls.borrow_mut().actor_draw[slot].fidget_288 = countdown;
        }
        if mobility_installed && actor.words().body.contact.landing.entry.word_8c <= 0x7e {
            mobility_fast_fall = actor
                .begin_mobility_prefix(actor_terrain)
                .map_err(|error| MovementSessionError::Actor { slot, error })?;
        } else {
            actor
                .advance_match_prefix(actor_terrain)
                .map_err(|error| MovementSessionError::Actor { slot, error })?;
        }
        //41d3c0 releases314 only outside68..71/73.6a and6b
        //retain the actual loop through their provider work.
        let mode = actor.words().body.contact.landing.entry.word_8c;
        if !(0x68..=0x71).contains(&mode) && mode != 0x73 {
            tx.controls.borrow_mut().firearm_loop[slot] = false;
        }
        Ok(())
    })?;
    let weapon_out = {
        let actor = *services.actor(slot)?;
        let mut controls = tx.controls.borrow_mut();
        let enabled =
            controls.rope[slot].word_23c != 0 && controls.animal_actor[slot].selected_168 != 0;
        let aim = controls.shooting[slot].aim;
        controls.actor_draw[slot].advance_aim(aim, enabled);
        if enabled {
            controls.rope[slot].word_240 =
                w2_sim::fixed_word::fixed_mul(controls.rope[slot].word_240 as i32, 0xcccc)
                    .wrapping_add(w2_sim::fixed_word::fixed_mul(0x10000, 0x3333))
                    as u32;
        }
        let eligible = actor.words().control.word_13c != 0
            && actor.tools().word_140 == 0
            && actor.tools().roster_f00 == 0
            && super::super::ready(&actor);
        controls.actor_draw[slot].advance_actor(eligible);
        idle_pose::weapon_out(
            &controls,
            configuration,
            slot,
            actor.words().body.contact.landing.entry.word_8c,
            eligible,
        )
    };
    //41d80b virtual80(67): the same4194f0/420060 old-65 entry an
    //Aim press makes, so each family's lnk->aim pair is reused.
    if let Some(index) = weapon_out {
        if configuration.weapons[index].rope.is_some() {
            tx.visit_rope_families(services, &mut blasts, "rope idle weapon draw", |ctx| {
                rope_host::common_entry(ctx, slot, 0x67, false, &[])
            })?;
        } else {
            tx.controls
                .borrow_mut()
                .take_weapon_out(services, slot, resources, configuration)?;
        }
    }
    //An aimed sprite draws its frame from the provider phase, and
    //an Aim press only reaches it once the draw animation ends.
    //While aiming, keep the current aimed frame on the crosshair.
    {
        let aim = tx.controls.borrow().shooting[slot].aim as u32;
        //Borrow only these two words: an unoptimised copy of the
        //whole actor in this closure overflowed CI's test stack.
        let words = services.actor(slot)?.words();
        let (mode, current) = (
            words.body.contact.landing.entry.word_8c,
            words.provider.current,
        );
        if mode == 0x67
            && current.rate_10 == 0
            && current.phase_c != aim
            && idle_pose::aimed(current.resource_8)
        {
            services.set_match_phase(slot, aim)?;
        }
    }
    //41d3c0: the live421c90 head prefix follows424330,
    //before water/death admission and before the principal.
    //It can synchronously change mode/pose/ammunition here.
    let prefix_entry = services.actor(slot)?.words().body.contact.landing.entry;
    let rope_herd_visited = tx.controls.borrow().selection_present[slot]
        && prefix_entry.word_8c == 0x78
        && prefix_entry.word_2a0 != 0
        && configuration.weapons[tx.controls.borrow().selected_weapons[slot]]
            .animal
            .is_some();
    if prefix_entry.word_22c != 0 || rope_herd_visited {
        let finished = tx.visit_rope_families(
            services,
            &mut blasts,
            "rope synchronous head prefix",
            |ctx| {
                ninja_rope::normal_prefix(ctx, slot)?;
                ctx.families
                    .advance_attached_herd(ctx.services, ctx.controls, ctx.journal, slot)
            },
        )?;
        tx.record_shot_finished(finished);
    }
    if services.actors()[slot].is_none() {
        return Ok(true);
    }
    {
        let mut entities = tx.entities.borrow_mut();
        world_objects::actor_pickup(
            services,
            configuration,
            &mut tx.controls.borrow_mut(),
            &mut entities.projectiles,
            &mut tx.world.borrow_mut(),
            &mut tx.journal.borrow_mut(),
            &mut tx.world_pickups.borrow_mut(),
            slot,
        )
        .map_err(|e| tx.fail(e, "automatic crate pickup"))?;
    }
    //A synchronous herd constructor may already have changed
    //the authoritative planes before this actor's principal.
    let post_prefix_rows = if rope_herd_visited && blasts.changed() {
        Some(
            blasts
                .collision(resources)
                .map_err(|_| MovementSessionError::Bounds("rope herd current terrain"))?
                .to_vec(),
        )
    } else {
        None
    };
    let actor_collision = post_prefix_rows
        .as_deref()
        .or(actor_rows.as_deref())
        .unwrap_or_else(|| resources.terrain.mask().rows());
    let actor_mask =
        w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(), actor_collision)
            .map_err(|_| MovementSessionError::Bounds("post-prefix actor terrain"))?;
    let actor_terrain = MovementTerrain::new(
        actor_mask,
        resources.worm.mask(),
        resources.worm.offset.0,
        resources.worm.offset.1,
    );
    //44ff60 acceptance consults the other worms and the world
    //bodies' current state under this worm's own mask.
    let actor_world = {
        let entities = tx.entities.borrow();
        world_objects::worm_obstacles(&entities.projectiles, resources)
    }
    .map_err(|e| tx.fail(e, "actor registry obstacles"))?;
    let actor_obstacles = w2_sim::worm_movement::registry_obstacles(
        actor_terrain,
        services.actors(),
        Some(slot),
        &actor_world,
    )?;
    let actor_terrain = {
        let words = services.actor(slot)?.words();
        actor_terrain.with_obstacles(
            actor_obstacles.as_slice(),
            words.body.word_7c,
            words.body.contact.landing.position,
        )
    };
    let digging_loop_retained = matches!(
        services
            .actor(slot)?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c,
        0x6e | 0x71
    );
    let water_control = {
        let entities = tx.entities.borrow();
        water::control_registered(
            slot,
            services,
            removal_y,
            resources,
            actor_collision,
            &mut tx.controls.borrow_mut(),
            terrain_tools::ExitRegistry {
                configuration,
                projectiles: &entities.projectiles,
                graves: &entities.graves,
            },
        )
        .map_err(|e| tx.fail(e, "water synchronous mode entry"))?
    };
    match water_control {
        water::WaterControl::Removed => {
            let actor = services.actor(slot)?;
            let pending = actor.health().map_or(0, |health| health.pending);
            if pending != 0 {
                let mut journal = tx.journal.borrow_mut();
                let rank = journal
                    .common_registry
                    .physical_entries()
                    .find(|entry| {
                        entry.entity == common_registry::RegistryEntity::Actor { slot: slot as u8 }
                    })
                    .map(|entry| entry.rank)
                    .ok_or(MovementSessionError::Bounds("removed damage text rank"))?;
                tx.scene_tasks
                    .borrow_mut()
                    .emit_removed_damage(
                        [sampled_water_position.x, sampled_water_position.y],
                        pending,
                        actor.words().body.contact.landing.entry.word_134,
                        rank,
                        &mut journal,
                    )
                    .map_err(|e| tx.fail(e, "removed damage text constructor"))?;
            }
            //41d3c0 sends3f2 after its obituary draw, before removal.
            tx.journal.borrow_mut().drowning_notice = true;
            tx.death.borrow_mut().drowned.push(slot);
            return Ok(true);
        }
        water::WaterControl::Sinking => {
            let mut controls = tx.controls.borrow_mut();
            controls.finish_ammunition(slot);
            controls.shooting[slot].interrupt();
            controls.firearms[slot].interrupt();
            controls.melee[slot].interrupt();
            controls.terrain_tools[slot].interrupt();
            if !digging_loop_retained {
                controls.firearm_loop[slot] = false;
            }
            return Ok(true);
        }
        water::WaterControl::Dry => {}
    }
    let principal_allowed = services.with_actor(slot, |actor, random| {
        {
            let mut death_guard = tx.death.borrow_mut();
            let death_state = &mut *death_guard;
            let (death_controlled, completed) = death::control(
                slot,
                actor,
                random,
                resources,
                &mut death_state.requested,
                &mut death_state.animation,
            )?;
            if death_controlled {
                if completed {
                    death_state.completed_death = Some(slot);
                }
                return Ok(false);
            }
        }
        if surrender_pose::idle(actor, &tx.controls.borrow()) {
            //The surrendered idle principal follows the SAME common
            //input prefix, including its synchronous mode changes.
            if mobility_installed {
                complete_mobility_and_clear(slot, actor, actor_terrain, mobility_fast_fall)?;
            }
            surrender_pose::control(slot, actor, &tx.controls.borrow(), resources)?;
            finish_actor_control(tx, slot, actor, actor_terrain, random)?;
            return Ok(false);
        }
        //41d3c0's65 principal is41fe40 for EVERY idle worm, not only a
        //surrendered team: it returns a finished weapon, walk or landing
        //pose to breathing. The family principals below own non-idle modes.
        idle_pose::control(slot, actor, &tx.controls.borrow(), resources)?;
        if !tx.controls.borrow().selection_present[slot] {
            //No descriptor principal exists for physical0. Preserve
            //the one already-started common prefix and suffix.
            if mobility_installed {
                complete_mobility_and_clear(slot, actor, actor_terrain, mobility_fast_fall)?;
            }
            finish_actor_control(tx, slot, actor, actor_terrain, random)?;
            return Ok(false);
        }
        if mobility_installed {
            return Ok(true);
        }
        let selected = tx.controls.borrow().selected_weapons[slot];
        if has_dedicated_principal(configuration.weapons[selected]) {
            //The owned principal below owns this visit's action.
            //Run its one common suffix only AFTER that principal.
            return Ok(true);
        }
        run_default_actor_control(tx, slot, actor, actor_terrain, random)?;
        Ok(true)
    })?;
    if !principal_allowed {
        if tx.death.borrow().completed_death == Some(slot) {
            //Run41c5d0 NOW, outside the actor borrow but before
            //the next physical worm can choose its speech/RNG.
            let position = services.actor(slot)?.words().body.contact.landing.position;
            let mut entities = tx.entities.borrow_mut();
            let entities = &mut *entities;
            let mut current = LazyStagedTerrain::from_changes(resources, &blasts)
                .map_err(|_| MovementSessionError::Bounds("ordinary death current terrain"))?;
            fire_host::dispatch(
                services,
                resources,
                configuration,
                &mut tx.controls.borrow_mut(),
                &mut tx.turn.borrow_mut(),
                &mut entities.projectiles,
                &mut entities.sequence,
                &mut entities.graves,
                &mut blasts,
                &mut current,
                &mut tx.journal.borrow_mut(),
                &mut tx.fire_state.borrow_mut(),
                fire_host::FireEvent::Death {
                    position,
                    name: &configuration.teams[slot / 8].worms[slot % 8],
                },
            )
            .map_err(|e| tx.fail(e, "ordinary death shared effects"))?;
        }
        return Ok(true);
    }
    principals::run_principals(
        tx,
        services,
        &mut blasts,
        slot,
        actor_collision,
        actor_terrain,
        mobility_fast_fall,
        rope_herd_visited,
    )
}
