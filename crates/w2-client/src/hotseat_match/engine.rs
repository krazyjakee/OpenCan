//! One transactional terrain/movement/projectile owner for normal hotseat.
//!
//! Preparation supplies actual checked resources. Presentation borrows this
//! owner and never steps physics, reconstructs health, or edits collision rows.

pub(super) mod replay;
pub use replay::{CanonicalProjection, SNAPSHOT_VERSION};
mod actor_access;
mod blast;
use blast::settle_registered_blast;
mod camera_regions;
pub(in crate::hotseat_match) mod common_registry;
mod draw_tasks;
pub(in crate::hotseat_match) use draw_tasks::DrawTaskVisit;
pub(in crate::hotseat_match) mod ai;
pub(super) mod air_strikes;
pub(super) mod animals;
pub(super) mod clusters;
mod common_audio;
mod death;
mod direct_contact;
pub(super) mod environment_rules;
pub(super) mod fire_hazards;
mod firearm_world;
pub(super) mod firearms;
mod homing;
pub(super) mod idle_pose;
pub(super) mod inventory_actions;
mod launch;
pub(super) use launch::mode3_contact_cue;
use launch::{contacts, forces, launch_into};
pub(super) mod melee;
mod melee_host;
mod observe;
mod recovery;
mod request_journal;
pub(in crate::hotseat_match) mod root_hud;
mod selection_pause;
pub(super) mod special_weapons;
mod surrender_pose;
pub(in crate::hotseat_match) mod target_cursor;
mod terrain_changes;
pub(super) mod terrain_tools;
mod tick;
mod water;
pub use environment_rules::EnvironmentNotice;
pub(super) mod animal_actor;
mod animal_host;
pub(super) mod cheats;
pub(super) mod constraint_host;
mod fire_host;
pub(super) mod mobility_tools;
pub(super) mod ninja_rope;
pub(super) mod placed_actor;
pub(super) mod placed_explosives;
mod placed_host;
mod rope_host;
mod strike_host;
pub(super) mod world_objects;

use super::controls::{physical_slot, ready};
use super::{CheckedHotseatSetup, PreparedHotseatStart, PreparedMatchResources};
use super::{MatchAction, MatchCommand, MatchControls};
use std::cell::RefCell;
use w2_app::ValidationAcceptance;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::{
    BallisticBody, CollisionActor, MatchContacts, ProjectileContacts, ProjectileForces, Roster,
    TurnEffect, TurnState,
};
use w2_sim::motion_step::MotionVelocity;
use w2_sim::worm_movement::{
    MovementRequest, MovementSessionError, MovementTerrain, MovementTickReport,
    PreparedMovementSession,
};

mod projectile_pool;
use crate::StringErr;
pub use projectile_pool::{
    EntityKey, MAX_MATCH_PROJECTILES, MAX_PROJECTILE_POOL, POOL_BOUND, ProjectilePool, TERRAIN_KEY,
    entity_key, grave_key, is_audio_entity_key, is_projectile_key, projectile_key,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchProjectile {
    pub body: BallisticBody,
    pub weapon: usize,
    ///World entries have no weapon/profile/stock identity. Their weapon index
    ///is usize::MAX and must never be dereferenced by a family dispatcher.
    pub(super) world: Option<world_objects::WorldObjectState>,
    pub packet: [u32; 11],
    pub order: u64,
    pub homing: Option<w2_sim::homing_weapons::HomingState>,
    pub constructor_pending: bool,
    ///Actual435b40 construction sent427 for its nonzero first packet word.
    ///Its matching429 is observed when this same registry entry is destroyed.
    pub(super) team_task_notification: bool,
    /// Base413e50 retains3fd damage even on bodies without worm health.
    pub blast_damage: i32,
    pub remote: w2_sim::cluster_weapons::RemoteSelector,
    pub trail: w2_sim::cluster_weapons::ClusterTrailState,
    /// An ordered non-ballistic child in this SAME registry. When present,
    /// its task is the sole authoritative position/phase/lifetime; `body` is
    /// inactive compatibility storage and is neither stepped nor projected.
    pub dragon_ball: Option<w2_sim::melee::DragonBallTask>,
    pub flame: Option<w2_sim::fire_hazards::FlameState>,
    pub fire_spark: Option<w2_sim::fire_hazards::FireSparkState>,
    ///425870/425a60 nonphysical child; inactive body/weapon storage is never dispatched.
    pub common_debris: Option<w2_sim::common_effects::CommonDebris>,
    pub animal: Option<w2_sim::animal_weapons::AnimalState>,
    pub mine: Option<w2_sim::placed_explosives::MineState>,
    pub mine_word_9c: i32,
    pub physical_rank: u32,
    pub animal_loop: Option<u32>,
    pub(super) strike_carrier: Option<w2_sim::air_strikes::CarrierState>,
    pub(super) strike_payload: bool,
    pub(super) strike_sprite: Option<w2_sim::air_strikes::StrikeSpriteState>,
}

///Actual clock-target notifications surrounding this controller work visit.
///They are emitted by the committed transaction, never inferred by painting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClockWork {
    pub hide_before: bool,
    pub hide_after: bool,
    pub show_after: bool,
}

