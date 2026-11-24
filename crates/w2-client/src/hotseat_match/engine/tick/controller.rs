//! Post-event environment progression, acknowledgement, owner release, and controller handoff.

use super::super::{
    environment_rules, inventory_actions, physical_slot, selection_pause, world_objects,
};
use super::{TickTransaction, settlement};
use crate::StringErr;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::worm_movement::{MovementTerrain, PreparedMovementSession};

pub(super) fn release_owner_416(
    movement: &mut PreparedMovementSession<MATCH_WORMS>,
    tx: &mut TickTransaction<'_>,
    slot: usize,
) -> Result<(), String> {
    let collision = tx.final_terrain.collision(tx.resources);
    let mut finished = tx.shot_finished.get();
    movement.transact_match(|services| {
        tx.with_utility(services, slot, collision, &mut finished, |ctx| {
            ctx.release_team_416()
        })
    })?;
    tx.shot_finished.set(finished);
    Ok(())
}

fn release_and_skip_active_owner(
    movement: &mut PreparedMovementSession<MATCH_WORMS>,
    tx: &mut TickTransaction<'_>,
    team: u8,
    utility_controller_retired: &mut bool,
) -> Result<(), String> {
    let owner_slot =
        inventory_actions::retained_owner_slot(tx.controls.get_mut(), tx.turn.get_mut())
            .filter(|slot| movement.actors()[*slot].is_some());
    if let Some(slot) = owner_slot {
        release_owner_416(movement, tx, slot)?;
        tx.turn.get_mut().finish_owner();
        *utility_controller_retired = true;
    }
    super::super::super::controls::inventory::selection::retain_active_worm(
        &mut tx.controls.get_mut().inventory_active_worms,
        u32::from(team),
        0,
    )
    .string_err()?;
    tx.turn.get_mut().skip();
    tx.clock.hide_after = true;
    Ok(())
}

