//! Transactional selected movement drain: physical body visits, ordered input,
//! then control children. This integrates actual consumers; it does not claim
//! the remaining original controller, effect, roster or fast-fall work.

use super::{MAX_MOVEMENT_ACTIONS, MovementTerrainBody, PreparedControl, PreparedControlError};
use crate::TickIndex;
use crate::dry_motion_update::DryMotionRegistryWords;
use crate::motion_registry_step::{MotionRegistryError, motion_registry_step};
use crate::random::{GameRandomStates, GameRandomStreams};
use crate::session_encoding::{Encoder, EncodingError};
use crate::worm_movement::{
    MovementObstacle, MovementObstacleBuffer, MovementTerrain, ObstacleOwner, RegistryContacts,
    WorldContactEffects,
};
use core::fmt;

/// Original registry inputs shared by every physical actor visit. No gravity,
/// wind, water or context defaults are inferred from a presentation scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementEnvironment {
    pub waterline: i32,
    pub force_x: i32,
    pub force_y: i32,
    pub context: u8,
}

/// Explicit physical slot, not a raw native identity or an application team ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementCommand {
    pub actor_slot: usize,
    pub tag: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementSessionError {
    Bounds(&'static str),
    TickExhausted,
    UnsupportedEvent(u32),
    Actor {
        slot: usize,
        error: PreparedControlError,
    },
}
impl fmt::Display for MovementSessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bounds(name) => write!(f, "movement session: invalid {name}"),
            Self::TickExhausted => f.write_str("movement session tick exhausted"),
            Self::UnsupportedEvent(tag) => write!(f, "unavailable movement input {tag:#x}"),
            Self::Actor { slot, error } => write!(f, "movement actor slot {slot}: {error}"),
        }
    }
}
impl core::error::Error for MovementSessionError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementTickReport {
    pub tick: TickIndex,
    pub actor_visits: u32,
    pub control_visits: u32,
    pub accepted_counter: u32,
    pub registry_counter: i32,
}

/// One authoritative pose/provider per occupied slot. Every actor's service
/// metadata and emitted requests, both counters and the independently owned RNG
/// streams participate in the enclosing transaction. Holes never compact.
///
/// This is the selected movement portion of the accepted drain, in its proved
/// registry-before-input-before-control order. The complete SupportedSession
/// remains separate until its controller/effects and movement profiles join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparedMovementSession<const N: usize> {
    pub(super) actors: [Option<PreparedControl>; N],
    pub(super) random: GameRandomStreams,
    next_tick: TickIndex,
    accepted_counter: u32,
    registry_counter: i32,
    terrain_body: MovementTerrainBody,
    pub(super) environment: MovementEnvironment,
}
impl<const N: usize> PreparedMovementSession<N> {
    pub fn new(
        actors: [Option<PreparedControl>; N],
        random: GameRandomStreams,
        next_tick: TickIndex,
        accepted_counter: u32,
        registry_counter: i32,
        terrain_body: MovementTerrainBody,
        environment: MovementEnvironment,
    ) -> Result<Self, MovementSessionError> {
        // The normal match keeps eight sparse physical slots for each of six
        // teams. The unrelated core-preview SessionInitial has its own bound.
        if N > crate::hotseat_match::MATCH_WORMS {
            return Err(MovementSessionError::Bounds("physical actor count"));
        }
        if terrain_body.category >= 32
            || terrain_body.velocity.x != 0
            || terrain_body.velocity.y != 0
        {
            return Err(MovementSessionError::Bounds("static terrain body"));
        }
        for actor in actors.iter().flatten() {
            if actor.movement.context_9d1d != environment.context {
                return Err(MovementSessionError::Bounds("entry/registry context"));
            }
        }
        Ok(Self {
            actors,
            random,
            next_tick,
            accepted_counter,
            registry_counter,
            terrain_body,
            environment,
        })
    }
    pub const fn actors(&self) -> &[Option<PreparedControl>; N] {
        &self.actors
    }
    pub const fn random(&self) -> GameRandomStates {
        self.random.states()
    }
    pub const fn next_tick(&self) -> TickIndex {
        self.next_tick
    }
    pub const fn accepted_counter(&self) -> u32 {
        self.accepted_counter
    }
    pub const fn registry_counter(&self) -> i32 {
        self.registry_counter
    }
    pub const fn environment(&self) -> MovementEnvironment {
        self.environment
    }