type AnnouncementForView = (u32, i32, u32, Vec<u8>);

#[derive(Clone, Debug)]
pub struct MatchTickReceipt {
    ///Ordered frozen41a540 producer observations. Stock is filtered per view.
    pub actor_statuses: Vec<(usize, super::ActorStatus)>,
    pub movement: MovementTickReport,
    /// Provisional emissions become visible only with this successful receipt.
    pub requests: Vec<(usize, MovementRequest)>,
    /// Full notifications, indexed into the same ordered committed receipt.
    pub health_requests: Vec<(usize, w2_sim::worm_movement::MovementHealthRequest)>,
    pub blasts: Vec<MatchBlast>,
    pub terrain_changed: bool,
    /// Five raw45c000 words, addressed by ordered tag13 request records.
    pub fire_effects: Vec<[u32; 5]>,
    ///Source-qualified queued/direct calls, indexed by FIFO marker19.
    pub common_cues: Vec<super::common_audio::CommonCue>,
    pub entity_effects: Vec<(usize, u64, [u32; 2], [u32; 5])>,
    pub world_water_effects: Vec<world_objects::WorldWaterEffect>,
    pub world_pickups: Vec<world_objects::WorldPickupNotice>,
    pub world_drops: Vec<world_objects::WorldDropNotice>,
    ///Committed407d30 unlocks; presentation never advances these counters/RNG.
    pub inventory_unlocks: Vec<(u8, super::controls::inventory::delays::DelayUnlock)>,
    pub turn_activation: Option<super::controls::inventory::activation::TurnActivationNotice>,
    ///Ordered manual41e attribution changes within the same committed work.
    pub actor_switches: Vec<(usize, [u32; 2])>,
    ///Committed core412/413/41e/3f7 delivery; display-only, outside canonical state.
    pub camera_quiet_reset: bool,
    pub launches: Vec<(usize, [u32; 11])>,
    ///Full original rope424 payload, retained beside its ordered common marker.
    pub rope_uses: Vec<(usize, [u32; 8])>,
    /// Controller emissions become visible only after the complete tick commits.
    pub environment_effects: Vec<[u32; 5]>,
    pub environment_notices: Vec<EnvironmentNotice>,
    pub turn: TurnEffect,
    pub clock: ClockWork,
    /// Original controller replay decision BEFORE round/crate/next-turn work.
    /// Some(health-notice prefix length, living-team count) is an observation
    /// of this successful transaction, never a presentation-supplied gate.
    pub action_replay_boundary: Option<(usize, u8)>,
    ///43aa40 resets metrics after health acknowledgement or death selection;
    ///index separates earlier/later synchronous notices within this same tick.
    pub action_replay_metrics_reset: Option<usize>,
    ///43b430/43b43a clear prior48c/490 after final actor completion and
    ///before environment/drop work. Health/death acknowledgement returns
    ///earlier, so this is distinct from the replay-predicate boundary.
    pub action_attribution_end: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchBlast {
    pub position: GroundPosition,
    pub power: i32,
    pub impulse_percent: i32,
    ///Nonzero45cfa0 final word. Only436db0 supplies1; base413e50 then sends
    ///3fe with each receiver's `damage*100/power` to the controller.
    pub percentage_notice: bool,
}

///Committed3ed cue sidecars from the same bounded match journal. No work
///report, fixed tick or actor input is manufactured for a base-only admission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseEventReceipt {
    pub tick: w2_sim::TickIndex,
    pub requests: Vec<(usize, MovementRequest)>,
    pub fire_effects: Vec<[u32; 5]>,
    pub entity_effects: Vec<(usize, u64, [u32; 2], [u32; 5])>,
    pub common_cues: Vec<super::common_audio::CommonCue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct EnvironmentBaseCheckpoint {
    movement: Box<PreparedMovementSession<48>>,
    scene_tasks: environment_rules::SceneTasks,
    actor_draw: [super::controls::actor_draw::ActorDrawState; 48],
    actor_camera_refresh: u64,
    projectiles: ProjectilePool,
    sequence: u64,
    fire_state: fire_host::FireRegistryState,
    draw_tasks: draw_tasks::DrawTasks,
    common_registry: common_registry::CommonRegistry,
}

#[derive(Clone)]
pub struct MatchCore {
    /// Derived replay-cache invalidation only; never authoritative state.
    terrain_cache_revision: u64,
    pub acceptance: ValidationAcceptance,
    pub configuration: CheckedHotseatSetup,
    pub resources: PreparedMatchResources,
    movement: Box<PreparedMovementSession<48>>,
    projectiles: ProjectilePool,
    pub(in crate::hotseat_match) round_statistics: crate::round_series::statistics::MatchStatistics,
    common_registry: common_registry::CommonRegistry,
    draw_tasks: draw_tasks::DrawTasks,
    pub turn: TurnState,
    pub controls: MatchControls,
    ///Actual shared274, initialized by4403e0. Only43aa40's admitted controller
    ///prefix advances this staged counter; it is not turn/registry/wall time.
    active_elapsed_ms: u32,
    common_audio: common_audio::CueState,
    cpu: ai::CpuMatchState,
    forced_draw: bool,
    pending_sudden_death: bool,
    ///444270 typed-word flags (bit = code), sent by4455b0 as3f5 at the next
    ///live dispatch; a failed tick keeps them on the committed owner.
    pending_cheats: u8,
    deaths: death::DeathState,
    projectile_sequence: u64,
    kamikaze_started: bool,
    fire_state: fire_host::FireRegistryState,
    /// Shared3130..3140 output of45cc70, replaced transactionally.
    focus_marker: [u32; 5],
    strike_focus: [u32; 5],
    mine_deck: w2_sim::placed_explosives::MineDudDeck,
    registry_activity: placed_host::RegistryActivity,
    world: world_objects::WorldMatchState,
    pub(super) environment_rules: w2_sim::environment_rules::EnvironmentRules,
    pub(super) sudden_death: w2_sim::environment_rules::SuddenDeathRules,
    pub(super) environment_envelope: w2_sim::environment_rules::EnvelopeState,
    environment_health_bars: w2_sim::environment_rules::TeamHealthBars<6>,
    root_hud: root_hud::RootHud,
    pub(in crate::hotseat_match) environment_controller: environment_rules::EnvironmentController,
    pub(in crate::hotseat_match) environment_scene_tasks: environment_rules::SceneTasks,
}

impl MatchCore {
    pub fn new(start: PreparedHotseatStart) -> Self {
        let controls = MatchControls::new(&start.configuration);
        let round_statistics =
            crate::round_series::statistics::MatchStatistics::new(&start.configuration);
        let environment_rules = w2_sim::environment_rules::EnvironmentRules::new(
            start.movement.environment().waterline,
        );
        let sudden_death =
            w2_sim::environment_rules::SuddenDeathRules::new(start.configuration.round_seconds);
        let environment_controller = environment_rules::EnvironmentController::new(
            if start.configuration.force_borders {
                1
            } else {
                start.resources.terrain.opaque_scalar()
            },
            start.configuration.worm_selection_mode,
        );
        let roster = Roster::observe(start.movement.actors(), start.configuration.roster.counts);
        let mut environment_health_bars =
            w2_sim::environment_rules::TeamHealthBars::new(core::array::from_fn(|team| {
                roster.team_health(team as u8 + 1)
            }));
        //Only registered teams have original scorebar children. Spare backing
        //cells must not interpolate fictitious full bars or retain shared278.
        for team in start.configuration.teams.len()..6 {
            environment_health_bars.displayed[team] = 0;
            environment_health_bars.targets[team] = 0;
        }
        let mut common_registry = common_registry::CommonRegistry::new();
        let mut draw_tasks = draw_tasks::DrawTasks::default();
        //The same prepared constructor order: team/worm actors, then initial
        //world appearances. Mutable rank is separate from their source slots.
        for (slot, actor) in start.movement.actors().iter().enumerate() {
            if actor.is_some() {
                common_registry
                    .insert(common_registry::RegistryEntity::Actor { slot: slot as u8 })
                    .expect("prepared actor capacity");
                draw_tasks
                    .insert(
                        common_registry::RegistryEntity::Actor { slot: slot as u8 },
                        [2, (slot / 8 + 1) as u32],
                    )
                    .expect("prepared actor task parent");
            }
        }
        for event in &start.world.registry_events {
            if let common_registry::RegistryEvent::Insert { entity, kind, .. } = *event {
                match kind {
                    common_registry::RegistrationKind::PhysicalFront => {
                        common_registry
                            .insert(entity)
                            .expect("checked initial shared registry capacity");
                    }
                    common_registry::RegistrationKind::PhysicalAppend => {
                        common_registry
                            .append(entity)
                            .expect("checked initial shared registry capacity");
                    }
                    common_registry::RegistrationKind::NonPhysical => {}
                }
            }
        }
        draw_tasks
            .apply(&start.world.registry_events)
            .expect("checked initial world task parents");
        let root_hud = root_hud::RootHud::new(start.configuration.teams.len())
            .expect("checked registered root HUD team capacity");
        Self {
            terrain_cache_revision: 0,
            acceptance: start.acceptance,
            configuration: start.configuration,
            resources: start.resources,
            movement: start.movement,
            turn: start.turn,
            projectiles: start.world.entries,
            common_registry,
            draw_tasks,
            controls,
            round_statistics,
            active_elapsed_ms: 0,
            common_audio: common_audio::CueState::default(),
            cpu: ai::CpuMatchState::default(),
            forced_draw: false,
            pending_sudden_death: false,
            pending_cheats: 0,
            deaths: death::DeathState::new(),
            projectile_sequence: start.world.sequence,
            world: start.world.state,
            kamikaze_started: false,
            fire_state: fire_host::FireRegistryState::default(),
            focus_marker: [0; 5],
            strike_focus: [0; 5],
            mine_deck: w2_sim::placed_explosives::MineDudDeck::original(),
            registry_activity: placed_host::RegistryActivity::default(),
            environment_rules,
            sudden_death,
            environment_envelope: w2_sim::environment_rules::EnvelopeState::default(),
            environment_health_bars,
            root_hud,
            environment_controller,
            environment_scene_tasks: environment_rules::SceneTasks::default(),
        }
    }

