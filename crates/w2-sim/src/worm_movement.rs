//! Retained ordinary worm control words, composed with owned provider state.
//!
//! The body remains the sole owner of position, velocity, facing and mode.
//! Original input tags are used directly; no physical key mapping is assumed.
//! Services represent the original ground, state-entry and coefficient requests.
//! This boundary is called after registry motion, at actor event 0x3ea.

mod prepared;
mod resources;
mod terrain;
pub use prepared::match_services::MovementMatchServices;
pub use prepared::{
    FIDGET_RESOURCES, FIDGET_WEIGHTS, HEAVY_HURT_FIDGET, IdleFidget, LIGHT_HURT_FIDGET,
    base_idle_resource, weighted_fidget,
};
pub use prepared::{
    MAX_MOVEMENT_ACTIONS, MAX_MOVEMENT_REQUESTS, MatchCombatState, MatchToolWords, MovementAction,
    MovementCommand, MovementEnvironment, MovementHealth, MovementHealthRequest,
    MovementPreparedError, MovementPreparedServices, MovementRequest, MovementSessionError,
    MovementTerrainBody, MovementTickReport, PreparedControl, PreparedControlError,
    PreparedMovement, PreparedMovementSession, RegistryContacts, ToolCoefficient, ToolEntryPlan,
    WorldContactEffects, registry_obstacles,
};
pub use resources::{
    MAX_MOVEMENT_RESOURCES, MovementResourceError, MovementResourceRecord, MovementResources,
};
pub use terrain::{
    MAX_MOVEMENT_OBSTACLES, MovementContact, MovementObstacle, MovementObstacleBuffer,
    MovementTerrain, MovementTerrainError, ObstacleOwner,
};

use core::fmt;

use crate::dry_motion_update::DryMotionWords;
use crate::fixed_word::fixed_mul;
use crate::ground_step::{GroundPosition, GroundStep};
use crate::provider_phase::{ProviderPhaseError, ProviderPhaseState, provider_phase_step};
use crate::session_encoding::{DRY_WORD_BYTES, Encoder, EncodingError};
use crate::walk::{WalkDirection, WalkError, WalkInput, WalkMode, WalkOutcome, WalkState};

pub const CONTROL_PHASE_DELTA: i32 = 0x51e;
pub const MOVEMENT_WORD_BYTES: usize = DRY_WORD_BYTES + (12 + 87) * 4;

/// Additional actor fields; pose, velocity, facing and mode live in `body`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WormControlWords {
    pub word_94: i32,
    pub word_13c: u32,
    pub word_144: u32,
    pub word_14c: u32,
    pub word_1cc: u32,
    pub word_1dc: i32,
    pub word_1e0: u32,
    pub word_1e4: i32,
    pub word_214: i32,
    pub word_218: i32,
    pub word_270: i32,
    pub word_274: u32,
}

/// Caller-supplied original shared input guards, independent of presentation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WormControlContext {
    pub input_gate_9d3a: u8,
    pub boost_1148: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WormMovementWords {
    pub body: DryMotionWords,
    pub control: WormControlWords,
    pub provider: ProviderPhaseState,
}

/// Services must retain their own ordered requests. Portable owner transactions
/// stage this storage and the enclosing service owner together.
pub trait WormMovementServices {
    type Error;

    /// Original41c840 reads the shared Artillery byte after its facing/reset
    /// prefix, before any ground query or position/entry callback. Standalone
    /// numeric consumers retain their documented gate-clear profile; prepared
    /// actors override this from their existing canonical control context.
    fn input_gate_9d3a(&self) -> u8 {
        0
    }

