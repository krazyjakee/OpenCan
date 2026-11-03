//! One transactional terrain/movement/projectile owner for normal hotseat.
//!
//! Preparation supplies actual checked resources. Presentation borrows this
//! owner and never steps physics, reconstructs health, or edits collision rows.

pub(super) mod replay;
pub use replay::{CanonicalProjection, SNAPSHOT_VERSION};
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
    TurnEffect, TurnState, clear_ordinary_crater,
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
        let mut terrain = changes.stage(&self.resources)?;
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
            let mut terrain = changes.stage(&self.resources)?;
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
            self.resources
                .terrain
                .replace_match_rows(terrain.collision)
                .string_err()?;
            self.resources.cluster_terrain = terrain.cluster;
            self.terrain_cache_revision = self.terrain_cache_revision.wrapping_add(1);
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
        if commands.len() > w2_sim::worm_movement::MAX_MOVEMENT_ACTIONS {
            return Err("The match command queue is full.".to_owned());
        }
        for command in commands {
            //External/direct commands have human provenance. CPU411 is emitted
            //only by the staged task below, before any family dispatch or RNG.
            if matches!(command.action, MatchAction::CpuTarget(_)) {
                return Err("CPU target input origin".to_owned());
            }
            if self
                .configuration
                .cpu_team((command.actor_slot / 8 + 1) as u8)
            {
                return Err(
                    "A computer-controlled team does not accept human gameplay commands.".into(),
                );
            }
            if self
                .movement
                .actors()
                .get(command.actor_slot)
                .and_then(Option::as_ref)
                .is_none()
            {
                return Err("The match command targets an unavailable worm.".to_owned());
            }
        }
        let mut movement = self.movement.clone();
        let cpu = RefCell::new(self.cpu.clone());
        let mut active_elapsed_ms = self.active_elapsed_ms;
        let results_progress = RefCell::new(self.round_statistics.results.clone());
        let mut common_audio = self.common_audio;
        let mut utility_controller_retired = false;
        let mut environment_rules = self.environment_rules;
        let mut sudden_death = self.sudden_death;
        //445720 consumes the menu latch before the next live3ea dispatch.
        //Failure keeps the pending request on the committed owner.
        if self.pending_sudden_death {
            sudden_death.expire_round();
        }
        let mut environment_envelope = self.environment_envelope;
        let mut environment_health_bars = self.environment_health_bars;
        let mut root_hud = self.root_hud.clone();
        let actor_statuses = RefCell::new(Vec::new());
        //4455b0 sends each pending typed-word flag as3f5 before the next live
        //3ea dispatch; 428650/439c80 install their shared words at once.
        let mut cheat_controls = self.controls;
        let mut cheat_world = self.world;
        cheats::deliver(
            self.pending_cheats,
            &mut movement,
            &mut cheat_controls,
            &mut cheat_world,
            &mut root_hud,
        )?;
        let mut environment_controller = self.environment_controller;
        let removal_y = environment_controller.removal_y;
        let mut environment_effects = Vec::new();
        let mut environment_notices = Vec::new();
        let mut environment_output = None;
        let nuclear_state = RefCell::new((&mut environment_rules, &mut environment_controller));
        let has_mobility = self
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
        let mobility_installed = self
            .configuration
            .roster
            .counts
            .iter()
            .any(|&count| count != 0);
        let world = RefCell::new(cheat_world);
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
                            self.turn.active.map(physical_slot) == Some(slot)
                                && matches!(
                                    self.turn.phase,
                                    w2_sim::hotseat_match::TurnPhase::Active
                                        | w2_sim::hotseat_match::TurnPhase::Retreat
                                ),
                        )
                        .string_err()?;
                }
                Ok::<_, String>(())
            })?;
        }
        let projectiles = self.projectiles.clone();
        let projectile_sequence = self.projectile_sequence;
        let death::DeathState {
            mut requested,
            mut animation,
            graves,
            mut water_bubbles,
        } = self.deaths;
        let mut completed_death = None;
        let mut drowned = Vec::new();
        let controls = RefCell::new(cheat_controls);
        let turn = RefCell::new(self.turn);
        let launches = RefCell::new(Vec::new());
        let rope_uses = RefCell::new(Vec::new());
        let mobility_dispatched = RefCell::new(Vec::new());
        let mut shot_finished = false;
        let input_shot_finished = core::cell::Cell::new(false);
        let manual_activation = RefCell::new(None);
        let actor_switches = RefCell::new(Vec::new());
        let action_error = RefCell::new(None);
        let mut journal_storage =
            request_journal::MatchRequestJournal::with_registry(&self.common_registry);
        journal_storage.controller_position = common_audio.reply_origin();
        let journal = RefCell::new(&mut journal_storage);
        let blasts = RefCell::new(terrain_changes::TerrainChanges::default());
        let terrain = MovementTerrain::new(
            self.resources.terrain.mask(),
            self.resources.worm.mask(),
            self.resources.worm.offset.0,
            self.resources.worm.offset.1,
        );
        let registry_counter = movement.registry_counter();
        let registry_activity = RefCell::new({
            let mut activity = self.registry_activity;
            activity.begin_accepted_drain();
            //Fresh ordinary frontend GAME+c5c survives its bounded final
            //team shuffle as0, then440724 copies it to shared9d44. Mission
            //and network imports have no admitted local-byte bridge here.
            activity.set_actor_camera_context(
                (self.configuration.match_menu_scope == super::MatchMenuScope::LocalHotseat)
                    .then_some(placed_host::ActorCameraViewContext {
                        raw_local_kind_9d44: 0,
                        raw_replay_a788: u32::from(replay_a788),
                    }),
            );
            activity
        });
        //Copies are provisional view observations at the exact common
        //suffix, consumed once at successful completion of this physical visit.
        let camera_suffix: RefCell<Vec<Option<w2_sim::worm_movement::PreparedControl>>> =
            RefCell::new(vec![None; w2_sim::hotseat_match::MATCH_WORMS]);
        let camera_bounds = [
            self.environment_controller.left_fixed,
            (1920_i32 << 16).wrapping_sub(self.environment_controller.left_fixed),
            self.environment_controller.top_fixed,
        ];
        let mine_deck = RefCell::new(self.mine_deck);
        let mine_busy = RefCell::new(false);
        let configuration = &self.configuration;
        let resources = &self.resources;
        let entities = RefCell::new((projectiles, projectile_sequence, graves));
        //4459eb..445a16 clears active flags before3e9, retaining coordinates.
        //Stage both aliases here so a rejected transaction keeps prior focus.
        let focus_marker = RefCell::new({
            let mut region = self.focus_marker;
            region[0] = 0;
            region
        });
        let strike_focus = RefCell::new({
            let mut region = self.strike_focus;
            region[0] = 0;
            region
        });
        let carrier_busy = RefCell::new(false);
        let kamikaze_started = RefCell::new(self.kamikaze_started);
        let fire_state = RefCell::new(self.fire_state);
        let scene_tasks = RefCell::new(self.environment_scene_tasks);
        let world_water_effects = RefCell::new(Vec::new());
        let world_pickups = RefCell::new(Vec::new());
        let mut world_drops = Vec::new();
        //The same staged owner produces CPU intents before accepted work.
        //Its local history and shared draws roll back with every other owner.
        let generated = movement.transact_match(|services| {
            if cpu.borrow().active_team.is_none() {
                return Ok(Vec::new());
            }
            let controls = controls.borrow();
            let turn = turn.borrow();
            let entities = entities.borrow();
            let mut frame = ai::world::World::new(
                services,
                ai::world::Inputs {
                    configuration,
                    resources,
                    controls: &controls,
                    turn: &turn,
                    entries: &entities.0,
                    graves: &entities.2,
                    registry: &self.common_registry,
                    sudden_death: &sudden_death,
                    statistics: &self.round_statistics,
                    registry_counter,
                },
            )?;
            cpu.borrow_mut().produce(&mut frame)
        })?;
        let generated_count = generated.len();
        let commands = generated
            .into_iter()
            .chain(commands.iter().copied())
            .collect::<Vec<_>>();
        if commands.len() > w2_sim::worm_movement::MAX_MOVEMENT_ACTIONS {
            return Err("The combined human/CPU command queue is full.".into());
        }
        //4509f0 worm sweeps consult the registered world bodies' current state
        //and queue their velocity writes before those bodies' own visits.
        let world_obstacles = world_objects::worm_obstacles(&entities.borrow().0, resources)?;
        let world_contact_effects =
            RefCell::new(w2_sim::worm_movement::WorldContactEffects::default());
        let report = movement
            .tick_with_match_contacts(
                terrain,
                &world_obstacles,
                &world_contact_effects,
                &[],
                |services| {
                    let mut entities=entities.borrow_mut();
                    let (projectiles,sequence,graves)=&mut *entities;
                    for &(slot, velocity) in world_contact_effects.borrow().entries() {
                        if let Some(Some(entry)) = projectiles.get_mut(slot) {
                            entry.body.velocity = velocity;
                        }
                    }
                    let mut changes=blasts.borrow_mut();
                    let mut marker=focus_marker.borrow_mut();
                    let physical_stage=RefCell::new(changes.stage(resources)
                        .map_err(|_|MovementSessionError::Bounds("physical current terrain"))?);
                    let mut contacts = animal_host::StagedContacts {
                        inner:contacts(resources, services.actors())
                            .map_err(|_| MovementSessionError::Bounds("match collision footprints"))?,
                        stage:&physical_stage,resources,world:world_objects::WorldContactView::empty(),
                    };
                    for slot in 0..MAX_PROJECTILE_POOL {
                        //A constructor in this visit may extend the pool; later slots are
                        //visited in the same pass exactly as later prefix slots were.
                        if slot >= projectiles.len() {break;}
                        let Some(mut projectile)=projectiles[slot] else {continue;};
                        if projectile.common_debris.is_some() || projectile.fire_spark.is_some() {
                            //These address5 tasks receive3ed after physical bodies, in retained order.
                            continue;
                        }
                        let selector=if let Some(world)=projectile.world {world.footprint_selector()}
                        else if projectile.strike_payload {
                            configuration.weapons[projectile.weapon].strike
                                .expect("checked registered strike").payload.visual().footprint_selector
                        }else{3};
                        let holder=resources.projectile_footprint(selector)
                            .map_err(|_|MovementSessionError::Bounds("projectile footprint selection"))?;
                        contacts.world=world_objects::WorldContactView::new(projectiles,slot,selector);
                        contacts.inner.set_projectile(holder.mask(),holder.offset)
                            .map_err(|_|MovementSessionError::Bounds("projectile footprint preparation"))?;
                        if projectile.dragon_ball.is_some() || projectile.flame.is_some() || projectile.strike_carrier.is_some() {continue;}
                        let force=forces(configuration,services.environment().force_x,registry_counter,slot,
                            [services.environment().waterline,removal_y]);
                        if let Some(state)=projectile.mine {
                            placed_explosives::normal_mine_physics(&mut projectile.body,&state,force,&mut contacts,
                                |[cue,x,y,last]|journal.borrow_mut().retain_entity_effect(projectile_key(slot),projectile.order,
                                    [projectile.packet[0],projectile.packet[1]],[cue,0,x,y,last]).map_err(|error|error.to_string()))
                                .map_err(|_|MovementSessionError::Bounds("mine shared physics/contact"))?;
                        } else if let Some(mut state)=projectile.animal {
                            let settings=if projectile.world==Some(world_objects::WorldObjectState::BreakupSheep) {
                                world_objects::breakup_settings()
                            } else {configuration.weapons[projectile.weapon].animal
                                .ok_or(MovementSessionError::Bounds("animal checked profile"))?};
                            projectile.body.advance_physics_with_contact(force,&mut contacts,|body,contacts,hit,edge| {
                                let mut host=animal_host::NormalAnimalContext {
                                    scene_tasks: &mut scene_tasks.borrow_mut(),
                                    configuration,
                                    effects: fire_host::CommonEffects {sequence, state: &mut fire_state.borrow_mut()},
                                    services,resources,controls:&mut controls.borrow_mut(),
                                    turn:&mut turn.borrow_mut(),projectiles,graves,
                                    changes:&mut changes,journal:&mut journal.borrow_mut(),
                                    marker:&mut marker,body,contacts,packet:projectile.packet,order:projectile.order,
                                    loop_cue:&mut projectile.animal_loop,registry_slot:slot,
                                };
                                animals::NormalAnimalBody{settings:&settings,state:&mut state,
                                    packet_owner:projectile.packet[0]}.contact(hit,edge,&mut host)
                            }).map_err(|_|MovementSessionError::Bounds("animal shared physics/contact"))?;
                            projectile.animal=Some(state);
                        } else if matches!(projectile.world,Some(world_objects::WorldObjectState::Crate(_))) {
                            world_objects::normal_crate_physics(&mut projectile.body,force,&mut contacts,
                                |[cue,x,y,last]|journal.borrow_mut().retain_entity_effect(48+slot,projectile.order,
                                    [0,0],[cue,0,x,y,last]).map_err(|error|error.to_string()))
                                .map_err(|_|MovementSessionError::Bounds("crate shared physics/contact"))?;
                        } else if matches!(projectile.world,Some(world_objects::WorldObjectState::OilDrum(_))) {
                            //40ac30: virtual48 MineImpact49 at the contact velocity, then414600.
                            let mut heard=Vec::new();
                            services.with_random(|random|
                                projectile.body.advance_physics_with_contact(force,&mut contacts,|body,contacts,hit,edge|{
                                    heard.push(world_objects::contact_sound(0x49,body.velocity));
                                    Ok(body.respond_to_contact(hit,edge,random,contacts))
                                }).map_err(|_|MovementSessionError::Bounds("world shared physics/contact")))?;
                            for [cue,x,y,last] in heard {
                                let mut journal=journal.borrow_mut();
                                journal.flush(services)?;
                                journal.retain_entity_effect(projectile_key(slot),projectile.order,[0,0],[cue,0,x,y,last])?;
                            }
                        } else if projectile.world.is_some() {
                            services.with_random(|random|
                                projectile.body.advance_physics(force,random,&mut contacts)
                                    .map_err(|_|MovementSessionError::Bounds("world shared physics/contact")))?;
                        } else if configuration.weapons[projectile.weapon].id.value()==38 {
                            projectile.body.advance_physics_with_contact(force,&mut contacts,|body,contacts,hit,edge| {
                                special_weapons::ming_contact(services,body,contacts,&mut journal.borrow_mut(),
                                    slot,projectile.order,projectile.packet,hit,edge)
                            }).map_err(|_|MovementSessionError::Bounds("Ming synchronous physics/contact"))?;
                        } else if projectile.strike_payload {
                            projectile.body.advance_physics_with_contact(force,&mut contacts,|body,contacts,hit,edge| {
                                strike_host::contact(services,resources,configuration,
                                    &mut controls.borrow_mut(),&mut turn.borrow_mut(),projectiles,
                                    fire_host::CommonEffects {sequence, state: &mut fire_state.borrow_mut()},
                                    &mut scene_tasks.borrow_mut(),graves,
                                    &mut changes,&mut journal.borrow_mut(),&mut marker,
                                    body,contacts,projectile.packet,projectile.order,slot,projectile.weapon,hit,edge)
                            }).map_err(|_|MovementSessionError::Bounds("strike synchronous physics/contact"))?;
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
                            services.with_random(|random| match bounce {
                                None if !motion_trail => projectile.body.advance_physics(force,random,&mut contacts),
                                _ => projectile.body.advance_physics_with_contact(force,&mut contacts,|body,contacts,hit,edge| {
                                    //4363a0 adds the incoming speed before every contact guard.
                                    //The immutable descriptor retains this bit after submersion.
                                    if motion_trail { projectile.trail.motion.add_contact(body.velocity); }
                                    Ok(body.respond_to_contact_with_cue(hit,edge,random,contacts,|velocity| {
                                        if bounce.is_some() { heard.push(velocity); }
                                    }))
                                }),
                            }
                                .map_err(|error| {
                                    use w2_sim::{
                                        fixed_word::FixedDivError,
                                        hotseat_match::BallisticError,
                                        motion_step::MotionStepError,
                                    };
                                    MovementSessionError::Bounds(match error {
                                        BallisticError::AlreadyRemoved => "match projectile physics: already removed body",
                                        BallisticError::UnsupportedCategory(_) => "match projectile physics: unsupported contact category",
                                        BallisticError::Contact(_) => "match projectile physics: contact preparation or force query",
                                        BallisticError::Sweep(MotionStepError::RemainingOutOfRange { .. }) => "match projectile physics: sweep remaining fraction",
                                        BallisticError::Sweep(MotionStepError::DisplacementExceeded { .. }) => "match projectile physics: sweep displacement bound",
                                        BallisticError::Sweep(MotionStepError::SignedMagnitudeOverflow) => "match projectile physics: sweep signed magnitude overflow",
                                        BallisticError::Sweep(MotionStepError::CoordinateOverflow) => "match projectile physics: sweep coordinate overflow",
                                        BallisticError::Sweep(MotionStepError::Contact(_)) => "match projectile physics: sweep contact query",
                                        BallisticError::Angular(FixedDivError::DivideByZero) => "match projectile physics: angular zero divisor",
                                        BallisticError::Angular(FixedDivError::QuotientOverflow) => "match projectile physics: angular quotient overflow",
                                    })
                                }))?;
                            if let Some(cue) = bounce {
                                for velocity in heard {
                                    //436537..55b: wrapping absolute values, sum, signed/5;
                                    //413c00 replaces the body's retained12c handle.
                                    let gain = velocity.x.wrapping_abs().wrapping_add(velocity.y.wrapping_abs()) / 5;
                                    let mut journal = journal.borrow_mut();
                                    journal.flush(services)?;
                                    journal.retain_entity_effect(projectile_key(slot), projectile.order,
                                        [projectile.packet[0], projectile.packet[1]],
                                        [cue, 0, 0x10000, gain as u32, 0])?;
                                }
                            }
                        }
                        //3ed follows the physical pre-event and precedes the
                        //actor3ea principal; presentation polls stay readonly.
                        if let Some(world_objects::WorldObjectState::Crate(mut state))=projectile.world {
                            state.advance_animation();projectile.world=Some(world_objects::WorldObjectState::Crate(state));
                        }
                        contacts.world.commit_velocities(projectiles);
                        projectiles[slot]=Some(projectile);
                    }
                    contacts.world=world_objects::WorldContactView::new(projectiles,usize::MAX,3);
                    contacts.inner.set_projectile(resources.projectile.mask(),resources.projectile.offset)
                        .map_err(|_|MovementSessionError::Bounds("grave footprint preparation"))?;
                    for (slot, grave) in graves.iter_mut().enumerate() {
                        if let Some(grave) = grave {
                            let force = forces(configuration, 0, registry_counter,
                                48 + MAX_MATCH_PROJECTILES + slot,
                                [services.environment().waterline,removal_y]);
                            //42c1a0: virtual48 CrossImpact4b at the contact velocity,
                            //then414600; the grave owns its retained12c handle.
                            let mut heard = Vec::new();
                            services.with_random(|random| grave.body.advance_physics_with_contact(
                                force, &mut contacts, |body, contacts, hit, edge| {
                                    heard.push(world_objects::contact_sound(0x4b, body.velocity));
                                    Ok(body.respond_to_contact(hit, edge, random, contacts))
                                })
                                .map_err(|_| MovementSessionError::Bounds("match grave physics")))?;
                            for [cue, x, y, last] in heard {
                                let mut journal = journal.borrow_mut();
                                journal.flush(services)?;
                                journal.retain_entity_effect(grave_key(slot), 0, [0, 0], [cue, 0, x, y, last])?;
                            }
                        }
                    }
                    contacts.world.commit_velocities(projectiles);
                    for (slot, body) in contacts.inner.actors.iter().enumerate() {
                        if let Some(body) = body {
                            let current = services.actor(slot)?.words().body.contact.landing;
                            let previous = MotionVelocity::new(current.velocity_x, current.entry.velocity_y);
                            if body.velocity != previous {
                                services.set_motion(slot, body.velocity, 1)?;
                            }
                        }
                    }
                    for (command_index, command) in commands.iter().enumerate() {
                        //Modern pointer aim is an ordinary Aim here. Only the two
                        //422 lock points see it, and they leave the next worm open.
                        let lock_command = *command;
                        let command = &MatchCommand {
                            action: command.action.pointer_as_aim(),
                            ..*command
                        };
                        let cpu_input = command_index < generated_count;
                        let actor=*services.actor(command.actor_slot)?;
                        let owner=actor.words().body.contact.landing.entry.word_134;
                        let owner_admitted=turn.borrow().active.map(physical_slot)==Some(command.actor_slot)
                            && actor.health().is_some_and(|health|health.current>0);
                        if owner_admitted && matches!(turn.borrow().phase,
                            w2_sim::hotseat_match::TurnPhase::Active | w2_sim::hotseat_match::TurnPhase::Retreat) {
                            let selection_delivery = match command.action {
                                MatchAction::SelectWeapon(_) => true,
                                MatchAction::CycleWeapon => {
                                    let selected = controls.borrow();
                                    let current = selected.selected_profile(command.actor_slot)
                                        .and_then(|index| configuration.weapons.get(index)).map(|weapon| weapon.id);
                                    selected.weapon_menu(configuration, command.actor_slot / 8)
                                        .ok().is_some_and(|menu| menu.next(current).is_some())
                                }
                                _ => false,
                            };
                            if selection_delivery {
                                journal.borrow_mut().camera_quiet_reset = true;
                                //407e67: every team412 selection clears that team's 9c latch.
                                if let Some(team) = (owner as usize).checked_sub(1).filter(|&team| team < 6) {
                                    controls.borrow_mut().homing_announced_9c[team] = 0;
                                }
                            }
                        }
                        if owner_admitted && command.action == MatchAction::BeginCharge
                            && controls.borrow().inventory_active_worms[command.actor_slot / 8] != 0 {
                            cpu.borrow_mut().begin_fire(command.actor_slot);
                        }
                        if owner_admitted {
                            let input_260=controls.borrow().animal_actor[command.actor_slot].input_260;
                            let controlled=actor.words().control.word_13c;
                            let prefix=match command.action {
                                MatchAction::Movement(tag)=>matches!(tag,0x3ff|0x400|0x403..=0x408)
                                    || (matches!(tag,0x401|0x402)&&input_260!=0)
                                    || (matches!(tag,0x40e..=0x411)&&controlled!=0),
                                MatchAction::Aim{up,down}=>(up||down)&&input_260!=0,
                                MatchAction::BeginCharge|MatchAction::ReleaseFire=>true,
                                MatchAction::CycleFuse|MatchAction::SetFuse(_)|MatchAction::SetQuantity(_)|MatchAction::SetBounce(_)|MatchAction::SelectWeapon(_)=>controlled!=0,
                                MatchAction::CycleWeapon=> {
                                    let controls=controls.borrow();
                                    let current=controls.selected_profile(command.actor_slot).map(|index|
                                        configuration.weapons.get(index).map(|weapon|weapon.id)
                                            .ok_or(MovementSessionError::Bounds("current match weapon selection"))
                                    ).transpose()?;
                                    controlled!=0 && controls.weapon_menu(configuration,command.actor_slot/8)?.next(current).is_some()
                                },
                                _=>false,
                            };
                            if prefix {
                                controls.borrow_mut().actor_draw[command.actor_slot].input_prefix();
                                journal.borrow_mut().promote_entity(common_registry::RegistryEntity::Actor{slot:command.actor_slot as u8})
                                    .map_err(|_|MovementSessionError::Bounds("actor input prefix rank"))?;
                            }
                        }
                        if owner_admitted && matches!(turn.borrow().phase,
                            w2_sim::hotseat_match::TurnPhase::Active | w2_sim::hotseat_match::TurnPhase::Retreat) {
                            let input_260 = controls.borrow().animal_actor[command.actor_slot].input_260;
                            let delivered = match command.action {
                                MatchAction::Movement(tag) => camera_regions::actor::input_admitted(tag, input_260),
                                MatchAction::Aim { up, down } => (up || down) && input_260 != 0,
                                _ => false,
                            };
                            if delivered {
                                camera_regions::observe_actor(&mut registry_activity.borrow_mut(),
                                    configuration, command.actor_slot, &actor, camera_bounds);
                            }
                        }
                        if command.action==MatchAction::CycleWorm {
                            if !owner_admitted {continue;}
                            let selection_mode=nuclear_state.borrow().1.selection_mode;
                            let candidate=if cpu_input {
                                ai::cycle_candidate(&controls.borrow(), &turn.borrow(), services, configuration)?
                            } else {controls.borrow().manual_worm_candidate(&turn.borrow(),services,
                                configuration.roster.counts,selection_mode)?};
                            if let Some(next) = candidate {
                                journal.borrow_mut().camera_quiet_reset = true;
                                //439c80/41e reads the selected physical actor's
                                //virtual5c into controller534/538 before forwarding.
                                journal.borrow_mut().controller_position = Some(
                                    services.actor(next)?.words().body.contact.landing.position);
                                //Matching team41e clears A8 BEFORE407500,
                                //including a valid unchanged physical worm.
                                selection_pause::clear_team(&mut turn.borrow_mut(),
                                    &mut journal.borrow_mut(),command.actor_slot)?;
                            }
                            if let Some(next)=candidate && next!=command.actor_slot {
                                let mut selection_controls=controls.borrow_mut();
                                let mut selection_turn=turn.borrow_mut();
                                let mut selection_journal=journal.borrow_mut();
                                let mut finished=false;
                                inventory_actions::NormalUtilityContext {services,configuration,resources,
                                    elapsed_ms:active_elapsed_ms,collision:Some(&physical_stage.borrow().collision),controls:&mut selection_controls,turn:&mut selection_turn,
                                    journal:&mut selection_journal,slot:command.actor_slot,finished:&mut finished}
                                    .release_actor_416().map_err(|error| {
                                        *action_error.borrow_mut()=Some(error);
                                        MovementSessionError::Bounds("manual selection actor416")})?;
                                let selected = if cpu_input {
                                    selection_turn.select_cpu_worm((next%8+1) as u8)
                                } else {
                                    selection_turn.select_active_worm((next%8+1) as u8)
                                };
                                if !selected {
                                    return Err(MovementSessionError::Bounds("manual selection active team"));
                                }
                                actor_switches.borrow_mut().push((selection_journal.health_requests.len(),[(next/8+1) as u32,(next%8+1) as u32]));
                                *manual_activation.borrow_mut()=Some(super::controls::inventory::activation::actor_413(
                                    &mut selection_controls,services,next,&mut marker,active_elapsed_ms,
                                    |controls, notice| queue_activation_status(&mut root_hud, resources, configuration,
                                        controls, next, notice, &mut actor_statuses.borrow_mut()))?);
                                //40765d..40766f calls45c000 with literal cue0x52/kind8,
                                //pitch/volume10000 and trailing0. This is the raw common cue
                                //queue, not the typed weapon effect API (kinds1/3/5 only).
                                selection_journal.retain_fire_effect(next,(next/8+1) as u32,
                                    [0x52,8,0x10000,0x10000,0])?;
                                selection_controls.restore_inventory_selection(next,&mut selection_turn,
                                    services,terrain,resources,configuration)?;
                                if selection_controls.selection_present[next] {
                                    selection_controls.homing_announced_9c[next/8] = 0;
                                }
                                selection_journal.flush(services)?;
                            }
                            continue;
                        }
                        if controls.borrow_mut().record_manual_selection_input(&turn.borrow(),command.actor_slot,&actor,lock_command.action) {
                            selection_pause::input_422(&mut turn.borrow_mut(),
                                &mut journal.borrow_mut(),command.actor_slot)?;
                            //The actual controller422 receiver also calls427d00.
                            //Keep its once-only hold in this SAME staged root;
                            //menu visibility and rejected input never synthesize it.
                            root_hud.record_422();
                        }
                        //40a stores the actual team's persistent415df0 flag,
                        //then439210 uses the SAME existing owner-release path.
                        //Keep the recorded Surrender command distinct; only its
                        //internal release goes through already-owned Skip logic.
                        let surrender_release;
                        let mut surrender_reply = false;
                        //439f1d: an owned409 queues Coward only when4b8 is zero.
                        let skip_reply = command.action==MatchAction::Skip && owner_admitted
                            && !turn.borrow().attacked;
                        let command=if command.action==MatchAction::Surrender {
                            if !owner_admitted || !matches!(turn.borrow().phase,
                                w2_sim::hotseat_match::TurnPhase::Active|w2_sim::hotseat_match::TurnPhase::Retreat) {continue;}
                            surrender_reply = controls.borrow().surrendered[command.actor_slot / 8] == 0;
                            super::controls::inventory::utility::surrender(
                                &mut controls.borrow_mut().surrendered,owner)?;
                            surrender_release=MatchCommand{action:MatchAction::Skip,..*command};
                            &surrender_release
                        } else {command};
                        //The ordinary Skip/40a release sends actual416 before
                        //the existing family/generic cleanup. Physical45/46 keep
                        //their dedicated release_owner receiver and controller exit.
                        let selected_utility=controls.borrow().selected_profile(command.actor_slot)
                            .is_some_and(|index|super::controls::inventory::utility_action::UtilityAction::from_physical(
                                configuration.weapons[index].id.value()).is_some());
                        //Physical45 reaches the same reply through its409 team event.
                        let skip_team = turn.borrow().active.map(|(team, _)| u32::from(team));
                        if skip_reply && !selected_utility && let Some(team) = skip_team {
                            journal.borrow_mut().retain_controller_reply(services, team, 9,
                                &configuration.roster.counts[..configuration.teams.len()])
                                .map_err(|error| { *action_error.borrow_mut() = Some(error);
                                    MovementSessionError::Bounds("normal Skip reply") })?;
                        }
                        if command.action==MatchAction::Skip && owner_admitted && !selected_utility
                            && inventory_actions::retained_owner_slot(&controls.borrow(),&turn.borrow())==Some(command.actor_slot) {
                            let mut finished=false;
                            inventory_actions::NormalUtilityContext {services,configuration,resources,elapsed_ms:active_elapsed_ms,collision:Some(&physical_stage.borrow().collision),
                                controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),journal:&mut journal.borrow_mut(),
                                slot:command.actor_slot,finished:&mut finished}.release_team_416()
                                .map_err(|error|{*action_error.borrow_mut()=Some(error);
                                    MovementSessionError::Bounds("ordinary Skip actor416")})?;
                            input_shot_finished.set(input_shot_finished.get() || finished);
                        }
                        if surrender_reply {
                            journal.borrow_mut().retain_surrender_reply(services, owner,
                                &configuration.roster.counts[..configuration.teams.len()])
                                .map_err(|error| { *action_error.borrow_mut() = Some(error);
                                    MovementSessionError::Bounds("normal Surrender reply") })?;
                        }
                        let mut handled=false;
                        if owner_admitted {
                            let mut visits:Vec<_>=projectiles.iter().enumerate().filter_map(|(slot,entry)|
                                entry.filter(|entry|entry.animal.is_some() && entry.packet[0]==owner
                                    && !entry.body.removed).map(|entry|(entry.order,slot))).collect();
                            visits.sort_unstable();
                            for (_,slot) in visits {
                                let mut active=projectiles[slot].expect("live animal input receiver");
                                let mut state=active.animal.take().expect("animal state");
                                let profile=configuration.weapons[active.weapon].animal.expect("checked profile");
                                handled|=animal_host::route_input(&mut animal_host::NormalAnimalContext {
                                    scene_tasks: &mut scene_tasks.borrow_mut(),
                                    configuration,
                                    effects: fire_host::CommonEffects {sequence, state: &mut fire_state.borrow_mut()},
                                    services,resources,controls:&mut controls.borrow_mut(),
                                    turn:&mut turn.borrow_mut(),projectiles,graves,changes:&mut changes,
                                    journal:&mut journal.borrow_mut(),marker:&mut marker,
                                    body:&mut active.body,contacts:&mut contacts,packet:active.packet,
                                    order:active.order,registry_slot:slot,loop_cue:&mut active.animal_loop,
                                },command.action,&mut state,&mut active.remote,owner,profile)
                                    .map_err(|error| {*action_error.borrow_mut()=Some(error);
                                        MovementSessionError::Bounds("animal owner input")})?;
                                active.animal=Some(state);projectiles[slot]=Some(active);
                            }
                        }
                        if handled {continue;}
                        if controls.borrow().selection_present[command.actor_slot] {
                        let mode=actor.words().body.contact.landing.entry.word_8c;
                        let selected=controls.borrow().selected_weapons[command.actor_slot];
                        if command.action==MatchAction::BeginCharge
                            && configuration.weapons[selected].placed.is_some_and(|settings|
                                matches!(settings.family,w2_sim::placed_explosives::PlacedFamily::Dynamite
                                    |w2_sim::placed_explosives::PlacedFamily::DeployableMine
                                    |w2_sim::placed_explosives::PlacedFamily::HolyGrenade
                                    |w2_sim::placed_explosives::PlacedFamily::MingVase))
                            && matches!(actor.words().body.contact.landing.entry.word_8c,0x78..=0x7a) {
                            if owner_admitted && turn.borrow().phase==w2_sim::hotseat_match::TurnPhase::Active
                                && controls.borrow().ammunition[selected][command.actor_slot/8]!=0 {
                                let before=journal.borrow().requests.len();
                                let before_launches=launches.borrow().len();
                                placed_explosives::normal_attached_placed_fire(
                                    &mut placed_actor::NormalPlacedActorContext {
                                        services,resources,configuration,controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),
                                        projectiles,sequence,graves,changes:&mut changes,journal:&mut journal.borrow_mut(),
                                        launches:&mut launches.borrow_mut(),slot:command.actor_slot,
                                    }).map_err(|error|{*action_error.borrow_mut()=Some(error);
                                        MovementSessionError::Bounds("placed attached input")})?;
                                mobility_dispatched.borrow_mut().extend(before_launches..launches.borrow().len());
                                input_shot_finished.set(input_shot_finished.get() || journal.borrow().requests[before..].iter().any(|(slot,request)|
                                    *slot==command.actor_slot && request.tag==0x425));
                                *physical_stage.borrow_mut()=changes.stage(resources)
                                    .map_err(|_|MovementSessionError::Bounds("placed attached current terrain"))?;
                            }
                            continue;
                        }
                        if owner_admitted && (matches!(mode,0x72|0x78)
                            || configuration.weapons[controls.borrow().selected_weapons[command.actor_slot]].rope.is_some()) {
                            let before=launches.borrow().len();
                            let mut attached_environment=nuclear_state.borrow_mut();
                            let (attached_rules,attached_controller)=&mut *attached_environment;
                            let mut attached_activity=registry_activity.borrow_mut();
                            let result=rope_host::RopeFamilies{resources,configuration,turn:&mut turn.borrow_mut(),
                                projectiles,sequence,graves,changes:&mut changes,launches:&mut launches.borrow_mut(),
                                use_requests:&mut rope_uses.borrow_mut(),fire:&mut fire_state.borrow_mut(),
                                focus:&mut strike_focus.borrow_mut(),
                                busy:&mut carrier_busy.borrow_mut(),kamikaze_started:&mut kamikaze_started.borrow_mut(),
                                environment:Some(mobility_tools::AttachedToolEnvironment {rules:attached_rules,controller:attached_controller,
                                    action_pending:&mut attached_activity.pending_278,marker:&mut marker})}.input(services,&mut controls.borrow_mut(),
                                    &mut journal.borrow_mut(),command.actor_slot,command.action)
                                .map_err(|error|{*action_error.borrow_mut()=Some(error);
                                    MovementSessionError::Bounds("rope normal input")})?;
                            if result.handled {
                                mobility_dispatched.borrow_mut().extend(before..launches.borrow().len());
                                input_shot_finished.set(input_shot_finished.get() || result.finished);
                                continue;
                            }
                        }
                        let mobility_settings=mobility_tools::running_settings(&controls.borrow(),
                            configuration,command.actor_slot,mode);
                        if owner_admitted && let Some(settings)=mobility_settings {
                            let mut attached_environment=nuclear_state.borrow_mut();
                            let (attached_rules,attached_controller)=&mut *attached_environment;
                            let mut attached_activity=registry_activity.borrow_mut();
                            let mut ctx=mobility_tools::NormalMobilityContext {
                                services,resources,configuration,controls:&mut controls.borrow_mut(),
                                turn:&mut turn.borrow_mut(),changes:&mut changes,journal:&mut journal.borrow_mut(),
                                actor_slot:command.actor_slot,settings,
                                projectiles,projectile_sequence:sequence,graves,launches:&mut launches.borrow_mut(),
                                foreign:Some(mobility_tools::MobilityForeign {fire:&mut fire_state.borrow_mut(),
                                    focus:&mut strike_focus.borrow_mut(),
                                    busy:&mut carrier_busy.borrow_mut(),kamikaze_started:&mut kamikaze_started.borrow_mut(),
                                environment:Some(mobility_tools::AttachedToolEnvironment {rules:attached_rules,controller:attached_controller,
                                    action_pending:&mut attached_activity.pending_278,marker:&mut marker})}),
                            };
                            let before=ctx.launches.len();
                            let before_requests=ctx.journal.requests.len();
                            if mobility_tools::route_input(&mut ctx,command.actor_slot,command.action)
                                .map_err(|error|{*action_error.borrow_mut()=Some(error);
                                    MovementSessionError::Bounds("mobility normal input")})? {
                                mobility_dispatched.borrow_mut().extend(before..ctx.launches.len());
                                //Cached42cde0 descriptor54 is zero for30/31;
                                //their425 spends stock without ending the turn.
                                //Supported foreign attached factories retain
                                //their existing425 completion/retreat owner.
                                input_shot_finished.set(input_shot_finished.get() || ctx.journal.requests[before_requests..].iter().any(|(slot,request)|
                                    *slot==command.actor_slot && request.tag==0x425
                                        && !matches!(request.words[2],30|31)));
                                continue;
                            }
                        }
                        let selected=controls.borrow().selected_weapons[command.actor_slot];
                        if super::controls::inventory::utility_action::UtilityAction::from_physical(configuration.weapons[selected].id.value()).is_some()
                            && command.action==MatchAction::Skip {
                            if owner_admitted {
                                let mut finished=false;
                                inventory_actions::NormalUtilityContext {services,configuration,resources,elapsed_ms:active_elapsed_ms,collision:Some(&physical_stage.borrow().collision),
                                    controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),
                                    journal:&mut journal.borrow_mut(),slot:command.actor_slot,finished:&mut finished}
                                    .release_owner().map_err(|error|{*action_error.borrow_mut()=Some(error);
                                        MovementSessionError::Bounds("utility owner release")})?;
                                input_shot_finished.set(input_shot_finished.get() || finished);
                            }
                            continue;
                        }
                        if super::controls::inventory::utility_action::UtilityAction::from_physical(configuration.weapons[selected].id.value()).is_some()
                            && command.action==MatchAction::BeginCharge {
                            if owner_admitted && turn.borrow().phase==w2_sim::hotseat_match::TurnPhase::Active
                                && controls.borrow().ammunition[selected][command.actor_slot/8]!=0 {
                                let mut finished=false;
                                inventory_actions::NormalUtilityContext {services,configuration,resources,elapsed_ms:active_elapsed_ms,collision:Some(&physical_stage.borrow().collision),
                                    controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),
                                    journal:&mut journal.borrow_mut(),slot:command.actor_slot,finished:&mut finished}
                                    .begin().map_err(|error|{*action_error.borrow_mut()=Some(error);
                                        MovementSessionError::Bounds("utility normal Fire")})?;
                                input_shot_finished.set(input_shot_finished.get() || finished);
                            }
                            continue;
                        }
                        if configuration.weapons[selected].id.value() == 47 {
                            if command.action == MatchAction::BeginCharge {
                                if owner_admitted && turn.borrow().phase == w2_sim::hotseat_match::TurnPhase::Active
                                    && controls.borrow().ammunition[selected][command.actor_slot / 8] != 0 {
                                    let mut state = nuclear_state.borrow_mut();
                                    let (rules, controller) = &mut *state;
                                    let mut finished = false;
                                    let mut receiver = environment_rules::NormalNuclearContext {
                                        settings: configuration.nuclear, configuration, resources,
                                        controls: &mut controls.borrow_mut(), turn: &mut turn.borrow_mut(),
                                        rules, controller, action_pending: &mut registry_activity.borrow_mut().pending_278,
                                        marker: &mut marker, journal: &mut journal.borrow_mut(), finished: &mut finished,
                                    };
                                    special_weapons::NormalNuclearActor {services, receiver: &mut receiver, slot: command.actor_slot}
                                        .begin().map_err(|error| {*action_error.borrow_mut() = Some(error);
                                            MovementSessionError::Bounds("Nuclear normal input")})?;
                                }
                                continue;
                            }
                            if mode == 0x73 && command.action != MatchAction::Skip { continue; }
                        }
                        if let Some(prepared)=configuration.weapons[selected].terrain_tool
                            && matches!(command.action,MatchAction::BeginCharge|MatchAction::Aim{..}|MatchAction::Skip) {
                            let mut control=controls.borrow_mut();
                            let mut action=control.terrain_tools[command.actor_slot];
                            let mut tool_turn=turn.borrow_mut();
                            let mut tool_journal=journal.borrow_mut();
                            let mut tool_kamikaze=kamikaze_started.borrow_mut();
                            let mut tool_fire_state=fire_state.borrow_mut();
                            let mut ctx=terrain_tools::NormalTerrainToolContext::new(melee_host::NormalMeleeContext {
                                services,resources,configuration,controls:&mut control,
                                turn:&mut tool_turn,projectiles,graves,
                                changes:&mut changes,journal:&mut tool_journal,
                                effects: fire_host::CommonEffects {sequence, state: &mut tool_fire_state},
                                kamikaze_started:&mut tool_kamikaze,task_source:None,
                            });
                            let result=match command.action {
                                MatchAction::BeginCharge=>terrain_tools::begin_tool(&mut ctx,command.actor_slot,prepared,&mut action)
                                    .map(|stopped|input_shot_finished.set(input_shot_finished.get()||stopped)),
                                MatchAction::Aim{up,down}=>terrain_tools::aim_tool(&mut ctx,command.actor_slot,prepared,up,down),
                                MatchAction::Skip=>{
                                    if owner_admitted {
                                        let mode=ctx.services.actor(command.actor_slot)?.words().body.contact.landing.entry.word_8c;
                                        if matches!(mode,0x67..=0x6b | 0x6e | 0x71) {
                                            ctx.common.enter_mode(command.actor_slot,0x65).map_err(|error| {
                                                *action_error.borrow_mut()=Some(error);
                                                MovementSessionError::Bounds("tool Skip mode exit")})?;
                                        }
                                        action.interrupt();
                                        ctx.controls.finish_ammunition(command.actor_slot);
                                        super::controls::inventory::selection::retain_active_worm(
                                            &mut ctx.controls.inventory_active_worms,
                                            (command.actor_slot/8+1) as u32,0)?;
                                        ctx.turn.skip();
                                    }
                                    Ok(())
                                },
                                _=>unreachable!("filtered tool command"),
                            };
                            result.map_err(|error|{*action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("terrain-tool normal input")})?;
                            ctx.controls.terrain_tools[command.actor_slot]=action;
                            *physical_stage.borrow_mut()=ctx.changes.stage(resources)
                                .map_err(|_|MovementSessionError::Bounds("tool command current terrain"))?;
                            continue;
                        }
                        if command.action==MatchAction::BeginCharge
                            && let Some(settings)=configuration.weapons[selected].strike {
                            if owner_admitted {
                                let mut ctx=strike_host::NormalStrikeActorContext {
                                    resources,configuration,controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),
                                    projectiles,sequence,graves,changes:&mut changes,journal:&mut journal.borrow_mut(),
                                    fire:&mut fire_state.borrow_mut(),
                                    launches:&mut launches.borrow_mut(),focus:&mut strike_focus.borrow_mut(),
                                    busy:&mut carrier_busy.borrow_mut(),
                                    roster_guard:u32::from(!super::controls::ready(&actor)),
                                };
                                air_strikes::NormalStrikeActor {settings,services,receiver:&mut ctx,slot:command.actor_slot}
                                    .begin().map_err(|error| {*action_error.borrow_mut()=Some(error);
                                        MovementSessionError::Bounds("strike class3 input")})?;
                                *physical_stage.borrow_mut()=changes.stage(resources)
                                    .map_err(|_|MovementSessionError::Bounds("strike command current terrain"))?;
                            }
                            continue;
                        }
                        //423490 sends an airborne75..77/7b Fire to422d30, whose kind4
                        //subkind4 arm is the immediate4232d0 Kamikaze (#54).
                        if command.action==MatchAction::BeginCharge
                            && configuration.weapons[selected].melee.is_some_and(|profile|
                                profile.id()==w2_sim::melee::MeleeId::Kamikaze)
                            && matches!(actor.words().body.contact.landing.entry.word_8c,0x75..=0x77|0x7b) {
                            if owner_admitted && turn.borrow().phase==w2_sim::hotseat_match::TurnPhase::Active
                                && controls.borrow().ammunition[selected][command.actor_slot/8]!=0 {
                                let result={
                                    let mut melee_controls=controls.borrow_mut();
                                    let mut melee_turn=turn.borrow_mut();
                                    let mut melee_journal=journal.borrow_mut();
                                    let mut melee_kamikaze=kamikaze_started.borrow_mut();
                                    let mut melee_fire_state=fire_state.borrow_mut();
                                    melee::normal_airborne_kamikaze(&mut melee_host::NormalMeleeContext {
                                        services,resources,configuration,controls:&mut melee_controls,
                                        turn:&mut melee_turn,projectiles,graves,
                                        changes:&mut changes,journal:&mut melee_journal,
                                        effects: fire_host::CommonEffects {sequence, state: &mut melee_fire_state},
                                        kamikaze_started:&mut melee_kamikaze,task_source:None,
                                    },command.actor_slot)
                                };
                                result.map_err(|error|{*action_error.borrow_mut()=Some(error);
                                    MovementSessionError::Bounds("airborne Kamikaze input")})?;
                                *physical_stage.borrow_mut()=changes.stage(resources)
                                    .map_err(|_|MovementSessionError::Bounds("airborne Kamikaze current terrain"))?;
                            }
                            continue;
                        }
                        if command.action==MatchAction::BeginCharge
                            && configuration.weapons[selected].placed.is_some_and(|settings|
                                settings.family!=w2_sim::placed_explosives::PlacedFamily::HolyGrenade) {
                            if owner_admitted && turn.borrow().phase==w2_sim::hotseat_match::TurnPhase::Active
                                && controls.borrow().ammunition[selected][command.actor_slot/8]!=0
                                && ((matches!(actor.words().body.contact.landing.entry.word_8c,0x65..=0x67)
                                    && super::controls::ready(&actor)
                                    && controls.borrow().shooting[command.actor_slot].phase==w2_sim::hotseat_match::ShotPhase::Aiming)
                                    || matches!(actor.words().body.contact.landing.entry.word_8c,0x75..=0x77|0x7b)) {
                                let before=journal.borrow().requests.len();
                                let before_launches=launches.borrow().len();
                                placed_explosives::normal_actor_begin(&mut placed_actor::NormalPlacedActorContext {
                                    services,resources,configuration,controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),
                                    projectiles,sequence,graves,changes:&mut changes,journal:&mut journal.borrow_mut(),
                                    launches:&mut launches.borrow_mut(),slot:command.actor_slot,
                                }).map_err(|error|{*action_error.borrow_mut()=Some(error);
                                    MovementSessionError::Bounds("placed class2 input")})?;
                                mobility_dispatched.borrow_mut().extend(before_launches..launches.borrow().len());
                                input_shot_finished.set(input_shot_finished.get() || journal.borrow().requests[before..].iter().any(|(slot,request)|
                                    *slot==command.actor_slot && request.tag==0x425));
                                *physical_stage.borrow_mut()=changes.stage(resources)
                                    .map_err(|_|MovementSessionError::Bounds("placed class2 current terrain"))?;
                            }
                            continue;
                        }
                        if command.action==MatchAction::BeginCharge
                            && let Some(settings)=configuration.weapons[selected].animal {
                            //423490 (65..67) and422d30 (75..77/7b) both require the
                            //actual selected168 and action260; 419480 clears168 when a
                            //herd completes, so a finished herd cannot fire again.
                            let entry=actor.words().body.contact.landing.entry;
                            let cells=controls.borrow().animal_actor[command.actor_slot];
                            let airborne=matches!(entry.word_8c,0x75..=0x77|0x7b);
                            if owner_admitted && turn.borrow().phase==w2_sim::hotseat_match::TurnPhase::Active
                                && cells.selected_168!=0 && cells.input_260!=0
                                && entry.word_2a0==0
                                && controls.borrow().ammunition[selected][command.actor_slot/8]!=0
                                && (airborne || (matches!(entry.word_8c,0x65..=0x67)
                                    && super::controls::ready(&actor)
                                    && controls.borrow().shooting[command.actor_slot].phase==w2_sim::hotseat_match::ShotPhase::Aiming)) {
                                let before=journal.borrow().requests.len();
                                let result={
                                    let mut ctx=animal_actor::NormalAnimalActorContext {
                                        services,resources,configuration,controls:&mut controls.borrow_mut(),
                                        turn:&mut turn.borrow_mut(),projectiles,sequence,graves,
                                        changes:&mut changes,journal:&mut journal.borrow_mut(),
                                        launches:&mut launches.borrow_mut(),slot:command.actor_slot,
                                    };
                                    if airborne {
                                        //422d30 class2: 45bee0, then the shared423190 kernel.
                                        animals::normal_airborne_launch(&mut ctx).map(|_|())
                                    } else {
                                        animals::NormalAnimalActor{settings:&settings}.begin(&mut ctx)
                                    }
                                };
                                result.map_err(|error| {*action_error.borrow_mut()=Some(error);
                                    MovementSessionError::Bounds("animal class2 input")})?;
                                if airborne {
                                    //A non-herd423190 drop runs419480/425 synchronously.
                                    input_shot_finished.set(input_shot_finished.get() || journal.borrow().requests[before..].iter().any(|(slot,request)|
                                        *slot==command.actor_slot && request.tag==0x425));
                                    *physical_stage.borrow_mut()=changes.stage(resources)
                                        .map_err(|_|MovementSessionError::Bounds("animal class2 current terrain"))?;
                                }
                            }
                            continue;
                        }
                        if command.action == MatchAction::BeginCharge
                            && homing::remote_fire(command.actor_slot, &controls.borrow(),
                                &turn.borrow(), configuration, services, projectiles)? {
                            continue;
                        }
                        }
                        //Keep the existing checked collision-view admission before
                        //either receiver, including the read-only CPU target path.
                        let command_collision = physical_stage.borrow();
                        let command_terrain = MovementTerrain::new(w2_sim::terrain::MonoMask::new(
                            resources.terrain.mask().layout(),&command_collision.collision)
                            .map_err(|_|MovementSessionError::Bounds("command current collision"))?,
                            resources.worm.mask(),resources.worm.offset.0,resources.worm.offset.1);
                        let cpu_target_stored = if let MatchAction::CpuTarget(packet) = command.action {
                            let current = *services.actor(command.actor_slot)?;
                            controls.borrow_mut().apply_cpu_target_from(
                                &mut turn.borrow_mut(), command.actor_slot, &current, packet,
                                if cpu_input {super::controls::inventory::selection::SelectionEntry::Cpu}
                                    else {super::controls::inventory::selection::SelectionEntry::Human})?
                        } else {
                        let status = controls.borrow_mut().apply_status_from(
                            (lock_command, if cpu_input {super::controls::inventory::selection::SelectionEntry::Cpu}
                                else {super::controls::inventory::selection::SelectionEntry::Human}),
                            &mut turn.borrow_mut(),
                            services,
                            command_terrain,
                            resources,
                            configuration,
                        )?;
                        if let Some(status) = status {
                            root_hud.actor_status_42d((command.actor_slot/8+1) as u32, status,
                                resources.root_captions.status_flush());
                            actor_statuses.borrow_mut().push((command.actor_slot/8, status));
                        }
                            false
                        };
                        drop(command_collision);
                        if cpu_target_stored {
                            let current = services.actor(command.actor_slot)?;
                            camera_regions::observe_actor(&mut registry_activity.borrow_mut(),
                                configuration, command.actor_slot, current, camera_bounds);
                        }
                        if let MatchAction::SetTarget(target) = command.action {
                            let current = services.actor(command.actor_slot)?;
                            if owner_admitted && controls.borrow().selection_present[command.actor_slot]
                                && controls.borrow().targets[command.actor_slot] == Some(target)
                                && camera_regions::actor::target_admitted(current.words().control.word_13c,
                                    current.words().body.contact.landing.entry.word_2a0,
                                    current.words().body.contact.landing.entry.word_138,
                                    (command.actor_slot % 8 + 1) as u32) {
                                camera_regions::observe_actor(&mut registry_activity.borrow_mut(),
                                    configuration, command.actor_slot, current, camera_bounds);
                            }
                        }
                        if owner_admitted && mobility_installed && controls.borrow().selection_present[command.actor_slot]
                            && matches!(command.action,MatchAction::SelectWeapon(_)|MatchAction::CycleWeapon) {
                            let mut selected_controls=controls.borrow_mut();
                            let index=selected_controls.selected_weapons[command.actor_slot];
                            if configuration.weapons[index].terrain_tool.is_none() && configuration.weapons[index].id.value()!=47 {
                                selected_controls.animal_actor[command.actor_slot].selected_168=
                                    if selected_controls.ammunition[index][command.actor_slot/8]!=0 {configuration.weapons[index].id.value()}else{0};
                            }
                            let rope=configuration.weapons[index].rope.is_some();
                            drop(selected_controls);
                            if rope && services.actor(command.actor_slot)?.words().body.contact.landing.entry.word_8c==0x67 {
                                let mut attached_environment=nuclear_state.borrow_mut();
                                let (attached_rules,attached_controller)=&mut *attached_environment;
                                let mut attached_activity=registry_activity.borrow_mut();
                                rope_host::RopeFamilies{resources,configuration,turn:&mut turn.borrow_mut(),
                                    projectiles,sequence,graves,changes:&mut changes,launches:&mut launches.borrow_mut(),
                                    use_requests:&mut rope_uses.borrow_mut(),fire:&mut fire_state.borrow_mut(),
                                    focus:&mut strike_focus.borrow_mut(),
                                    busy:&mut carrier_busy.borrow_mut(),kamikaze_started:&mut kamikaze_started.borrow_mut(),
                                    environment:Some(mobility_tools::AttachedToolEnvironment {rules:attached_rules,controller:attached_controller,
                                        action_pending:&mut attached_activity.pending_278,marker:&mut marker})}.visit(services,&mut controls.borrow_mut(),
                                        &mut journal.borrow_mut(),|ctx| {
                                            let aim=ctx.controls.shooting[command.actor_slot].aim;
                                            let physical=ctx.configuration.weapons[index].id.value();
                                            ninja_rope::normal_aim(ctx,command.actor_slot,0x67,aim,physical).map(|_|())
                                        }).map_err(|error|{*action_error.borrow_mut()=Some(error);
                                            MovementSessionError::Bounds("rope selected aim provider")})?;
                            }
                        }
                    }
                    Ok(())
                },
                |slot, services| {
                    let sampled_water_position = services.actor(slot)?.words().body.contact.landing.position;
                    results_progress.borrow_mut().visit(
                        slot,
                        services.actor(slot)?,
                        controls.borrow().surrendered[slot / 8],
                        active_elapsed_ms,
                    );
                    let mut blasts=blasts.borrow_mut();
                    //Later physical actors read terrain already mutated by
                    //earlier synchronous firearm rays in this accepted tick.
                    // An empty timeline is the checked base mask itself. Do
                    // not clone all three terrain planes for this read-only
                    // actor probe. Once any earlier operation exists, retain
                    // the same ordered staging before the next actor reads.
                    let actor_rows = if blasts.changed() {
                        Some(homing::staged_terrain(resources, &blasts)
                            .map_err(|_| MovementSessionError::Bounds("actor current terrain"))?)
                    } else {
                        None
                    };
                    let actor_mask = if let Some(rows) = &actor_rows {
                        w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(), &rows.collision)
                            .map_err(|_| MovementSessionError::Bounds("actor current terrain rows"))?
                    } else {
                        resources.terrain.mask()
                    };
                    let actor_terrain=MovementTerrain::new(actor_mask,resources.worm.mask(),
                        resources.worm.offset.0,resources.worm.offset.1);
                    //44ff60 acceptance consults the other worms and the world
                    //bodies' current state under this worm's own mask.
                    let actor_world={let entities=entities.borrow();
                        world_objects::worm_obstacles(&entities.0,resources)}
                        .map_err(|error|{*action_error.borrow_mut()=Some(error);
                            MovementSessionError::Bounds("actor registry obstacles")})?;
                    let actor_obstacles=w2_sim::worm_movement::registry_obstacles(actor_terrain,
                        services.actors(),Some(slot),&actor_world)?;
                    let actor_terrain={let words=services.actor(slot)?.words();
                        actor_terrain.with_obstacles(actor_obstacles.as_slice(),words.body.word_7c,
                            words.body.contact.landing.position)};
                    let mut mobility_fast_fall=false;
                    let waterline = services.environment().waterline;
                    services.with_actor(slot, |actor, random| {
                    surrender_pose::bind(actor, &controls.borrow())?;
                    actor.advance_match_health_notice();
                    water::prefix(actor, &mut water_bubbles[slot], random, |packet| {
                        scene_tasks.borrow_mut().emit_recorded(packet, waterline, &mut journal.borrow_mut()).map_err(|error| {
                            *action_error.borrow_mut() = Some(error);
                            MovementSessionError::Bounds("drowning scene emission")
                        })
                    })?;
                    //41d81f clears BEFORE418a80, before provider51e. The
                    //controlled ready65->67 arm changes none of418a80's
                    //position/f0/team/control inputs and never chooses mode.
                    if registry_activity.borrow_mut().take_actor_camera_refresh(slot) {
                        camera_regions::observe_actor(&mut registry_activity.borrow_mut(),
                            configuration, slot, actor, camera_bounds);
                    }
                    //0x41d150 at41d832: standing fidgets follow41d81f/418a80 and
                    //precede provider51e; 0x41fdb0 supplies the appended base idle.
                    //The fidget also promotes the actor's common rank (288+808).
                    if resources.fidgets_prepared() {
                        let mut countdown=controls.borrow().actor_draw[slot].fidget_288;
                        if let Some(fidget)=actor.advance_match_fidget(&mut countdown,random) {
                            for resource in [fidget.fidget,fidget.base] {
                                let pose=resources.pose(resource,0)
                                    .map_err(|_|MovementSessionError::Bounds("idle fidget resource"))?;
                                actor.enqueue_match_pose(pose)
                                    .map_err(|error|MovementSessionError::Actor{slot,error})?;
                            }
                            journal.borrow_mut().promote_entity(common_registry::RegistryEntity::Actor{slot:slot as u8})
                                .map_err(|_|MovementSessionError::Bounds("idle fidget rank"))?;
                        }
                        controls.borrow_mut().actor_draw[slot].fidget_288=countdown;
                    }
                    if mobility_installed && actor.words().body.contact.landing.entry.word_8c<=0x7e {
                        mobility_fast_fall=actor.begin_mobility_prefix(actor_terrain)
                            .map_err(|error|MovementSessionError::Actor{slot,error})?;
                    } else {
                        actor.advance_match_prefix(actor_terrain)
                            .map_err(|error| MovementSessionError::Actor { slot, error })?;
                    }
                    //41d3c0 releases314 only outside68..71/73.6a and6b
                    //retain the actual loop through their provider work.
                    let mode=actor.words().body.contact.landing.entry.word_8c;
                    if !(0x68..=0x71).contains(&mode) && mode!=0x73 {
                        controls.borrow_mut().firearm_loop[slot]=false;
                    }
                    Ok(())
                    })?;
                    let weapon_out={
                        let actor=*services.actor(slot)?;
                        let mut controls=controls.borrow_mut();
                        let enabled=controls.rope[slot].word_23c!=0 && controls.animal_actor[slot].selected_168!=0;
                        let aim=controls.shooting[slot].aim;
                        controls.actor_draw[slot].advance_aim(aim,enabled);
                        if enabled {
                            controls.rope[slot].word_240=w2_sim::fixed_word::fixed_mul(controls.rope[slot].word_240 as i32,0xcccc)
                                .wrapping_add(w2_sim::fixed_word::fixed_mul(0x10000,0x3333)) as u32;
                        }
                        let eligible=actor.words().control.word_13c!=0 && actor.tools().word_140==0
                            && actor.tools().roster_f00==0 && super::controls::ready(&actor);
                        controls.actor_draw[slot].advance_actor(eligible);
                        idle_pose::weapon_out(&controls,configuration,slot,
                            actor.words().body.contact.landing.entry.word_8c,eligible)
                    };
                    //41d80b virtual80(67): the same4194f0/420060 old-65 entry an
                    //Aim press makes, so each family's lnk->aim pair is reused.
                    if let Some(index)=weapon_out {
                        if configuration.weapons[index].rope.is_some() {
                            let mut entities=entities.borrow_mut();let(projectiles,sequence,graves)=&mut *entities;
                            let mut attached_environment=nuclear_state.borrow_mut();
                            let (attached_rules,attached_controller)=&mut *attached_environment;
                            let mut attached_activity=registry_activity.borrow_mut();
                            let mut attached_marker=focus_marker.borrow_mut();
                            rope_host::RopeFamilies{resources,configuration,turn:&mut turn.borrow_mut(),
                                projectiles,sequence,graves,changes:&mut blasts,launches:&mut launches.borrow_mut(),
                                use_requests:&mut rope_uses.borrow_mut(),fire:&mut fire_state.borrow_mut(),
                                focus:&mut strike_focus.borrow_mut(),
                                busy:&mut carrier_busy.borrow_mut(),kamikaze_started:&mut kamikaze_started.borrow_mut(),
                                environment:Some(mobility_tools::AttachedToolEnvironment {rules:attached_rules,controller:attached_controller,
                                    action_pending:&mut attached_activity.pending_278,marker:&mut attached_marker})}.visit(services,&mut controls.borrow_mut(),
                                    &mut journal.borrow_mut(),|ctx| rope_host::common_entry(ctx,slot,0x67,false,&[]))
                                .map_err(|error|{*action_error.borrow_mut()=Some(error);
                                    MovementSessionError::Bounds("rope idle weapon draw")})?;
                        } else {
                            controls.borrow_mut().take_weapon_out(services,slot,resources,configuration)?;
                        }
                    }
                    //An aimed sprite draws its frame from the provider phase, and
                    //an Aim press only reaches it once the draw animation ends.
                    //While aiming, keep the current aimed frame on the crosshair.
                    {
                        let aim=controls.borrow().shooting[slot].aim as u32;
                        //Borrow only these two words: an unoptimised copy of the
                        //whole actor in this closure overflowed CI's test stack.
                        let words=services.actor(slot)?.words();
                        let (mode,current)=(words.body.contact.landing.entry.word_8c,words.provider.current);
                        if mode==0x67 && current.rate_10==0
                            && current.phase_c!=aim && idle_pose::aimed(current.resource_8) {
                            services.set_match_phase(slot,aim)?;
                        }
                    }
                    //41d3c0: the live421c90 head prefix follows424330,
                    //before water/death admission and before the principal.
                    //It can synchronously change mode/pose/ammunition here.
                    let prefix_entry=services.actor(slot)?.words().body.contact.landing.entry;
                    let rope_herd_visited=controls.borrow().selection_present[slot]
                        && prefix_entry.word_8c==0x78 && prefix_entry.word_2a0!=0
                        && configuration.weapons[controls.borrow().selected_weapons[slot]].animal.is_some();
                    if prefix_entry.word_22c!=0 || rope_herd_visited {
                        let mut entities=entities.borrow_mut();let(projectiles,sequence,graves)=&mut *entities;
                        let mut attached_environment=nuclear_state.borrow_mut();
                        let (attached_rules,attached_controller)=&mut *attached_environment;
                        let mut attached_activity=registry_activity.borrow_mut();
                        let mut attached_marker=focus_marker.borrow_mut();
                        shot_finished|=rope_host::RopeFamilies{resources,configuration,turn:&mut turn.borrow_mut(),
                            projectiles,sequence,graves,changes:&mut blasts,launches:&mut launches.borrow_mut(),
                            use_requests:&mut rope_uses.borrow_mut(),fire:&mut fire_state.borrow_mut(),
                            focus:&mut strike_focus.borrow_mut(),
                            busy:&mut carrier_busy.borrow_mut(),kamikaze_started:&mut kamikaze_started.borrow_mut(),
                            environment:Some(mobility_tools::AttachedToolEnvironment {rules:attached_rules,controller:attached_controller,
                                action_pending:&mut attached_activity.pending_278,marker:&mut attached_marker})}.visit(services,&mut controls.borrow_mut(),
                                &mut journal.borrow_mut(),|ctx| {
                                    ninja_rope::normal_prefix(ctx,slot)?;
                                    ctx.families.advance_attached_herd(ctx.services,ctx.controls,ctx.journal,slot)
                                })
                            .map_err(|error|{*action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("rope synchronous head prefix")})?;
                    }
                    if services.actors()[slot].is_none() {return Ok(true);}
                    {
                        let mut entities=entities.borrow_mut();
                        world_objects::actor_pickup(services,configuration,&mut controls.borrow_mut(),
                            &mut entities.0,&mut world.borrow_mut(),&mut journal.borrow_mut(),
                            &mut world_pickups.borrow_mut(),slot).map_err(|error| {
                                *action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("automatic crate pickup")
                            })?;
                    }
                    //A synchronous herd constructor may already have changed
                    //the authoritative planes before this actor's principal.
                    let post_prefix_rows=if rope_herd_visited {Some(homing::staged_terrain(resources,&blasts)
                        .map_err(|_|MovementSessionError::Bounds("rope herd current terrain"))?)}else{None};
                    let actor_collision = post_prefix_rows.as_ref().or(actor_rows.as_ref())
                        .map_or_else(|| resources.terrain.mask().rows(), |rows| rows.collision.as_slice());
                    let actor_mask=w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(),actor_collision)
                        .map_err(|_|MovementSessionError::Bounds("post-prefix actor terrain"))?;
                    let actor_terrain=MovementTerrain::new(actor_mask,resources.worm.mask(),
                        resources.worm.offset.0,resources.worm.offset.1);
                    //44ff60 acceptance consults the other worms and the world
                    //bodies' current state under this worm's own mask.
                    let actor_world={let entities=entities.borrow();
                        world_objects::worm_obstacles(&entities.0,resources)}
                        .map_err(|error|{*action_error.borrow_mut()=Some(error);
                            MovementSessionError::Bounds("actor registry obstacles")})?;
                    let actor_obstacles=w2_sim::worm_movement::registry_obstacles(actor_terrain,
                        services.actors(),Some(slot),&actor_world)?;
                    let actor_terrain={let words=services.actor(slot)?.words();
                        actor_terrain.with_obstacles(actor_obstacles.as_slice(),words.body.word_7c,
                            words.body.contact.landing.position)};
                    let digging_loop_retained=matches!(services.actor(slot)?.words().body.contact.landing.entry.word_8c,0x6e|0x71);
                    let water_control={
                        let entities=entities.borrow();let(projectiles,_,graves)=&*entities;
                        water::control_registered(slot,services,removal_y,resources,actor_collision,
                            &mut controls.borrow_mut(),terrain_tools::ExitRegistry{configuration,projectiles,graves})
                            .map_err(|error|{*action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("water synchronous mode entry")})?
                    };
                    match water_control {
                        water::WaterControl::Removed=>{
                            let actor = services.actor(slot)?;
                            let pending = actor.health().map_or(0, |health| health.pending);
                            if pending != 0 {
                                let mut journal = journal.borrow_mut();
                                let rank = journal
                                    .common_registry
                                    .physical_entries()
                                    .find(|entry| {
                                        entry.entity == common_registry::RegistryEntity::Actor { slot: slot as u8 }
                                    })
                                    .map(|entry| entry.rank)
                                    .ok_or(MovementSessionError::Bounds("removed damage text rank"))?;
                                scene_tasks
                                    .borrow_mut()
                                    .emit_removed_damage(
                                        [sampled_water_position.x, sampled_water_position.y],
                                        pending,
                                        actor.words().body.contact.landing.entry.word_134,
                                        rank,
                                        &mut journal,
                                    )
                                    .map_err(|error| {
                                        *action_error.borrow_mut() = Some(error);
                                        MovementSessionError::Bounds("removed damage text constructor")
                                    })?;
                            }
                            //41d3c0 sends3f2 after its obituary draw, before removal.
                            journal.borrow_mut().drowning_notice=true;
                            drowned.push(slot);return Ok(true);}
                        water::WaterControl::Sinking=>{
                            let mut controls=controls.borrow_mut();
                            controls.finish_ammunition(slot);
                            controls.shooting[slot].interrupt();
                            controls.firearms[slot].interrupt();
                            controls.melee[slot].interrupt();
                            controls.terrain_tools[slot].interrupt();
                            if !digging_loop_retained {controls.firearm_loop[slot]=false;}
                            return Ok(true);
                        }
                        water::WaterControl::Dry=>{}
                    }
                    let principal_allowed=services.with_actor(slot,|actor,random| {
                    let (death_controlled, completed) = death::control(
                        slot,
                        actor,
                        random,
                        resources,
                        &mut requested,
                        &mut animation,
                    )?;
                    if death_controlled {
                        if completed {
                            completed_death = Some(slot);
                        }
                        return Ok(false);
                    }
                    if surrender_pose::idle(actor, &controls.borrow()) {
                        //The surrendered idle principal follows the SAME common
                        //input prefix, including its synchronous mode changes.
                        if mobility_installed {
                            let edge=actor.complete_mobility_prefix(actor_terrain,mobility_fast_fall)
                                .map_err(|error|MovementSessionError::Actor{slot,error})?;
                            if edge {actor.clear_mobility_inputs();}
                        }
                        surrender_pose::control(slot, actor, &controls.borrow(), resources)?;
                        actor.finish_match_control_observed(actor_terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                            .map_err(|error|MovementSessionError::Actor{slot,error})?;
                        return Ok(false);
                    }
                    //41d3c0's65 principal is41fe40 for EVERY idle worm, not only a
                    //surrendered team: it returns a finished weapon, walk or landing
                    //pose to breathing. The family principals below own non-idle modes.
                    idle_pose::control(slot, actor, &controls.borrow(), resources)?;
                    if !controls.borrow().selection_present[slot] {
                        //No descriptor principal exists for physical0. Preserve
                        //the one already-started common prefix and suffix.
                        if mobility_installed {
                            let edge=actor.complete_mobility_prefix(actor_terrain,mobility_fast_fall)
                                .map_err(|error|MovementSessionError::Actor{slot,error})?;
                            if edge {actor.clear_mobility_inputs();}
                        }
                        actor.finish_match_control_observed(actor_terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                            .map_err(|error|MovementSessionError::Actor{slot,error})?;
                        return Ok(false);
                    }
                    if mobility_installed {return Ok(true);}
                    let selected=controls.borrow().selected_weapons[slot];
                    if matches!(configuration.weapons[selected].id.value(),45..=47)
                        || configuration.weapons[selected].terrain_tool.is_some()
                        || configuration.weapons[selected].melee.is_some()
                        || configuration.weapons[selected].animal.is_some() || configuration.weapons[selected].strike.is_some()
                        || configuration.weapons[selected].placed.is_some_and(|settings|
                            settings.family!=w2_sim::placed_explosives::PlacedFamily::HolyGrenade) {
                        //The owned principal below owns this visit's action.
                        //Run its one common suffix only AFTER that principal.
                        return Ok(true);
                    }
                    let (consumed, launch, finished) = controls
                        .borrow_mut()
                        .control(slot, actor, random, resources, configuration)?;
                    if let Some(launch) = launch {
                        journal.borrow_mut().retain_detached(slot, w2_sim::worm_movement::MovementRequest {
                            tag: 0x424,
                            words: [launch.1[0], launch.1[1], configuration.weapons[launch.0].id.value()],
                        })?;
                        let weapon=configuration.weapons[launch.0];
                        let eligible=turn.borrow().active.map(physical_slot)==Some(slot)
                            && actor.health().is_some_and(|health|health.current>0);
                        turn.borrow_mut().record_firing_sequence(1, 1, weapon.counts_attack());
                        turn.borrow_mut().record_weapon_retirement(weapon.retirement_bound(),eligible);
                        launches.borrow_mut().push(launch);
                    }
                    if finished {
                        let entry = actor.words().body.contact.landing.entry;
                        journal.borrow_mut().retain_detached(slot, w2_sim::worm_movement::MovementRequest {
                            tag: 0x425,
                            words: [entry.word_134, entry.word_138,
                                configuration.weapons[controls.borrow().selected_weapons[slot]].id.value()],
                        })?;
                    }
                    shot_finished |= finished;
                    if !consumed {
                        actor
                            .finish_match_control_observed(actor_terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                            .map_err(|error| MovementSessionError::Actor { slot, error })?;
                    }
                    Ok(true)
                    })?;
                    if !principal_allowed {
                        if completed_death==Some(slot) {
                            //Run41c5d0 NOW, outside the actor borrow but before
                            //the next physical worm can choose its speech/RNG.
                            let position=services.actor(slot)?.words().body.contact.landing.position;
                            let mut entities=entities.borrow_mut();
                            let(projectiles,sequence,graves)=&mut *entities;
                            let mut current=blasts.stage(resources)
                                .map_err(|_|MovementSessionError::Bounds("ordinary death current terrain"))?;
                            fire_host::dispatch(services,resources,configuration,
                                &mut controls.borrow_mut(),&mut turn.borrow_mut(),
                                projectiles,sequence,graves,&mut blasts,&mut current,
                                &mut journal.borrow_mut(),&mut fire_state.borrow_mut(),
                                fire_host::FireEvent::Death {position,
                                    name:&configuration.teams[slot/8].worms[slot%8]},
                            ).map_err(|error|{*action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("ordinary death shared effects")})?;
                        }
                        return Ok(true);
                    }
                    let rope_mode=services.actor(slot)?.words().body.contact.landing.entry.word_8c;
                    let rope_flying=services.actor(slot)?.words().body.contact.landing.entry.word_22c!=0;
                    if rope_flying || matches!(rope_mode,0x70|0x78) {
                        let mut entities=entities.borrow_mut();let(projectiles,sequence,graves)=&mut *entities;
                        let mut attached_environment=nuclear_state.borrow_mut();
                        let (attached_rules,attached_controller)=&mut *attached_environment;
                        let mut attached_activity=registry_activity.borrow_mut();
                        let mut attached_marker=focus_marker.borrow_mut();
                        let handled=rope_host::RopeFamilies{resources,configuration,turn:&mut turn.borrow_mut(),
                            projectiles,sequence,graves,changes:&mut blasts,launches:&mut launches.borrow_mut(),
                            use_requests:&mut rope_uses.borrow_mut(),fire:&mut fire_state.borrow_mut(),
                            focus:&mut strike_focus.borrow_mut(),
                            busy:&mut carrier_busy.borrow_mut(),kamikaze_started:&mut kamikaze_started.borrow_mut(),
                            environment:Some(mobility_tools::AttachedToolEnvironment {rules:attached_rules,controller:attached_controller,
                                action_pending:&mut attached_activity.pending_278,marker:&mut attached_marker})}.visit(services,&mut controls.borrow_mut(),
                                &mut journal.borrow_mut(),|ctx| {
                                    let mode=ctx.services.actor(slot).map_err(|error|error.to_string())?
                                        .words().body.contact.landing.entry.word_8c;
                                    if !matches!(mode,0x70|0x78) {return Ok(false);}
                                    ctx.services.with_actor(slot,|actor,_| {
                                        let edge=actor.complete_mobility_prefix(actor_terrain,mobility_fast_fall)
                                            .map_err(|error|MovementSessionError::Actor{slot,error})?;
                                        if edge {actor.clear_mobility_inputs();}
                                        Ok(())
                                    }).map_err(|error|error.to_string())?;
                                    ninja_rope::normal_hang_control(ctx,slot)?;
                                    ninja_rope::normal_principal(ctx,slot)?;
                                    ctx.services.with_actor(slot,|actor,random|actor.finish_match_control_observed(actor_terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                                        .map_err(|error|MovementSessionError::Actor{slot,error}))
                                        .map_err(|error|error.to_string())?;
                                    Ok(true)
                                }).map_err(|error|{*action_error.borrow_mut()=Some(error);
                                    MovementSessionError::Bounds("rope synchronous actor visit")})?;
                        if handled {return Ok(true);}
                    }
                    if mobility_installed {
                        let mode=services.actor(slot)?.words().body.contact.landing.entry.word_8c;
                        let settings=mobility_tools::running_settings(&controls.borrow(),configuration,slot,mode);
                        if let Some(settings)=settings {
                            let mut entities=entities.borrow_mut();let(projectiles,sequence,graves)=&mut *entities;
                            let mut attached_environment=nuclear_state.borrow_mut();
                            let (attached_rules,attached_controller)=&mut *attached_environment;
                            let mut attached_activity=registry_activity.borrow_mut();
                            let mut attached_marker=focus_marker.borrow_mut();
                            let mut ctx=mobility_tools::NormalMobilityContext {
                                services,resources,configuration,controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),
                                changes:&mut blasts,journal:&mut journal.borrow_mut(),actor_slot:slot,settings,
                                projectiles,projectile_sequence:sequence,graves,launches:&mut launches.borrow_mut(),
                                foreign:Some(mobility_tools::MobilityForeign {fire:&mut fire_state.borrow_mut(),
                                    focus:&mut strike_focus.borrow_mut(),
                                    busy:&mut carrier_busy.borrow_mut(),kamikaze_started:&mut kamikaze_started.borrow_mut(),
                                environment:Some(mobility_tools::AttachedToolEnvironment {rules:attached_rules,controller:attached_controller,
                                    action_pending:&mut attached_activity.pending_278,marker:&mut attached_marker})}),
                            };
                            let result=(||->Result<bool,String> {
                                if mobility_fast_fall {mobility_tools::normal_parachute_fast_fall(&mut ctx,slot)?;}
                                let edge=ctx.services.with_actor(slot,|actor,_|actor.complete_mobility_prefix(
                                    actor_terrain,mobility_fast_fall).map_err(|error|MovementSessionError::Actor{slot,error}))
                                    .map_err(|error|error.to_string())?;
                                if edge {
                                    mobility_tools::normal_bungee_edge(&mut ctx,slot)?;
                                    ctx.services.with_actor(slot,|actor,_|{actor.clear_mobility_inputs();Ok(())})
                                        .map_err(|error|error.to_string())?;
                                }
                                let mode=ctx.services.actor(slot).map_err(|error|error.to_string())?
                                    .words().body.contact.landing.entry.word_8c;
                                if mode==0x79 {mobility_tools::normal_hang_control(&mut ctx,slot)?;}
                                if mode==0x7a {mobility_tools::normal_parachute_control(&mut ctx,slot)?;}
                                let outcome=mobility_tools::normal_actor_control(&mut ctx,slot)?;
                                shot_finished|=outcome.finished;
                                if outcome.handled {
                                    if outcome.continues_suffix {
                                        ctx.services.with_actor(slot,|actor,random|actor.finish_match_control_observed(actor_terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                                            .map_err(|error|MovementSessionError::Actor{slot,error}))
                                            .map_err(|error|error.to_string())?;
                                    }
                                    return Ok(true);
                                }
                                Ok(false)
                            })();
                            if result.map_err(|error|{*action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("mobility synchronous actor visit")})? {return Ok(true);}
                        } else {
                            services.with_actor(slot,|actor,_| {
                                let edge=actor.complete_mobility_prefix(actor_terrain,mobility_fast_fall)
                                    .map_err(|error|MovementSessionError::Actor{slot,error})?;
                                //422160 is a proved no-op for any other selected descriptor.
                                if edge {actor.clear_mobility_inputs();}
                                Ok(())
                            })?;
                        }
                        let selected=controls.borrow().selected_weapons[slot];
                        let profile=configuration.weapons[selected];
                        if !matches!(profile.id.value(),45..=47) && profile.melee.is_none() && profile.animal.is_none() && profile.strike.is_none()
                            && profile.terrain_tool.is_none()
                            && !profile.placed.is_some_and(|settings|settings.family!=w2_sim::placed_explosives::PlacedFamily::HolyGrenade) {
                            services.with_actor(slot,|actor,random| {
                                let(consumed,launch,finished)=controls.borrow_mut().control(slot,actor,random,resources,configuration)?;
                                if let Some(launch)=launch {
                                    journal.borrow_mut().retain_detached(slot, w2_sim::worm_movement::MovementRequest {
                                        tag: 0x424,
                                        words: [launch.1[0], launch.1[1], configuration.weapons[launch.0].id.value()],
                                    })?;
                                    let launched=configuration.weapons[launch.0];
                                    let eligible=turn.borrow().active.map(physical_slot)==Some(slot)
                                        && actor.health().is_some_and(|health|health.current>0);
                                    turn.borrow_mut().record_firing_sequence(1, 1, launched.counts_attack());
                                    turn.borrow_mut().record_weapon_retirement(launched.retirement_bound(),eligible);
                                    launches.borrow_mut().push(launch);
                                }
                                if finished {
                                    let entry = actor.words().body.contact.landing.entry;
                                    journal.borrow_mut().retain_detached(slot, w2_sim::worm_movement::MovementRequest {
                                        tag: 0x425,
                                        words: [entry.word_134, entry.word_138,
                                            configuration.weapons[controls.borrow().selected_weapons[slot]].id.value()],
                                    })?;
                                }
                                shot_finished|=finished;
                                if !consumed {actor.finish_match_control_observed(actor_terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                                    .map_err(|error|MovementSessionError::Actor{slot,error})?;}
                                Ok(())
                            })?;
                        }
                    }
                    let weapon = controls.borrow().selected_weapons[slot];
                    if super::controls::inventory::utility_action::UtilityAction::from_physical(configuration.weapons[weapon].id.value()).is_some() {
                        inventory_actions::NormalUtilityContext {services,configuration,resources,elapsed_ms:active_elapsed_ms,collision:Some(actor_collision),
                            controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),
                            journal:&mut journal.borrow_mut(),slot,finished:&mut shot_finished}
                            .control().map_err(|error|{*action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("utility synchronous actor principal")})?;
                        services.with_actor(slot,|actor,random|actor.finish_match_control_observed(actor_terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                            .map_err(|error|MovementSessionError::Actor{slot,error}))?;
                        return Ok(true);
                    }
                    if configuration.weapons[weapon].id.value() == 47 {
                        let mut state = nuclear_state.borrow_mut();
                        let (rules, controller) = &mut *state;
                        let mut receiver = environment_rules::NormalNuclearContext {
                            settings: configuration.nuclear, configuration, resources,
                            controls: &mut controls.borrow_mut(), turn: &mut turn.borrow_mut(),
                            rules, controller, action_pending: &mut registry_activity.borrow_mut().pending_278,
                            marker: &mut focus_marker.borrow_mut(), journal: &mut journal.borrow_mut(),
                            finished: &mut shot_finished,
                        };
                        special_weapons::NormalNuclearActor {services, receiver: &mut receiver, slot}
                            .control().map_err(|error| {*action_error.borrow_mut() = Some(error);
                                MovementSessionError::Bounds("Nuclear normal principal")})?;
                        services.with_actor(slot, |actor, random| actor.finish_match_control_observed(actor_terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                            .map_err(|error| MovementSessionError::Actor {slot, error}))?;
                    }
                    if let Some(profile) = configuration.weapons[weapon].firearm {
                        let aim = controls.borrow().shooting[slot].aim;
                        let terrain = homing::staged_terrain(resources, &blasts)
                            .map_err(|_| MovementSessionError::Bounds("firearm current terrain"))?;
                        let mut entities=entities.borrow_mut();
                        let(projectiles,sequence,graves)=&mut *entities;
                        match (firearm_world::World { services, resources, configuration, graves,
                            effects: fire_host::CommonEffects {sequence, state: &mut fire_state.borrow_mut()},
                            controls: &mut controls.borrow_mut(), turn: &mut turn.borrow_mut(),
                            terrain, journal:&mut journal.borrow_mut(), blasts: &mut blasts,projectiles }).control(slot, profile, aim) {
                            Ok(finished) => shot_finished |= finished,
                            Err(error) => {
                                *action_error.borrow_mut() = Some(error);
                                return Err(MovementSessionError::Bounds("firearm synchronous actor visit"));
                            }
                        }
                    }
                    if configuration.weapons[weapon].placed.is_some_and(|settings|
                        settings.family!=w2_sim::placed_explosives::PlacedFamily::HolyGrenade) {
                        let mut entities=entities.borrow_mut();let(projectiles,sequence,graves)=&mut *entities;
                        let mut ctx=placed_actor::NormalPlacedActorContext {services,resources,configuration,
                            controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),projectiles,sequence,graves,
                            changes:&mut blasts,journal:&mut journal.borrow_mut(),launches:&mut launches.borrow_mut(),slot};
                        let before_launches=ctx.launches.len();
                        let outcome:placed_explosives::PlacedControlOutcome=placed_explosives::normal_actor_control(&mut ctx).map_err(|error|{
                            *action_error.borrow_mut()=Some(error);MovementSessionError::Bounds("placed actor principal")})?;
                        mobility_dispatched.borrow_mut().extend(before_launches..ctx.launches.len());
                        shot_finished|=outcome.finished;
                        if outcome.continues_suffix && ctx.services.actors()[slot].is_some() {
                            let current=ctx.changes.staged(resources).map_err(|_|MovementSessionError::Bounds("placed suffix terrain"))?;
                            let mask=w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(),&current.collision)
                                .map_err(|_|MovementSessionError::Bounds("placed suffix rows"))?;
                            let terrain=MovementTerrain::new(mask,resources.worm.mask(),resources.worm.offset.0,resources.worm.offset.1);
                            ctx.services.with_actor(slot,|actor,random|actor.finish_match_control_observed(terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                                .map_err(|error|MovementSessionError::Actor{slot,error}))?;
                        }
                    }
                    if let Some(settings)=configuration.weapons[weapon].strike {
                        let mut entities=entities.borrow_mut();let(projectiles,sequence,graves)=&mut *entities;
                        let mut ctx=strike_host::NormalStrikeActorContext {
                            resources,configuration,controls:&mut controls.borrow_mut(),turn:&mut turn.borrow_mut(),
                            projectiles,sequence,graves,changes:&mut blasts,journal:&mut journal.borrow_mut(),
                            fire:&mut fire_state.borrow_mut(),
                            launches:&mut launches.borrow_mut(),focus:&mut strike_focus.borrow_mut(),
                            busy:&mut carrier_busy.borrow_mut(),roster_guard:0,
                        };
                        let outcome=air_strikes::NormalStrikeActor {settings,services,receiver:&mut ctx,slot}
                            .control().map_err(|error| {*action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("strike actor principal")})?;
                        shot_finished|=outcome.finished;
                        if outcome.continues_suffix && services.actors()[slot].is_some() {
                            let current=ctx.changes.staged(resources)
                                .map_err(|_|MovementSessionError::Bounds("strike suffix terrain"))?;
                            let mask=w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(),&current.collision)
                                .map_err(|_|MovementSessionError::Bounds("strike suffix rows"))?;
                            let terrain=MovementTerrain::new(mask,resources.worm.mask(),resources.worm.offset.0,resources.worm.offset.1);
                            services.with_actor(slot,|actor,random|actor.finish_match_control_observed(terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                                .map_err(|error|MovementSessionError::Actor{slot,error}))?;
                        }
                    }
                    if configuration.weapons[weapon].animal.is_some() {
                        let mut entities=entities.borrow_mut();let (projectiles,sequence,graves)=&mut *entities;
                        let mut controls=controls.borrow_mut();let mut turn=turn.borrow_mut();
                        let mut journal=journal.borrow_mut();
                        let mut ctx=animal_actor::NormalAnimalActorContext {
                            services,resources,configuration,controls:&mut controls,turn:&mut turn,
                            projectiles,sequence,graves,changes:&mut blasts,journal:&mut journal,
                            launches:&mut launches.borrow_mut(),slot,
                        };
                        let outcome=animals::normal_actor_control(&mut ctx).map_err(|error| {
                            *action_error.borrow_mut()=Some(error);MovementSessionError::Bounds("animal actor principal")
                        })?;
                        shot_finished|=outcome.finished;
                        if outcome.continues_suffix && ctx.services.actors()[slot].is_some() {
                            let current=ctx.changes.staged(resources)
                                .map_err(|_|MovementSessionError::Bounds("animal suffix terrain"))?;
                            let mask=w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(),&current.collision)
                                .map_err(|_|MovementSessionError::Bounds("animal suffix rows"))?;
                            let terrain=MovementTerrain::new(mask,resources.worm.mask(),resources.worm.offset.0,resources.worm.offset.1);
                            ctx.services.with_actor(slot,|actor,random|actor.finish_match_control_observed(terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                                .map_err(|error|MovementSessionError::Actor{slot,error}))?;
                            drop(current);
                            shot_finished|=!rope_herd_visited && animals::normal_actor_after_suffix(&mut ctx).map_err(|error| {
                                *action_error.borrow_mut()=Some(error);MovementSessionError::Bounds("animal herd suffix")
                            })?;
                        }
                    }
                    if let Some(prepared)=configuration.weapons[weapon].terrain_tool {
                        let mut entities=entities.borrow_mut();let(projectiles,sequence,graves)=&mut *entities;
                        let mut control=controls.borrow_mut();let mut action=control.terrain_tools[slot];
                        let mut tool_turn=turn.borrow_mut();
                        let mut tool_journal=journal.borrow_mut();
                        let mut tool_kamikaze=kamikaze_started.borrow_mut();
                        let mut tool_fire_state=fire_state.borrow_mut();
                        let mut ctx=terrain_tools::NormalTerrainToolContext::new(melee_host::NormalMeleeContext {
                            services,resources,configuration,controls:&mut control,turn:&mut tool_turn,
                            projectiles,graves,changes:&mut blasts,journal:&mut tool_journal,
                            effects: fire_host::CommonEffects {sequence, state: &mut tool_fire_state},
                            kamikaze_started:&mut tool_kamikaze,task_source:None,
                        });
                        let outcome=terrain_tools::normal_actor_control(&mut ctx,slot,prepared,&mut action)
                            .map_err(|error|{*action_error.borrow_mut()=Some(error);
                                MovementSessionError::Bounds("terrain-tool actor principal")})?;
                        ctx.controls.terrain_tools[slot]=action;
                        shot_finished|=outcome.finished;
                        if outcome.continues_suffix && ctx.services.actors()[slot].is_some() {
                            let current=ctx.common.changes.staged(resources)
                                .map_err(|_|MovementSessionError::Bounds("tool suffix terrain"))?;
                            let mask=w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(),&current.collision)
                                .map_err(|_|MovementSessionError::Bounds("tool suffix rows"))?;
                            let terrain=MovementTerrain::new(mask,resources.worm.mask(),resources.worm.offset.0,resources.worm.offset.1);
                            ctx.common.services.with_actor(slot,|actor,random|actor.finish_match_control_observed(terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                                .map_err(|error|MovementSessionError::Actor{slot,error}))?;
                        }
                    }
                    if configuration.weapons[weapon].melee.is_some() {
                        let mut entities=entities.borrow_mut();
                        let (projectiles,sequence,graves)=&mut *entities;
                        let outcome=melee::normal_actor_control(&mut melee_host::NormalMeleeContext {
                            services,resources,configuration,controls:&mut controls.borrow_mut(),
                            turn:&mut turn.borrow_mut(),projectiles,graves,
                            changes:&mut blasts,journal:&mut journal.borrow_mut(),
                            kamikaze_started:&mut kamikaze_started.borrow_mut(),
                            effects: fire_host::CommonEffects {sequence, state: &mut fire_state.borrow_mut()},
                            task_source:None,
                        },slot).map_err(|error| {
                            *action_error.borrow_mut()=Some(error);
                            MovementSessionError::Bounds("melee synchronous actor visit")
                        })?;
                        shot_finished|=outcome.finished;
                        if outcome.continues_suffix && services.actors()[slot].is_some() {
                            let current=blasts.staged(resources).map_err(|error| {
                                *action_error.borrow_mut()=Some(error);MovementSessionError::Bounds("melee suffix terrain")
                            })?;
                            let mask=w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(),&current.collision)
                                .map_err(|_|MovementSessionError::Bounds("melee suffix terrain rows"))?;
                            let terrain=MovementTerrain::new(mask,resources.worm.mask(),resources.worm.offset.0,resources.worm.offset.1);
                            services.with_actor(slot,|actor,random|actor.finish_match_control_observed(terrain, random, |current| {camera_suffix.borrow_mut()[slot] = Some(*current);})
                                .map_err(|error|MovementSessionError::Actor{slot,error}))?;
                        }
                    }
                    Ok(true)
                },
                (|slot, emitted| {
                    journal.borrow_mut().observe_with_fall_sprites(slot, emitted,
                        &mut fire_state.borrow_mut().common_sprites)
                },
                |_, _, _| {},
                |slot, current| {
                    let suffix = camera_suffix.borrow_mut()[slot].take();
                    if current.is_none() { return; }
                    let Some(actor) = suffix else { return; };
                    let admission = camera_regions::actor::late_admission(
                        actor.words().body.contact.landing.entry.word_8c,
                        !super::controls::ready(&actor));
                    if matches!(admission, camera_regions::actor::LateCameraAdmission::BeforeActivity
                        | camera_regions::actor::LateCameraAdmission::AfterActivity) {
                        camera_regions::observe_actor(&mut registry_activity.borrow_mut(),
                            configuration, slot, &actor, camera_bounds);
                    }
                }),
            )
            .map_err(|error| action_error.into_inner().unwrap_or_else(|| error.to_string()))?;
        shot_finished |= input_shot_finished.get();
        let _ = nuclear_state.into_inner();
        let launches = launches.into_inner();
        let mut blasts = blasts.into_inner();
        let mut focus_marker = focus_marker.into_inner();
        let mut strike_focus = strike_focus.into_inner();
        let mut carrier_busy = carrier_busy.into_inner();
        let (mut projectiles, mut projectile_sequence, mut graves) = entities.into_inner();
        let mut turn = turn.into_inner();
        //Input439210 precedes43aa40's interpolation. A later controller
        //death/timeout retirement is recorded separately after that stage.
        let mut clock = ClockWork {
            hide_before: matches!(
                self.turn.phase,
                w2_sim::hotseat_match::TurnPhase::Active
                    | w2_sim::hotseat_match::TurnPhase::Retreat
            ) && turn.phase == w2_sim::hotseat_match::TurnPhase::Resolving,
            ..ClockWork::default()
        };
        for (receipt, (weapon, packet)) in launches.iter().enumerate() {
            if mobility_dispatched.borrow().contains(&receipt)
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
                &mut projectiles,
                &mut projectile_sequence,
                None,
                *weapon,
                *packet,
                &mut journal.borrow_mut(),
            )?;
        }
        movement.transact_match(|services| {
            let shared = RefCell::new((&mut turn, &mut graves));
            homing::finish_constructors(
                configuration,
                resources,
                services,
                &mut projectiles,
                &mut projectile_sequence,
                &mut blasts,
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
                        &mut journal.borrow_mut(),
                        configuration,
                        projectiles,
                    )
                },
                &mut |services, projectiles, sequence, changes, terrain, event| {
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
                        &mut journal.borrow_mut(),
                        &mut fire_state.borrow_mut(),
                        event,
                    )
                },
                &journal,
            )
        })?;
        let constructor_blasts = blasts.len();

        movement.transact_match(|services| {
            journal.borrow_mut().flush(services).string_err()?;
            for slot in &drowned {
                journal
                    .borrow_mut()
                    .remove_entity(common_registry::RegistryEntity::Actor { slot: *slot as u8 })?;
                services.remove_actor(*slot).string_err()?;
                water_bubbles[*slot] = 0;
                if requested == Some(*slot) {
                    requested = None;
                }
                if animation.is_some_and(|current| current.slot == *slot) {
                    animation = None;
                }
            }
            for (slot, grave) in graves.iter_mut().enumerate() {
                let Some(active) = grave else { continue };
                let identity = common_registry::RegistryEntity::Grave {
                    slot: slot as u16,
                    order: 0,
                };
                if active.active() {
                    journal.borrow_mut().promote_entity(identity)?;
                    //42c295..42c303: the same active receiver submits group13
                    //BEFORE its removal boundary/phase/bubble event suffix.
                    camera_regions::point(
                        &mut registry_activity.borrow_mut().camera_grave,
                        active.body.position,
                    );
                }
                let event = services.with_random(|random| {
                    Ok::<_, String>(active.advance_event(removal_y, random))
                })?;
                water::emit_grave_bubble(
                    active,
                    event,
                    &mut scene_tasks.borrow_mut(),
                    services.environment().waterline,
                    &mut journal.borrow_mut(),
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
                    journal.borrow_mut().remove_entity(identity)?;
                    *grave = None;
                }
            }
            if let Some(slot) = completed_death {
                water_bubbles[slot] = 0;
                let actor = *services.actor(slot).string_err()?;
                let words = actor.words();
                let landing = words.body.contact.landing;
                let position = landing.position;
                //Its power30 emission was already settled synchronously at
                //the completing physical visit; never emit/debit it twice.
                journal.borrow_mut().register_entity_at(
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
                journal
                    .borrow_mut()
                    .remove_entity(common_registry::RegistryEntity::Actor { slot: slot as u8 })?;
                services.remove_actor(slot).string_err()?;
                animation = None;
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
                    &mut turn,
                    &mut graves,
                    &mut journal.borrow_mut(),
                    configuration,
                    &projectiles,
                )?;
                homing::receive_projectile_blast(
                    &mut projectiles,
                    *blast,
                    None,
                    &mut journal.borrow_mut().blast_tiers,
                )?;
            }
            let shared = RefCell::new((&mut turn, &mut graves));
            let event_marker = RefCell::new(focus_marker);
            let mut homing_latch = controls.borrow().homing_announced_9c;
            homing::advance_events(
                configuration,
                resources,
                services,
                &mut projectiles,
                &mut projectile_sequence,
                registry_counter,
                removal_y,
                &mut blasts,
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
                        &mut journal.borrow_mut(),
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
                            journal: &mut journal.borrow_mut(),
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
                            &mut journal.borrow_mut(),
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
                        &mut journal.borrow_mut(),
                        &mut fire_state.borrow_mut(),
                        event,
                    )
                },
                &mut |services, projectiles, sequence, changes, terrain, slot, active| {
                    let mut shared = shared.borrow_mut();
                    let (turn, graves) = &mut *shared;
                    let state = active.animal.take().expect("selected animal event");
                    let stage = RefCell::new(std::mem::replace(
                        terrain,
                        homing::StagedTerrain {
                            collision: Vec::new(),
                            cluster: None,
                        },
                    ));
                    let mut contacts = animal_host::StagedContacts {
                        inner: contacts(resources, services.actors())?,
                        stage: &stage,
                        resources,
                        world: world_objects::WorldContactView::new(projectiles, slot, 3),
                    };
                    let mut marker = *event_marker.borrow();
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
                            journal: &mut journal.borrow_mut(),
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
                    *event_marker.borrow_mut() = marker;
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
                        &mut journal.borrow_mut(),
                        &mut fire_state.borrow_mut(),
                        &mut strike_focus,
                        &mut carrier_busy,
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
                            &mut journal.borrow_mut(),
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
                            &mut journal.borrow_mut(),
                            &mut fire_state.borrow_mut(),
                            &mut scene_tasks.borrow_mut(),
                            &mut event_marker.borrow_mut(),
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
                            &mut journal.borrow_mut(),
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
                        &mut journal.borrow_mut(),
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
                        [
                            environment_controller.left_fixed,
                            (1920_i32 << 16).wrapping_sub(environment_controller.left_fixed),
                            environment_controller.top_fixed,
                        ],
                        position,
                        wet,
                    )
                },
                &mut homing_latch,
                &journal,
            )?;
            controls.borrow_mut().homing_announced_9c = homing_latch;
            focus_marker = event_marker.into_inner();
            Ok::<_, String>(())
        })?;
        //4151a0 posts each collected crate's text in its pickup order.
        for notice in world_pickups.borrow().iter() {
            if let Some(text) = resources.root_captions.format_pickup(notice.contents)? {
                let private = !matches!(
                    notice.contents,
                    w2_sim::world_objects::CratePickupNotice::Health(_)
                );
                root_hud.pickup_42d(notice.collector[0], &text, private);
            }
        }
        // Core3ea forwards its real children before428540/426c80. Compose the
        // preceding ordered mutations once, then clear water rows in these
        // same retained planes. Any failure still precedes the match commit.
        let mut final_terrain = homing::staged_terrain(resources, &blasts)?;
        let mut environment_terrain_changed = false;
        movement.transact_match(|services| {
            if let Some(amplitude) = root_hud.rows_3ea().bounce_amplitude {
                //427c21 calls45c000: amplitude is word4 (gain), not pitch.
                journal
                    .borrow_mut()
                    .retain_common_cue(
                        super::common_audio::CommonCue {
                            source: super::common_audio::CommonCueSource::Environment,
                            banked: false,
                            delivery: super::common_audio::CommonCueDelivery::Queued,
                            words: [0x56, 8, 0x10000, amplitude as u32, 0],
                        },
                        &configuration.roster.counts[..configuration.teams.len()],
                    )
                    .string_err()?;
            }
            environment_rules::advance_health_bars(
                services,
                &mut environment_health_bars,
                &mut registry_activity.borrow_mut().pending_278,
            )?;
            environment_rules::NormalEnvironmentProgress {
                state: &mut environment_rules,
                envelope: &mut environment_envelope,
                services,
                common: &mut environment_rules::NormalEnvironmentHost {
                    root_hud: Some(&mut root_hud),
                    registered_teams: configuration.teams.len(),
                    controller: &mut environment_controller,
                    resources,
                    action_pending: &mut registry_activity.borrow_mut().pending_278,
                    terrain: &mut final_terrain,
                    terrain_changed: &mut environment_terrain_changed,
                    journal: &mut journal.borrow_mut(),
                    effects: &mut environment_effects,
                    notices: &mut environment_notices,
                    envelope_output: &mut environment_output,
                },
            }
            .advance_after_children()?;
            root_hud.captions_3ea();
            Ok::<_, String>(())
        })?;
        //439c80/425 is distinct from the424 ammunition arm. Its actual
        //descriptor54 gate controls the controller latch, and4392a0 updates
        //only4d0. Never install active4cc until the FULL415ed0 guard is zero.
        let explicit_acknowledgements: Vec<_> = journal
            .borrow()
            .requests
            .iter()
            .filter_map(|(slot, request)| {
                (request.tag == 0x425).then_some((*slot, request.words[2]))
            })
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
                let eligible = turn.active.map(physical_slot) == Some(slot)
                    && movement.actors()[slot]
                        .as_ref()
                        .and_then(|actor| actor.health())
                        .is_some_and(|health| health.current > 0);
                turn.record_weapon_retirement(retirement_bound, eligible);
                turn.acknowledge_shooting(true);
            }
        }
        if explicit_acknowledgements.is_empty()
            && shot_finished
            && let Some(slot) = turn.active.map(physical_slot)
            && let Some(index) = controls.borrow().selected_profile(slot)
        {
            let weapon = configuration.weapons[index];
            if weapon.ends_turn_on_acknowledgement() {
                let eligible = movement.actors()[slot]
                    .as_ref()
                    .and_then(|actor| actor.health())
                    .is_some_and(|health| health.current > 0);
                turn.record_weapon_retirement(weapon.retirement_bound(), eligible);
                turn.acknowledge_shooting(true);
            }
        }
        clock.hide_before |= turn.shooting_acknowledgement;

        //Actual team3ea follows its actor children;409410 advances once here
        //before43aa40. This normal factory owns the proved ordinary offline
        //context; imported GAME/network/restore contexts need their own binding.
        //Cue admission never suppresses countdown/expiry434.
        selection_pause::visit_teams(
            &mut turn,
            &mut journal.borrow_mut(),
            Some(selection_pause::CueAdmission::ordinary_offline()),
            configuration.teams.len(),
        )
        .string_err()?;

        //Actual controller entry follows all synchronous body/emission work.
        //Apply ONLY real433/434 notifications; no UI/menu/pause alias exists.
        for (_, request) in &journal.borrow().requests {
            turn.controller_event(request.tag);
        }
        let elapsed_roster = turn
            .active
            .map(physical_slot)
            .and_then(|slot| movement.actors()[slot].as_ref())
            .map(|actor| actor.tools().roster_f00);
        if elapsed_roster.is_some_and(|guard| turn.permits_active_elapsed(guard)) {
            active_elapsed_ms = active_elapsed_ms.wrapping_add(20);
        }
        //43ad81 advances an already activated forced drop before settlement;
        //only typed word2's3f5 arms it (`cheats::deliver`), never the adapter.
        if turn.active.is_some() {
            movement.transact_match(|services| {
                world_objects::controller_forced(
                    services,
                    configuration,
                    resources,
                    &mut projectiles,
                    &mut projectile_sequence,
                    &final_terrain,
                    &mut world.borrow_mut(),
                    &mut registry_activity.borrow_mut(),
                    &mut journal.borrow_mut(),
                    &mut world_drops,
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
        if turn.active.map(physical_slot).is_some_and(|slot| {
            movement.actors()[slot]
                .as_ref()
                .is_none_or(|actor| actor.health().is_some_and(|health| health.current == 0))
        }) {
            //43aa40 releases a dead active owner through439210/416. The
            //same staged control word rolls back with a later tick error.
            let (team, _) = turn.active.expect("checked active owner");
            let owner_slot = inventory_actions::retained_owner_slot(&controls.borrow(), &turn)
                .filter(|slot| movement.actors()[*slot].is_some());
            if let Some(slot) = owner_slot {
                movement.transact_match(|services| {
                    inventory_actions::NormalUtilityContext {
                        services,
                        configuration,
                        resources,
                        elapsed_ms: active_elapsed_ms,
                        collision: Some(&final_terrain.collision),
                        controls: &mut controls.borrow_mut(),
                        turn: &mut turn,
                        journal: &mut journal.borrow_mut(),
                        slot,
                        finished: &mut shot_finished,
                    }
                    .release_team_416()
                })?;
                turn.finish_owner();
                utility_controller_retired = true;
            }
            super::controls::inventory::selection::retain_active_worm(
                &mut controls.borrow_mut().inventory_active_worms,
                u32::from(team),
                0,
            )
            .string_err()?;
            turn.skip();
            clock.hide_after = true;
        }
        //0x43adc9: a living owner still holding control is next tested by
        //0x415d90, i.e. 0x403c60 over the 415b20 mode mirror. Knocked7d/7e,
        //81/82 and sinking83 take43af60: 45cce0 activity, then439210/416.
        //Hit receivers that already skipped this turn have left Active and
        //Retreat, and a dead owner was released above, so neither repeats.
        if matches!(
            turn.phase,
            w2_sim::hotseat_match::TurnPhase::Active | w2_sim::hotseat_match::TurnPhase::Retreat
        ) && let Some((team, worm)) = turn.active
            && movement.actors()[physical_slot((team, worm))]
                .as_ref()
                .is_some_and(|actor| {
                    w2_sim::hotseat_match::owner_mode_ends_control(
                        actor.words().body.contact.landing.entry.word_8c,
                    )
                })
        {
            registry_activity.borrow_mut().pending_278 = 12;
            let owner_slot = inventory_actions::retained_owner_slot(&controls.borrow(), &turn)
                .filter(|slot| movement.actors()[*slot].is_some());
            if let Some(slot) = owner_slot {
                movement.transact_match(|services| {
                    inventory_actions::NormalUtilityContext {
                        services,
                        configuration,
                        resources,
                        elapsed_ms: active_elapsed_ms,
                        collision: Some(&final_terrain.collision),
                        controls: &mut controls.borrow_mut(),
                        turn: &mut turn,
                        journal: &mut journal.borrow_mut(),
                        slot,
                        finished: &mut shot_finished,
                    }
                    .release_team_416()
                })?;
                turn.finish_owner();
                utility_controller_retired = true;
            }
            super::controls::inventory::selection::retain_active_worm(
                &mut controls.borrow_mut().inventory_active_worms,
                u32::from(team),
                0,
            )
            .string_err()?;
            turn.skip();
            clock.hide_after = true;
        }
        let team_task_count = inventory_actions::team_task_count(&projectiles[..]);
        let retirement_slot = inventory_actions::retained_owner_slot(&controls.borrow(), &turn);
        if !utility_controller_retired
            && turn.retirement_ready
            && team_task_count == 0
            && let Some(slot) = retirement_slot
        {
            movement.transact_match(|services| {
                inventory_actions::NormalUtilityContext {
                    services,
                    configuration,
                    resources,
                    elapsed_ms: active_elapsed_ms,
                    collision: Some(&final_terrain.collision),
                    controls: &mut controls.borrow_mut(),
                    turn: &mut turn,
                    journal: &mut journal.borrow_mut(),
                    slot,
                    finished: &mut shot_finished,
                }
                .release_team_416()
            })?;
            turn.finish_owner();
            utility_controller_retired = true;
            clock.hide_after = true;
        }
        let resolving = matches!(
            turn.phase,
            w2_sim::hotseat_match::TurnPhase::Selecting
                | w2_sim::hotseat_match::TurnPhase::Resolving
        );
        //43aa40's4a0 arm also visits health/sort/death settlement between
        //repeated shots. TEAM414 blocks CPU work until that prefix can clear
        //pending damage and deliver415; next-turn work still requires127.
        let controller_settlement = resolving
            || (turn.phase == w2_sim::hotseat_match::TurnPhase::Active && turn.controls_ended);
        //43aa40 queries7d4 word2 after the synchronous constructor/removal
        //visits. This is the live427/429 projection of this SAME registry,
        //not a second retained counter or a physical-category inference.

        let settled = team_task_count == 0
            && projectiles
                .iter()
                .flatten()
                .all(|entry| !placed_host::blocks_settlement(entry))
            && graves.iter().flatten().all(|grave| !grave.active())
            && requested.is_none()
            && animation.is_none()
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
            .transact_match(|services| journal.borrow_mut().flush(services))
            .string_err()?;
        let mut round_statistics = self.round_statistics.clone();
        round_statistics.results = results_progress.into_inner();
        let statistics_prefix = journal.borrow().health_requests.len();
        let statistics_switch_prefix = actor_switches.borrow().len();
        round_statistics.stage_notices(
            &journal.borrow().health_requests,
            &actor_switches.borrow(),
            None,
        )?;
        //439c80/3fe and3f2 read the48c owner retained while this tick's
        //synchronous blasts and drowning removals delivered them.
        {
            let mut journal = journal.borrow_mut();
            common_audio.observe_notices(
                self.round_statistics
                    .attribution_owner()
                    .map(|[team, _]| team),
                journal.blast_tiers,
                journal.drowning_notice,
            );
            journal.blast_tiers = request_journal::BlastTiers::default();
            journal.drowning_notice = false;
        }
        let action_replay_prefix = if controller_settlement && settled {
            movement
                .transact_match(|services| journal.borrow_mut().flush(services))
                .string_err()?;
            Some(journal.borrow().health_requests.len())
        } else {
            None
        };
        //43aa40 asks43a930 BEFORE acknowledging pending health or selecting a
        //death, and before its round/crate/next-turn branches. These readonly
        //observations never delay or alter the existing authoritative work.
        let action_replay_boundary = action_replay_prefix
            .filter(|_| {
                turn.previous_team() != 0
                    && registry_activity.borrow().pending_278 == 0
                    && !carrier_busy
                    && !*mine_busy.borrow()
            })
            .map(|prefix| {
                let roster = Roster::observe(movement.actors(), configuration.roster.counts);
                let teams = super::controls::inventory::utility::controller_team_health(
                    &roster,
                    &controls.borrow().surrendered,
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
        let mut action_replay_metrics_reset = None;
        //This is the SAME settled43aa40 prefix already observed by replay,
        //after synchronous activity/owner work and before health/death/round.
        let root_controller_entry = controller_settlement
            && settled
            && registry_activity.borrow().pending_278 == 0
            && !carrier_busy
            && !*mine_busy.borrow();
        let wants_damage_acknowledgement = pending_damage && settled && controller_settlement;
        let acknowledged_damage =
            wants_damage_acknowledgement && root_controller_entry && root_hud.request_bars();
        let mut root_controller_pending = wants_damage_acknowledgement && !acknowledged_damage;
        if acknowledged_damage {
            action_replay_metrics_reset = action_replay_prefix;
            //4276a0 sends41f before its415bf0/415af0 loop: the controller's41f
            //case calls439400 and ignores its result on this path.
            let commentary_health = super::controls::inventory::utility::controller_team_health(
                &Roster::observe(movement.actors(), configuration.roster.counts),
                &controls.borrow().surrendered,
            );
            movement.transact_match(|services| {
                common_audio
                    .commentary(common_audio::CommentaryContext {
                        services,
                        journal: &mut journal.borrow_mut(),
                        statistics: &mut round_statistics,
                        turn: &mut turn,
                        team_health: commentary_health,
                        counts: &configuration.roster.counts[..configuration.teams.len()],
                    })
                    .map(|_| ())
            })?;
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
                                .borrow_mut()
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
                            controls.borrow_mut().actor_draw[slot].notice_2da =
                                health.pending as u32;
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
        //Native427730 precedes dead-actor selection. Only an actual signed
        //adjacent inversion requests427ce0; its successful readiness return
        //permits the separate4277c0 scan. Either branch occupies this visit,
        //including an already pending swap that cannot be restarted.
        if root_controller_entry && !pending_damage {
            let row_roster = Roster::observe(movement.actors(), configuration.roster.counts);
            let row_health = super::controls::inventory::utility::controller_team_health(
                &row_roster,
                &controls.borrow().surrendered,
            );
            let value = |team: u32| row_health[team as usize - 1];
            if root_hud.sort_needed(value) {
                root_controller_pending = true;
                if root_hud.request_bars() {
                    root_hud.start_sort_if_idle(value);
                }
            }
        }
        //43aa40 reads415960 only after health/bar/sort work. Its read clears
        //the same worm68 even when the following caption ring is full.
        if root_controller_entry
            && !pending_damage
            && !root_controller_pending
            && let Some([team, worm]) = round_statistics.attribution_owner()
        {
            let pending = round_statistics.take_pending_kills(team, worm)?;
            if pending != 0 {
                let count = u8::try_from(pending.min(15)).map_err(|_| {
                    "The wrapped kill-caption count reaches an undefined native table index."
                        .to_owned()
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
                movement.transact_match(|services| {
                    root_hud.emit_variant(
                        services,
                        &resources.root_captions,
                        super::resources::root_captions::CaptionKind::Kills(count),
                        team + 0x10,
                        name,
                    )
                })?;
                //45cce0 is shared activity278=12, not a statistics reset.
                registry_activity.borrow_mut().pending_278 = 12;
                root_controller_pending = true;
            }
        }
        // One deferred41d is selected per settled controller visit. Pending
        // health acknowledgement occupies its own visit before this selection.
        if controller_settlement
            && settled
            && !acknowledged_damage
            && !root_controller_pending
            && requested.is_none()
            && animation.is_none()
        {
            requested = death::select(movement.actors());
            if requested.is_some() {
                action_replay_metrics_reset = action_replay_prefix;
            }
        }
        //The native reverse zero-health row scan follows deferred41d and
        //precedes terminal/next-turn work. A pending removal occupies this
        //visit without restarting its caption, RNG or cue.
        if root_controller_entry
            && !pending_damage
            && !root_controller_pending
            && requested.is_none()
            && animation.is_none()
        {
            let row_roster = Roster::observe(movement.actors(), configuration.roster.counts);
            let row_health = super::controls::inventory::utility::controller_team_health(
                &row_roster,
                &controls.borrow().surrendered,
            );
            if root_hud.removal_needed(|team| row_health[team as usize - 1]) {
                root_controller_pending = true;
                if root_hud.request_bars()
                    && let Some((_, team)) =
                        root_hud.start_removal_if_idle(|team| row_health[team as usize - 1])
                {
                    let configured = configuration
                        .teams
                        .iter()
                        .find(|configured| u32::from(configured.raw_team) == team)
                        .ok_or("The removed row has no configured team.")?;
                    movement.transact_match(|services| {
                        root_hud.emit_variant(
                            services,
                            &resources.root_captions,
                            super::resources::root_captions::CaptionKind::Eliminated,
                            team + 0x10,
                            &configured.name,
                        )
                    })?;
                    journal
                        .borrow_mut()
                        .retain_common_cue(
                            super::common_audio::CommonCue {
                                source: super::common_audio::CommonCueSource::Environment,
                                banked: false,
                                delivery: super::common_audio::CommonCueDelivery::Queued,
                                words: [0x55, 8, 0x10000, 0x10000, 0],
                            },
                            &configuration.roster.counts[..configuration.teams.len()],
                        )
                        .string_err()?;
                }
            }
        }
        let mut controls = controls.into_inner();
        let roster = Roster::observe(movement.actors(), configuration.roster.counts);
        //4159d0 affects only controller eligibility. Preserve the actual
        //unfiltered roster for health/statistics/environmental consumers.
        let controller_team_health = super::controls::inventory::utility::controller_team_health(
            &roster,
            &controls.surrendered,
        );
        let living_teams = controller_team_health
            .iter()
            .take(configuration.teams.len())
            .filter(|&&health| health > 0)
            .count();
        let environment_controller_pending = registry_activity.borrow().pending_278 != 0;
        let shooting_guard = turn
            .active
            .map(physical_slot)
            .and_then(|slot| movement.actors()[slot].as_ref())
            .map(|actor| actor.tools().roster_f00);
        let started_retreat =
            shooting_guard.is_some_and(|guard| turn.consume_shooting_acknowledgement(guard));
        if started_retreat {
            //43aa40's acknowledged/full415ed0-zero arm sends TEAM421
            //before installing retreat. The same actor260 and distinct
            //TEAMb0 clear here; neither waits for actor416 retirement.
            let slot = physical_slot(turn.active.ok_or("Acknowledged shot lost its owner.")?);
            movement.transact_match(|services| {
                let mut finished = false;
                inventory_actions::NormalUtilityContext {
                    services,
                    configuration,
                    resources,
                    elapsed_ms: active_elapsed_ms,
                    collision: Some(&final_terrain.collision),
                    controls: &mut controls,
                    turn: &mut turn,
                    journal: &mut journal.borrow_mut(),
                    slot,
                    finished: &mut finished,
                }
                .acknowledged_team_421()
            })?;
        }
        //The timer and settled415 use the actual full roster query. Physical
        //motion remains in mandatory resolution below; it cannot substitute
        //for this independent controller gate or clear414 during firing.
        let actor_ready = shooting_guard == Some(0);
        let mandatory = environment_controller_pending
            || root_controller_pending
            || carrier_busy
            || *mine_busy.borrow()
            || acknowledged_damage
            || requested.is_some()
            || animation.is_some()
            || graves.iter().flatten().any(|grave| grave.active())
            || death::select(movement.actors()).is_some()
            || projectiles
                .iter()
                .flatten()
                .any(placed_host::blocks_settlement)
            || movement.actors().iter().flatten().any(|actor| {
                !ready(actor)
                    || actor
                        .health()
                        .is_some_and(|health| health.pending != 0 || health.word_17c != 0)
            });
        let eligibility = w2_sim::environment_rules::RoundEligibility {
            ending: u32::from(turn.controls_ended),
            shot_ack_pending: u32::from(turn.shooting_acknowledgement),
            retreat_ms: turn.retreat_ms,
            active_team: turn.active.map_or(0, |(team, _)| u32::from(team)),
            blocked_4b0: u32::from(turn.controller_blocked),
            roster_guard: shooting_guard.unwrap_or(u32::MAX) as i32,
        };
        //43aa40's settled127 branch, with no126 game-over latch and at least two
        //eligible teams, calls439400 BEFORE its43b430 48c/490 clear. A nonzero
        //result calls45ccf0(2) (278=100) and returns before round/crate/turn work.
        let commentary_consumed = if !started_retreat
            && !mandatory
            && resolving
            && turn.previous_team() != 0
            && living_teams >= 2
            && turn.outcome.is_none()
        {
            let consumed = movement.transact_match(|services| {
                common_audio.commentary(common_audio::CommentaryContext {
                    services,
                    journal: &mut journal.borrow_mut(),
                    statistics: &mut round_statistics,
                    turn: &mut turn,
                    team_health: controller_team_health,
                    counts: &configuration.roster.counts[..configuration.teams.len()],
                })
            })?;
            if consumed {
                registry_activity.borrow_mut().pending_278 = 100;
            }
            consumed
        } else {
            false
        };
        let action_attribution_end = if !commentary_consumed
            && !started_retreat
            && !mandatory
            && resolving
            && turn.previous_team() != 0
        {
            movement
                .transact_match(|services| journal.borrow_mut().flush(services))
                .string_err()?;
            Some(journal.borrow().health_requests.len())
        } else {
            None
        };
        let mut environment_consumed = false;
        movement.transact_match(|services| {
            let mut common = environment_rules::NormalEnvironmentHost {
                root_hud: Some(&mut root_hud),
                registered_teams: configuration.teams.len(),
                controller: &mut environment_controller,
                resources,
                action_pending: &mut registry_activity.borrow_mut().pending_278,
                terrain: &mut final_terrain,
                terrain_changed: &mut environment_terrain_changed,
                journal: &mut journal.borrow_mut(),
                effects: &mut environment_effects,
                notices: &mut environment_notices,
                envelope_output: &mut environment_output,
            };
            let mut round = environment_rules::NormalRoundEnvironment {
                round: &mut sudden_death,
                environment: &mut environment_rules,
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
                    turn.phase,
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
        let mut crate_drop_consumed = false;
        if !started_retreat
            && !mandatory
            && !commentary_consumed
            && !environment_consumed
            && resolving
            && living_teams >= 2
        {
            movement.transact_match(|services| {
                crate_drop_consumed = world_objects::controller_drop(
                    services,
                    configuration,
                    resources,
                    &mut projectiles,
                    &mut projectile_sequence,
                    &final_terrain,
                    &mut world.borrow_mut(),
                    &mut registry_activity.borrow_mut(),
                    &mut journal.borrow_mut(),
                    &mut world_drops,
                    (1..=configuration.teams.len())
                        .map(|advance| {
                            ((usize::from(turn.previous_team()) + advance - 1)
                                % configuration.teams.len())
                                + 1
                        })
                        .find(|team| controller_team_health[*team - 1] > 0)
                        .ok_or("The settled crate caller has no living registered team.")?
                        as u8,
                    sudden_death.transition_delay != 0 || sudden_death.active,
                )?;
                Ok::<_, String>(())
            })?;
        }
        //Fewer than2 eligible teams call439210 before clearing the owner.
        //Active timeout follows the actual ControlsEnded transition below.
        //The distinct4c4/queryword2 path already ran at its earlier actualsite.
        if !utility_controller_retired
            && let Some(slot) = inventory_actions::retained_owner_slot(&controls, &turn)
        {
            let terminal_eligibility = !started_retreat
                && !mandatory
                && !environment_consumed
                && !crate_drop_consumed
                && settled
                && living_teams < 2;
            if terminal_eligibility {
                movement.transact_match(|services| {
                    inventory_actions::NormalUtilityContext {
                        services,
                        configuration,
                        resources,
                        elapsed_ms: active_elapsed_ms,
                        collision: Some(&final_terrain.collision),
                        controls: &mut controls,
                        turn: &mut turn,
                        journal: &mut journal.borrow_mut(),
                        slot,
                        finished: &mut shot_finished,
                    }
                    .release_team_416()
                })?;
                turn.finish_owner();
                utility_controller_retired = true;
                clock.hide_after = true;
            }
        }
        let inventory_retiring_owner = if turn.phase == w2_sim::hotseat_match::TurnPhase::Active {
            turn.active
        } else {
            None
        };
        let countdown_before = turn.turn_ms;
        let controls_ended_before = turn.controls_ended;
        let mut turn_effect = if started_retreat || utility_controller_retired {
            w2_sim::hotseat_match::TurnEffect::None
        } else {
            turn.advance_with_team_health(
                &roster,
                actor_ready,
                mandatory || commentary_consumed || environment_consumed || crate_drop_consumed,
                controller_team_health,
            )
        };
        if controls_ended_before
            && !turn.controls_ended
            && turn.phase == w2_sim::hotseat_match::TurnPhase::Active
            && turn.active == inventory_retiring_owner
        {
            let slot = physical_slot(turn.active.ok_or("Restored controls lost their owner.")?);
            focus_marker = movement.transact_match(|services| {
                inventory_actions::actor_controls_415(services, &mut journal.borrow_mut(), slot)
            })?;
        }
        if let Some(position) = journal.borrow().controller_position {
            common_audio.record_origin(position);
        }
        //The independent positive-to-zero cue precedes43aa40's warning arm.
        if inventory_retiring_owner.is_some()
            && countdown_before > 0
            && turn.turn_ms == 0
            && matches!(turn_effect, TurnEffect::ControlsEnded { .. })
        {
            journal
                .borrow_mut()
                .retain_common_cue(
                    common_audio::countdown_expiry(),
                    &configuration.roster.counts[..configuration.teams.len()],
                )
                .string_err()?;
        }
        //43aa40 observes the actual post-decrement4d8 before439210 clears
        //its owner. These two retained cue words never advance the timer.
        if let Some((team, _)) = inventory_retiring_owner
            && let Some(cue) = common_audio
                .observe_countdown(u32::from(team), turn.turn_ms)
                .map_err(str::to_owned)?
        {
            journal
                .borrow_mut()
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
            let cue = common_audio.timeout_cue(
                u32::from(team),
                &journal.borrow().common_registry,
                movement.actors(),
            )?;
            journal
                .borrow_mut()
                .retain_common_cue(
                    cue,
                    &configuration.roster.counts[..configuration.teams.len()],
                )
                .string_err()?;
            //The sole turn processor has now stored zero and emitted the
            //actual Active timeout. Dispatch416 before clearing its owner;
            //Retreat expiry keeps its distinct414 path above.
            if let Some(slot) = inventory_actions::retained_owner_slot(&controls, &turn) {
                movement.transact_match(|services| {
                    inventory_actions::NormalUtilityContext {
                        services,
                        configuration,
                        resources,
                        elapsed_ms: active_elapsed_ms,
                        collision: Some(&final_terrain.collision),
                        controls: &mut controls,
                        turn: &mut turn,
                        journal: &mut journal.borrow_mut(),
                        slot,
                        finished: &mut shot_finished,
                    }
                    .release_team_416()
                })?;
                turn.finish_owner();
            }
            clock.hide_after = true;
            super::controls::inventory::selection::retain_active_worm(
                &mut controls.inventory_active_worms,
                u32::from(team),
                0,
            )
            .string_err()?;
        }
        movement
            .transact_match(|services| journal.borrow_mut().flush(services))
            .string_err()?;
        let actor_switches = actor_switches.into_inner();
        let suffix_switches = actor_switches[statistics_switch_prefix..]
            .iter()
            .map(|(index, owner)| {
                index
                    .checked_sub(statistics_prefix)
                    .map(|index| (index, *owner))
                    .ok_or("A statistics switch precedes the already observed prefix.")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let suffix_end = action_attribution_end
            .map(|index| {
                index
                    .checked_sub(statistics_prefix)
                    .ok_or("The statistics attribution clear precedes its observed prefix.")
            })
            .transpose()?;
        round_statistics.stage_notices(
            &journal.borrow().health_requests[statistics_prefix..],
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
                        super::resources::root_captions::CaptionKind::Winner,
                        u32::from(team) + 0x10,
                        configured.name.as_slice(),
                    )
                }
                w2_sim::hotseat_match::TurnOutcome::Draw => (
                    super::resources::root_captions::CaptionKind::Draw,
                    0x17,
                    &[][..],
                ),
            };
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
                    round_statistics.team_received_damage(u32::from(team))?,
                ))
            }
            TurnEffect::Completed(w2_sim::hotseat_match::TurnOutcome::Draw) => {
                common_audio::draw_cue(u32::from(turn.previous_team()))
            }
            _ => None,
        };
        if let Some(cue) = terminal_cue {
            journal
                .borrow_mut()
                .retain_common_cue(
                    cue,
                    &configuration.roster.counts[..configuration.teams.len()],
                )
                .string_err()?;
        }
        let mut inventory_unlocks = Vec::new();
        cpu.borrow_mut().reconcile_owner(configuration, &controls)?;
        if turn.outcome.is_some() {
            cpu.borrow_mut().finish_team(configuration)?;
        }
        let mut turn_activation = manual_activation.into_inner();
        if let TurnEffect::Started {
            team,
            worm: sequential_worm,
        } = turn_effect
        {
            common_audio.begin_turn();
            let worm = if environment_controller.selection_mode == 1 {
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
                    let [initial_health, same_team_removed, other_team_removed] =
                        round_statistics.intelligent_words(team, physical)?;
                    observations[usize::from(physical - 1)] = Some(
                        super::controls::inventory::intelligent_selection::WormWords {
                            current_health: health,
                            initial_health,
                            same_team_removed,
                            other_team_removed,
                        },
                    );
                }
                let chosen = movement.transact_match(|services|services.with_random(|random|
                    super::controls::inventory::intelligent_selection::select_worm(count,
                        |physical|observations[usize::from(physical-1)],
                        ||random.next_u32(w2_sim::random::GameRandomStream::State1138))
                        .map_err(|error|format!("Intelligent worm selection cannot execute its recovered arithmetic: {error:?}"))))?;
                //438faf..438fb9 sends core41c with the actual weighted
                //selection payload after its sole RNG draw, before the real
                //team activation. Core428650 clears quiet before forwarding.
                journal.borrow_mut().camera_quiet_reset = true;
                chosen
            } else {
                sequential_worm
            };
            if !turn.select_active_worm(worm) {
                return Err("The selected worm is outside the active team.".to_owned());
            }
            turn_effect = TurnEffect::Started { team, worm };
            //438fd0 initializes4d0 from9d25 before team activation. OPT3
            //remains the separate eligible4392a0 minimum on424/425.
            turn.retreat_bound_ms = i32::from(configuration.initial_retreat_seconds) * 1000;
            round_statistics.set_owner([u32::from(team), u32::from(worm)])?;
            controls.manual_selection_locked = false;
            //Actual TEAM413 (408509), not an actor-only manual413.
            controls.inventory_team_planning[usize::from(team - 1)] = true;
            clock.show_after = true;
            world.borrow_mut().registry.drop_due = true;
            sudden_death.begin_next_turn();
            let slot = physical_slot((team, worm));
            super::controls::inventory::delays::begin_team_activation(
                &mut controls.inventory_team_turns,
                usize::from(team - 1),
            )
            .string_err()?;
            //The same team412 activation clears its WeaponHoming latch (408349).
            controls.homing_announced_9c[usize::from(team - 1)] = 0;
            //One actual413 activation: sharedfocus/modeledresets, the SAME
            //unconditional1138 turntext draw, then14c; before team407d30.
            turn_activation = Some(
                movement
                    .transact_match(|services| {
                        super::controls::inventory::activation::actor_413(
                            &mut controls,
                            services,
                            slot,
                            &mut focus_marker,
                            active_elapsed_ms,
                            |controls, notice| {
                                queue_activation_status(
                                    &mut root_hud,
                                    resources,
                                    configuration,
                                    controls,
                                    slot,
                                    notice,
                                    &mut actor_statuses.borrow_mut(),
                                )
                            },
                        )
                    })
                    .string_err()?,
            );
            movement
                .transact_match(|services| {
                    //438fd0 reads the actually selected actor's virtual5c
                    //into534/538 at this start, before the next timer visit.
                    let position = services.actor(slot)?.words().body.contact.landing.position;
                    journal.borrow_mut().controller_position = Some(position);
                    common_audio.record_origin(position);
                    let unlock = super::controls::inventory::delays::normal_after_actor_activation(
                        &mut controls,
                        services,
                        usize::from(team - 1),
                        |services, _| {
                            //407d30 resolves team/ordinal7 then45c000 Queued8,
                            //unity frequency/gain and final0. Priority is independent
                            //of the bank lookup; no actor-owned handle is fabricated.
                            journal.borrow_mut().flush(services)?;
                            journal.borrow_mut().retain_detached(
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
            //Team413 calls407420 only after actor413 and407d30. It saves
            //the actual worm's selection and sends the same412 principal;
            //no category/delay filter or independent input loop is added.
            movement
                .transact_match(|services| {
                    controls.restore_inventory_selection(
                        slot,
                        &mut turn,
                        services,
                        terrain,
                        resources,
                        configuration,
                    )
                })
                .string_err()?;
            //TEAM413 alone arms the human pre-action hold, after actor413,
            //407d30 and407420. A manual actor-only413 never revisits this arm.
            let living = movement.actors()[usize::from(team - 1) * 8..usize::from(team) * 8]
                .iter()
                .flatten()
                .filter(|actor| actor.health().is_some_and(|health| health.current != 0))
                .count() as u8;
            cpu.borrow_mut().begin_team(
                configuration,
                team,
                movement.random().state_1138,
                living,
            )?;
            if !configuration.cpu_team(team) {
                selection_pause::arm_team(
                    &mut turn,
                    &mut journal.borrow_mut(),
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
            if sudden_death.round_ms != 0 && sudden_death.round_ms / 1000 < 180 {
                movement.transact_match(|services| {
                    root_hud.emit_variant(
                        services,
                        &resources.root_captions,
                        super::resources::root_captions::CaptionKind::Warning,
                        0x17,
                        &[],
                    )
                })?;
            }
            sudden_death.next_turn_selected();
            controls.rearm_turn_actions(slot, configuration, mobility_installed);
        }
        if mobility_installed {
            movement
                .transact_match(|services| {
                    for slot in 0..48 {
                        if services.actors()[slot].is_some() {
                            services.set_match_controlled(
                                slot,
                                turn.active.map(physical_slot) == Some(slot)
                                    && matches!(
                                        turn.phase,
                                        w2_sim::hotseat_match::TurnPhase::Active
                                            | w2_sim::hotseat_match::TurnPhase::Retreat
                                    ),
                            )?;
                        }
                    }
                    Ok::<_, MovementSessionError>(())
                })
                .string_err()?;
        }
        movement
            .transact_match(|services| {
                let mut journal = journal.borrow_mut();
                journal.flush(services)?;
                journal.drain_fall_sprites(&mut fire_state.borrow_mut().common_sprites, true)?;
                Ok::<_, MovementSessionError>(())
            })
            .string_err()?;
        let _ = journal.into_inner();
        let journal = journal_storage;
        for &(slot, request) in &journal.requests {
            if slot < 48 {
                round_statistics.results.observe(slot, &[Some(request)]);
            }
        }
        let mut draw_tasks = self.draw_tasks.clone();
        draw_tasks.apply_tasks(&journal.task_events)?;
        //All fallible work precedes this one installation, including water,
        //health notices, round expiry, roster refresh and synchronous effects.
        let terrain_changed = blasts.changed() || environment_terrain_changed;
        if terrain_changed {
            self.resources
                .terrain
                .replace_match_rows(final_terrain.collision)
                .expect("checked staged collision row extent");
            self.resources.cluster_terrain = final_terrain.cluster;
            self.terrain_cache_revision = self.terrain_cache_revision.wrapping_add(1);
        }
        self.round_statistics = round_statistics;
        self.draw_tasks = draw_tasks;
        self.common_registry = journal.common_registry.clone();
        self.movement = movement;
        self.cpu = cpu.into_inner();
        self.projectiles = projectiles;
        self.projectile_sequence = projectile_sequence;
        self.kamikaze_started = kamikaze_started.into_inner();
        self.fire_state = fire_state.into_inner();
        self.mine_deck = mine_deck.into_inner();
        self.registry_activity = registry_activity.into_inner();
        self.focus_marker = focus_marker;
        self.strike_focus = strike_focus;
        self.environment_rules = environment_rules;
        self.sudden_death = sudden_death;
        self.pending_sudden_death = false;
        self.pending_cheats = 0;
        self.environment_envelope = environment_envelope;
        self.environment_health_bars = environment_health_bars;
        self.root_hud = root_hud;
        self.environment_controller = environment_controller;
        self.environment_scene_tasks = scene_tasks.into_inner();
        self.world = world.into_inner();
        self.controls = controls;
        self.active_elapsed_ms = active_elapsed_ms;
        self.common_audio = common_audio;
        self.deaths = death::DeathState {
            requested,
            animation,
            graves,
            water_bubbles,
        };
        self.turn = turn;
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
            actor_switches,
            launches,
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
}

///Actor413's source-ordered42d producers inside the same tick transaction.
fn queue_activation_status(
    hud: &mut root_hud::RootHud,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    controls: &super::MatchControls,
    slot: usize,
    notice: super::controls::inventory::activation::TurnActivationNotice,
    statuses: &mut Vec<(usize, super::ActorStatus)>,
) -> Result<(), MovementSessionError> {
    let name = &configuration.teams[slot / 8].worms[slot % 8];
    if let Some(text) = resources
        .root_captions
        .format(
            super::resources::root_captions::CaptionKind::Activation,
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
