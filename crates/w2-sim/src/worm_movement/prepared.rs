//! Concrete prepared movement services and their staged request owner.
//!
//! Actions call the existing real ground, entry, provider and launch consumers.
//! This is an explicit action boundary, not the accepted-work scheduler or a
//! full original entity dispatcher. Immutable geometry is an action input.

use super::{
    MAX_MOVEMENT_RESOURCES, MOVEMENT_WORD_BYTES, MovementResourceError, MovementResources,
    MovementTerrain, MovementTerrainError, WormControlContext, WormMovementError,
    WormMovementServices, WormMovementWords, worm_movement_control, worm_movement_event,
    worm_movement_walk,
};
use crate::ground_step::{GroundPosition, GroundStep};
use crate::movement_entry::MovementEntryServices;
use crate::provider_phase::{ProviderPhaseError, provider_phase_enqueue};
use crate::session_encoding::{Encoder, EncodingError};
use crate::walk::WalkInput;
use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};
use core::fmt;

mod control;
pub use control::{PreparedControl, PreparedControlError};
mod constraint;
mod mobility;
mod terrain_tools;
mod tools;
pub use tools::{MatchToolWords, ToolCoefficient, ToolEntryPlan};
mod physics;
pub use physics::{MovementTerrainBody, RegistryContacts, WorldContactEffects};
mod fall;
pub use fall::{MovementHealth, MovementHealthRequest};
mod accepted;
pub use accepted::{
    MovementCommand, MovementEnvironment, MovementSessionError, MovementTickReport,
    PreparedMovementSession, registry_obstacles,
};
#[cfg(test)]
mod accepted_tests;
mod match_combat;
mod match_control;
pub use match_combat::MatchCombatState;
mod idle_fidget;
mod match_health;
pub use idle_fidget::{
    FIDGET_RESOURCES, FIDGET_WEIGHTS, HEAVY_HURT_FIDGET, IdleFidget, LIGHT_HURT_FIDGET,
    base_idle_resource, weighted_fidget,
};
pub mod match_services;

pub const MAX_MOVEMENT_REQUESTS: usize = 64;
pub const MAX_MOVEMENT_ACTIONS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementAction {
    Event(u32),
    Walk(WalkInput),
    Control,
}

/// Owned request boundary. Voice is a resolve/release/play lifecycle request,
/// not a guessed native handle or an executed host sound. The recipient owns
/// that lifecycle; this owner retains its raw identity, cue and banked selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementRequest {
    pub tag: u32,
    pub words: [u32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementPreparedError {
    UnsupportedProfile(&'static str),
    ActionsFull,
    RequestsFull,
    Resource(MovementResourceError),
    Terrain(MovementTerrainError),
    Provider(ProviderPhaseError),
    UnsupportedEntry { old_mode: u32, new_mode: u32 },
    EntryTail { offset: u16, word: u32 },
    UnsupportedAngle(u32),
}
impl From<crate::movement_entry::MovementEntryError<MovementPreparedError>>
    for MovementPreparedError
{
    fn from(error: crate::movement_entry::MovementEntryError<MovementPreparedError>) -> Self {
        use crate::movement_entry::MovementEntryError as E;
        match error {
            E::Service(error) => error,
            E::Provider(error) => Self::Provider(error),
            E::UnsupportedEdge { old_mode, new_mode } => {
                Self::UnsupportedEntry { old_mode, new_mode }
            }
            E::UnsupportedTailWord { offset, word } => Self::EntryTail { offset, word },
        }
    }
}
impl From<crate::movement_idle::MovementIdleError<MovementPreparedError>>
    for MovementPreparedError
{
    fn from(error: crate::movement_idle::MovementIdleError<MovementPreparedError>) -> Self {
        use crate::movement_idle::MovementIdleError as E;
        match error {
            E::Service(error) => error,
            E::Provider(error) => Self::Provider(error),
            E::UnsupportedEdge { old_mode, new_mode } => {
                Self::UnsupportedEntry { old_mode, new_mode }
            }
            E::UnsupportedTailWord { offset, word } => Self::EntryTail { offset, word },
        }
    }
}
impl fmt::Display for MovementPreparedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedProfile(name) => {
                write!(f, "unavailable prepared movement profile: {name}")
            }
            Self::ActionsFull => f.write_str("movement action capacity exceeded"),
            Self::RequestsFull => f.write_str("movement request capacity exceeded"),
            Self::Resource(e) => e.fmt(f),
            Self::Terrain(e) => e.fmt(f),
            Self::Provider(e) => e.fmt(f),
            Self::UnsupportedEntry { old_mode, new_mode } => {
                write!(f, "unavailable prepared entry {old_mode:#x}->{new_mode:#x}")
            }
            Self::EntryTail { offset, word } => {
                write!(f, "unavailable prepared entry tail +{offset:#x}={word:#x}")
            }
            Self::UnsupportedAngle(angle) => {
                write!(f, "unavailable original launch angle {angle:#x}")
            }
        }
    }
}
impl core::error::Error for MovementPreparedError {}