pub(super) fn advance_controller(
    movement: &mut PreparedMovementSession<MATCH_WORMS>,
    tx: &mut TickTransaction<'_>,
    terrain: MovementTerrain<'_>,
) -> Result<(), String> {
    let configuration = tx.configuration;
    let resources = tx.resources;
    let mut utility_controller_retired = false;

    movement.transact_match(|services| {
        let root_hud = tx.root_hud.get_mut();
        let journal = tx.journal.get_mut();
        if let Some(amplitude) = root_hud.rows_3ea().bounce_amplitude {
            //427c21 calls45c000: amplitude is word4 (gain), not pitch.
            journal
                .retain_common_cue(
                    super::super::super::common_audio::CommonCue {
                        source: super::super::super::common_audio::CommonCueSource::Environment,
                        banked: false,
                        delivery: super::super::super::common_audio::CommonCueDelivery::Queued,
                        words: [0x56, 8, 0x10000, amplitude as u32, 0],
                    },
                    &configuration.roster.counts[..configuration.teams.len()],
                )
                .string_err()?;
        }
        let pending_278 = &mut tx.registry_activity.get_mut().pending_278;
        environment_rules::advance_health_bars(
            services,
            &mut tx.environment_health_bars,
            pending_278,
        )?;
        environment_rules::NormalEnvironmentProgress {
            state: tx.environment_rules.get_mut(),
            envelope: &mut tx.environment_envelope,
            services,
            common: &mut environment_rules::NormalEnvironmentHost {
                root_hud: Some(root_hud),
                registered_teams: configuration.teams.len(),
                controller: tx.environment_controller.get_mut(),
                resources,
                action_pending: pending_278,
                terrain: &mut tx.final_terrain,
                terrain_changed: &mut tx.environment_terrain_changed,
                journal,
                effects: &mut tx.environment_effects,
                notices: &mut tx.environment_notices,
                envelope_output: &mut tx.environment_output,
            },
        }
        .advance_after_children()?;
        root_hud.captions_3ea();
        Ok::<_, String>(())
    })?;

    //439c80/425 is distinct from the424 ammunition arm. Its actual
    //descriptor54 gate controls the controller latch, and4392a0 updates
    //only4d0. Never install active4cc until the FULL415ed0 guard is zero.
    let explicit_acknowledgements: Vec<_> = tx
        .journal
        .get_mut()
        .requests
        .iter()
        .filter_map(|(slot, request)| (request.tag == 0x425).then_some((*slot, request.words[2])))
        .collect();
    for &(slot, physical) in &explicit_acknowledgements {
        //42cde0 retains a real empty descriptor at physical0: table327c,
        //54 at32d0 is1 and58 at32d4 is0. A class2 herd that completes
        //after416 cleared168 still sends that actual0 in419480/425.
        //439c80 resolves it without adding a selectable capability.
        let (ends_turn, retirement_bound) = if physical == 0 {
            (true, 0)
        } else {
            let weapon = configuration
                .weapons
                .iter()
                .find(|weapon| weapon.id.value() == physical)
                .ok_or("The actual425 descriptor is absent from this prepared match.")?;
            (
                weapon.ends_turn_on_acknowledgement(),
                weapon.retirement_bound(),
            )
        };
        if ends_turn {
            let turn = tx.turn.get_mut();
            let eligible = turn.active.map(physical_slot) == Some(slot)
                && movement.actors()[slot]
                    .as_ref()
                    .and_then(|actor| actor.health())
                    .is_some_and(|health| health.current > 0);
            turn.record_weapon_retirement(retirement_bound, eligible);
            turn.acknowledge_shooting(true);
        }
    }
    let active_slot = tx.turn.get_mut().active.map(physical_slot);
    if explicit_acknowledgements.is_empty()
        && tx.shot_finished.get()
        && let Some(slot) = active_slot
        && let Some(index) = tx.controls.get_mut().selected_profile(slot)
    {
        let weapon = configuration.weapons[index];
        if weapon.ends_turn_on_acknowledgement() {
            let eligible = movement.actors()[slot]
                .as_ref()
                .and_then(|actor| actor.health())
                .is_some_and(|health| health.current > 0);
            let turn = tx.turn.get_mut();
            turn.record_weapon_retirement(weapon.retirement_bound(), eligible);
            turn.acknowledge_shooting(true);
        }
    }
    tx.clock.hide_before |= tx.turn.get_mut().shooting_acknowledgement;

    //Actual team3ea follows its actor children;409410 advances once here
    //before43aa40. This normal factory owns the proved ordinary offline
    //context; imported GAME/network/restore contexts need their own binding.
    //Cue admission never suppresses countdown/expiry434.
    selection_pause::visit_teams(
        tx.turn.get_mut(),
        tx.journal.get_mut(),
        Some(selection_pause::CueAdmission::ordinary_offline()),
        configuration.teams.len(),
    )
    .string_err()?;

    //Actual controller entry follows all synchronous body/emission work.
    //Apply ONLY real433/434 notifications; no UI/menu/pause alias exists.
    {
        let turn = tx.turn.get_mut();
        for (_, request) in &tx.journal.get_mut().requests {
            turn.controller_event(request.tag);
        }
    }
    let elapsed_roster = tx
        .turn
        .get_mut()
        .active
        .map(physical_slot)
        .and_then(|slot| movement.actors()[slot].as_ref())
        .map(|actor| actor.tools().roster_f00);
    if elapsed_roster.is_some_and(|guard| tx.turn.get_mut().permits_active_elapsed(guard)) {
        tx.active_elapsed_ms = tx.active_elapsed_ms.wrapping_add(20);
    }
    //43ad81 advances an already activated forced drop before settlement;
    //only typed word2's3f5 arms it (`cheats::deliver`), never the adapter.
    if tx.turn.get_mut().active.is_some() {
        let collision = tx.final_terrain.collision(resources);
        let entities = tx.entities.get_mut();
        let world = tx.world.get_mut();
        let registry_activity = tx.registry_activity.get_mut();
        let journal = tx.journal.get_mut();
        movement.transact_match(|services| {
            world_objects::controller_forced(
                services,
                configuration,
                resources,
                &mut entities.projectiles,
                &mut entities.sequence,
                collision,
                world,
                registry_activity,
                journal,
                &mut tx.world_drops,
            )
        })?;
    }
    // Controller43aa40 acknowledges pending damage only after the actual
    // bodies/projectiles settle. Entity41a740 clears the roster pending
    // cells and starts each affected actor's existing health-notice timer.
    // The acknowledgement itself occupies this controller visit.
    let pending_damage = movement
        .actors()
        .iter()
        .flatten()
        .any(|actor| actor.health().is_some_and(|health| health.pending != 0));
    //43aa40 first releases a dead active turn owner. A different worm's
    // death must retain the shooter's remaining retreat before settlement.
    if tx
        .turn
        .get_mut()
        .active
        .map(physical_slot)
        .is_some_and(|slot| {
            movement.actors()[slot]
                .as_ref()
                .is_none_or(|actor| actor.health().is_some_and(|health| health.current == 0))
        })
    {
        //43aa40 releases a dead active owner through439210/416. The
        //same staged control word rolls back with a later tick error.
        let (team, _) = tx.turn.get_mut().active.expect("checked active owner");
        release_and_skip_active_owner(movement, tx, team, &mut utility_controller_retired)?;
    }
    //0x43adc9: a living owner still holding control is next tested by
    //0x415d90, i.e. 0x403c60 over the 415b20 mode mirror. Knocked7d/7e,
    //81/82 and sinking83 take43af60: 45cce0 activity, then439210/416.
    //Hit receivers that already skipped this turn have left Active and
    //Retreat, and a dead owner was released above, so neither repeats.
    let living_owner = tx.turn.get_mut().active;
    if matches!(
        tx.turn.get_mut().phase,
        w2_sim::hotseat_match::TurnPhase::Active | w2_sim::hotseat_match::TurnPhase::Retreat
    ) && let Some((team, worm)) = living_owner
        && movement.actors()[physical_slot((team, worm))]
            .as_ref()
            .is_some_and(|actor| {
                w2_sim::hotseat_match::owner_mode_ends_control(
                    actor.words().body.contact.landing.entry.word_8c,
                )
            })
    {
        tx.registry_activity.get_mut().pending_278 = 12;
        release_and_skip_active_owner(movement, tx, team, &mut utility_controller_retired)?;
    }
    let team_task_count =
        inventory_actions::team_task_count(&tx.entities.get_mut().projectiles[..]);
    let retirement_slot =
        inventory_actions::retained_owner_slot(tx.controls.get_mut(), tx.turn.get_mut());
    if !utility_controller_retired
        && tx.turn.get_mut().retirement_ready
        && team_task_count == 0
        && let Some(slot) = retirement_slot
    {
        release_owner_416(movement, tx, slot)?;
        tx.turn.get_mut().finish_owner();
        utility_controller_retired = true;
        tx.clock.hide_after = true;
    }

    settlement::advance_settlement(
        movement,
        tx,
        terrain,
        pending_damage,
        team_task_count,
        utility_controller_retired,
    )
}