    /// Canonical authoritative projection excludes the transient presentation
    /// request logs while preserving every actor/provider/health/RNG word.
    pub fn encode_authoritative(&self, output: &mut [u8]) -> Result<usize, EncodingError> {
        let mut projection = *self;
        for actor in projection.actors.iter_mut().flatten() {
            actor.movement.acknowledge_requests();
            actor.health_requests = [None; 2];
        }
        projection.encode_canonical(output)
    }

    /// Commands are bounded and target-validated before any work. Real kernel
    /// visits consume contact RNG in physical order; the registry counter then
    /// increments once. FIFO inputs do not advance provider phase. The synthetic
    /// control pass advances each occupied child's phase exactly once.
    pub fn tick(
        &mut self,
        terrain: MovementTerrain<'_>,
        commands: &[MovementCommand],
    ) -> Result<MovementTickReport, MovementSessionError> {
        self.tick_with_requests(terrain, commands, |_, _| {})
    }

    /// Observe newly emitted requests in registry/input/control execution order.
    /// Observations are provisional until this function returns Ok; callers must
    /// discard them on error and must never execute presentation inside this callback.
    pub fn tick_with_requests(
        &mut self,
        terrain: MovementTerrain<'_>,
        commands: &[MovementCommand],
        observed: impl FnMut(usize, &[Option<super::MovementRequest>]),
    ) -> Result<MovementTickReport, MovementSessionError> {
        self.tick_staged(
            terrain,
            commands,
            false,
            None,
            |_| Ok(()),
            |slot, services| services.with_actor(slot, |_, _| Ok(false)),
            (observed, |_, _, _| {}, |_, _| {}),
        )
    }

    /// The match tick with worm registry contacts. Every worm's sweep and its
    /// fallback control acceptance consult the other worms and the supplied
    /// world bodies (mines, crates, oil drums). Contacted-worm changes land at
    /// once; world-body velocity writes are queued in `world_effects`.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_with_match_contacts(
        &mut self,
        terrain: MovementTerrain<'_>,
        world: &[MovementObstacle<'_>],
        world_effects: &core::cell::RefCell<WorldContactEffects>,
        commands: &[MovementCommand],
        registry_stage: impl FnOnce(
            &mut super::match_services::MovementMatchServices<'_, N>,
        ) -> Result<(), MovementSessionError>,
        entity_control: impl FnMut(
            usize,
            &mut super::match_services::MovementMatchServices<'_, N>,
        ) -> Result<bool, MovementSessionError>,
        observations: (
            impl FnMut(usize, &[Option<super::MovementRequest>]),
            impl FnMut(usize, u32, &PreparedControl),
            impl FnMut(usize, Option<&PreparedControl>),
        ),
    ) -> Result<MovementTickReport, MovementSessionError> {
        self.tick_staged(
            terrain,
            commands,
            true,
            Some((world, world_effects)),
            registry_stage,
            entity_control,
            observations,
        )
    }