    fn ground(
        &mut self,
        position: GroundPosition,
        delta: i32,
        search_limit: i32,
    ) -> Result<GroundStep, Self::Error>;
    fn accept_position(&mut self, position: GroundPosition) -> Result<bool, Self::Error>;
    /// Execute the original entry, including provider/category/notification work.
    /// An unsupported service path must fail instead of merely storing the mode.
    fn enter(&mut self, words: &mut WormMovementWords, mode: u32) -> Result<(), Self::Error>;
    /// Exact original 42c6d0/42c6f0 outputs for the requested low-word angle.
    /// Host trigonometry or caller-chosen impulse vectors are not substitutions.
    fn coefficients(&mut self, angle: u32) -> Result<[i32; 2], Self::Error>;
    /// Original mode76 descent queues resources1d and1c without clearing.
    fn queue_resource(
        &mut self,
        words: &mut WormMovementWords,
        resource: u32,
    ) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WormMovementError<E> {
    UnsupportedEvent(u32),
    UnsupportedMode(u32),
    UnsupportedDirection(u32),
    FastFallContinuation,
    FallingContinuation,
    UnsupportedWord { offset: u16, word: u32 },
    Provider(ProviderPhaseError),
    Walk(WalkError<E>),
    Service(E),
}
impl<E> From<E> for WormMovementError<E> {
    fn from(error: E) -> Self {
        Self::Service(error)
    }
}
impl<E: fmt::Display> fmt::Display for WormMovementError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedEvent(tag) => write!(f, "unsupported movement event {tag:#x}"),
            Self::UnsupportedMode(mode) => write!(f, "unsupported movement mode {mode:#x}"),
            Self::UnsupportedDirection(word) => write!(f, "unsupported facing word {word:#x}"),
            Self::FastFallContinuation => {
                f.write_str("fast fall requires the recovered 7d continuation")
            }
            Self::FallingContinuation => {
                f.write_str("walking fall requires the complete 422160 continuation")
            }
            Self::UnsupportedWord { offset, word } => {
                write!(f, "unsupported movement word +{offset:#x}: {word:#x}")
            }
            Self::Provider(error) => error.fmt(f),
            Self::Walk(error) => error.fmt(f),
            Self::Service(error) => error.fmt(f),
        }
    }
}
impl<E: core::error::Error + 'static> core::error::Error for WormMovementError<E> {}

/// Consume one exact actor input event. Owner storage is unchanged on failure;
/// external service effects require the enclosing owner's staging transaction.
pub fn worm_movement_event<S: WormMovementServices>(
    words: &mut WormMovementWords,
    context: WormControlContext,
    tag: u32,
    services: &mut S,
) -> Result<(), WormMovementError<S::Error>> {
    if matches!(tag, 0x405 | 0x406) && words.body.contact.landing.entry.word_104 != 0 {
        return Err(WormMovementError::UnsupportedWord {
            offset: 0x104,
            word: words.body.contact.landing.entry.word_104,
        });
    }
    let mut next = *words;
    match tag {
        0x403 => next.body.contact.word_1a0 = (-1_i32) as u32,
        0x404 => next.body.contact.word_1a0 = 1,
        0x405 => {
            // The ordinary profile has +104 clear. Extended 7f/80 and the
            // virtual+ec override require separate complete consumers.
            if context.input_gate_9d3a == 0 {
                match next.body.contact.landing.entry.word_8c {
                    0x75 => next.control.word_270 = -1,
                    0x65 | 0x66 => {
                        next.control.word_270 = 1;
                        next.control.word_274 = 0;
                        services.enter(&mut next, 0x75)?;
                    }
                    //41a9a0 base405/406: these supported modes match no jump arm.
                    0x68..=0x74 | 0x76..=0x77 | 0x7b..=0x7e => {}
                    mode => return Err(WormMovementError::UnsupportedMode(mode)),
                }
            }
        }
        0x406 => {
            if context.input_gate_9d3a == 0 {
                match next.body.contact.landing.entry.word_8c {
                    0x75 => {
                        if next.control.word_270 == 0 {
                            next.control.word_274 = 1;
                        }
                    }
                    0x65 | 0x66 => {
                        // Entry observes the PREVIOUS request words in this arm.
                        services.enter(&mut next, 0x75)?;
                        next.control.word_270 = 0;
                        next.control.word_274 = 0;
                    }
                    //41a9a0 base405/406: these supported modes match no jump arm.
                    0x68..=0x74 | 0x76..=0x77 | 0x7b..=0x7e => {}
                    mode => return Err(WormMovementError::UnsupportedMode(mode)),
                }
            }
        }
        other => return Err(WormMovementError::UnsupportedEvent(other)),
    }
    *words = next;
    Ok(())
}

