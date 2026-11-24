//! Next-turn worm selection, team/actor 413 activation, inventory restoration, and wind roll.

use super::super::{environment_rules, physical_slot, selection_pause};
use super::{TickTransaction, queue_activation_status};
use crate::StringErr;
use w2_sim::hotseat_match::{MATCH_WORMS, TurnEffect};
use w2_sim::worm_movement::{MovementSessionError, MovementTerrain, PreparedMovementSession};

pub(super) fn begin_turn(
    movement: &mut PreparedMovementSession<MATCH_WORMS>,
    tx: &mut TickTransaction<'_>,
    terrain: MovementTerrain<'_>,
    team: u8,
    sequential_worm: u8,
) -> Result<TurnEffect, String> {
    let configuration = tx.configuration;
    let resources = tx.resources;
    tx.common_audio.begin_turn();
    let worm = if tx.environment_controller.get_mut().selection_mode == 1 {
        let count = configuration.roster.counts[usize::from(team - 1)];
        let mut observations = [None; 8];
        for physical in 1..=count {
            let slot = physical_slot((team, physical));
            //Destroyed physical holes have zero health in the same
            //roster. Their initial words and counters remain retained.
            let health = movement.actors()[slot]
                .as_ref()
                .and_then(|actor| actor.health())
                .map_or(0, |health| health.current);
            let [initial_health, same_team_removed, other_team_removed] = tx
                .round_statistics
                .get_mut()
                .intelligent_words(team, physical)?;
            observations[usize::from(physical - 1)] = Some(
                super::super::super::controls::inventory::intelligent_selection::WormWords {
                    current_health: health,
                    initial_health,
                    same_team_removed,
                    other_team_removed,
                },
            );
        }
        let chosen = movement.transact_match(|services| {
            services.with_random(|random| {
                super::super::super::controls::inventory::intelligent_selection::select_worm(
                    count,
                    |physical| observations[usize::from(physical - 1)],
                    || random.next_u32(w2_sim::random::GameRandomStream::State1138),
                )
                .map_err(|error| {
                    format!(
                        "Intelligent worm selection cannot execute its recovered arithmetic: {error:?}"
                    )
                })
            })
        })?;
        //438faf..438fb9 sends core41c with the actual weighted
        //selection payload after its sole RNG draw, before the real
        //team activation. Core428650 clears quiet before forwarding.
        tx.journal.get_mut().camera_quiet_reset = true;
        chosen
    } else {
        sequential_worm
    };
    if !tx.turn.get_mut().select_active_worm(worm) {
        return Err("The selected worm is outside the active team.".to_owned());
    }
    //438fd0 initializes4d0 from9d25 before team activation. OPT3
    //remains the separate eligible4392a0 minimum on424/425.
    tx.turn.get_mut().retreat_bound_ms = i32::from(configuration.initial_retreat_seconds) * 1000;
    tx.round_statistics
        .get_mut()
        .set_owner([u32::from(team), u32::from(worm)])?;
    let controls = tx.controls.get_mut();
    controls.manual_selection_locked = false;
    //Actual TEAM413 (408509), not an actor-only manual413.
    controls.inventory_team_planning[usize::from(team - 1)] = true;
    tx.clock.show_after = true;
    tx.world.get_mut().registry.drop_due = true;
    tx.sudden_death.begin_next_turn();
    let slot = physical_slot((team, worm));
    super::super::super::controls::inventory::delays::begin_team_activation(
        &mut controls.inventory_team_turns,
        usize::from(team - 1),
    )
    .string_err()?;
    //The same team412 activation clears its WeaponHoming latch (408349).
    controls.homing_announced_9c[usize::from(team - 1)] = 0;
    //One actual413 activation: sharedfocus/modeledresets, the SAME
    //unconditional1138 turntext draw, then14c; before team407d30.
    let focus_marker = tx.focus_marker.get_mut();
    let root_hud = tx.root_hud.get_mut();
    let actor_statuses = tx.actor_statuses.get_mut();
    let elapsed_ms = tx.active_elapsed_ms;
    *tx.manual_activation.get_mut() = Some(
        movement
            .transact_match(|services| {
                super::super::super::controls::inventory::activation::actor_413(
                    controls,
                    services,
                    slot,
                    focus_marker,
                    elapsed_ms,
                    |controls, notice| {
                        queue_activation_status(
                            root_hud,
                            resources,
                            configuration,
                            controls,
                            slot,
                            notice,
                            actor_statuses,
                        )
                    },
                )
            })
            .string_err()?,
    );
    {
        let journal = tx.journal.get_mut();
        let common_audio = &mut tx.common_audio;
        let inventory_unlocks = &mut tx.inventory_unlocks;
        movement
            .transact_match(|services| {
                //438fd0 reads the actually selected actor's virtual5c
                //into534/538 at this start, before the next timer visit.
                let position = services.actor(slot)?.words().body.contact.landing.position;
                journal.controller_position = Some(position);
                common_audio.record_origin(position);
                let unlock =
                    super::super::super::controls::inventory::delays::normal_after_actor_activation(
                        controls,
                        services,
                        usize::from(team - 1),
                        |services, _| {
                            //407d30 resolves team/ordinal7 then45c000 Queued8,
                            //unity frequency/gain and final0. Priority is independent
                            //of the bank lookup; no actor-owned handle is fabricated.
                            journal.flush(services)?;
                            journal.retain_detached(
                                slot,
                                w2_sim::worm_movement::MovementRequest {
                                    tag: 20,
                                    words: [7, 8, 1],
                                },
                            )?;
                            Ok(())
                        },
                    )?;
                if let Some(unlock) = unlock {
                    inventory_unlocks.push((team, unlock));
                }
                Ok::<_, MovementSessionError>(())
            })
            .string_err()?;
    }
    //Team413 calls407420 only after actor413 and407d30. It saves
    //the actual worm's selection and sends the same412 principal;
    //no category/delay filter or independent input loop is added.
    {
        let turn = tx.turn.get_mut();
        movement
            .transact_match(|services| {
                controls.restore_inventory_selection(
                    slot,
                    turn,
                    services,
                    terrain,
                    resources,
                    configuration,
                )
            })
            .string_err()?;
    }
    //TEAM413 alone arms the human pre-action hold, after actor413,
    //407d30 and407420. A manual actor-only413 never revisits this arm.
    let living = movement.actors()[usize::from(team - 1) * 8..usize::from(team) * 8]
        .iter()
        .flatten()
        .filter(|actor| actor.health().is_some_and(|health| health.current != 0))
        .count() as u8;
    tx.cpu
        .get_mut()
        .begin_team(configuration, team, movement.random().state_1138, living)?;
    if !configuration.cpu_team(team) {
        selection_pause::arm_team(
            tx.turn.get_mut(),
            tx.journal.get_mut(),
            slot,
            configuration.pre_action_pause_seconds,
        )
        .string_err()?;
    }
    root_hud.request_bars();
    movement.transact_match(|services| {
        //438fd0 passes the selected actor7d0 output DWORD, not its
        //record address. Calm strength also executes438d30 rejection
        //draws on the same staged1138 before the later water rearm.
        environment_rules::NormalWindEnvironment { services }
            .select_for_actor(slot, configuration.wind_percent)?;
        Ok::<_, String>(())
    })?;
    if tx.sudden_death.round_ms != 0 && tx.sudden_death.round_ms / 1000 < 180 {
        movement.transact_match(|services| {
            root_hud.emit_variant(
                services,
                &resources.root_captions,
                super::super::super::resources::root_captions::CaptionKind::Warning,
                0x17,
                &[],
            )
        })?;
    }
    tx.sudden_death.next_turn_selected();
    controls.rearm_turn_actions(slot, configuration, tx.mobility_installed);
    Ok(TurnEffect::Started { team, worm })
}