    ///Explicit original3ed dispatch, independent of ordinary work and drawing.
    ///The normal runtime records this dispatch in its existing replay stream.
    ///The supplied optional emission is the owned scene caller's five words.
    ///`outer_9dd8` is the admitted outer presentation word read before this
    ///visit's446a60 completion; it only selects the41b06b idle phrase.
    pub fn environment_base_event(
        &mut self,
        emission: Option<[i32; 5]>,
        outer_9dd8: Option<u32>,
    ) -> Result<BaseEventReceipt, String> {
        let mut scene_tasks = self.environment_scene_tasks;
        let mut projectiles = self.projectiles.clone();
        let mut sequence = self.projectile_sequence;
        let mut fire_state = self.fire_state;
        let mut controls = self.controls;
        let mut turn = self.turn;
        let mut graves = self.deaths.graves;
        let mut changes = terrain_changes::TerrainChanges::default();
        let mut terrain = terrain_changes::LazyStagedTerrain::default();
        let mut journal =
            request_journal::MatchRequestJournal::with_registry(&self.common_registry);
        let mut draw_tasks = self.draw_tasks.clone();
        let tick = self.movement.next_tick();
        self.movement.transact_match(|services| {
            //426430 constructs task[5,0] before Scene[12,0].412000 drains
            //all its actual children (including same-broadcast newborns) first.
            fire_host::dispatch(
                services,
                &self.resources,
                &self.configuration,
                &mut controls,
                &mut turn,
                &mut projectiles,
                &mut sequence,
                &mut graves,
                &mut changes,
                &mut terrain,
                &mut journal,
                &mut fire_state,
                fire_host::FireEvent::BaseChildren {
                    tasks: &draw_tasks,
                    scene: &mut scene_tasks,
                },
            )?;
            //45b1b0's3ed arm emits and returns, without412000. A newly
            //admitted child therefore first receives3ed on the next base event.
            if let Some(packet) = emission {
                scene_tasks.emit_recorded(
                    packet,
                    services.environment().waterline,
                    &mut journal,
                )?;
            }
            draw_tasks.apply_tasks(&journal.task_events)?;
            Ok::<_, String>(())
        })?;
        self.environment_scene_tasks = scene_tasks;
        self.projectiles = projectiles;
        self.projectile_sequence = sequence;
        self.fire_state = fire_state;
        self.controls = controls;
        self.turn = turn;
        self.deaths.graves = graves;
        self.draw_tasks = draw_tasks;
        //41a sets every actor's1b0 when43aa40 installs the retreat countdown
        //(the only Retreat entry); 439210's41b clears it as Retreat resolves.
        let retreat_1b0 = self.turn.phase == w2_sim::hotseat_match::TurnPhase::Retreat;
        for (slot, actor) in self.movement.actors().iter().enumerate() {
            if let Some(actor) = actor {
                let eligible = actor.words().control.word_13c != 0
                    && actor.tools().word_140 == 0
                    && actor.tools().roster_f00 == 0
                    && super::controls::ready(actor);
                let restored = self.controls.actor_draw[slot].base_event(eligible);
                //41b042..41b09e, before the41b0b3 restore: with140 and1b0
                //clear, the idle worm queues Hello14 (outer9dd8 bit0 clear) or
                //ComeOnThen08 (set) at priority8, unity words and final0. The
                //outer word is presentation state: it draws no gameplay RNG.
                //An unavailable word keeps the phrase silent, never guessed.
                if restored
                    && !retreat_1b0
                    && let Some(outer) = outer_9dd8
                {
                    journal
                        .retain_detached(
                            slot,
                            MovementRequest {
                                tag: 20,
                                words: [if outer & 1 == 0 { 0x14 } else { 0x08 }, 8, 1],
                            },
                        )
                        .string_err()?;
                }
                //41b126 sets30c only on this real3ed restoration and only
                //when BOTH actual403db0 descriptor flags are clear.
                let physical = self.controls.animal_actor[slot].selected_168;
                let classified = (physical != 0)
                    .then(|| {
                        self.configuration
                            .weapons
                            .iter()
                            .position(|weapon| weapon.id.value() == physical)
                    })
                    .flatten();
                let camera_refresh = match classified {
                    Some(index) => {
                        !super::controls::fuse::selectable(&self.configuration, index)
                            && !super::controls::bounce::selectable(&self.configuration, index)
                    }
                    None => physical == 0,
                };
                if restored && camera_refresh {
                    self.registry_activity.request_actor_camera_refresh(slot);
                }
            }
        }
        self.common_registry = journal.common_registry;
        //4269d0 constructs task7 after Teams.404ad0 advances its records
        //once on this same3ed; later ordinary3ea emissions wait until next3ed.
        self.fire_state.common_sprites.advance();
        Ok(BaseEventReceipt {
            tick,
            requests: journal.requests,
            fire_effects: journal.fire_effects,
            entity_effects: journal.entity_effects,
            common_cues: journal.common_cues,
        })
    }

