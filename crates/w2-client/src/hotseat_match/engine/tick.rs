//! Transactional 20ms match tick orchestrator and staged state.

mod actor_step;
mod commands;
mod controller;
mod projectiles;
mod settlement;
mod turn_start;

use super::terrain_changes::LazyStagedTerrain;
use super::{
    CheckedHotseatSetup, ClockWork, MatchAction, MatchCommand, MatchControls, MatchCore,
    MatchTickReceipt, PreparedMatchResources, ProjectilePool, ai, animal_host, camera_regions,
    cheats, common_audio, contacts, death, environment_rules, fire_host, inventory_actions,
    mobility_tools, ninja_rope, physical_slot, placed_host, request_journal, root_hud, rope_host,
    terrain_changes, world_objects,
};
use crate::StringErr;
use std::cell::{Cell, RefCell};
use w2_sim::hotseat_match::{Grave, MATCH_WORMS, TurnEffect, TurnPhase, TurnState};
use w2_sim::worm_movement::{
    MovementMatchServices, MovementSessionError, MovementTerrain, PreparedControl,
    PreparedMovementSession,
};

pub(super) struct TickDeathState {
    pub requested: Option<usize>,
    pub animation: Option<death::DeathAnimation>,
    pub water_bubbles: [u32; MATCH_WORMS],
    pub completed_death: Option<usize>,
    pub drowned: Vec<usize>,
}

pub(super) struct TickEntities {
    pub projectiles: ProjectilePool,
    pub sequence: u64,
    pub graves: [Option<Grave>; MATCH_WORMS],
}

pub(super) struct TickTransaction<'a> {
    pub configuration: &'a CheckedHotseatSetup,
    pub resources: &'a PreparedMatchResources,
    pub initial_turn_phase: TurnPhase,
    pub initial_attribution_owner: Option<[u32; 2]>,
    pub registry_counter: i32,
    pub removal_y: i32,
    pub camera_bounds: [i32; 3],
    pub mobility_installed: bool,
    pub active_elapsed_ms: u32,
    pub cpu: RefCell<ai::CpuMatchState>,
    pub round_statistics: RefCell<crate::round_series::statistics::MatchStatistics>,
    pub common_audio: common_audio::CueState,
    pub environment_rules: RefCell<w2_sim::environment_rules::EnvironmentRules>,
    pub environment_controller: RefCell<environment_rules::EnvironmentController>,
    pub sudden_death: w2_sim::environment_rules::SuddenDeathRules,
    pub environment_envelope: w2_sim::environment_rules::EnvelopeState,
    pub environment_health_bars: w2_sim::environment_rules::TeamHealthBars<6>,
    pub root_hud: RefCell<root_hud::RootHud>,
    pub actor_statuses: RefCell<Vec<(usize, super::super::ActorStatus)>>,
    pub environment_effects: Vec<[u32; 5]>,
    pub environment_notices: Vec<super::EnvironmentNotice>,
    pub environment_output: Option<w2_sim::environment_rules::EnvelopeOutput>,
    pub world: RefCell<world_objects::WorldMatchState>,
    pub controls: RefCell<MatchControls>,
    pub turn: RefCell<TurnState>,
    pub death: RefCell<TickDeathState>,
    pub entities: RefCell<TickEntities>,
    pub launches: RefCell<Vec<(usize, [u32; 11])>>,
    pub rope_uses: RefCell<Vec<(usize, [u32; 8])>>,
    pub mobility_dispatched: RefCell<Vec<usize>>,
    pub shot_finished: Cell<bool>,
    pub manual_activation:
        RefCell<Option<super::super::controls::inventory::activation::TurnActivationNotice>>,
    pub actor_switches: RefCell<Vec<(usize, [u32; 2])>>,
    pub action_error: RefCell<Option<String>>,
    pub journal: RefCell<request_journal::MatchRequestJournal>,
    pub blasts: RefCell<terrain_changes::TerrainChanges>,
    pub registry_activity: RefCell<placed_host::RegistryActivity>,
    pub camera_suffix: RefCell<Vec<Option<PreparedControl>>>,
    pub mine_deck: RefCell<w2_sim::placed_explosives::MineDudDeck>,
    pub mine_busy: RefCell<bool>,
    pub focus_marker: RefCell<[u32; 5]>,
    pub strike_focus: RefCell<[u32; 5]>,
    pub carrier_busy: RefCell<bool>,
    pub kamikaze_started: RefCell<bool>,
    pub fire_state: RefCell<fire_host::FireRegistryState>,
    pub scene_tasks: RefCell<environment_rules::SceneTasks>,
    pub world_water_effects: RefCell<Vec<world_objects::WorldWaterEffect>>,
    pub world_pickups: RefCell<Vec<world_objects::WorldPickupNotice>>,
    pub world_drops: Vec<world_objects::WorldDropNotice>,
    pub clock: ClockWork,
    pub final_terrain: LazyStagedTerrain,
    pub environment_terrain_changed: bool,
    pub inventory_unlocks: Vec<(u8, super::super::controls::inventory::delays::DelayUnlock)>,
    pub turn_effect: TurnEffect,
    pub action_replay_boundary: Option<(usize, u8)>,
    pub action_replay_metrics_reset: Option<usize>,
    pub action_attribution_end: Option<usize>,
}