    /// The accepted movement drain with match stages. `registry_stage` runs the
    /// match's projectile registry visits after worm body physics, before FIFO
    /// inputs and controls; `with_water` enables450700 in the same registry
    /// loop. `entity_control` may consume a physical slot's complete control
    /// visit: true means it did, false uses ordinary movement. A firing/contact
    /// producer finishes there before a later physical actor; no counter,
    /// registry or second control pass is introduced.
    ///
    /// The observation tuple is request emissions, FIFO input receipt
    /// immediately before each input consumer, then each occupied control
    /// visit's completion (None if that visit removed the actor). They are
    /// provisional until the whole tick returns Ok; callers stage external
    /// effects and discard them on error.
    #[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
    pub(super) fn tick_staged(
        &mut self,
        terrain: MovementTerrain<'_>,
        commands: &[MovementCommand],
        with_water: bool,
        contacts: Option<(
            &[MovementObstacle<'_>],
            &core::cell::RefCell<WorldContactEffects>,
        )>,
        registry_stage: impl FnOnce(
            &mut super::match_services::MovementMatchServices<'_, N>,
        ) -> Result<(), MovementSessionError>,
        mut entity_control: impl FnMut(
            usize,
            &mut super::match_services::MovementMatchServices<'_, N>,
        ) -> Result<bool, MovementSessionError>,
        observations: (
            impl FnMut(usize, &[Option<super::MovementRequest>]),
            impl FnMut(usize, u32, &PreparedControl),
            impl FnMut(usize, Option<&PreparedControl>),
        ),
    ) -> Result<MovementTickReport, MovementSessionError> {
        let (mut observed, mut input_received, mut actor_completed) = observations;
        if commands.len() > MAX_MOVEMENT_ACTIONS {
            return Err(MovementSessionError::Bounds("input capacity"));
        }
        for command in commands {
            if self
                .actors
                .get(command.actor_slot)
                .and_then(Option::as_ref)
                .is_none()
            {
                return Err(MovementSessionError::Bounds("input actor slot"));
            }
            if !matches!(command.tag, 0x3ff..=0x406) {
                return Err(MovementSessionError::UnsupportedEvent(command.tag));
            }
        }
        let next_tick = self
            .next_tick
            .checked_next()
            .ok_or(MovementSessionError::TickExhausted)?;
        let mut staged = *self;
        // Retain only the latest successful tick's immutable emissions. Clear
        // on the staged copy so a rejected tick keeps the previous committed
        // log available; normal operation never accumulates unbounded history.
        for actor in staged.actors.iter_mut().flatten() {
            actor.movement.requests = [None; super::MAX_MOVEMENT_REQUESTS];
            actor.movement.request_count = 0;
            actor.health_requests = [None; 2];
        }
        let mut actor_visits = 0;
        let mut control_visits = 0;
        let environment = staged.environment;
        let body = staged.terrain_body;
        let accepted = staged.accepted_counter;
        if let Some((world, world_effects)) = contacts {
            //4509f0 visits every physical slot in order; each worm sweeps
            //against the others' current state and changes them at once.
            let observed_counter = staged.registry_counter;
            let mut seen = [0_usize; N];
            for index in 0..N {
                let Some(mut actor) = staged.actors[index].take() else {
                    continue;
                };
                let obstacles = registry_obstacles(terrain, &staged.actors, None, world)?;
                let words = actor.words();
                let view = terrain.with_obstacles(
                    obstacles.as_slice(),
                    words.body.word_7c,
                    words.body.contact.landing.position,
                );
                let result = actor.registry_match_step_contacts(
                    view,
                    body,
                    DryMotionRegistryWords {
                        word_330: observed_counter,
                        waterline_334: environment.waterline,
                        word_338: environment.force_y,
                        word_33c: environment.force_x,
                        slot_index: index as i32,
                        accepted_counter_268: accepted,
                        context_9d1d: environment.context,
                    },
                    &mut staged.random,
                    RegistryContacts {
                        others: &mut staged.actors,
                        world: &mut world_effects.borrow_mut(),
                    },
                );
                let requests = actor.movement().requests().len();
                staged.actors[index] = Some(actor);
                result.map_err(|error| MovementSessionError::Actor { slot: index, error })?;
                if world_effects.borrow().overflowed() {
                    return Err(MovementSessionError::Bounds("world contact effects"));
                }
                actor_visits += 1;
                if let Some(actor) = &staged.actors[index] {
                    observed(index, &actor.movement().requests()[seen[index]..]);
                }
                seen[index] = requests;
            }
            //A contacted worm that had already visited keeps its new requests.
            for (index, actor) in staged.actors.iter().enumerate() {
                if let Some(actor) = actor
                    && actor.movement().requests().len() > seen[index]
                {
                    observed(index, &actor.movement().requests()[seen[index]..]);
                }
            }
            staged.registry_counter = staged.registry_counter.wrapping_add(1);
        } else {
            motion_registry_step(
                N as i32,
                &mut staged.actors,
                &mut staged.registry_counter,
                |actor, index, counter| {
                    let update = if with_water {
                        PreparedControl::registry_match_step
                    } else {
                        PreparedControl::registry_step
                    };
                    update(
                        actor,
                        terrain,
                        body,
                        DryMotionRegistryWords {
                            word_330: counter,
                            waterline_334: environment.waterline,
                            word_338: environment.force_y,
                            word_33c: environment.force_x,
                            slot_index: index,
                            accepted_counter_268: accepted,
                            context_9d1d: environment.context,
                        },
                        &mut staged.random,
                    )
                    .map_err(|error| MovementSessionError::Actor {
                        slot: index as usize,
                        error,
                    })?;
                    actor_visits += 1;
                    observed(index as usize, actor.movement().requests());
                    Ok::<(), MovementSessionError>(())
                },
            )
            .map_err(|error| match error {
                MotionRegistryError::Update { error, .. } => error,
                _ => MovementSessionError::Bounds("motion registry"),
            })?;
        }
        let before_requests: [usize; N] = core::array::from_fn(|slot| {
            staged.actors[slot]
                .as_ref()
                .map_or(0, |actor| actor.movement().requests().len())
        });
        let drained = staged.transact_match(|services| {
            registry_stage(services)?;
            Ok::<_, MovementSessionError>(services.request_windows_drained())
        })?;
        for (slot, actor) in staged.actors.iter().enumerate() {
            if let Some(actor) = actor {
                observed(
                    slot,
                    &actor.movement().requests()[if drained[slot] {
                        0
                    } else {
                        before_requests[slot]
                    }..],
                );
            }
        }
        for command in commands {
            // Pre-validation established that this physical slot is occupied.
            if let Some(actor) = &mut staged.actors[command.actor_slot] {
                let first = actor.movement().requests().len();
                input_received(command.actor_slot, command.tag, actor);
                actor.apply_input(terrain, command.tag).map_err(|error| {
                    MovementSessionError::Actor {
                        slot: command.actor_slot,
                        error,
                    }
                })?;
                observed(command.actor_slot, &actor.movement().requests()[first..]);
            }
        }
        for slot in 0..N {
            if staged.actors[slot].is_some() {
                let first: [usize; N] = core::array::from_fn(|index| {
                    staged.actors[index]
                        .as_ref()
                        .map_or(0, |actor| actor.movement().requests().len())
                });
                let (consumed, drained) = {
                    let mut services =
                        super::match_services::MovementMatchServices::from_owner(&mut staged);
                    let consumed = entity_control(slot, &mut services)?;
                    (consumed, services.request_windows_drained())
                };
                if !consumed && let Some((world, _)) = contacts {
                    //44ff60 acceptance consults the same registry bodies.
                    if let Some(mut actor) = staged.actors[slot].take() {
                        let result = registry_obstacles(terrain, &staged.actors, None, world)
                            .and_then(|obstacles| {
                                let words = actor.words();
                                let view = terrain.with_obstacles(
                                    obstacles.as_slice(),
                                    words.body.word_7c,
                                    words.body.contact.landing.position,
                                );
                                actor
                                    .step_with_random(view, &mut staged.random)
                                    .map_err(|error| MovementSessionError::Actor { slot, error })
                            });
                        staged.actors[slot] = Some(actor);
                        result?;
                    }
                } else if !consumed && let Some(actor) = &mut staged.actors[slot] {
                    actor
                        .step_with_random(terrain, &mut staged.random)
                        .map_err(|error| MovementSessionError::Actor { slot, error })?;
                }
                control_visits += 1;
                actor_completed(slot, staged.actors[slot].as_ref());
                for (index, actor) in staged.actors.iter().enumerate() {
                    if let Some(actor) = actor {
                        observed(
                            index,
                            &actor.movement().requests()
                                [if drained[index] { 0 } else { first[index] }..],
                        );
                    }
                }
            }
        }
        staged.accepted_counter = staged.accepted_counter.wrapping_add(1);
        staged.next_tick = next_tick;
        let report = MovementTickReport {
            tick: self.next_tick,
            actor_visits,
            control_visits,
            accepted_counter: staged.accepted_counter,
            registry_counter: staged.registry_counter,
        };
        *self = staged;
        Ok(report)
    }

    pub fn canonical_len(&self) -> usize {
        // Header, tick, counters, RNG, terrain body and environment, slot count.
        8 + 8
            + 8
            + 12
            + 16
            + 16
            + 4
            + self
                .actors
                .iter()
                .map(|actor| 4 + actor.as_ref().map_or(0, PreparedControl::canonical_len))
                .sum::<usize>()
    }
    pub fn encode_canonical(&self, output: &mut [u8]) -> Result<usize, EncodingError> {
        Encoder::new(output).ensure_capacity(self.canonical_len())?;
        let mut e = Encoder::new(output);
        e.write_bytes(b"W2MS")?;
        e.write_u32(2)?;
        e.write_u64(self.next_tick.0)?;
        e.write_u32(self.accepted_counter)?;
        e.write_u32(self.registry_counter as u32)?;
        e.encode_rng_states(self.random.states())?;
        for word in [
            self.terrain_body.category,
            self.terrain_body.class_word_50,
            self.terrain_body.velocity.x as u32,
            self.terrain_body.velocity.y as u32,
            self.environment.waterline as u32,
            self.environment.force_x as u32,
            self.environment.force_y as u32,
            u32::from(self.environment.context),
            N as u32,
        ] {
            e.write_u32(word)?;
        }
        let mut position = e.position();
        for actor in &self.actors {
            output[position..position + 4]
                .copy_from_slice(&u32::from(actor.is_some()).to_le_bytes());
            position += 4;
            if let Some(actor) = actor {
                position += actor.encode_canonical(&mut output[position..])?;
            }
        }
        Ok(position)
    }
}

/// The other worms followed by the match's world bodies, in physical order,
/// as one worm's registry view. `skip` is the visiting worm's own slot when it
/// is still present in `actors`. Worms share the terrain's footprint holder.
pub fn registry_obstacles<'a>(
    terrain: MovementTerrain<'a>,
    actors: &[Option<PreparedControl>],
    skip: Option<usize>,
    world: &[MovementObstacle<'a>],
) -> Result<MovementObstacleBuffer<'a>, MovementSessionError> {
    let mut buffer = MovementObstacleBuffer::new(terrain.footprint());
    for (slot, actor) in actors.iter().enumerate() {
        let Some(actor) = actor else { continue };
        if skip == Some(slot) {
            continue;
        }
        let words = actor.words();
        let landing = words.body.contact.landing;
        let pushed = buffer.push(MovementObstacle {
            owner: ObstacleOwner::Worm(slot),
            category: u8::try_from(landing.entry.word_78).unwrap_or(u8::MAX),
            enabled: words.body.word_84 != 0,
            position: landing.position,
            velocity: landing.velocity(),
            mode: landing.entry.word_8c,
            mass_94: words.control.word_94,
            tangent_bc: words.body.contact.parameters.tangent_scale,
            mine: false,
            holder: terrain.footprint(),
            offset: (terrain.offset_x(), terrain.offset_y()),
        });
        if !pushed {
            return Err(MovementSessionError::Bounds("registry obstacles"));
        }
    }
    for obstacle in world {
        if !buffer.push(*obstacle) {
            return Err(MovementSessionError::Bounds("registry obstacles"));
        }
    }
    Ok(buffer)
}