    /// Actual constructor placement check, using impact|terrain before the
    /// full physics mask is installed. A blocked launch queues its explosion
    /// for the original entity event stage, rather than relocating its muzzle.
    #[cfg(test)]
    pub(crate) fn launch(&mut self, weapon: usize, packet: [u32; 11]) -> Result<usize, String> {
        if self
            .configuration
            .weapons
            .get(weapon)
            .is_some_and(|weapon| weapon.strike.is_some())
        {
            let mut projectiles = self.projectiles.clone();
            let mut sequence = self.projectile_sequence;
            let mut controls = self.controls;
            let mut turn = self.turn;
            let mut graves = self.deaths.graves;
            let mut fire = self.fire_state;
            let mut focus = self.strike_focus;
            let mut busy = false;
            let mut changes = terrain_changes::TerrainChanges::default();
            let mut terrain = terrain_changes::LazyStagedTerrain::default();
            let mut journal =
                request_journal::MatchRequestJournal::with_registry(&self.common_registry);
            let mut draw_tasks = self.draw_tasks.clone();
            let mut movement = self.movement.clone();
            let slot = movement.transact_match(|services| {
                let slot = strike_host::register_carrier(
                    &self.configuration,
                    &mut projectiles,
                    &mut sequence,
                    weapon,
                    packet,
                    &mut journal,
                )?
                .ok_or("The strike carrier registry is full.")?;
                let mut active = projectiles[slot].expect("registered carrier");
                let keep = strike_host::carrier_visit(
                    services,
                    &self.resources,
                    &self.configuration,
                    &mut controls,
                    &mut turn,
                    &mut projectiles,
                    &mut sequence,
                    &mut graves,
                    &mut changes,
                    &mut terrain,
                    &mut journal,
                    &mut fire,
                    &mut focus,
                    &mut busy,
                    slot,
                    &mut active,
                    true,
                )?;
                projectiles[slot] = keep.then_some(active);
                Ok::<_, String>(slot)
            })?;
            draw_tasks.apply_tasks(&journal.task_events)?;
            self.movement = movement;
            self.draw_tasks = draw_tasks;
            if let Some(terrain) = terrain.into_staged() {
                self.resources
                    .terrain
                    .replace_match_rows(terrain.collision)
                    .string_err()?;
                self.resources.cluster_terrain = terrain.cluster;
                self.terrain_cache_revision = self.terrain_cache_revision.wrapping_add(1);
            }
            self.projectiles = projectiles;
            self.projectile_sequence = sequence;
            self.controls = controls;
            self.turn = turn;
            self.deaths.graves = graves;
            self.fire_state = fire;
            self.strike_focus = focus;
            self.common_registry = journal.common_registry;
            return Ok(slot);
        }
        let mut journal =
            request_journal::MatchRequestJournal::with_registry(&self.common_registry);
        let mut draw_tasks = self.draw_tasks.clone();
        let mut projectiles = self.projectiles.clone();
        let mut sequence = self.projectile_sequence;
        let slot = launch_into(
            &self.configuration,
            &self.resources,
            self.movement.actors(),
            &mut projectiles,
            &mut sequence,
            None,
            weapon,
            packet,
            &mut journal,
        )?;
        draw_tasks.apply_tasks(&journal.task_events)?;
        self.projectiles = projectiles;
        self.projectile_sequence = sequence;
        self.draw_tasks = draw_tasks;
        self.common_registry = journal.common_registry;
        Ok(slot)
    }