/// Compose numeric walking with the existing checked ground and commit paths.
/// A temporary WalkState projects the sole authoritative body pose; it is never
/// retained as a second position owner. Unsupported walking fall diagnoses the
/// required enclosing continuation rather than storing a guessed final mode.
pub fn worm_movement_walk<S: WormMovementServices>(
    words: &mut WormMovementWords,
    input: WalkInput,
    services: &mut S,
) -> Result<WalkOutcome, WormMovementError<S::Error>> {
    worm_movement_walk_inner(words, input, services, false)
}

pub(crate) fn worm_movement_walk_until_tool<S: WormMovementServices>(
    words: &mut WormMovementWords,
    input: WalkInput,
    services: &mut S,
) -> Result<WalkOutcome, WormMovementError<S::Error>> {
    worm_movement_walk_inner(words, input, services, true)
}

fn worm_movement_walk_inner<S: WormMovementServices>(
    words: &mut WormMovementWords,
    input: WalkInput,
    services: &mut S,
    tool_boundary: bool,
) -> Result<WalkOutcome, WormMovementError<S::Error>> {
    let mut next = *words;
    let mode = WalkMode::from_raw(next.body.contact.landing.entry.word_8c).ok_or(
        WormMovementError::UnsupportedMode(next.body.contact.landing.entry.word_8c),
    )?;
    let direction = match next.body.contact.word_1a0 as i32 {
        -1 => WalkDirection::Left,
        1 => WalkDirection::Right,
        _ => {
            return Err(WormMovementError::UnsupportedDirection(
                next.body.contact.word_1a0,
            ));
        }
    };
    let mut walk = WalkState {
        x: next.body.contact.landing.position.x,
        y: next.body.contact.landing.position.y,
        direction,
        phase: next.control.word_1e0,
        cycle: next.control.word_1dc,
        origin: next.control.word_1e4,
        mode,
    };
    if let Some(requested) = match (input.left, input.right) {
        (true, false) => Some(WalkDirection::Left),
        (false, true) => Some(WalkDirection::Right),
        _ => None,
    } {
        if mode != WalkMode::Walking || direction != requested {
            next.control.word_1e4 = next.body.contact.landing.position.x;
            next.control.word_1dc = 0;
            next.control.word_1e0 = 0;
        }
        next.body.contact.word_1a0 = requested.raw() as u32;
        if services.input_gate_9d3a() != 0 {
            //41c840 returns here, retaining direction/origin/cycle/phase reset
            //but not requesting ground, entry, position, moved flag or falling.
            //This is voluntary control only; registry motion is unchanged.
            *words = next;
            return Ok(WalkOutcome {
                ground_status: None,
                queries: 0,
                commit_accepted: None,
                moved_flag_written: false,
                falling_requested: false,
                phase_advanced: false,
            });
        }
    }
    // Original41c840 enters the requested state before virtual+fc commits
    // position. Entry observes the old pose/F4 and the new numeric reset words.
    let owner = core::cell::RefCell::new(next);
    let services = core::cell::RefCell::new(services);
    let query_count = core::cell::Cell::new(0_u8);
    let effective = core::cell::Cell::new(crate::ground_step::GroundStepStatus::Blocked);
    let outcome = walk
        .step(
            WalkInput {
                sprite_id: 0,
                ..input
            },
            |position, delta, limit| {
                let result = services.borrow_mut().ground(position, delta, limit)?;
                let count = query_count.get() + 1;
                query_count.set(count);
                effective.set(
                    if count == 2
                        && result.status != crate::ground_step::GroundStepStatus::Unsupported
                    {
                        crate::ground_step::GroundStepStatus::Supported
                    } else {
                        result.status
                    },
                );
                Ok(result)
            },
            |position| {
                let status = effective.get();
                let requested = if status == crate::ground_step::GroundStepStatus::Supported {
                    0x66
                } else {
                    0x65
                };
                let mut state = owner.borrow_mut();
                let mut service = services.borrow_mut();
                // 41c919: the double-unsupported branch always requests7b.
                // Its result is observed before the effective-1 entry65 test.
                if status == crate::ground_step::GroundStepStatus::Unsupported {
                    service.enter(&mut state, 0x7b)?;
                }
                if state.body.contact.landing.entry.word_8c != requested {
                    service.enter(&mut state, requested)?;
                }
                service
                    .accept_position(position)
                    .map_err(WormMovementError::Service)
            },
        )
        .map_err(|error| match error {
            WalkError::Ground(error) | WalkError::Commit(error) => error,
        })?;
    next = owner.into_inner();
    next.body.contact.landing.position = walk.position();
    next.body.contact.word_1a0 = walk.direction.raw() as u32;
    next.control.word_1e0 = walk.phase;
    next.control.word_1dc = walk.cycle;
    next.control.word_1e4 = walk.origin;
    if outcome.moved_flag_written {
        next.body.contact.landing.entry.word_18c = 1;
    }
    if query_count.get() == 0 && next.body.contact.landing.entry.word_8c != walk.mode.raw() {
        services.borrow_mut().enter(&mut next, walk.mode.raw())?;
    }
    if outcome.commit_accepted == Some(true) {
        next.body.contact.landing.wake_f4 = 0;
    }
    // 41c96b calls422160 only AFTER the entry/position/18c work above.
    // The available full post-entry13c word proves the ordinary helper no-op.
    // Nonzero does not prove an active branch, but cannot admit it without
    // the additional owned raw gates and services. Keep that profile explicit.
    if outcome.falling_requested && next.control.word_13c != 0 && !tool_boundary {
        return Err(WormMovementError::FallingContinuation);
    }
    *words = next;
    Ok(outcome)
}