/// Own the actual movement words, loaded metadata and every pending request.
/// Neither asset lookup nor callback code is supplied by action callers.
/// Context and opaque final flag-service return are explicit initial values.
/// Replacing immutable terrain/footprint inputs remains the enclosing world's
/// responsibility; these inputs are not claimed as retained owner state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparedMovement {
    words: WormMovementWords,
    resources: MovementResources,
    context: WormControlContext,
    context_9d1d: u8,
    state_flag_return: u32,
    idle_team_gate: u32,
    requests: [Option<MovementRequest>; MAX_MOVEMENT_REQUESTS],
    request_count: usize,
}
impl PreparedMovement {
    pub const fn new(
        words: WormMovementWords,
        resources: MovementResources,
        context: WormControlContext,
        context_9d1d: u8,
        state_flag_return: u32,
        idle_team_gate: u32,
    ) -> Self {
        Self {
            words,
            resources,
            context,
            context_9d1d,
            state_flag_return,
            idle_team_gate,
            requests: [None; MAX_MOVEMENT_REQUESTS],
            request_count: 0,
        }
    }
    pub const fn words(&self) -> &WormMovementWords {
        &self.words
    }
    pub const fn resources(&self) -> &MovementResources {
        &self.resources
    }
    pub fn requests(&self) -> &[Option<MovementRequest>] {
        &self.requests[..self.request_count]
    }
    /// Recipient acknowledgement clears only the retained pending request owner.
    pub fn acknowledge_requests(&mut self) {
        self.requests = [None; MAX_MOVEMENT_REQUESTS];
        self.request_count = 0;
    }

    /// Stage the entire owner, including requests emitted before a late failure.
    /// The action order is explicit, never described as a recovered whole tick.
    pub fn execute(
        &mut self,
        terrain: MovementTerrain<'_>,
        actions: &[MovementAction],
    ) -> Result<(), WormMovementError<MovementPreparedError>> {
        if actions.len() > MAX_MOVEMENT_ACTIONS {
            return Err(WormMovementError::Service(
                MovementPreparedError::ActionsFull,
            ));
        }
        let mut staged = *self;
        let mut words = staged.words;
        for action in actions {
            let context = staged.context;
            let mut services = MovementPreparedServices {
                owner: &mut staged,
                terrain,
                pair: [
                    words.provider.current.resource_8,
                    words.provider.current.phase_c,
                ],
            };
            match *action {
                MovementAction::Event(tag) => {
                    worm_movement_event(&mut words, context, tag, &mut services)?
                }
                MovementAction::Walk(input) => {
                    worm_movement_walk(&mut words, input, &mut services)?;
                }
                MovementAction::Control => {
                    worm_movement_control(&mut words, context, &mut services)?
                }
            }
        }
        staged.words = words;
        *self = staged;
        Ok(())
    }

    /// Compose enclosing original consumers with these concrete services.
    /// The supplied words are the enclosing actor's authoritative current state,
    /// including motion performed earlier in accepted work. On success they
    /// replace this owner's previous snapshot; on failure both snapshots and
    /// every retained request remain unchanged. Other enclosing storage must be
    /// staged by the caller before invoking this transaction.
    pub fn transact<R, E>(
        &mut self,
        words: &mut WormMovementWords,
        terrain: MovementTerrain<'_>,
        consumer: impl FnOnce(
            &mut WormMovementWords,
            &mut MovementPreparedServices<'_, '_>,
        ) -> Result<R, E>,
    ) -> Result<R, E> {
        let mut staged = *self;
        let mut next = *words;
        let mut services = MovementPreparedServices {
            owner: &mut staged,
            terrain,
            pair: [
                next.provider.current.resource_8,
                next.provider.current.phase_c,
            ],
        };
        let result = consumer(&mut next, &mut services)?;
        staged.words = next;
        *self = staged;
        *words = next;
        Ok(result)
    }