    /// Accepted20ms body/input/control/event transaction. All body state and RNG
    /// are staged; destructive terrain writes follow every fallible operation.
    /// The action/death controller consumes this owner before normal installation.
    #[cfg(test)]
    pub(crate) fn advance(
        &mut self,
        commands: &[w2_sim::worm_movement::MovementCommand],
    ) -> Result<MatchTickReceipt, String> {
        let commands: Vec<_> = commands
            .iter()
            .map(|command| MatchCommand {
                actor_slot: command.actor_slot,
                action: MatchAction::Movement(command.tag),
            })
            .collect();
        self.advance_commands(&commands)
    }

    ///447dd0's confirmed Draw is terminal without changing health or stock.
    pub(in crate::hotseat_match) fn force_draw(&mut self) -> Result<(), String> {
        if !self.draw_request_available() {
            return Err(
                "Draw is unavailable in this match context or the match has already ended.".into(),
            );
        }
        self.turn.phase = w2_sim::hotseat_match::TurnPhase::Complete;
        self.turn.outcome = Some(w2_sim::hotseat_match::TurnOutcome::Draw);
        self.forced_draw = true;
        Ok(())
    }
    pub(in crate::hotseat_match) fn request_sudden_death(&mut self) -> Result<(), String> {
        if !self.sudden_death_request_available() {
            return Err("Sudden death has already been requested or the match has ended.".into());
        }
        self.pending_sudden_death = true;
        Ok(())
    }
    ///444270 also wants shared9d33 (GAMEc4b, the scheme's secret-weapons
    ///byte) and lets code4 through in network play. The port admits typed
    ///words in every local match outside missions, and none online.
    pub(in crate::hotseat_match) fn cheat_codes_available(&self) -> bool {
        self.configuration.match_menu_scope == super::MatchMenuScope::LocalHotseat
    }
    ///A recognised typed word. Repeating a pending code is the same single
    ///flag, as444270 only stores1 again.
    pub(in crate::hotseat_match) fn activate_cheat(&mut self, raw: u8) -> Result<(), String> {
        let code = w2_sim::cheat_codes::CheatCode::from_raw(raw)
            .ok_or("This is not one of the seven original cheat words.")?;
        if !self.cheat_codes_available() {
            return Err("Cheat words work only in local matches outside missions.".into());
        }
        if code == w2_sim::cheat_codes::CheatCode::Two && !self.forced_shower_prepared() {
            return Err("Super Shopper needs Secret weapons turned on in the scheme.".into());
        }
        self.pending_cheats |= 1 << raw;
        Ok(())
    }
    ///Word 2's 439c80 shower deals from the 4403e0 special bag. The original
    ///only reads typed words with OPT27 set, when Start prepares every weapon
    ///in that bag. The port reads them in other local matches too, where the
    ///bag's weapons may be unprepared and collecting one would fault (#95).
    fn forced_shower_prepared(&self) -> bool {
        let bag = &self.world.registry.forced.bag;
        bag.available()
            .iter()
            .chain(bag.dealt())
            .all(|choice| match choice {
                w2_sim::world_objects::CrateChoice::Sentinel => true,
                w2_sim::world_objects::CrateChoice::Weapon(raw) => self
                    .configuration
                    .weapons
                    .iter()
                    .any(|weapon| weapon.id.value() == u32::from(*raw)),
            })
    }
    pub(in crate::hotseat_match) fn draw_request_available(&self) -> bool {
        self.configuration.match_menu_scope.outcome_commands() && self.turn.outcome.is_none()
    }
    pub(in crate::hotseat_match) fn forced_draw(&self) -> bool {
        self.forced_draw
    }
    pub(in crate::hotseat_match) fn sudden_death_request_available(&self) -> bool {
        //447460 checks query7d2 word2;43b8f0 produces4a4||4a8.
        self.configuration.match_menu_scope.outcome_commands()
            && self.turn.outcome.is_none()
            && !self.pending_sudden_death
            && self.sudden_death.transition_delay == 0
            && !self.sudden_death.active
    }

    #[cfg(test)]
    pub(crate) fn advance_commands(
        &mut self,
        commands: &[MatchCommand],
    ) -> Result<MatchTickReceipt, String> {
        self.advance_commands_with_camera(commands, false)
    }

    ///The actual replay envelope is a view input, never a recorded command.
    ///Recorded deterministic replay without a visible envelope uses false.
    pub(in crate::hotseat_match) fn advance_commands_with_camera(
        &mut self,
        commands: &[MatchCommand],
        replay_a788: bool,
    ) -> Result<MatchTickReceipt, String> {
        tick::advance_commands_with_camera(self, commands, replay_a788)
    }
}