/// Advance the provider at the exact 3ea delta before testing the launch gate.
/// The impulse is ADDITIVE through actual414680 semantics; registry motion
/// consumes it on the following pre3e9 visit, not before this control stage.
pub fn worm_movement_control<S: WormMovementServices>(
    words: &mut WormMovementWords,
    context: WormControlContext,
    services: &mut S,
) -> Result<(), WormMovementError<S::Error>> {
    let mut next = *words;
    let mode = next.body.contact.landing.entry.word_8c;
    if !matches!(mode, 0x65 | 0x66 | 0x75 | 0x76 | 0x77 | 0x7b) {
        return Err(WormMovementError::UnsupportedMode(mode));
    }
    provider_phase_step(&mut next.provider, CONTROL_PHASE_DELTA)
        .map_err(WormMovementError::Provider)?;
    if matches!(mode, 0x76 | 0x7b) && next.body.contact.landing.entry.velocity_y >= 0x80000 {
        return Err(WormMovementError::FastFallContinuation);
    }
    worm_movement_control_after_phase(&mut next, context, services)?;
    *words = next;
    Ok(())
}

/// Principal selected arm after the original provider/common stages. The
/// enclosing caller owns the earlier phase and fast-fall guard exactly once.
pub(crate) fn worm_movement_control_after_phase<S: WormMovementServices>(
    words: &mut WormMovementWords,
    context: WormControlContext,
    services: &mut S,
) -> Result<(), WormMovementError<S::Error>> {
    let mut next = *words;
    let mode = next.body.contact.landing.entry.word_8c;
    if !matches!(mode, 0x65 | 0x66 | 0x75 | 0x76 | 0x77 | 0x7b) {
        return Err(WormMovementError::UnsupportedMode(mode));
    }
    match mode {
        0x66 if next.provider.current.resource_8 == 0x25 => {
            next.control.word_1e0 = next
                .control
                .word_1e0
                .wrapping_add(crate::walk::WALK_PHASE_INCREMENT);
            // Actual provider40e410 accepts a manual phase only for rate zero.
            // Loaded animated resources retain their independently advanced phase.
            if next.provider.current.rate_10 == 0 {
                next.provider.current.phase_c = next.control.word_1e0;
            }
            let cycle = (next.control.word_1e0 as i32) >> 16;
            if next.control.word_1dc != cycle {
                next.control.word_1dc = cycle;
                next.control.word_1e4 = next.body.contact.landing.position.x;
            }
        }
        0x75 if ((next.provider.current.phase_c & 0xffff0000) as i32) >= 0x10000 => {
            let boosted = context.boost_1148 != 0 && next.control.word_144 == 0;
            let request = next.control.word_270;
            let special = request == 0 && next.control.word_274 != 0;
            let magnitude = if boosted && !special {
                0x6c000
            } else {
                0x48000
            };
            let angle = if request >= 1 {
                0x2aaa
            } else if request < 0 {
                0x38e3
            } else if special {
                0x3d70
            } else {
                0x4000
            };
            let [cos, sin] = services.coefficients(angle)?;
            let mut x = (next.body.contact.word_1a0 as i32).wrapping_mul(fixed_mul(cos, magnitude));
            let mut y = fixed_mul(sin, magnitude);
            if special {
                x = x.wrapping_mul(3) / 2;
                y = y.wrapping_mul(3) / 2;
            }
            if request < 1 {
                x = x.wrapping_neg();
            }
            y = y.wrapping_neg();
            if next.body.word_90 == 0 {
                next.body.contact.landing.velocity_x = next
                    .body
                    .contact
                    .landing
                    .velocity_x
                    .wrapping_add(fixed_mul(x, next.control.word_94));
                next.body.contact.landing.entry.velocity_y = next
                    .body
                    .contact
                    .landing
                    .entry
                    .velocity_y
                    .wrapping_add(fixed_mul(y, next.control.word_94));
            }
            services.enter(&mut next, 0x76)?;
        }
        0x76 if next.provider.current.resource_8 == 0x1b
            && next.body.contact.landing.entry.velocity_y > 0 =>
        {
            services.queue_resource(&mut next, 0x1d)?;
            services.queue_resource(&mut next, 0x1c)?;
        }
        0x77 if (next.provider.current.phase_c as i32) >= 0x10000 => {
            services.enter(&mut next, 0x65)?;
        }
        _ => {}
    }
    *words = next;
    Ok(())
}

#[cfg(test)]
mod tests;

impl WormMovementWords {
    /// Complete owned actor/provider words, explicit LE with physical queue order.
    pub fn encode_canonical(&self, output: &mut [u8]) -> Result<usize, EncodingError> {
        let mut e = Encoder::new(output);
        e.ensure_capacity(MOVEMENT_WORD_BYTES)?;
        e.encode_dry_words(&self.body)?;
        let c = self.control;
        for word in [
            c.word_94 as u32,
            c.word_13c,
            c.word_144,
            c.word_14c,
            c.word_1cc,
            c.word_1dc as u32,
            c.word_1e0,
            c.word_1e4 as u32,
            c.word_214 as u32,
            c.word_218 as u32,
            c.word_270 as u32,
            c.word_274,
        ] {
            e.write_u32(word)?;
        }
        let p = self.provider;
        for row in core::iter::once(p.current).chain(p.entries) {
            for word in [
                row.phase_c,
                row.resource_8,
                row.rate_10 as u32,
                row.loop_14,
                row.divisor_18 as u32,
            ] {
                e.write_u32(word)?;
            }
        }
        e.write_u32(p.pending_tail_1c)?;
        e.write_u32(p.cursor_20)?;
        Ok(e.position())
    }
}