impl TickTransaction<'_> {
    pub(super) fn fail(&self, error: String, label: &'static str) -> MovementSessionError {
        *self.action_error.borrow_mut() = Some(error);
        MovementSessionError::Bounds(label)
    }

    pub(super) fn map_action<T>(
        &self,
        result: Result<T, String>,
        label: &'static str,
    ) -> Result<T, MovementSessionError> {
        result.map_err(|error| self.fail(error, label))
    }

    pub(super) fn record_shot_finished(&self, finished: bool) {
        if finished {
            self.shot_finished.set(true);
        }
    }

    pub(super) fn with_rope_families<R>(
        &self,
        entities: &mut TickEntities,
        changes: &mut terrain_changes::TerrainChanges,
        marker: &mut [u32; 5],
        label: &'static str,
        consume: impl FnOnce(
            &mut rope_host::RopeFamilies<'_>,
            &mut MatchControls,
            &mut request_journal::MatchRequestJournal,
        ) -> Result<R, String>,
    ) -> Result<R, MovementSessionError> {
        let mut turn = self.turn.borrow_mut();
        let mut launches = self.launches.borrow_mut();
        let mut use_requests = self.rope_uses.borrow_mut();
        let mut fire = self.fire_state.borrow_mut();
        let mut focus = self.strike_focus.borrow_mut();
        let mut busy = self.carrier_busy.borrow_mut();
        let mut kamikaze_started = self.kamikaze_started.borrow_mut();
        let mut rules = self.environment_rules.borrow_mut();
        let mut controller = self.environment_controller.borrow_mut();
        let mut activity = self.registry_activity.borrow_mut();
        let mut controls = self.controls.borrow_mut();
        let mut journal = self.journal.borrow_mut();
        let mut families = rope_host::RopeFamilies {
            resources: self.resources,
            configuration: self.configuration,
            turn: &mut turn,
            projectiles: &mut entities.projectiles,
            sequence: &mut entities.sequence,
            graves: &mut entities.graves,
            changes,
            launches: &mut launches,
            use_requests: &mut use_requests,
            fire: &mut fire,
            focus: &mut focus,
            busy: &mut busy,
            kamikaze_started: &mut kamikaze_started,
            environment: Some(mobility_tools::AttachedToolEnvironment {
                rules: &mut rules,
                controller: &mut controller,
                action_pending: &mut activity.pending_278,
                marker,
            }),
        };
        self.map_action(consume(&mut families, &mut controls, &mut journal), label)
    }

    pub(super) fn visit_rope_families<R>(
        &self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        changes: &mut terrain_changes::TerrainChanges,
        label: &'static str,
        consume: impl FnOnce(&mut ninja_rope::NormalRopeContext<'_, '_, '_>) -> Result<R, String>,
    ) -> Result<R, MovementSessionError> {
        let mut entities = self.entities.borrow_mut();
        let mut marker = self.focus_marker.borrow_mut();
        self.with_rope_families(
            &mut entities,
            changes,
            &mut marker,
            label,
            |families, controls, journal| families.visit(services, controls, journal, consume),
        )
    }

    pub(super) fn with_utility<'session, R>(
        &self,
        services: &mut MovementMatchServices<'session, MATCH_WORMS>,
        slot: usize,
        collision: &[u8],
        finished: &mut bool,
        consume: impl FnOnce(
            &mut inventory_actions::NormalUtilityContext<'_, 'session>,
        ) -> Result<R, String>,
    ) -> Result<R, String> {
        let mut controls = self.controls.borrow_mut();
        let mut turn = self.turn.borrow_mut();
        let mut journal = self.journal.borrow_mut();
        let mut ctx = inventory_actions::NormalUtilityContext {
            services,
            configuration: self.configuration,
            resources: self.resources,
            elapsed_ms: self.active_elapsed_ms,
            collision: Some(collision),
            controls: &mut controls,
            turn: &mut turn,
            journal: &mut journal,
            slot,
            finished,
        };
        consume(&mut ctx)
    }
}

