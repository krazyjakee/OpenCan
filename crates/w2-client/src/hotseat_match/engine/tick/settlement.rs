//! Turn settlement, damage acknowledgement, HUD/audio commentary, and next-turn start.

use super::super::{
    common_audio, common_registry, death, environment_rules, inventory_actions, physical_slot,
    placed_host, ready, request_journal, world_objects,
};
use super::{TickTransaction, controller::release_owner_416, turn_start};
use crate::StringErr;
use w2_sim::hotseat_match::{MATCH_WORMS, Roster, TurnEffect};
use w2_sim::worm_movement::{MovementSessionError, MovementTerrain, PreparedMovementSession};

pub(super) fn advance_settlement(
    movement: &mut PreparedMovementSession<MATCH_WORMS>,
    tx: &mut TickTransaction<'_>,
    terrain: MovementTerrain<'_>,
    pending_damage: bool,
    team_task_count: u32,
    mut utility_controller_retired: bool,
) -> Result<(), String> {
    let configuration = tx.configuration;
    let resources = tx.resources;

    let resolving = matches!(
        tx.turn.get_mut().phase,
        w2_sim::hotseat_match::TurnPhase::Selecting | w2_sim::hotseat_match::TurnPhase::Resolving
    );
    //43aa40's4a0 arm also visits health/sort/death settlement between
    //repeated shots. TEAM414 blocks CPU work until that prefix can clear
    //pending damage and deliver415; next-turn work still requires127.
    let controller_settlement = resolving
        || (tx.turn.get_mut().phase == w2_sim::hotseat_match::TurnPhase::Active
            && tx.turn.get_mut().controls_ended);
    //43aa40 queries7d4 word2 after the synchronous constructor/removal
    //visits. This is the live427/429 projection of this SAME registry,
    //not a second retained counter or a physical-category inference.

    let settled = team_task_count == 0
        && tx
            .entities
            .get_mut()
            .projectiles
            .iter()
            .flatten()
            .all(|entry| !placed_host::blocks_settlement(entry))
        && tx
            .entities
            .get_mut()
            .graves
            .iter()
            .flatten()
            .all(|grave| !grave.active())
        && tx.death.get_mut().requested.is_none()
        && tx.death.get_mut().animation.is_none()
        && movement.actors().iter().flatten().all(|actor| {
            ready(actor)
                && !matches!(
                    actor.words().body.contact.landing.entry.word_8c,
                    0x68..=0x6b | 0x6e | 0x71
                )
                && actor.health().is_none_or(|health| health.word_17c == 0)
        });
    //4157d0 updates the SAME staged accounting owner before43aa40 can
    //read-and-clear68. Later synchronous notices are staged as a suffix;
    //neither the caption nor the next intelligent selection double-counts.
    movement
        .transact_match(|services| tx.journal.get_mut().flush(services))
        .string_err()?;
    let statistics_prefix = tx.journal.get_mut().health_requests.len();
    let statistics_switch_prefix = tx.actor_switches.get_mut().len();
    tx.round_statistics.get_mut().stage_notices(
        &tx.journal.get_mut().health_requests,
        tx.actor_switches.get_mut(),
        None,
    )?;
    //439c80/3fe and3f2 read the48c owner retained while this tick's
    //synchronous blasts and drowning removals delivered them.
    {
        let journal = tx.journal.get_mut();
        tx.common_audio.observe_notices(
            tx.initial_attribution_owner.map(|[team, _]| team),
            journal.blast_tiers,
            journal.drowning_notice,
        );
        journal.blast_tiers = request_journal::BlastTiers::default();
        journal.drowning_notice = false;
    }
    let action_replay_prefix = if controller_settlement && settled {
        movement
            .transact_match(|services| tx.journal.get_mut().flush(services))
            .string_err()?;
        Some(tx.journal.get_mut().health_requests.len())
    } else {
        None
    };
    let carrier_busy = *tx.carrier_busy.get_mut();
    let mine_busy = *tx.mine_busy.get_mut();
    //43aa40 asks43a930 BEFORE acknowledging pending health or selecting a
    //death, and before its round/crate/next-turn branches. These readonly
    //observations never delay or alter the existing authoritative work.
    tx.action_replay_boundary = action_replay_prefix
        .filter(|_| {
            tx.turn.get_mut().previous_team() != 0
                && tx.registry_activity.get_mut().pending_278 == 0
                && !carrier_busy
                && !mine_busy
        })
        .map(|prefix| {
            let roster = Roster::observe(movement.actors(), configuration.roster.counts);
            let teams = super::super::super::controls::inventory::utility::controller_team_health(
                &roster,
                &tx.controls.get_mut().surrendered,
            );
            (
                prefix,
                teams
                    .iter()
                    .take(configuration.teams.len())
                    .filter(|&&health| health > 0)
                    .count() as u8,
            )
        });
    //This is the SAME settled43aa40 prefix already observed by replay,
    //after synchronous activity/owner work and before health/death/round.
    let root_controller_entry = controller_settlement
        && settled
        && tx.registry_activity.get_mut().pending_278 == 0
        && !carrier_busy
        && !mine_busy;
    let wants_damage_acknowledgement = pending_damage && settled && controller_settlement;
    let acknowledged_damage = wants_damage_acknowledgement
        && root_controller_entry
        && tx.root_hud.get_mut().request_bars();
    let mut root_controller_pending = wants_damage_acknowledgement && !acknowledged_damage;
    if acknowledged_damage {
        tx.action_replay_metrics_reset = action_replay_prefix;
        //4276a0 sends41f before its415bf0/415af0 loop: the controller's41f
        //case calls439400 and ignores its result on this path.
        let commentary_health =
            super::super::super::controls::inventory::utility::controller_team_health(
                &Roster::observe(movement.actors(), configuration.roster.counts),
                &tx.controls.get_mut().surrendered,
            );
        {
            let journal = tx.journal.get_mut();
            let round_statistics = tx.round_statistics.get_mut();
            let turn = tx.turn.get_mut();
            movement.transact_match(|services| {
                tx.common_audio
                    .commentary(common_audio::CommentaryContext {
                        services,
                        journal,
                        statistics: round_statistics,
                        turn,
                        team_health: commentary_health,
                        counts: &configuration.roster.counts[..configuration.teams.len()],
                    })
                    .map(|_| ())
            })?;
        }
        {
            let journal = tx.journal.get_mut();
            let controls = tx.controls.get_mut();
            movement
                .transact_match(|services| {
                    for slot in 0..48 {
                        let Some(actor) = services.actors()[slot] else {
                            continue;
                        };
                        let Some(mut health) = actor.health().copied() else {
                            continue;
                        };
                        if health.pending != 0 {
                            journal
                                .promote_entity(common_registry::RegistryEntity::Actor {
                                    slot: slot as u8,
                                })
                                .map_err(|_| {
                                    MovementSessionError::Bounds(
                                        "actor health acknowledgement rank",
                                    )
                                })?;
                            //41a7a8 formats the pending damage into actor+2da
                            //before clearing it; the notice shows damage taken.
                            controls.actor_draw[slot].notice_2da = health.pending as u32;
                            health.pending = 0;
                            health.word_178 = 0;
                            health.word_17c = 1;
                            services.set_health(slot, health)?;
                        }
                    }
                    Ok::<_, MovementSessionError>(())
                })
                .string_err()?;
        }
    }
    //Native427730 precedes dead-actor selection. Only an actual signed
    //adjacent inversion requests427ce0; its successful readiness return
    //permits the separate4277c0 scan. Either branch occupies this visit,
    //including an already pending swap that cannot be restarted.
    if root_controller_entry && !pending_damage {
        let row_roster = Roster::observe(movement.actors(), configuration.roster.counts);
        let row_health = super::super::super::controls::inventory::utility::controller_team_health(
            &row_roster,
            &tx.controls.get_mut().surrendered,
        );
        let value = |team: u32| row_health[team as usize - 1];
        let root_hud = tx.root_hud.get_mut();
        if root_hud.sort_needed(value) {
            root_controller_pending = true;
            if root_hud.request_bars() {
                root_hud.start_sort_if_idle(value);
            }
        }
    }
    //43aa40 reads415960 only after health/bar/sort work. Its read clears
    //the same worm68 even when the following caption ring is full.
    let attribution_owner = tx.round_statistics.get_mut().attribution_owner();
    if root_controller_entry
        && !pending_damage
        && !root_controller_pending
        && let Some([team, worm]) = attribution_owner
    {
        let pending = tx
            .round_statistics
            .get_mut()
            .take_pending_kills(team, worm)?;
        if pending != 0 {
            let count = u8::try_from(pending.min(15)).map_err(|_| {
                "The wrapped kill-caption count reaches an undefined native table index.".to_owned()
            })?;
            let configured = configuration
                .teams
                .iter()
                .find(|configured| u32::from(configured.raw_team) == team)
                .ok_or("The kill-caption owner has no configured team.")?;
            let name = configured
                .worms
                .get(worm as usize - 1)
                .ok_or("The kill-caption owner has no configured worm.")?;
            let root_hud = tx.root_hud.get_mut();
            movement.transact_match(|services| {
                root_hud.emit_variant(
                    services,
                    &resources.root_captions,
                    super::super::super::resources::root_captions::CaptionKind::Kills(count),
                    team + 0x10,
                    name,
                )
            })?;
            //45cce0 is shared activity278=12, not a statistics reset.
            tx.registry_activity.get_mut().pending_278 = 12;
            root_controller_pending = true;
        }
    }
    // One deferred41d is selected per settled controller visit. Pending
    // health acknowledgement occupies its own visit before this selection.
    if controller_settlement
        && settled
        && !acknowledged_damage
        && !root_controller_pending
        && tx.death.get_mut().requested.is_none()
        && tx.death.get_mut().animation.is_none()
    {
        let selected = death::select(movement.actors());
        tx.death.get_mut().requested = selected;
        if selected.is_some() {
            tx.action_replay_metrics_reset = action_replay_prefix;
        }
    }
    //The native reverse zero-health row scan follows deferred41d and
    //precedes terminal/next-turn work. A pending removal occupies this
    //visit without restarting its caption, RNG or cue.
    if root_controller_entry
        && !pending_damage
        && !root_controller_pending
        && tx.death.get_mut().requested.is_none()
        && tx.death.get_mut().animation.is_none()
    {
        let row_roster = Roster::observe(movement.actors(), configuration.roster.counts);
        let row_health = super::super::super::controls::inventory::utility::controller_team_health(
            &row_roster,
            &tx.controls.get_mut().surrendered,
        );
        let root_hud = tx.root_hud.get_mut();
        if root_hud.removal_needed(|team| row_health[team as usize - 1]) {
            root_controller_pending = true;
            if root_hud.request_bars() {
                let removed = root_hud.start_removal_if_idle(|team| row_health[team as usize - 1]);
                if let Some((_, team)) = removed {
                    let configured = configuration
                        .teams
                        .iter()
                        .find(|configured| u32::from(configured.raw_team) == team)
                        .ok_or("The removed row has no configured team.")?;
                    movement.transact_match(|services| {
                        root_hud.emit_variant(
                            services,
                            &resources.root_captions,
                            super::super::super::resources::root_captions::CaptionKind::Eliminated,
                            team + 0x10,
                            &configured.name,
                        )
                    })?;
                    tx.journal
                        .get_mut()
                        .retain_common_cue(
                            super::super::super::common_audio::CommonCue {
                                source:
                                    super::super::super::common_audio::CommonCueSource::Environment,
                                banked: false,
                                delivery:
                                    super::super::super::common_audio::CommonCueDelivery::Queued,
                                words: [0x55, 8, 0x10000, 0x10000, 0],
                            },
                            &configuration.roster.counts[..configuration.teams.len()],
                        )
                        .string_err()?;
                }
            }
        }
    }
    let roster = Roster::observe(movement.actors(), configuration.roster.counts);
    //4159d0 affects only controller eligibility. Preserve the actual
    //unfiltered roster for health/statistics/environmental consumers.
    let controller_team_health =
        super::super::super::controls::inventory::utility::controller_team_health(
            &roster,
            &tx.controls.get_mut().surrendered,
        );
    let living_teams = controller_team_health
        .iter()
        .take(configuration.teams.len())
        .filter(|&&health| health > 0)
        .count();
    let environment_controller_pending = tx.registry_activity.get_mut().pending_278 != 0;
    let shooting_guard = tx
        .turn
        .get_mut()
        .active
        .map(physical_slot)
        .and_then(|slot| movement.actors()[slot].as_ref())
        .map(|actor| actor.tools().roster_f00);
    let started_retreat = shooting_guard
        .is_some_and(|guard| tx.turn.get_mut().consume_shooting_acknowledgement(guard));
    if started_retreat {
        //43aa40's acknowledged/full415ed0-zero arm sends TEAM421
        //before installing retreat. The same actor260 and distinct
        //TEAMb0 clear here; neither waits for actor416 retirement.
        let slot = physical_slot(
            tx.turn
                .get_mut()
                .active
                .ok_or("Acknowledged shot lost its owner.")?,
        );
        let collision = tx.final_terrain.collision(resources);
        let mut finished = false;
        movement.transact_match(|services| {
            tx.with_utility(services, slot, collision, &mut finished, |ctx| {
                ctx.acknowledged_team_421()
            })
        })?;
    }
    //The timer and settled415 use the actual full roster query. Physical
    //motion remains in mandatory resolution below; it cannot substitute
    //for this independent controller gate or clear414 during firing.
    let actor_ready = shooting_guard == Some(0);
    let mandatory = environment_controller_pending
        || root_controller_pending
        || carrier_busy
        || mine_busy
        || acknowledged_damage
        || tx.death.get_mut().requested.is_some()
        || tx.death.get_mut().animation.is_some()
        || tx
            .entities
            .get_mut()
            .graves
            .iter()
            .flatten()
            .any(|grave| grave.active())
        || death::select(movement.actors()).is_some()
        || tx
            .entities
            .get_mut()
            .projectiles
            .iter()
            .flatten()
            .any(placed_host::blocks_settlement)
        || movement.actors().iter().flatten().any(|actor| {
            !ready(actor)
                || actor
                    .health()
                    .is_some_and(|health| health.pending != 0 || health.word_17c != 0)
        });
    let eligibility = {
        let turn = tx.turn.get_mut();
        w2_sim::environment_rules::RoundEligibility {
            ending: u32::from(turn.controls_ended),
            shot_ack_pending: u32::from(turn.shooting_acknowledgement),
            retreat_ms: turn.retreat_ms,
            active_team: turn.active.map_or(0, |(team, _)| u32::from(team)),
            blocked_4b0: u32::from(turn.controller_blocked),
            roster_guard: shooting_guard.unwrap_or(u32::MAX) as i32,
        }
    };
    //43aa40's settled127 branch, with no126 game-over latch and at least two
    //eligible teams, calls439400 BEFORE its43b430 48c/490 clear. A nonzero
    //result calls45ccf0(2) (278=100) and returns before round/crate/turn work.
    let commentary_consumed = if !started_retreat
        && !mandatory
        && resolving
        && tx.turn.get_mut().previous_team() != 0
        && living_teams >= 2
        && tx.turn.get_mut().outcome.is_none()
    {
        let consumed = {
            let journal = tx.journal.get_mut();
            let round_statistics = tx.round_statistics.get_mut();
            let turn = tx.turn.get_mut();
            movement.transact_match(|services| {
                tx.common_audio.commentary(common_audio::CommentaryContext {
                    services,
                    journal,
                    statistics: round_statistics,
                    turn,
                    team_health: controller_team_health,
                    counts: &configuration.roster.counts[..configuration.teams.len()],
                })
            })?
        };
        if consumed {
            tx.registry_activity.get_mut().pending_278 = 100;
        }
        consumed
    } else {
        false
    };
    tx.action_attribution_end = if !commentary_consumed
        && !started_retreat
        && !mandatory
        && resolving
        && tx.turn.get_mut().previous_team() != 0
    {
        movement
            .transact_match(|services| tx.journal.get_mut().flush(services))
            .string_err()?;
        Some(tx.journal.get_mut().health_requests.len())
    } else {
        None
    };
    let mut environment_consumed = false;
    {
        let root_hud = tx.root_hud.get_mut();
        let environment_controller = tx.environment_controller.get_mut();
        let pending_278 = &mut tx.registry_activity.get_mut().pending_278;
        let journal = tx.journal.get_mut();
        let environment_rules = tx.environment_rules.get_mut();
        let turn_phase = tx.turn.get_mut().phase;
        movement.transact_match(|services| {
            let mut common = environment_rules::NormalEnvironmentHost {
                root_hud: Some(root_hud),
                registered_teams: configuration.teams.len(),
                controller: environment_controller,
                resources,
                action_pending: pending_278,
                terrain: &mut tx.final_terrain,
                terrain_changed: &mut tx.environment_terrain_changed,
                journal,
                effects: &mut tx.environment_effects,
                notices: &mut tx.environment_notices,
                envelope_output: &mut tx.environment_output,
            };
            let mut round = environment_rules::NormalRoundEnvironment {
                round: &mut tx.sudden_death,
                environment: environment_rules,
                services,
                common: &mut common,
            };
            round.advance_round(eligibility)?;
            //Terminal outcome takes precedence over sudden-death activation.
            //An environmental transition occupies this controller visit; it
            //cannot also choose a new owner or decrement a second turn clock.
            if !started_retreat
                && !mandatory
                && !commentary_consumed
                && matches!(
                    turn_phase,
                    w2_sim::hotseat_match::TurnPhase::Selecting
                        | w2_sim::hotseat_match::TurnPhase::Resolving
                )
                && living_teams >= 2
            {
                environment_consumed = round.settled_transition(
                    environment_rules::EnvironmentOptions::from_checked(configuration),
                )?
                    != w2_sim::environment_rules::SettledEnvironmentStep::Continue;
            }
            Ok::<_, String>(())
        })?;
    }
    let mut crate_drop_consumed = false;
    if !started_retreat
        && !mandatory
        && !commentary_consumed
        && !environment_consumed
        && resolving
        && living_teams >= 2
    {
        let previous_team = tx.turn.get_mut().previous_team();
        let sudden_death_active = tx.sudden_death.transition_delay != 0 || tx.sudden_death.active;
        let collision = tx.final_terrain.collision(resources);
        let entities = tx.entities.get_mut();
        let world = tx.world.get_mut();
        let registry_activity = tx.registry_activity.get_mut();
        let journal = tx.journal.get_mut();
        movement.transact_match(|services| {
            crate_drop_consumed = world_objects::controller_drop(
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
                (1..=configuration.teams.len())
                    .map(|advance| {
                        ((usize::from(previous_team) + advance - 1) % configuration.teams.len()) + 1
                    })
                    .find(|team| controller_team_health[*team - 1] > 0)
                    .ok_or("The settled crate caller has no living registered team.")?
                    as u8,
                sudden_death_active,
            )?;
            Ok::<_, String>(())
        })?;
    }
    //Fewer than2 eligible teams call439210 before clearing the owner.
    //Active timeout follows the actual ControlsEnded transition below.
    //The distinct4c4/queryword2 path already ran at its earlier actualsite.
    let terminal_slot =
        inventory_actions::retained_owner_slot(tx.controls.get_mut(), tx.turn.get_mut());
    if !utility_controller_retired && let Some(slot) = terminal_slot {
        let terminal_eligibility = !started_retreat
            && !mandatory
            && !environment_consumed
            && !crate_drop_consumed
            && settled
            && living_teams < 2;
        if terminal_eligibility {
            release_owner_416(movement, tx, slot)?;
            tx.turn.get_mut().finish_owner();
            utility_controller_retired = true;
            tx.clock.hide_after = true;
        }
    }
    let inventory_retiring_owner =
        if tx.turn.get_mut().phase == w2_sim::hotseat_match::TurnPhase::Active {
            tx.turn.get_mut().active
        } else {
            None
        };
    let countdown_before = tx.turn.get_mut().turn_ms;
    let controls_ended_before = tx.turn.get_mut().controls_ended;
    let mut turn_effect = if started_retreat || utility_controller_retired {
        w2_sim::hotseat_match::TurnEffect::None
    } else {
        tx.turn.get_mut().advance_with_team_health(
            &roster,
            actor_ready,
            mandatory || commentary_consumed || environment_consumed || crate_drop_consumed,
            controller_team_health,
        )
    };
    if controls_ended_before
        && !tx.turn.get_mut().controls_ended
        && tx.turn.get_mut().phase == w2_sim::hotseat_match::TurnPhase::Active
        && tx.turn.get_mut().active == inventory_retiring_owner
    {
        let slot = physical_slot(
            tx.turn
                .get_mut()
                .active
                .ok_or("Restored controls lost their owner.")?,
        );
        let journal = tx.journal.get_mut();
        *tx.focus_marker.get_mut() = movement.transact_match(|services| {
            inventory_actions::actor_controls_415(services, journal, slot)
        })?;
    }
    if let Some(position) = tx.journal.get_mut().controller_position {
        tx.common_audio.record_origin(position);
    }
    //The independent positive-to-zero cue precedes43aa40's warning arm.
    if inventory_retiring_owner.is_some()
        && countdown_before > 0
        && tx.turn.get_mut().turn_ms == 0
        && matches!(turn_effect, TurnEffect::ControlsEnded { .. })
    {
        tx.journal
            .get_mut()
            .retain_common_cue(
                common_audio::countdown_expiry(),
                &configuration.roster.counts[..configuration.teams.len()],
            )
            .string_err()?;
    }
    //43aa40 observes the actual post-decrement4d8 before439210 clears
    //its owner. These two retained cue words never advance the timer.
    if let Some((team, _)) = inventory_retiring_owner
        && let Some(cue) = tx
            .common_audio
            .observe_countdown(u32::from(team), tx.turn.get_mut().turn_ms)
            .map_err(str::to_owned)?
    {
        tx.journal
            .get_mut()
            .retain_common_cue(
                cue,
                &configuration.roster.counts[..configuration.teams.len()],
            )
            .string_err()?;
    }
    //Only Active timeout takes439210/416 here. Retreat expiry also
    //returns ControlsEnded, but its original event is414, not416.
    if matches!(turn_effect, TurnEffect::ControlsEnded { .. })
        && let Some((team, _)) = inventory_retiring_owner
    {
        //43ac92 chooses its reply from the SAME physical category9
        //traversal, using retained534/538, before439210 releases the owner.
        let cue = tx.common_audio.timeout_cue(
            u32::from(team),
            &tx.journal.get_mut().common_registry,
            movement.actors(),
        )?;
        tx.journal
            .get_mut()
            .retain_common_cue(
                cue,
                &configuration.roster.counts[..configuration.teams.len()],
            )
            .string_err()?;
        //The sole turn processor has now stored zero and emitted the
        //actual Active timeout. Dispatch416 before clearing its owner;
        //Retreat expiry keeps its distinct414 path above.
        let timeout_slot =
            inventory_actions::retained_owner_slot(tx.controls.get_mut(), tx.turn.get_mut());
        if let Some(slot) = timeout_slot {
            release_owner_416(movement, tx, slot)?;
            tx.turn.get_mut().finish_owner();
        }
        tx.clock.hide_after = true;
        super::super::super::controls::inventory::selection::retain_active_worm(
            &mut tx.controls.get_mut().inventory_active_worms,
            u32::from(team),
            0,
        )
        .string_err()?;
    }
    movement
        .transact_match(|services| tx.journal.get_mut().flush(services))
        .string_err()?;
    let suffix_switches = tx.actor_switches.get_mut()[statistics_switch_prefix..]
        .iter()
        .map(|(index, owner)| {
            index
                .checked_sub(statistics_prefix)
                .map(|index| (index, *owner))
                .ok_or("A statistics switch precedes the already observed prefix.")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let suffix_end = tx
        .action_attribution_end
        .map(|index| {
            index
                .checked_sub(statistics_prefix)
                .ok_or("The statistics attribution clear precedes its observed prefix.")
        })
        .transpose()?;
    tx.round_statistics.get_mut().stage_notices(
        &tx.journal.get_mut().health_requests[statistics_prefix..],
        &suffix_switches,
        suffix_end,
    )?;
    if let TurnEffect::Completed(outcome) = turn_effect {
        let (kind, selector, name) = match outcome {
            w2_sim::hotseat_match::TurnOutcome::Winner(team) => {
                let configured = configuration
                    .teams
                    .iter()
                    .find(|configured| configured.raw_team == team)
                    .ok_or("The winning caption has no configured team.")?;
                (
                    super::super::super::resources::root_captions::CaptionKind::Winner,
                    u32::from(team) + 0x10,
                    configured.name.as_slice(),
                )
            }
            w2_sim::hotseat_match::TurnOutcome::Draw => (
                super::super::super::resources::root_captions::CaptionKind::Draw,
                0x17,
                &[][..],
            ),
        };
        let root_hud = tx.root_hud.get_mut();
        movement.transact_match(|services| {
            root_hud.emit_variant(services, &resources.root_captions, kind, selector, name)
        })?;
    }
    //The terminal query includes THIS tick's received-damage notices.
    //415a10 is not health and is not a CPU/team-control flag.
    let terminal_cue = match turn_effect {
        TurnEffect::Completed(w2_sim::hotseat_match::TurnOutcome::Winner(team)) => {
            Some(common_audio::terminal_cue(
                u32::from(team),
                tx.round_statistics
                    .get_mut()
                    .team_received_damage(u32::from(team))?,
            ))
        }
        TurnEffect::Completed(w2_sim::hotseat_match::TurnOutcome::Draw) => {
            common_audio::draw_cue(u32::from(tx.turn.get_mut().previous_team()))
        }
        _ => None,
    };
    if let Some(cue) = terminal_cue {
        tx.journal
            .get_mut()
            .retain_common_cue(
                cue,
                &configuration.roster.counts[..configuration.teams.len()],
            )
            .string_err()?;
    }
    tx.cpu
        .get_mut()
        .reconcile_owner(configuration, tx.controls.get_mut())?;
    if tx.turn.get_mut().outcome.is_some() {
        tx.cpu.get_mut().finish_team(configuration)?;
    }
    if let TurnEffect::Started {
        team,
        worm: sequential_worm,
    } = turn_effect
    {
        turn_effect = turn_start::begin_turn(movement, tx, terrain, team, sequential_worm)?;
    }
    tx.turn_effect = turn_effect;
    if tx.mobility_installed {
        let active_slot = tx.turn.get_mut().active.map(physical_slot);
        let active_phase = matches!(
            tx.turn.get_mut().phase,
            w2_sim::hotseat_match::TurnPhase::Active | w2_sim::hotseat_match::TurnPhase::Retreat
        );
        movement
            .transact_match(|services| {
                for slot in 0..48 {
                    if services.actors()[slot].is_some() {
                        services.set_match_controlled(
                            slot,
                            active_slot == Some(slot) && active_phase,
                        )?;
                    }
                }
                Ok::<_, MovementSessionError>(())
            })
            .string_err()?;
    }
    {
        let journal = tx.journal.get_mut();
        let common_sprites = &mut tx.fire_state.get_mut().common_sprites;
        movement
            .transact_match(|services| {
                journal.flush(services)?;
                journal.drain_fall_sprites(common_sprites, true)?;
                Ok::<_, MovementSessionError>(())
            })
            .string_err()?;
    }
    Ok(())
}
