//! Per-actor weapon/tool/mobility principals executed after the common prefix.

use super::super::super::terrain_changes::{LazyStagedTerrain, TerrainChanges};
use super::super::super::{
    air_strikes, animal_actor, animals, environment_rules, fire_host, firearm_world, melee,
    melee_host, mobility_tools, ninja_rope, placed_actor, placed_explosives, special_weapons,
    strike_host, terrain_tools,
};
use super::super::TickTransaction;
use super::{
    complete_mobility_and_clear, finish_actor_suffix, finish_observed, has_dedicated_principal,
    run_default_actor_control,
};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::{MovementMatchServices, MovementSessionError, MovementTerrain};

#[allow(clippy::too_many_arguments)]
pub(super) fn run_principals(
    tx: &TickTransaction<'_>,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    blasts: &mut TerrainChanges,
    slot: usize,
    actor_collision: &[u8],
    actor_terrain: MovementTerrain<'_>,
    mobility_fast_fall: bool,
    rope_herd_visited: bool,
) -> Result<bool, MovementSessionError> {
    let configuration = tx.configuration;
    let resources = tx.resources;
    let rope_mode = services
        .actor(slot)?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_8c;
    let rope_flying = services
        .actor(slot)?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_22c
        != 0;
    if rope_flying || matches!(rope_mode, 0x70 | 0x78) {
        let handled =
            tx.visit_rope_families(services, blasts, "rope synchronous actor visit", |ctx| {
                let mode = ctx
                    .services
                    .actor(slot)
                    .string_err()?
                    .words()
                    .body
                    .contact
                    .landing
                    .entry
                    .word_8c;
                if !matches!(mode, 0x70 | 0x78) {
                    return Ok(false);
                }
                ctx.services
                    .with_actor(slot, |actor, _| {
                        complete_mobility_and_clear(slot, actor, actor_terrain, mobility_fast_fall)
                    })
                    .string_err()?;
                ninja_rope::normal_hang_control(ctx, slot)?;
                ninja_rope::normal_principal(ctx, slot)?;
                finish_observed(tx, ctx.services, slot, actor_terrain).string_err()?;
                Ok(true)
            })?;
        if handled {
            return Ok(true);
        }
    }
    if tx.mobility_installed {
        let mode = services
            .actor(slot)?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c;
        let settings =
            mobility_tools::running_settings(&tx.controls.borrow(), configuration, slot, mode);
        if let Some(settings) = settings {
            let mut entities = tx.entities.borrow_mut();
            let entities = &mut *entities;
            let mut attached_rules = tx.environment_rules.borrow_mut();
            let mut attached_controller = tx.environment_controller.borrow_mut();
            let mut attached_activity = tx.registry_activity.borrow_mut();
            let mut attached_marker = tx.focus_marker.borrow_mut();
            let mut ctx = mobility_tools::NormalMobilityContext {
                services,
                resources,
                configuration,
                controls: &mut tx.controls.borrow_mut(),
                turn: &mut tx.turn.borrow_mut(),
                changes: blasts,
                journal: &mut tx.journal.borrow_mut(),
                actor_slot: slot,
                settings,
                projectiles: &mut entities.projectiles,
                projectile_sequence: &mut entities.sequence,
                graves: &mut entities.graves,
                launches: &mut tx.launches.borrow_mut(),
                foreign: Some(mobility_tools::MobilityForeign {
                    fire: &mut tx.fire_state.borrow_mut(),
                    focus: &mut tx.strike_focus.borrow_mut(),
                    busy: &mut tx.carrier_busy.borrow_mut(),
                    kamikaze_started: &mut tx.kamikaze_started.borrow_mut(),
                    environment: Some(mobility_tools::AttachedToolEnvironment {
                        rules: &mut attached_rules,
                        controller: &mut attached_controller,
                        action_pending: &mut attached_activity.pending_278,
                        marker: &mut attached_marker,
                    }),
                }),
            };
            let result = (|| -> Result<bool, String> {
                if mobility_fast_fall {
                    mobility_tools::normal_parachute_fast_fall(&mut ctx, slot)?;
                }
                let edge = ctx
                    .services
                    .with_actor(slot, |actor, _| {
                        actor
                            .complete_mobility_prefix(actor_terrain, mobility_fast_fall)
                            .map_err(|error| MovementSessionError::Actor { slot, error })
                    })
                    .string_err()?;
                if edge {
                    mobility_tools::normal_bungee_edge(&mut ctx, slot)?;
                    ctx.services
                        .with_actor(slot, |actor, _| {
                            actor.clear_mobility_inputs();
                            Ok(())
                        })
                        .string_err()?;
                }
                let mode = ctx
                    .services
                    .actor(slot)
                    .string_err()?
                    .words()
                    .body
                    .contact
                    .landing
                    .entry
                    .word_8c;
                if mode == 0x79 {
                    mobility_tools::normal_hang_control(&mut ctx, slot)?;
                }
                if mode == 0x7a {
                    mobility_tools::normal_parachute_control(&mut ctx, slot)?;
                }
                let outcome = mobility_tools::normal_actor_control(&mut ctx, slot)?;
                tx.record_shot_finished(outcome.finished);
                if outcome.handled {
                    if outcome.continues_suffix {
                        finish_observed(tx, ctx.services, slot, actor_terrain).string_err()?;
                    }
                    return Ok(true);
                }
                Ok(false)
            })();
            if tx.map_action(result, "mobility synchronous actor visit")? {
                return Ok(true);
            }
        } else {
            //422160 is a proved no-op for any other selected descriptor.
            services.with_actor(slot, |actor, _| {
                complete_mobility_and_clear(slot, actor, actor_terrain, mobility_fast_fall)
            })?;
        }
        let selected = tx.controls.borrow().selected_weapons[slot];
        if !has_dedicated_principal(configuration.weapons[selected]) {
            services.with_actor(slot, |actor, random| {
                run_default_actor_control(tx, slot, actor, actor_terrain, random)
            })?;
        }
    }
    let weapon = tx.controls.borrow().selected_weapons[slot];
    if super::super::super::super::controls::inventory::utility_action::UtilityAction::from_physical(
        configuration.weapons[weapon].id.value(),
    )
    .is_some()
    {
        let mut finished = false;
        tx.with_utility(services, slot, actor_collision, &mut finished, |ctx| {
            ctx.control()
        })
        .map_err(|e| tx.fail(e, "utility synchronous actor principal"))?;
        tx.record_shot_finished(finished);
        finish_observed(tx, services, slot, actor_terrain)?;
        return Ok(true);
    }
    if configuration.weapons[weapon].id.value() == 47 {
        let mut rules = tx.environment_rules.borrow_mut();
        let mut controller = tx.environment_controller.borrow_mut();
        let mut finished = false;
        let mut receiver = environment_rules::NormalNuclearContext {
            settings: configuration.nuclear,
            configuration,
            resources,
            controls: &mut tx.controls.borrow_mut(),
            turn: &mut tx.turn.borrow_mut(),
            rules: &mut rules,
            controller: &mut controller,
            action_pending: &mut tx.registry_activity.borrow_mut().pending_278,
            marker: &mut tx.focus_marker.borrow_mut(),
            journal: &mut tx.journal.borrow_mut(),
            finished: &mut finished,
        };
        special_weapons::NormalNuclearActor {
            services,
            receiver: &mut receiver,
            slot,
        }
        .control()
        .map_err(|e| tx.fail(e, "Nuclear normal principal"))?;
        tx.record_shot_finished(finished);
        finish_observed(tx, services, slot, actor_terrain)?;
    }
    if let Some(profile) = configuration.weapons[weapon].firearm {
        let aim = tx.controls.borrow().shooting[slot].aim;
        let terrain = LazyStagedTerrain::from_changes(resources, blasts)
            .map_err(|_| MovementSessionError::Bounds("firearm current terrain"))?;
        let mut entities = tx.entities.borrow_mut();
        let entities = &mut *entities;
        let finished = (firearm_world::World {
            services,
            resources,
            configuration,
            graves: &mut entities.graves,
            effects: fire_host::CommonEffects {
                sequence: &mut entities.sequence,
                state: &mut tx.fire_state.borrow_mut(),
            },
            controls: &mut tx.controls.borrow_mut(),
            turn: &mut tx.turn.borrow_mut(),
            terrain,
            journal: &mut tx.journal.borrow_mut(),
            blasts,
            projectiles: &mut entities.projectiles,
        })
        .control(slot, profile, aim)
        .map_err(|e| tx.fail(e, "firearm synchronous actor visit"))?;
        tx.record_shot_finished(finished);
    }
    if configuration.weapons[weapon]
        .placed
        .is_some_and(|settings| {
            settings.family != w2_sim::placed_explosives::PlacedFamily::HolyGrenade
        })
    {
        let mut entities = tx.entities.borrow_mut();
        let entities = &mut *entities;
        let mut ctx = placed_actor::NormalPlacedActorContext {
            services,
            resources,
            configuration,
            controls: &mut tx.controls.borrow_mut(),
            turn: &mut tx.turn.borrow_mut(),
            projectiles: &mut entities.projectiles,
            sequence: &mut entities.sequence,
            graves: &mut entities.graves,
            changes: blasts,
            journal: &mut tx.journal.borrow_mut(),
            launches: &mut tx.launches.borrow_mut(),
            slot,
        };
        let before_launches = ctx.launches.len();
        let outcome: placed_explosives::PlacedControlOutcome =
            placed_explosives::normal_actor_control(&mut ctx)
                .map_err(|e| tx.fail(e, "placed actor principal"))?;
        tx.mobility_dispatched
            .borrow_mut()
            .extend(before_launches..ctx.launches.len());
        tx.record_shot_finished(outcome.finished);
        if outcome.continues_suffix && ctx.services.actors()[slot].is_some() {
            finish_actor_suffix(
                tx,
                ctx.services,
                ctx.changes,
                slot,
                "placed suffix terrain",
                "placed suffix rows",
            )?;
        }
    }
    if let Some(settings) = configuration.weapons[weapon].strike {
        let mut entities = tx.entities.borrow_mut();
        let entities = &mut *entities;
        let mut ctx = strike_host::NormalStrikeActorContext {
            resources,
            configuration,
            controls: &mut tx.controls.borrow_mut(),
            turn: &mut tx.turn.borrow_mut(),
            projectiles: &mut entities.projectiles,
            sequence: &mut entities.sequence,
            graves: &mut entities.graves,
            changes: blasts,
            journal: &mut tx.journal.borrow_mut(),
            fire: &mut tx.fire_state.borrow_mut(),
            launches: &mut tx.launches.borrow_mut(),
            focus: &mut tx.strike_focus.borrow_mut(),
            busy: &mut tx.carrier_busy.borrow_mut(),
            roster_guard: 0,
        };
        let outcome = air_strikes::NormalStrikeActor {
            settings,
            services,
            receiver: &mut ctx,
            slot,
        }
        .control()
        .map_err(|e| tx.fail(e, "strike actor principal"))?;
        tx.record_shot_finished(outcome.finished);
        if outcome.continues_suffix && services.actors()[slot].is_some() {
            finish_actor_suffix(
                tx,
                services,
                ctx.changes,
                slot,
                "strike suffix terrain",
                "strike suffix rows",
            )?;
        }
    }
    if configuration.weapons[weapon].animal.is_some() {
        let mut entities = tx.entities.borrow_mut();
        let entities = &mut *entities;
        let mut controls = tx.controls.borrow_mut();
        let mut turn = tx.turn.borrow_mut();
        let mut journal = tx.journal.borrow_mut();
        let mut ctx = animal_actor::NormalAnimalActorContext {
            services,
            resources,
            configuration,
            controls: &mut controls,
            turn: &mut turn,
            projectiles: &mut entities.projectiles,
            sequence: &mut entities.sequence,
            graves: &mut entities.graves,
            changes: blasts,
            journal: &mut journal,
            launches: &mut tx.launches.borrow_mut(),
            slot,
        };
        let outcome = animals::normal_actor_control(&mut ctx)
            .map_err(|e| tx.fail(e, "animal actor principal"))?;
        tx.record_shot_finished(outcome.finished);
        if outcome.continues_suffix && ctx.services.actors()[slot].is_some() {
            finish_actor_suffix(
                tx,
                ctx.services,
                ctx.changes,
                slot,
                "animal suffix terrain",
                "animal suffix rows",
            )?;
            let herd_finished = !rope_herd_visited
                && animals::normal_actor_after_suffix(&mut ctx)
                    .map_err(|e| tx.fail(e, "animal herd suffix"))?;
            tx.record_shot_finished(herd_finished);
        }
    }
    if let Some(prepared) = configuration.weapons[weapon].terrain_tool {
        let mut entities = tx.entities.borrow_mut();
        let entities = &mut *entities;
        let mut control = tx.controls.borrow_mut();
        let mut action = control.terrain_tools[slot];
        let mut tool_turn = tx.turn.borrow_mut();
        let mut tool_journal = tx.journal.borrow_mut();
        let mut tool_kamikaze = tx.kamikaze_started.borrow_mut();
        let mut tool_fire_state = tx.fire_state.borrow_mut();
        let mut ctx = melee_host::NormalMeleeContext {
            services,
            resources,
            configuration,
            controls: &mut control,
            turn: &mut tool_turn,
            projectiles: &mut entities.projectiles,
            graves: &mut entities.graves,
            changes: blasts,
            journal: &mut tool_journal,
            effects: fire_host::CommonEffects {
                sequence: &mut entities.sequence,
                state: &mut tool_fire_state,
            },
            kamikaze_started: &mut tool_kamikaze,
            task_source: None,
        };
        let outcome = terrain_tools::normal_actor_control(&mut ctx, slot, prepared, &mut action)
            .map_err(|e| tx.fail(e, "terrain-tool actor principal"))?;
        ctx.controls.terrain_tools[slot] = action;
        tx.record_shot_finished(outcome.finished);
        if outcome.continues_suffix && ctx.services.actors()[slot].is_some() {
            finish_actor_suffix(
                tx,
                ctx.services,
                ctx.changes,
                slot,
                "tool suffix terrain",
                "tool suffix rows",
            )?;
        }
    }
    if configuration.weapons[weapon].melee.is_some() {
        let mut entities = tx.entities.borrow_mut();
        let entities = &mut *entities;
        let outcome = melee::normal_actor_control(
            &mut melee_host::NormalMeleeContext {
                services,
                resources,
                configuration,
                controls: &mut tx.controls.borrow_mut(),
                turn: &mut tx.turn.borrow_mut(),
                projectiles: &mut entities.projectiles,
                graves: &mut entities.graves,
                changes: blasts,
                journal: &mut tx.journal.borrow_mut(),
                kamikaze_started: &mut tx.kamikaze_started.borrow_mut(),
                effects: fire_host::CommonEffects {
                    sequence: &mut entities.sequence,
                    state: &mut tx.fire_state.borrow_mut(),
                },
                task_source: None,
            },
            slot,
        )
        .map_err(|e| tx.fail(e, "melee synchronous actor visit"))?;
        tx.record_shot_finished(outcome.finished);
        if outcome.continues_suffix && services.actors()[slot].is_some() {
            finish_actor_suffix(
                tx,
                services,
                blasts,
                slot,
                "melee suffix terrain",
                "melee suffix terrain rows",
            )?;
        }
    }
    Ok(true)
}