    /// Complete owned fields, excluding immutable action geometry. No pointer,
    /// native handle, host time, struct padding or decoder storage is encoded.
    pub const fn canonical_len(&self) -> usize {
        8 + MOVEMENT_WORD_BYTES
            + 20
            + 4
            + MAX_MOVEMENT_RESOURCES * 20
            + 4
            + MAX_MOVEMENT_REQUESTS * 20
    }
    pub fn encode_canonical(&self, output: &mut [u8]) -> Result<usize, EncodingError> {
        let needed = self.canonical_len();
        Encoder::new(output).ensure_capacity(needed)?;
        output[..4].copy_from_slice(b"W2PM");
        output[4..8].copy_from_slice(&3_u32.to_le_bytes());
        self.words
            .encode_canonical(&mut output[8..8 + MOVEMENT_WORD_BYTES])?;
        let mut encoder = Encoder::new(&mut output[8 + MOVEMENT_WORD_BYTES..]);
        for word in [
            u32::from(self.context.input_gate_9d3a),
            self.context.boost_1148,
            u32::from(self.context_9d1d),
            self.state_flag_return,
            self.idle_team_gate,
            self.resources.len() as u32,
        ] {
            encoder.write_u32(word)?;
        }
        for row in self.resources.physical_records() {
            let fields = row.map_or([0; 5], |r| {
                [1, r.resource, r.rate as u32, r.loop_word, r.divisor as u32]
            });
            for word in fields {
                encoder.write_u32(word)?;
            }
        }
        encoder.write_u32(self.request_count as u32)?;
        for row in self.requests {
            let fields = row.map_or([0; 5], |r| [1, r.tag, r.words[0], r.words[1], r.words[2]]);
            for word in fields {
                encoder.write_u32(word)?;
            }
        }
        Ok(8 + MOVEMENT_WORD_BYTES + encoder.position())
    }
    fn emit(&mut self, tag: u32, words: [u32; 3]) -> Result<(), MovementPreparedError> {
        if self.request_count == MAX_MOVEMENT_REQUESTS {
            return Err(MovementPreparedError::RequestsFull);
        }
        self.requests[self.request_count] = Some(MovementRequest { tag, words });
        self.request_count += 1;
        Ok(())
    }
}

/// Concrete checked geometry, metadata, entry and request services. Constructed
/// only inside `PreparedMovement::transact`; consumers cannot replace callbacks
/// or directly mutate its retained request owner.
pub struct MovementPreparedServices<'a, 'b> {
    owner: &'a mut PreparedMovement,
    terrain: MovementTerrain<'b>,
    pair: [u32; 2],
}
impl MovementPreparedServices<'_, '_> {
    fn enter_fall(
        &mut self,
        words: &mut WormMovementWords,
        mode: u32,
        random: &mut crate::random::GameRandomStreams,
    ) -> Result<(), MovementPreparedError> {
        if mode != 0x74 {
            return self.enter(words, mode);
        }
        self.pair = [
            words.provider.current.resource_8,
            words.provider.current.phase_c,
        ];
        let cue = (words.body.contact.landing.entry.word_210 != 0).then(|| {
            (random.next_u32(crate::random::GameRandomStream::State1138) & 0xff) % 6 + 0xb
        });
        crate::movement_entry::movement_entry_recovery(
            words,
            mode,
            self.owner.context_9d1d,
            cue,
            self,
        )?;
        Ok(())
    }

