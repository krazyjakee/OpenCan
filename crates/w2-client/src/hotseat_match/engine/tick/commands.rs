//! Command queue admission and dispatch inside the accepted movement tick.

mod weapons;

use super::super::terrain_changes::LazyStagedTerrain;
use super::super::{
    MatchAction, MatchCommand, ai, animal_host, camera_regions, common_registry, fire_host,
    inventory_actions, mobility_tools, ninja_rope, physical_slot, placed_actor, placed_explosives,
    selection_pause, terrain_changes,
};
use super::{TickEntities, TickTransaction, queue_activation_status};
use std::cell::RefCell;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::{MovementMatchServices, MovementSessionError, MovementTerrain};

#[allow(clippy::too_many_arguments)]
pub(super) fn process_commands<'world>(
    tx: &TickTransaction<'world>,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    terrain: MovementTerrain<'_>,
    commands: &[MatchCommand],
    generated_count: usize,
    entities: &mut TickEntities,
    changes: &mut terrain_changes::TerrainChanges,
    marker: &mut [u32; 5],
    contacts_view: &mut animal_host::StagedContacts<'world>,
    physical_stage: &RefCell<LazyStagedTerrain>,
) -> Result<(), MovementSessionError> {
    let configuration = tx.configuration;
    let resources = tx.resources;

    for (command_index, command) in commands.iter().enumerate() {
        //Modern pointer aim is an ordinary Aim here. Only the two
        //422 lock points see it, and they leave the next worm open.
        let lock_command = *command;
        let command = &MatchCommand {
            action: command.action.pointer_as_aim(),
            ..*command
        };
        let cpu_input = command_index < generated_count;
        let actor = *services.actor(command.actor_slot)?;
        let owner = actor.words().body.contact.landing.entry.word_134;
        let owner_admitted = tx.turn.borrow().active.map(physical_slot) == Some(command.actor_slot)
            && actor.health().is_some_and(|health| health.current > 0);
        if owner_admitted
            && matches!(
                tx.turn.borrow().phase,
                w2_sim::hotseat_match::TurnPhase::Active
                    | w2_sim::hotseat_match::TurnPhase::Retreat
            )
        {
            let selection_delivery = match command.action {
                MatchAction::SelectWeapon(_) => true,
                MatchAction::CycleWeapon => {
                    let selected = tx.controls.borrow();
                    let current = selected
                        .selected_profile(command.actor_slot)
                        .and_then(|index| configuration.weapons.get(index))
                        .map(|weapon| weapon.id);
                    selected
                        .weapon_menu(configuration, command.actor_slot / 8)
                        .ok()
                        .is_some_and(|menu| menu.next(current).is_some())
                }
                _ => false,
            };
            if selection_delivery {
                tx.journal.borrow_mut().camera_quiet_reset = true;
                //407e67: every team412 selection clears that team's 9c latch.
                if let Some(team) = (owner as usize).checked_sub(1).filter(|&team| team < 6) {
                    tx.controls.borrow_mut().homing_announced_9c[team] = 0;
                }
            }
        }
        if owner_admitted
            && command.action == MatchAction::BeginCharge
            && tx.controls.borrow().inventory_active_worms[command.actor_slot / 8] != 0
        {
            tx.cpu.borrow_mut().begin_fire(command.actor_slot);
        }
        if owner_admitted {
            let input_260 = tx.controls.borrow().animal_actor[command.actor_slot].input_260;
            let controlled = actor.words().control.word_13c;
            let prefix = match command.action {
                MatchAction::Movement(tag) => {
                    matches!(tag, 0x3ff | 0x400 | 0x403..=0x408)
                        || (matches!(tag, 0x401 | 0x402) && input_260 != 0)
                        || (matches!(tag, 0x40e..=0x411) && controlled != 0)
                }
                MatchAction::Aim { up, down } => (up || down) && input_260 != 0,
                MatchAction::BeginCharge | MatchAction::ReleaseFire => true,
                MatchAction::CycleFuse
                | MatchAction::SetFuse(_)
                | MatchAction::SetQuantity(_)
                | MatchAction::SetBounce(_)
                | MatchAction::SelectWeapon(_) => controlled != 0,
                MatchAction::CycleWeapon => {
                    let controls = tx.controls.borrow();
                    let current = controls
                        .selected_profile(command.actor_slot)
                        .map(|index| {
                            configuration
                                .weapons
                                .get(index)
                                .map(|weapon| weapon.id)
                                .ok_or(MovementSessionError::Bounds(
                                    "current match weapon selection",
                                ))
                        })
                        .transpose()?;
                    controlled != 0
                        && controls
                            .weapon_menu(configuration, command.actor_slot / 8)?
                            .next(current)
                            .is_some()
                }
                _ => false,
            };
            if prefix {
                tx.controls.borrow_mut().actor_draw[command.actor_slot].input_prefix();
                tx.journal
                    .borrow_mut()
                    .promote_entity(common_registry::RegistryEntity::Actor {
                        slot: command.actor_slot as u8,
                    })
                    .map_err(|_| MovementSessionError::Bounds("actor input prefix rank"))?;
            }
        }
        if owner_admitted
            && matches!(
                tx.turn.borrow().phase,
                w2_sim::hotseat_match::TurnPhase::Active
                    | w2_sim::hotseat_match::TurnPhase::Retreat
            )
        {
            let input_260 = tx.controls.borrow().animal_actor[command.actor_slot].input_260;
            let delivered = match command.action {
                MatchAction::Movement(tag) => camera_regions::actor::input_admitted(tag, input_260),
                MatchAction::Aim { up, down } => (up || down) && input_260 != 0,
                _ => false,
            };
            if delivered {
                camera_regions::observe_actor(
                    &mut tx.registry_activity.borrow_mut(),
                    configuration,
                    command.actor_slot,
                    &actor,
                    tx.camera_bounds,
                );
            }
        }
        if command.action == MatchAction::CycleWorm {
            if !owner_admitted {
                continue;
            }
            let selection_mode = tx.environment_controller.borrow().selection_mode;
            let candidate = if cpu_input {
                ai::cycle_candidate(
                    &tx.controls.borrow(),
                    &tx.turn.borrow(),
                    services,
                    configuration,
                )?
            } else {
                tx.controls.borrow().manual_worm_candidate(
                    &tx.turn.borrow(),
                    services,
                    configuration.roster.counts,
                    selection_mode,
                )?
            };
            if let Some(next) = candidate {
                tx.journal.borrow_mut().camera_quiet_reset = true;
                //439c80/41e reads the selected physical actor's
                //virtual5c into controller534/538 before forwarding.
                tx.journal.borrow_mut().controller_position =
                    Some(services.actor(next)?.words().body.contact.landing.position);
                //Matching team41e clears A8 BEFORE407500,
                //including a valid unchanged physical worm.
                selection_pause::clear_team(
                    &mut tx.turn.borrow_mut(),
                    &mut tx.journal.borrow_mut(),
                    command.actor_slot,
                )?;
            }
            if let Some(next) = candidate
                && next != command.actor_slot
            {
                {
                    let mut finished = false;
                    let stage_ref = physical_stage.borrow();
                    tx.with_utility(
                        services,
                        command.actor_slot,
                        stage_ref.collision(resources),
                        &mut finished,
                        |ctx| ctx.release_actor_416(),
                    )
                    .map_err(|e| tx.fail(e, "manual selection actor416"))?;
                }
                let mut selection_controls = tx.controls.borrow_mut();
                let mut selection_turn = tx.turn.borrow_mut();
                let mut selection_journal = tx.journal.borrow_mut();
                let selected = if cpu_input {
                    selection_turn.select_cpu_worm((next % 8 + 1) as u8)
                } else {
                    selection_turn.select_active_worm((next % 8 + 1) as u8)
                };
                if !selected {
                    return Err(MovementSessionError::Bounds("manual selection active team"));
                }
                tx.actor_switches.borrow_mut().push((
                    selection_journal.health_requests.len(),
                    [(next / 8 + 1) as u32, (next % 8 + 1) as u32],
                ));
                *tx.manual_activation.borrow_mut() = Some(
                    super::super::super::controls::inventory::activation::actor_413(
                        &mut selection_controls,
                        services,
                        next,
                        marker,
                        tx.active_elapsed_ms,
                        |controls, notice| {
                            queue_activation_status(
                                &mut tx.root_hud.borrow_mut(),
                                resources,
                                configuration,
                                controls,
                                next,
                                notice,
                                &mut tx.actor_statuses.borrow_mut(),
                            )
                        },
                    )?,
                );
                //40765d..40766f calls45c000 with literal cue0x52/kind8,
                //pitch/volume10000 and trailing0. This is the raw common cue
                //queue, not the typed weapon effect API (kinds1/3/5 only).
                selection_journal.retain_fire_effect(
                    next,
                    (next / 8 + 1) as u32,
                    [0x52, 8, 0x10000, 0x10000, 0],
                )?;
                selection_controls.restore_inventory_selection(
                    next,
                    &mut selection_turn,
                    services,
                    terrain,
                    resources,
                    configuration,
                )?;
                if selection_controls.selection_present[next] {
                    selection_controls.homing_announced_9c[next / 8] = 0;
                }
                selection_journal.flush(services)?;
            }
            continue;
        }
        if tx.controls.borrow_mut().record_manual_selection_input(
            &tx.turn.borrow(),
            command.actor_slot,
            &actor,
            lock_command.action,
        ) {
            selection_pause::input_422(
                &mut tx.turn.borrow_mut(),
                &mut tx.journal.borrow_mut(),
                command.actor_slot,
            )?;
            //The actual controller422 receiver also calls427d00.
            //Keep its once-only hold in this SAME staged root;
            //menu visibility and rejected input never synthesize it.
            tx.root_hud.borrow_mut().record_422();
        }
        //40a stores the actual team's persistent415df0 flag,
        //then439210 uses the SAME existing owner-release path.
        //Keep the recorded Surrender command distinct; only its
        //internal release goes through already-owned Skip logic.
        let surrender_release;
        let mut surrender_reply = false;
        //439f1d: an owned409 queues Coward only when4b8 is zero.
        let skip_reply =
            command.action == MatchAction::Skip && owner_admitted && !tx.turn.borrow().attacked;
        let command = if command.action == MatchAction::Surrender {
            if !owner_admitted
                || !matches!(
                    tx.turn.borrow().phase,
                    w2_sim::hotseat_match::TurnPhase::Active
                        | w2_sim::hotseat_match::TurnPhase::Retreat
                )
            {
                continue;
            }
            surrender_reply = tx.controls.borrow().surrendered[command.actor_slot / 8] == 0;
            super::super::super::controls::inventory::utility::surrender(
                &mut tx.controls.borrow_mut().surrendered,
                owner,
            )?;
            surrender_release = MatchCommand {
                action: MatchAction::Skip,
                ..*command
            };
            &surrender_release
        } else {
            command
        };
        //The ordinary Skip/40a release sends actual416 before
        //the existing family/generic cleanup. Physical45/46 keep
        //their dedicated release_owner receiver and controller exit.
        let selected_utility = tx
            .controls
            .borrow()
            .selected_profile(command.actor_slot)
            .is_some_and(|index| {
                super::super::super::controls::inventory::utility_action::UtilityAction::from_physical(
                    configuration.weapons[index].id.value(),
                )
                .is_some()
            });
        //Physical45 reaches the same reply through its409 team event.
        let skip_team = tx.turn.borrow().active.map(|(team, _)| u32::from(team));
        if skip_reply
            && !selected_utility
            && let Some(team) = skip_team
        {
            tx.journal
                .borrow_mut()
                .retain_controller_reply(
                    services,
                    team,
                    9,
                    &configuration.roster.counts[..configuration.teams.len()],
                )
                .map_err(|e| tx.fail(e, "normal Skip reply"))?;
        }
        if command.action == MatchAction::Skip
            && owner_admitted
            && !selected_utility
            && inventory_actions::retained_owner_slot(&tx.controls.borrow(), &tx.turn.borrow())
                == Some(command.actor_slot)
        {
            let mut finished = false;
            let stage_ref = physical_stage.borrow();
            tx.with_utility(
                services,
                command.actor_slot,
                stage_ref.collision(resources),
                &mut finished,
                |ctx| ctx.release_team_416(),
            )
            .map_err(|e| tx.fail(e, "ordinary Skip actor416"))?;
            tx.record_shot_finished(finished);
        }
        if surrender_reply {
            tx.journal
                .borrow_mut()
                .retain_surrender_reply(
                    services,
                    owner,
                    &configuration.roster.counts[..configuration.teams.len()],
                )
                .map_err(|e| tx.fail(e, "normal Surrender reply"))?;
        }
        let mut handled = false;
        if owner_admitted {
            let mut visits: Vec<_> = entities
                .projectiles
                .iter()
                .enumerate()
                .filter_map(|(slot, entry)| {
                    entry
                        .filter(|entry| {
                            entry.animal.is_some()
                                && entry.packet[0] == owner
                                && !entry.body.removed
                        })
                        .map(|entry| (entry.order, slot))
                })
                .collect();
            visits.sort_unstable();
            for (_, slot) in visits {
                let mut active = entities.projectiles[slot].expect("live animal input receiver");
                let mut state = active.animal.take().expect("animal state");
                let profile = configuration.weapons[active.weapon]
                    .animal
                    .expect("checked profile");
                handled |= animal_host::route_input(
                    &mut animal_host::NormalAnimalContext {
                        scene_tasks: &mut tx.scene_tasks.borrow_mut(),
                        configuration,
                        effects: fire_host::CommonEffects {
                            sequence: &mut entities.sequence,
                            state: &mut tx.fire_state.borrow_mut(),
                        },
                        services,
                        resources,
                        controls: &mut tx.controls.borrow_mut(),
                        turn: &mut tx.turn.borrow_mut(),
                        projectiles: &mut entities.projectiles,
                        graves: &mut entities.graves,
                        changes,
                        journal: &mut tx.journal.borrow_mut(),
                        marker,
                        body: &mut active.body,
                        contacts: contacts_view,
                        packet: active.packet,
                        order: active.order,
                        registry_slot: slot,
                        loop_cue: &mut active.animal_loop,
                    },
                    command.action,
                    &mut state,
                    &mut active.remote,
                    owner,
                    profile,
                )
                .map_err(|e| tx.fail(e, "animal owner input"))?;
                active.animal = Some(state);
                entities.projectiles[slot] = Some(active);
            }
        }
        if handled {
            continue;
        }
        if tx.controls.borrow().selection_present[command.actor_slot] {
            let mode = actor.words().body.contact.landing.entry.word_8c;
            let selected = tx.controls.borrow().selected_weapons[command.actor_slot];
            if command.action == MatchAction::BeginCharge
                && configuration.weapons[selected]
                    .placed
                    .is_some_and(|settings| {
                        matches!(
                            settings.family,
                            w2_sim::placed_explosives::PlacedFamily::Dynamite
                                | w2_sim::placed_explosives::PlacedFamily::DeployableMine
                                | w2_sim::placed_explosives::PlacedFamily::HolyGrenade
                                | w2_sim::placed_explosives::PlacedFamily::MingVase
                        )
                    })
                && matches!(
                    actor.words().body.contact.landing.entry.word_8c,
                    0x78..=0x7a
                )
            {
                if owner_admitted
                    && tx.turn.borrow().phase == w2_sim::hotseat_match::TurnPhase::Active
                    && tx.controls.borrow().ammunition[selected][command.actor_slot / 8] != 0
                {
                    let before = tx.journal.borrow().requests.len();
                    let before_launches = tx.launches.borrow().len();
                    placed_explosives::normal_attached_placed_fire(
                        &mut placed_actor::NormalPlacedActorContext {
                            services,
                            resources,
                            configuration,
                            controls: &mut tx.controls.borrow_mut(),
                            turn: &mut tx.turn.borrow_mut(),
                            projectiles: &mut entities.projectiles,
                            sequence: &mut entities.sequence,
                            graves: &mut entities.graves,
                            changes,
                            journal: &mut tx.journal.borrow_mut(),
                            launches: &mut tx.launches.borrow_mut(),
                            slot: command.actor_slot,
                        },
                    )
                    .map_err(|e| tx.fail(e, "placed attached input"))?;
                    tx.mobility_dispatched
                        .borrow_mut()
                        .extend(before_launches..tx.launches.borrow().len());
                    tx.record_shot_finished(tx.journal.borrow().requests[before..].iter().any(
                        |(slot, request)| *slot == command.actor_slot && request.tag == 0x425,
                    ));
                    physical_stage
                        .borrow_mut()
                        .refresh_from(resources, changes)
                        .map_err(|_| {
                            MovementSessionError::Bounds("placed attached current terrain")
                        })?;
                }
                continue;
            }
            if owner_admitted
                && (matches!(mode, 0x72 | 0x78)
                    || configuration.weapons
                        [tx.controls.borrow().selected_weapons[command.actor_slot]]
                        .rope
                        .is_some())
            {
                let before = tx.launches.borrow().len();
                let result = tx.with_rope_families(
                    entities,
                    changes,
                    marker,
                    "rope normal input",
                    |families, controls, journal| {
                        families.input(
                            services,
                            controls,
                            journal,
                            command.actor_slot,
                            command.action,
                        )
                    },
                )?;
                if result.handled {
                    tx.mobility_dispatched
                        .borrow_mut()
                        .extend(before..tx.launches.borrow().len());
                    tx.record_shot_finished(result.finished);
                    continue;
                }
            }
            let mobility_settings = mobility_tools::running_settings(
                &tx.controls.borrow(),
                configuration,
                command.actor_slot,
                mode,
            );
            if owner_admitted && let Some(settings) = mobility_settings {
                let mut attached_rules = tx.environment_rules.borrow_mut();
                let mut attached_controller = tx.environment_controller.borrow_mut();
                let mut attached_activity = tx.registry_activity.borrow_mut();
                let mut ctx = mobility_tools::NormalMobilityContext {
                    services,
                    resources,
                    configuration,
                    controls: &mut tx.controls.borrow_mut(),
                    turn: &mut tx.turn.borrow_mut(),
                    changes,
                    journal: &mut tx.journal.borrow_mut(),
                    actor_slot: command.actor_slot,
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
                            marker,
                        }),
                    }),
                };
                let before = ctx.launches.len();
                let before_requests = ctx.journal.requests.len();
                if mobility_tools::route_input(&mut ctx, command.actor_slot, command.action)
                    .map_err(|e| tx.fail(e, "mobility normal input"))?
                {
                    tx.mobility_dispatched
                        .borrow_mut()
                        .extend(before..ctx.launches.len());
                    //Cached42cde0 descriptor54 is zero for30/31;
                    //their425 spends stock without ending the turn.
                    //Supported foreign attached factories retain
                    //their existing425 completion/retreat owner.
                    tx.record_shot_finished(ctx.journal.requests[before_requests..].iter().any(
                        |(slot, request)| {
                            *slot == command.actor_slot
                                && request.tag == 0x425
                                && !matches!(request.words[2], 30 | 31)
                        },
                    ));
                    continue;
                }
            }
            if weapons::dispatch_selected_weapon(
                tx,
                services,
                command,
                &actor,
                owner_admitted,
                entities,
                changes,
                marker,
                physical_stage,
            )? {
                continue;
            }
        }
        //Keep the existing checked collision-view admission before
        //either receiver, including the read-only CPU target path.
        let command_collision = physical_stage.borrow();
        let command_terrain = MovementTerrain::new(
            w2_sim::terrain::MonoMask::new(
                resources.terrain.mask().layout(),
                command_collision.collision(resources),
            )
            .map_err(|_| MovementSessionError::Bounds("command current collision"))?,
            resources.worm.mask(),
            resources.worm.offset.0,
            resources.worm.offset.1,
        );
        let entry_kind = if cpu_input {
            super::super::super::controls::inventory::selection::SelectionEntry::Cpu
        } else {
            super::super::super::controls::inventory::selection::SelectionEntry::Human
        };
        let cpu_target_stored = if let MatchAction::CpuTarget(packet) = command.action {
            let current = *services.actor(command.actor_slot)?;
            tx.controls.borrow_mut().apply_cpu_target_from(
                &mut tx.turn.borrow_mut(),
                command.actor_slot,
                &current,
                packet,
                entry_kind,
            )?
        } else {
            let status = tx.controls.borrow_mut().apply_status_from(
                (lock_command, entry_kind),
                &mut tx.turn.borrow_mut(),
                services,
                command_terrain,
                resources,
                configuration,
            )?;
            if let Some(status) = status {
                tx.root_hud.borrow_mut().actor_status_42d(
                    (command.actor_slot / 8 + 1) as u32,
                    status,
                    resources.root_captions.status_flush(),
                );
                tx.actor_statuses
                    .borrow_mut()
                    .push((command.actor_slot / 8, status));
            }
            false
        };
        drop(command_collision);
        if cpu_target_stored {
            let current = services.actor(command.actor_slot)?;
            camera_regions::observe_actor(
                &mut tx.registry_activity.borrow_mut(),
                configuration,
                command.actor_slot,
                current,
                tx.camera_bounds,
            );
        }
        if let MatchAction::SetTarget(target) = command.action {
            let current = services.actor(command.actor_slot)?;
            if owner_admitted
                && tx.controls.borrow().selection_present[command.actor_slot]
                && tx.controls.borrow().targets[command.actor_slot] == Some(target)
                && camera_regions::actor::target_admitted(
                    current.words().control.word_13c,
                    current.words().body.contact.landing.entry.word_2a0,
                    current.words().body.contact.landing.entry.word_138,
                    (command.actor_slot % 8 + 1) as u32,
                )
            {
                camera_regions::observe_actor(
                    &mut tx.registry_activity.borrow_mut(),
                    configuration,
                    command.actor_slot,
                    current,
                    tx.camera_bounds,
                );
            }
        }
        if owner_admitted
            && tx.mobility_installed
            && tx.controls.borrow().selection_present[command.actor_slot]
            && matches!(
                command.action,
                MatchAction::SelectWeapon(_) | MatchAction::CycleWeapon
            )
        {
            let mut selected_controls = tx.controls.borrow_mut();
            let index = selected_controls.selected_weapons[command.actor_slot];
            if configuration.weapons[index].terrain_tool.is_none()
                && configuration.weapons[index].id.value() != 47
            {
                selected_controls.animal_actor[command.actor_slot].selected_168 =
                    if selected_controls.ammunition[index][command.actor_slot / 8] != 0 {
                        configuration.weapons[index].id.value()
                    } else {
                        0
                    };
            }
            let rope = configuration.weapons[index].rope.is_some();
            drop(selected_controls);
            if rope
                && services
                    .actor(command.actor_slot)?
                    .words()
                    .body
                    .contact
                    .landing
                    .entry
                    .word_8c
                    == 0x67
            {
                tx.with_rope_families(
                    entities,
                    changes,
                    marker,
                    "rope selected aim provider",
                    |families, controls, journal| {
                        families.visit(services, controls, journal, |ctx| {
                            let aim = ctx.controls.shooting[command.actor_slot].aim;
                            let physical = ctx.configuration.weapons[index].id.value();
                            ninja_rope::normal_aim(ctx, command.actor_slot, 0x67, aim, physical)
                                .map(|_| ())
                        })
                    },
                )?;
            }
        }
    }
    Ok(())
}