/// The actual replay envelope is a view input, never a recorded command.
/// Recorded deterministic replay without a visible envelope uses false.
pub(super) fn advance_commands_with_camera(
    core: &mut MatchCore,
    commands: &[MatchCommand],
    replay_a788: bool,
) -> Result<MatchTickReceipt, String> {
    if commands.len() > w2_sim::worm_movement::MAX_MOVEMENT_ACTIONS {
        return Err("The match command queue is full.".to_owned());
    }
    for command in commands {
        //External/direct commands have human provenance. CPU411 is emitted
        //only by the staged task below, before any family dispatch or RNG.
        if matches!(command.action, MatchAction::CpuTarget(_)) {
            return Err("CPU target input origin".to_owned());
        }
        if core
            .configuration
            .cpu_team((command.actor_slot / 8 + 1) as u8)
        {
            return Err(
                "A computer-controlled team does not accept human gameplay commands.".into(),
            );
        }
        if core
            .movement
            .actors()
            .get(command.actor_slot)
            .and_then(Option::as_ref)
            .is_none()
        {
            return Err("The match command targets an unavailable worm.".to_owned());
        }
    }
    let mut movement: Box<PreparedMovementSession<MATCH_WORMS>> = core.movement.clone();
    let mut sudden_death = core.sudden_death;
    //445720 consumes the menu latch before the next live3ea dispatch.
    //Failure keeps the pending request on the committed owner.
    if core.pending_sudden_death {
        sudden_death.expire_round();
    }
    let mut root_hud = core.root_hud.clone();
    //4455b0 sends each pending typed-word flag as3f5 before the next live
    //3ea dispatch; 428650/439c80 install their shared words at once.
    let mut cheat_controls = core.controls;
    let mut cheat_world = core.world;
    cheats::deliver(
        core.pending_cheats,
        &mut movement,
        &mut cheat_controls,
        &mut cheat_world,
        &mut root_hud,
    )?;
    let has_mobility = core
        .configuration
        .weapons
        .iter()
        .any(|weapon| weapon.mobility.is_some());
    //The full common actor boundary owns raw13c/14c for world pickup too.
    //Reuse it for ordinary weapons; this does not install a tool principal.
    //Raw13c is the admitted turn owner for every ordinary match, including
    //a currently empty world. Otherwise14c would clear before a later
    //forced/turn crate existed. Reuse the same full common actor prefix;
    //only actual mobility settings below install a mobility principal.
    let mobility_installed = core
        .configuration
        .roster
        .counts
        .iter()
        .any(|&count| count != 0);
    if mobility_installed {
        movement.transact_match(|services| {
            //Only the mobility constructors consume198. A rope-only match
            //must not demand that unrelated constructor's force domain.
            let clearance = if has_mobility {
                Some(
                    w2_sim::mobility_tools::constraint::constructor_clearance_198(
                        services.environment().force_y,
                    )
                    .string_err()?,
                )
            } else {
                None
            };
            for slot in 0..48 {
                if services.actors()[slot].is_none() {
                    continue;
                }
                if let Some(clearance) = clearance
                    && services
                        .actor(slot)
                        .string_err()?
                        .tools()
                        .clearance_198
                        .is_none()
                {
                    services.set_tool_clearance(slot, clearance).string_err()?;
                }
                services
                    .set_match_controlled(
                        slot,
                        core.turn.active.map(physical_slot) == Some(slot)
                            && matches!(core.turn.phase, TurnPhase::Active | TurnPhase::Retreat),
                    )
                    .string_err()?;
            }
            Ok::<_, String>(())
        })?;
    }

    let death::DeathState {
        requested,
        animation,
        graves,
        water_bubbles,
    } = core.deaths;
    let mut journal_storage =
        request_journal::MatchRequestJournal::with_registry(&core.common_registry);
    journal_storage.controller_position = core.common_audio.reply_origin();
    let registry_counter = movement.registry_counter();
    let mut activity = core.registry_activity;
    activity.begin_accepted_drain();
    //Fresh ordinary frontend GAME+c5c survives its bounded final
    //team shuffle as0, then440724 copies it to shared9d44. Mission
    //and network imports have no admitted local-byte bridge here.
    activity.set_actor_camera_context(
        (core.configuration.match_menu_scope == super::super::MatchMenuScope::LocalHotseat)
            .then_some(placed_host::ActorCameraViewContext {
                raw_local_kind_9d44: 0,
                raw_replay_a788: u32::from(replay_a788),
            }),
    );
    let camera_bounds = [
        core.environment_controller.left_fixed,
        (1920_i32 << 16).wrapping_sub(core.environment_controller.left_fixed),
        core.environment_controller.top_fixed,
    ];
    //4459eb..445a16 clears active flags before3e9, retaining coordinates.
    //Stage both aliases here so a rejected transaction keeps prior focus.
    let mut focus_marker = core.focus_marker;
    focus_marker[0] = 0;
    let mut strike_focus = core.strike_focus;
    strike_focus[0] = 0;

    let mut tx = TickTransaction {
        configuration: &core.configuration,
        resources: &core.resources,
        initial_turn_phase: core.turn.phase,
        initial_attribution_owner: core.round_statistics.attribution_owner(),
        registry_counter,
        removal_y: core.environment_controller.removal_y,
        camera_bounds,
        mobility_installed,
        active_elapsed_ms: core.active_elapsed_ms,
        cpu: RefCell::new(core.cpu.clone()),
        round_statistics: RefCell::new(core.round_statistics.clone()),
        common_audio: core.common_audio,
        environment_rules: RefCell::new(core.environment_rules),
        environment_controller: RefCell::new(core.environment_controller),
        sudden_death,
        environment_envelope: core.environment_envelope,
        environment_health_bars: core.environment_health_bars,
        root_hud: RefCell::new(root_hud),
        actor_statuses: RefCell::new(Vec::new()),
        environment_effects: Vec::new(),
        environment_notices: Vec::new(),
        environment_output: None,
        world: RefCell::new(cheat_world),
        controls: RefCell::new(cheat_controls),
        turn: RefCell::new(core.turn),
        death: RefCell::new(TickDeathState {
            requested,
            animation,
            water_bubbles,
            completed_death: None,
            drowned: Vec::new(),
        }),
        entities: RefCell::new(TickEntities {
            projectiles: core.projectiles.clone(),
            sequence: core.projectile_sequence,
            graves,
        }),
        launches: RefCell::new(Vec::new()),
        rope_uses: RefCell::new(Vec::new()),
        mobility_dispatched: RefCell::new(Vec::new()),
        shot_finished: Cell::new(false),
        manual_activation: RefCell::new(None),
        actor_switches: RefCell::new(Vec::new()),
        action_error: RefCell::new(None),
        journal: RefCell::new(journal_storage),
        blasts: RefCell::new(terrain_changes::TerrainChanges::default()),
        registry_activity: RefCell::new(activity),
        //Copies are provisional view observations at the exact common
        //suffix, consumed once at successful completion of this physical visit.
        camera_suffix: RefCell::new(vec![None; MATCH_WORMS]),
        mine_deck: RefCell::new(core.mine_deck),
        mine_busy: RefCell::new(false),
        focus_marker: RefCell::new(focus_marker),
        strike_focus: RefCell::new(strike_focus),
        carrier_busy: RefCell::new(false),
        kamikaze_started: RefCell::new(core.kamikaze_started),
        fire_state: RefCell::new(core.fire_state),
        scene_tasks: RefCell::new(core.environment_scene_tasks),
        world_water_effects: RefCell::new(Vec::new()),
        world_pickups: RefCell::new(Vec::new()),
        world_drops: Vec::new(),
        clock: ClockWork::default(),
        final_terrain: LazyStagedTerrain::default(),
        environment_terrain_changed: false,
        inventory_unlocks: Vec::new(),
        turn_effect: TurnEffect::None,
        action_replay_boundary: None,
        action_replay_metrics_reset: None,
        action_attribution_end: None,
    };

    //The same staged owner produces CPU intents before accepted work.
    //Its local history and shared draws roll back with every other owner.
    let generated = movement.transact_match(|services| {
        if tx.cpu.borrow().active_team.is_none() {
            return Ok(Vec::new());
        }
        let controls = tx.controls.borrow();
        let turn = tx.turn.borrow();
        let entities = tx.entities.borrow();
        let journal = tx.journal.borrow();
        let statistics = tx.round_statistics.borrow();
        let mut frame = ai::world::World::new(
            services,
            ai::world::Inputs {
                configuration: tx.configuration,
                resources: tx.resources,
                controls: &controls,
                turn: &turn,
                entries: &entities.projectiles,
                graves: &entities.graves,
                registry: &journal.common_registry,
                sudden_death: &tx.sudden_death,
                statistics: &statistics,
                registry_counter: tx.registry_counter,
            },
        )?;
        tx.cpu.borrow_mut().produce(&mut frame)
    })?;
    let generated_count = generated.len();
    let commands = generated
        .into_iter()
        .chain(commands.iter().copied())
        .collect::<Vec<_>>();
    if commands.len() > w2_sim::worm_movement::MAX_MOVEMENT_ACTIONS {
        return Err("The combined human/CPU command queue is full.".into());
    }

    let terrain = MovementTerrain::new(
        tx.resources.terrain.mask(),
        tx.resources.worm.mask(),
        tx.resources.worm.offset.0,
        tx.resources.worm.offset.1,
    );
    //4509f0 worm sweeps consult the registered world bodies' current state
    //and queue their velocity writes before those bodies' own visits.
    let world_obstacles =
        world_objects::worm_obstacles(&tx.entities.borrow().projectiles, tx.resources)?;
    let world_contact_effects = RefCell::new(w2_sim::worm_movement::WorldContactEffects::default());
    let report = movement
        .tick_with_match_contacts(
            terrain,
            &world_obstacles,
            &world_contact_effects,
            &[],
            |services| {
                let mut entities = tx.entities.borrow_mut();
                let mut changes = tx.blasts.borrow_mut();
                let mut marker = tx.focus_marker.borrow_mut();
                let physical_stage = RefCell::new(
                    LazyStagedTerrain::from_changes(tx.resources, &changes)
                        .map_err(|_| MovementSessionError::Bounds("physical current terrain"))?,
                );
                let mut contacts_view = animal_host::StagedContacts {
                    inner: contacts(tx.resources, services.actors())
                        .map_err(|_| MovementSessionError::Bounds("match collision footprints"))?,
                    stage: &physical_stage,
                    resources: tx.resources,
                    world: world_objects::WorldContactView::empty(),
                };
                projectiles::step_physical_bodies(
                    &tx,
                    services,
                    &mut entities,
                    &mut changes,
                    &mut marker,
                    &mut contacts_view,
                    &world_contact_effects,
                )?;
                commands::process_commands(
                    &tx,
                    services,
                    terrain,
                    &commands,
                    generated_count,
                    &mut entities,
                    &mut changes,
                    &mut marker,
                    &mut contacts_view,
                    &physical_stage,
                )
            },
            |slot, services| actor_step::step_actor(&tx, slot, services),
            (
                |slot, emitted| {
                    tx.journal.borrow_mut().observe_with_fall_sprites(
                        slot,
                        emitted,
                        &mut tx.fire_state.borrow_mut().common_sprites,
                    )
                },
                |_, _, _| {},
                |slot, current| {
                    let suffix = tx.camera_suffix.borrow_mut()[slot].take();
                    if current.is_none() {
                        return;
                    }
                    let Some(actor) = suffix else {
                        return;
                    };
                    let admission = camera_regions::actor::late_admission(
                        actor.words().body.contact.landing.entry.word_8c,
                        !super::super::controls::ready(&actor),
                    );
                    if matches!(
                        admission,
                        camera_regions::actor::LateCameraAdmission::BeforeActivity
                            | camera_regions::actor::LateCameraAdmission::AfterActivity
                    ) {
                        camera_regions::observe_actor(
                            &mut tx.registry_activity.borrow_mut(),
                            tx.configuration,
                            slot,
                            &actor,
                            tx.camera_bounds,
                        );
                    }
                },
            ),
        )
        .map_err(|error| {
            tx.action_error
                .borrow_mut()
                .take()
                .unwrap_or_else(|| error.to_string())
        })?;

    projectiles::advance_projectile_events(&mut movement, &mut tx)?;
    controller::advance_controller(&mut movement, &mut tx, terrain)?;

    let TickTransaction {
        active_elapsed_ms,
        cpu,
        round_statistics,
        common_audio,
        environment_rules,
        environment_controller,
        sudden_death,
        environment_envelope,
        environment_health_bars,
        root_hud,
        actor_statuses,
        environment_effects,
        environment_notices,
        world,
        controls,
        turn,
        death,
        entities,
        launches,
        rope_uses,
        manual_activation,
        actor_switches,
        journal,
        blasts,
        registry_activity,
        mine_deck,
        focus_marker,
        strike_focus,
        kamikaze_started,
        fire_state,
        scene_tasks,
        world_water_effects,
        world_pickups,
        world_drops,
        clock,
        final_terrain,
        environment_terrain_changed,
        inventory_unlocks,
        turn_effect,
        action_replay_boundary,
        action_replay_metrics_reset,
        action_attribution_end,
        ..
    } = tx;

    let journal = journal.into_inner();
    let mut round_statistics = round_statistics.into_inner();
    for &(slot, request) in &journal.requests {
        if slot < 48 {
            round_statistics.results.observe(slot, &[Some(request)]);
        }
    }
    let mut draw_tasks = core.draw_tasks.clone();
    draw_tasks.apply_tasks(&journal.task_events)?;
    let blasts = blasts.into_inner();
    let terrain_changed = blasts.changed() || environment_terrain_changed;
    let staged_terrain = if terrain_changed {
        Some(match final_terrain.into_staged() {
            Some(staged) => staged,
            None => blasts.stage(&core.resources)?,
        })
    } else {
        None
    };

    //All fallible work precedes this one installation, including water,
    //health notices, round expiry, roster refresh and synchronous effects.
    if let Some(staged) = staged_terrain {
        core.resources
            .terrain
            .replace_match_rows(staged.collision)
            .expect("checked staged collision row extent");
        core.resources.cluster_terrain = staged.cluster;
        core.terrain_cache_revision = core.terrain_cache_revision.wrapping_add(1);
    }
    let TickEntities {
        projectiles,
        sequence: projectile_sequence,
        graves,
    } = entities.into_inner();
    let TickDeathState {
        requested,
        animation,
        water_bubbles,
        ..
    } = death.into_inner();
    let turn_activation = manual_activation.into_inner();

    core.round_statistics = round_statistics;
    core.draw_tasks = draw_tasks;
    core.common_registry = journal.common_registry.clone();
    core.movement = movement;
    core.cpu = cpu.into_inner();
    core.projectiles = projectiles;
    core.projectile_sequence = projectile_sequence;
    core.kamikaze_started = kamikaze_started.into_inner();
    core.fire_state = fire_state.into_inner();
    core.mine_deck = mine_deck.into_inner();
    core.registry_activity = registry_activity.into_inner();
    core.focus_marker = focus_marker.into_inner();
    core.strike_focus = strike_focus.into_inner();
    core.environment_rules = environment_rules.into_inner();
    core.sudden_death = sudden_death;
    core.pending_sudden_death = false;
    core.pending_cheats = 0;
    core.environment_envelope = environment_envelope;
    core.environment_health_bars = environment_health_bars;
    core.root_hud = root_hud.into_inner();
    core.environment_controller = environment_controller.into_inner();
    core.environment_scene_tasks = scene_tasks.into_inner();
    core.world = world.into_inner();
    core.controls = controls.into_inner();
    core.active_elapsed_ms = active_elapsed_ms;
    core.common_audio = common_audio;
    core.deaths = death::DeathState {
        requested,
        animation,
        graves,
        water_bubbles,
    };
    core.turn = turn.into_inner();
    Ok(MatchTickReceipt {
        actor_statuses: actor_statuses.into_inner(),
        movement: report,
        requests: journal.requests,
        health_requests: journal.health_requests,
        blasts: blasts.into_blasts(),
        terrain_changed,
        fire_effects: journal.fire_effects,
        common_cues: journal.common_cues,
        entity_effects: journal.entity_effects,
        world_water_effects: world_water_effects.into_inner(),
        world_pickups: world_pickups.into_inner(),
        world_drops,
        inventory_unlocks,
        camera_quiet_reset: journal.camera_quiet_reset || turn_activation.is_some(),
        turn_activation,
        actor_switches: actor_switches.into_inner(),
        launches: launches.into_inner(),
        rope_uses: rope_uses.into_inner(),
        environment_effects,
        environment_notices,
        turn: turn_effect,
        clock,
        action_replay_boundary,
        action_replay_metrics_reset,
        action_attribution_end,
    })
}

/// Actor413's source-ordered42d producers inside the same tick transaction.
pub(super) fn queue_activation_status(
    hud: &mut root_hud::RootHud,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    controls: &super::super::MatchControls,
    slot: usize,
    notice: super::super::controls::inventory::activation::TurnActivationNotice,
    statuses: &mut Vec<(usize, super::super::ActorStatus)>,
) -> Result<(), MovementSessionError> {
    let name = &configuration.teams[slot / 8].worms[slot % 8];
    if let Some(text) = resources
        .root_captions
        .format(
            super::super::resources::root_captions::CaptionKind::Activation,
            u32::from(notice.text_draw),
            name,
        )
        .map_err(|_| MovementSessionError::Bounds("activation caption data"))?
    {
        hud.caption_42d(notice.owner[0].wrapping_add(0x10), &text);
    }
    if let Some(status) = controls.actor_status(configuration, slot) {
        hud.actor_status_42d(
            (slot / 8 + 1) as u32,
            status,
            resources.root_captions.status_flush(),
        );
        statuses.push((slot / 8, status));
    }
    Ok(())
}
