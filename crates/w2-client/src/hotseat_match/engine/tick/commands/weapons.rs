//! Selected weapon-family input dispatch inside the command loop.

use super::super::super::terrain_changes::LazyStagedTerrain;
use super::super::super::{
    MatchAction, MatchCommand, air_strikes, animal_actor, animals, environment_rules, fire_host,
    homing, melee, melee_host, placed_actor, placed_explosives, special_weapons, strike_host,
    terrain_changes, terrain_tools,
};
use super::super::{TickEntities, TickTransaction};
use std::cell::RefCell;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::{MovementMatchServices, MovementSessionError, PreparedControl};

/// Returns `Ok(true)` when the command was consumed by the selected weapon family.
#[allow(clippy::too_many_arguments)]
pub(super) fn dispatch_selected_weapon(
    tx: &TickTransaction<'_>,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    command: &MatchCommand,
    actor: &PreparedControl,
    owner_admitted: bool,
    entities: &mut TickEntities,
    changes: &mut terrain_changes::TerrainChanges,
    marker: &mut [u32; 5],
    physical_stage: &RefCell<LazyStagedTerrain>,
) -> Result<bool, MovementSessionError> {
    let configuration = tx.configuration;
    let resources = tx.resources;
    let mode = actor.words().body.contact.landing.entry.word_8c;
    let TickEntities {
        projectiles,
        sequence,
        graves,
    } = entities;
    let selected = tx.controls.borrow().selected_weapons[command.actor_slot];

    if super::super::super::super::controls::inventory::utility_action::UtilityAction::from_physical(
        configuration.weapons[selected].id.value(),
    )
    .is_some()
        && command.action == MatchAction::Skip
    {
        if owner_admitted {
            let mut finished = false;
            let stage_ref = physical_stage.borrow();
            tx.with_utility(
                services,
                command.actor_slot,
                stage_ref.collision(resources),
                &mut finished,
                |ctx| ctx.release_owner(),
            )
            .map_err(|e| tx.fail(e, "utility owner release"))?;
            tx.record_shot_finished(finished);
        }
        return Ok(true);
    }
    if super::super::super::super::controls::inventory::utility_action::UtilityAction::from_physical(
        configuration.weapons[selected].id.value(),
    )
    .is_some()
        && command.action == MatchAction::BeginCharge
    {
        if owner_admitted
            && tx.turn.borrow().phase == w2_sim::hotseat_match::TurnPhase::Active
            && tx.controls.borrow().ammunition[selected][command.actor_slot / 8] != 0
        {
            let mut finished = false;
            let stage_ref = physical_stage.borrow();
            tx.with_utility(
                services,
                command.actor_slot,
                stage_ref.collision(resources),
                &mut finished,
                |ctx| ctx.begin(),
            )
            .map_err(|e| tx.fail(e, "utility normal Fire"))?;
            tx.record_shot_finished(finished);
        }
        return Ok(true);
    }
    if configuration.weapons[selected].id.value() == 47 {
        if command.action == MatchAction::BeginCharge {
            if owner_admitted
                && tx.turn.borrow().phase == w2_sim::hotseat_match::TurnPhase::Active
                && tx.controls.borrow().ammunition[selected][command.actor_slot / 8] != 0
            {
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
                    marker,
                    journal: &mut tx.journal.borrow_mut(),
                    finished: &mut finished,
                };
                special_weapons::NormalNuclearActor {
                    services,
                    receiver: &mut receiver,
                    slot: command.actor_slot,
                }
                .begin()
                .map_err(|e| tx.fail(e, "Nuclear normal input"))?;
            }
            return Ok(true);
        }
        if mode == 0x73 && command.action != MatchAction::Skip {
            return Ok(true);
        }
    }
    if let Some(prepared) = configuration.weapons[selected].terrain_tool
        && matches!(
            command.action,
            MatchAction::BeginCharge | MatchAction::Aim { .. } | MatchAction::Skip
        )
    {
        let mut control = tx.controls.borrow_mut();
        let mut action = control.terrain_tools[command.actor_slot];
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
            projectiles,
            graves,
            changes,
            journal: &mut tool_journal,
            effects: fire_host::CommonEffects {
                sequence,
                state: &mut tool_fire_state,
            },
            kamikaze_started: &mut tool_kamikaze,
            task_source: None,
        };
        let result = match command.action {
            MatchAction::BeginCharge => {
                terrain_tools::begin_tool(&mut ctx, command.actor_slot, prepared, &mut action)
                    .map(|stopped| tx.record_shot_finished(stopped))
            }
            MatchAction::Aim { up, down } => {
                terrain_tools::aim_tool(&mut ctx, command.actor_slot, prepared, up, down)
            }
            MatchAction::Skip => {
                if owner_admitted {
                    let mode = ctx
                        .services
                        .actor(command.actor_slot)?
                        .words()
                        .body
                        .contact
                        .landing
                        .entry
                        .word_8c;
                    if matches!(mode, 0x67..=0x6b | 0x6e | 0x71) {
                        ctx.enter_mode(command.actor_slot, 0x65)
                            .map_err(|e| tx.fail(e, "tool Skip mode exit"))?;
                    }
                    action.interrupt();
                    ctx.controls.finish_ammunition(command.actor_slot);
                    super::super::super::super::controls::inventory::selection::retain_active_worm(
                        &mut ctx.controls.inventory_active_worms,
                        (command.actor_slot / 8 + 1) as u32,
                        0,
                    )?;
                    ctx.turn.skip();
                }
                Ok(())
            }
            _ => unreachable!("filtered tool command"),
        };
        tx.map_action(result, "terrain-tool normal input")?;
        ctx.controls.terrain_tools[command.actor_slot] = action;
        physical_stage
            .borrow_mut()
            .refresh_from(resources, ctx.changes)
            .map_err(|_| MovementSessionError::Bounds("tool command current terrain"))?;
        return Ok(true);
    }
    if command.action == MatchAction::BeginCharge
        && let Some(settings) = configuration.weapons[selected].strike
    {
        if owner_admitted {
            let mut ctx = strike_host::NormalStrikeActorContext {
                resources,
                configuration,
                controls: &mut tx.controls.borrow_mut(),
                turn: &mut tx.turn.borrow_mut(),
                projectiles,
                sequence,
                graves,
                changes,
                journal: &mut tx.journal.borrow_mut(),
                fire: &mut tx.fire_state.borrow_mut(),
                launches: &mut tx.launches.borrow_mut(),
                focus: &mut tx.strike_focus.borrow_mut(),
                busy: &mut tx.carrier_busy.borrow_mut(),
                roster_guard: u32::from(!super::super::super::ready(actor)),
            };
            air_strikes::NormalStrikeActor {
                settings,
                services,
                receiver: &mut ctx,
                slot: command.actor_slot,
            }
            .begin()
            .map_err(|e| tx.fail(e, "strike class3 input"))?;
            physical_stage
                .borrow_mut()
                .refresh_from(resources, changes)
                .map_err(|_| MovementSessionError::Bounds("strike command current terrain"))?;
        }
        return Ok(true);
    }
    //423490 sends an airborne75..77/7b Fire to422d30, whose kind4
    //subkind4 arm is the immediate4232d0 Kamikaze (#54).
    if command.action == MatchAction::BeginCharge
        && configuration.weapons[selected]
            .melee
            .is_some_and(|profile| profile.id() == w2_sim::melee::MeleeId::Kamikaze)
        && matches!(mode, 0x75..=0x77 | 0x7b)
    {
        if owner_admitted
            && tx.turn.borrow().phase == w2_sim::hotseat_match::TurnPhase::Active
            && tx.controls.borrow().ammunition[selected][command.actor_slot / 8] != 0
        {
            melee::normal_airborne_kamikaze(
                &mut melee_host::NormalMeleeContext {
                    services,
                    resources,
                    configuration,
                    controls: &mut tx.controls.borrow_mut(),
                    turn: &mut tx.turn.borrow_mut(),
                    projectiles,
                    graves,
                    changes,
                    journal: &mut tx.journal.borrow_mut(),
                    effects: fire_host::CommonEffects {
                        sequence,
                        state: &mut tx.fire_state.borrow_mut(),
                    },
                    kamikaze_started: &mut tx.kamikaze_started.borrow_mut(),
                    task_source: None,
                },
                command.actor_slot,
            )
            .map_err(|e| tx.fail(e, "airborne Kamikaze input"))?;
            physical_stage
                .borrow_mut()
                .refresh_from(resources, changes)
                .map_err(|_| MovementSessionError::Bounds("airborne Kamikaze current terrain"))?;
        }
        return Ok(true);
    }
    if command.action == MatchAction::BeginCharge
        && configuration.weapons[selected]
            .placed
            .is_some_and(|settings| {
                settings.family != w2_sim::placed_explosives::PlacedFamily::HolyGrenade
            })
    {
        if owner_admitted
            && tx.turn.borrow().phase == w2_sim::hotseat_match::TurnPhase::Active
            && tx.controls.borrow().ammunition[selected][command.actor_slot / 8] != 0
            && ((matches!(mode, 0x65..=0x67)
                && super::super::super::ready(actor)
                && tx.controls.borrow().shooting[command.actor_slot].phase
                    == w2_sim::hotseat_match::ShotPhase::Aiming)
                || matches!(mode, 0x75..=0x77 | 0x7b))
        {
            let before = tx.journal.borrow().requests.len();
            let before_launches = tx.launches.borrow().len();
            placed_explosives::normal_actor_begin(&mut placed_actor::NormalPlacedActorContext {
                services,
                resources,
                configuration,
                controls: &mut tx.controls.borrow_mut(),
                turn: &mut tx.turn.borrow_mut(),
                projectiles,
                sequence,
                graves,
                changes,
                journal: &mut tx.journal.borrow_mut(),
                launches: &mut tx.launches.borrow_mut(),
                slot: command.actor_slot,
            })
            .map_err(|e| tx.fail(e, "placed class2 input"))?;
            tx.mobility_dispatched
                .borrow_mut()
                .extend(before_launches..tx.launches.borrow().len());
            tx.record_shot_finished(
                tx.journal.borrow().requests[before..]
                    .iter()
                    .any(|(slot, request)| *slot == command.actor_slot && request.tag == 0x425),
            );
            physical_stage
                .borrow_mut()
                .refresh_from(resources, changes)
                .map_err(|_| MovementSessionError::Bounds("placed class2 current terrain"))?;
        }
        return Ok(true);
    }
    if command.action == MatchAction::BeginCharge
        && let Some(settings) = configuration.weapons[selected].animal
    {
        //423490 (65..67) and422d30 (75..77/7b) both require the
        //actual selected168 and action260; 419480 clears168 when a
        //herd completes, so a finished herd cannot fire again.
        let entry = actor.words().body.contact.landing.entry;
        let cells = tx.controls.borrow().animal_actor[command.actor_slot];
        let airborne = matches!(entry.word_8c, 0x75..=0x77 | 0x7b);
        if owner_admitted
            && tx.turn.borrow().phase == w2_sim::hotseat_match::TurnPhase::Active
            && cells.selected_168 != 0
            && cells.input_260 != 0
            && entry.word_2a0 == 0
            && tx.controls.borrow().ammunition[selected][command.actor_slot / 8] != 0
            && (airborne
                || (matches!(entry.word_8c, 0x65..=0x67)
                    && super::super::super::ready(actor)
                    && tx.controls.borrow().shooting[command.actor_slot].phase
                        == w2_sim::hotseat_match::ShotPhase::Aiming))
        {
            let before = tx.journal.borrow().requests.len();
            let result = {
                let mut ctx = animal_actor::NormalAnimalActorContext {
                    services,
                    resources,
                    configuration,
                    controls: &mut tx.controls.borrow_mut(),
                    turn: &mut tx.turn.borrow_mut(),
                    projectiles,
                    sequence,
                    graves,
                    changes,
                    journal: &mut tx.journal.borrow_mut(),
                    launches: &mut tx.launches.borrow_mut(),
                    slot: command.actor_slot,
                };
                if airborne {
                    //422d30 class2: 45bee0, then the shared423190 kernel.
                    animals::normal_airborne_launch(&mut ctx).map(|_| ())
                } else {
                    animals::NormalAnimalActor {
                        settings: &settings,
                    }
                    .begin(&mut ctx)
                }
            };
            tx.map_action(result, "animal class2 input")?;
            if airborne {
                //A non-herd423190 drop runs419480/425 synchronously.
                tx.record_shot_finished(
                    tx.journal.borrow().requests[before..]
                        .iter()
                        .any(|(slot, request)| *slot == command.actor_slot && request.tag == 0x425),
                );
                physical_stage
                    .borrow_mut()
                    .refresh_from(resources, changes)
                    .map_err(|_| MovementSessionError::Bounds("animal class2 current terrain"))?;
            }
        }
        return Ok(true);
    }
    if command.action == MatchAction::BeginCharge
        && homing::remote_fire(
            command.actor_slot,
            &tx.controls.borrow(),
            &tx.turn.borrow(),
            configuration,
            services,
            projectiles,
        )?
    {
        return Ok(true);
    }
    Ok(false)
}