    fn fall_effect(
        &mut self,
        position: GroundPosition,
        resource: u32,
        intensity: i32,
        rate: i32,
    ) -> Result<(), MovementPreparedError> {
        //Internal visual DTO23/24; audio water11/effect12 are distinct.
        //Retain both original parameter triples, without inventing a full sprite packet.
        self.owner.emit(
            23,
            [
                position.x as u32,
                position.y.wrapping_add(0x70000) as u32,
                resource,
            ],
        )?;
        self.owner
            .emit(24, [0xc0000, intensity as u32, rate as u32])
    }
}
impl WormStateEntryServices for MovementPreparedServices<'_, '_> {
    type Error = MovementPreparedError;
    fn get_sprite_pair(&mut self, _: &WormStateEntryWords) -> Result<[u32; 2], Self::Error> {
        self.owner.emit(1, [self.pair[0], self.pair[1], 0])?;
        Ok(self.pair)
    }
    fn clear_sprite(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.owner.emit(2, [0; 3])
    }
    fn push_sprite(&mut self, _: &WormStateEntryWords, resource: u32) -> Result<(), Self::Error> {
        self.owner.emit(3, [resource, 0, 0])
    }
    fn remove_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.owner
            .emit(4, [actor.word_134, actor.word_138, actor.word_78])
    }
    fn insert_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.owner
            .emit(5, [actor.word_134, actor.word_138, actor.word_78])
    }
    fn free_word(&mut self, _: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
        self.owner.emit(6, [word, 0, 0])
    }
    fn register_state(
        &mut self,
        _: &WormStateEntryWords,
        id: [u32; 2],
        mode: u32,
    ) -> Result<(), Self::Error> {
        self.owner.emit(7, [id[0], id[1], mode])
    }
    fn state_flag(
        &mut self,
        _: &WormStateEntryWords,
        id: [u32; 2],
        flag: u32,
    ) -> Result<u32, Self::Error> {
        self.owner.emit(8, [id[0], id[1], flag])?;
        Ok(self.owner.state_flag_return)
    }
}
impl MovementEntryServices for MovementPreparedServices<'_, '_> {
    fn metadata(
        &mut self,
        resource: u32,
    ) -> Result<crate::provider_phase::ProviderPhaseEntry, Self::Error> {
        self.owner
            .resources
            .lookup(resource)
            .map_err(MovementPreparedError::Resource)
    }
    fn jump_voice(
        &mut self,
        actor: &WormMovementWords,
        cue: u32,
        banked: bool,
    ) -> Result<(), Self::Error> {
        self.owner.emit(
            9,
            [
                actor.body.contact.landing.entry.word_134,
                cue,
                u32::from(banked),
            ],
        )
    }
}
impl WormMovementServices for MovementPreparedServices<'_, '_> {
    type Error = MovementPreparedError;
    fn input_gate_9d3a(&self) -> u8 {
        self.owner.context.input_gate_9d3a
    }
    fn ground(
        &mut self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, Self::Error> {
        self.terrain
            .ground(position, delta, limit)
            .map_err(MovementPreparedError::Terrain)
    }
    fn accept_position(&mut self, position: GroundPosition) -> Result<bool, Self::Error> {
        self.terrain
            .accept_position(position)
            .map_err(MovementPreparedError::Terrain)
    }
    fn enter(&mut self, words: &mut WormMovementWords, mode: u32) -> Result<(), Self::Error> {
        self.pair = [
            words.provider.current.resource_8,
            words.provider.current.phase_c,
        ];
        if mode == 0x65 {
            crate::movement_idle::movement_idle_entry(words, self.owner.context_9d1d, self)?;
            return Ok(());
        }
        crate::movement_entry::movement_entry(words, mode, self.owner.context_9d1d, self)?;
        Ok(())
    }
    fn coefficients(&mut self, angle: u32) -> Result<[i32; 2], Self::Error> {
        match angle {
            0x2aaa => Ok([32771, 56753]),
            0x38e3 => Ok([11383, 64539]),
            0x4000 => Ok([0, 65536]),
            0x3d70 => Ok([4119, 65406]),
            _ => Err(MovementPreparedError::UnsupportedAngle(angle)),
        }
    }
    fn queue_resource(
        &mut self,
        words: &mut WormMovementWords,
        resource: u32,
    ) -> Result<(), Self::Error> {
        self.owner.emit(3, [resource, 0, 0])?;
        // Actual40e640 full-ring return precedes metadata lookup.
        let p = words.provider;
        for (offset, word) in [(0x1c, p.pending_tail_1c), (0x20, p.cursor_20)] {
            if word >= 16 {
                return Err(MovementPreparedError::Provider(
                    ProviderPhaseError::CursorOutOfBounds { offset, word },
                ));
            }
        }
        if (p.pending_tail_1c + 1) % 16 == p.cursor_20 {
            return Ok(());
        }
        let entry = self
            .owner
            .resources
            .lookup(resource)
            .map_err(MovementPreparedError::Resource)?;
        provider_phase_enqueue(&mut words.provider, entry)
            .map(|_| ())
            .map_err(MovementPreparedError::Provider)
    }
}

impl crate::movement_idle::MovementIdleServices for MovementPreparedServices<'_, '_> {
    fn idle_team_gate(&mut self, actor: &WormMovementWords) -> Result<u32, Self::Error> {
        self.owner
            .emit(10, [actor.body.contact.landing.entry.word_134, 0, 0])?;
        Ok(self.owner.idle_team_gate)
    }
}

impl crate::control_reconcile::ReconcileServices for MovementPreparedServices<'_, '_> {
    fn active(&mut self, words: &WormMovementWords) -> Result<bool, Self::Error> {
        // Actual bound virtual+f0 =40a8c0; angular/pose/provider are not inputs.
        let body = words.body;
        Ok(body.contact.landing.velocity_x != 0
            || body.contact.landing.entry.velocity_y != 0
            || body.word_f8 != 0
            || body.word_fc != 0
            || body.word_100 != 0)
    }
    fn ground_angle(
        &mut self,
        position: GroundPosition,
        limit: i32,
    ) -> Result<Option<i32>, Self::Error> {
        // This explicit single-terrain pixel profile has no other categories to
        // consult. It is not a fallback for a banked holder/category registry.
        // Numeric slope samples borrow geometry and never alter the actor mask.
        let terrain = self.terrain;
        crate::ground_angle::ground_angle(
            position,
            limit,
            |point| {
                terrain
                    .contact(point)
                    .map_err(MovementPreparedError::Terrain)
            },
            |point, delta, search| {
                terrain
                    .ground(point, delta, search)
                    .map_err(MovementPreparedError::Terrain)
            },
        )
    }
}
