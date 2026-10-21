//! Selected original418f60 contact enclosure with full movement-entry services.
//! Actor, distinct contact velocity and RNG publish together on success. The
//! enclosing service owner must separately stage its observable request prefix.

use crate::body_contact::{BodyPositionError, BodyPositionWords, body_contact_position};
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};
use crate::worm_movement::{WormMovementServices, WormMovementWords};
use core::fmt;

const ONE: i32 = 0x10000;

/// Explicit caller domains, without interpreting class50 as registry category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementContactContext {
    pub raw_edge: u32,
    pub contacted_class: u32,
    /// The concrete entry service must bind this original shared byte.
    pub context_9d1d: u8,
    pub accepted_counter_268: u32,
}

pub trait MovementContactServices: WormMovementServices {
    /// Own original team/cue resolution, release of a retained318 handle and
    /// playback/handle storage. This caller supplies the already drawn cue.
    fn ceiling_voice(&mut self, words: &WormMovementWords, cue: u32) -> Result<(), Self::Error>;
}

/// `414600` first asks the contacted body's slot 10 (`+0x28`). A nonzero
/// answer means that handler already changed both bodies; the mover's own
/// base response `414200` is skipped and only the facing suffix runs.
pub(crate) trait ContactedSlot10<E> {
    /// `None` is a zero return. `Some` carries the mover's new velocity; the
    /// handler may also update the mover-side copy of the contacted velocity.
    fn respond(
        &mut self,
        words: &WormMovementWords,
        raw_edge: u32,
        contact_velocity: &mut MotionVelocity,
        random: &mut GameRandomStreams,
    ) -> Result<Option<MotionVelocity>, E>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementContactOutcome {
    Reflected,
    Landed,
    Ceiling { cue: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementContactError<E> {
    UnsupportedMode(u32),
    UnsupportedEdge(u32),
    Position(E),
    Entry(E),
    Voice(E),
    Contacted(E),
    Base(BodyPositionError<E>),
}

impl<E: fmt::Display> fmt::Display for MovementContactError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedMode(mode) => write!(f, "unsupported movement-contact mode {mode:#x}"),
            Self::UnsupportedEdge(edge) => write!(f, "unsupported movement-contact edge {edge:#x}"),
            Self::Position(error) => write!(f, "movement-contact position: {error}"),
            Self::Entry(error) => write!(f, "movement-contact full entry: {error}"),
            Self::Voice(error) => write!(f, "movement-contact ceiling voice: {error}"),
            Self::Contacted(error) => write!(f, "movement-contact contacted handler: {error}"),
            Self::Base(error) => error.fmt(f),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for MovementContactError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Position(error)
            | Self::Entry(error)
            | Self::Voice(error)
            | Self::Contacted(error) => Some(error),
            Self::Base(error) => Some(error),
            _ => None,
        }
    }
}

/// Complete the supported modes, raw edges1..4 and the herd-owned2a0. The
/// caller proves distinct bodies and binds context9d1d into its full entry
/// service. Only Reflected applies the independent contact-body stop
/// threshold; ceiling and landing return before base response/suffix.
pub(crate) fn movement_contact<S: MovementContactServices>(
    words: &mut WormMovementWords,
    contact_velocity: &mut MotionVelocity,
    context: MovementContactContext,
    random: &mut GameRandomStreams,
    slot10: &mut impl ContactedSlot10<S::Error>,
    services: &mut S,
) -> Result<MovementContactOutcome, MovementContactError<S::Error>> {
    let mode = words.body.contact.landing.entry.word_8c;
    if !matches!(mode, 0x65..=0x6c | 0x6e | 0x71 | 0x73..=0x77 | 0x7a | 0x7b) {
        return Err(MovementContactError::UnsupportedMode(mode));
    }
    if !matches!(context.raw_edge, 1..=4) {
        return Err(MovementContactError::UnsupportedEdge(context.raw_edge));
    }
    let mut next = *words;
    let mut next_random = *random;
    let saved_position = next.body.contact.landing.position;
    let saved_velocity_y = next.body.contact.landing.entry.velocity_y;
    next.body.contact.landing.word_224 = 0;
    next.body.contact.landing.word_228 = 0;
    next.body.contact.landing.entry.word_22c = 0;

    //418f60 includes6c in the ceiling/support enclosure. A supported
    //Fire Punch stops its motion but retains6c and its actual provider;
    //only76/7b enter the ordinary77 landing animation here.
    if matches!(mode, 0x6c | 0x76 | 0x7a | 0x7b) {
        if context.raw_edge == 1 && !(mode == 0x76 && context.contacted_class == 9) {
            next.body.contact.landing.angular_velocity_e0 = 0;
            next.body.contact.landing.velocity_x = 0;
            next.body.contact.landing.entry.velocity_y = 0;
            let draw = next_random.next_u32(GameRandomStream::State1138);
            let cue = (draw & 0xff) % 3 + 0x26;
            services
                .ceiling_voice(&next, cue)
                .map_err(MovementContactError::Voice)?;
            *words = next;
            *random = next_random;
            return Ok(MovementContactOutcome::Ceiling { cue });
        }
        let test_down =
            context.raw_edge == 3 || (matches!(context.raw_edge, 2 | 4) && saved_velocity_y > -ONE);
        if test_down {
            let down = GroundPosition::new(saved_position.x, saved_position.y.wrapping_add(ONE));
            if !services
                .accept_position(down)
                .map_err(MovementContactError::Position)?
            {
                // The full entry sees impact velocity, zero224/228/22c and the
                // original pose/F4. Entry76 exit also sets response88 to1.
                if mode != 0x6c {
                    services
                        .enter(&mut next, 0x77)
                        .map_err(MovementContactError::Entry)?;
                }
                next.body.contact.landing.velocity_x = 0;
                next.body.contact.landing.entry.velocity_y = 0;
                next.body.contact.landing.angular_velocity_e0 = 0;
                *words = next;
                return Ok(MovementContactOutcome::Landed);
            }
            next.body.contact.landing.position = down;
            next.body.contact.landing.wake_f4 = 0;
            if services
                .accept_position(saved_position)
                .map_err(MovementContactError::Position)?
            {
                next.body.contact.landing.position = saved_position;
                next.body.contact.landing.wake_f4 = 0;
            }
        }
    }

    let result = movement_contact_base(
        &mut next,
        contact_velocity,
        context,
        &mut next_random,
        slot10,
        services,
    )?;
    *words = next;
    *random = next_random;
    Ok(result)
}

/// Base response and facing suffix shared with the damageable fall enclosure.
/// The caller has already performed the mode-specific contact prefix.
pub(crate) fn movement_contact_base<S: MovementContactServices>(
    words: &mut WormMovementWords,
    contact_velocity: &mut MotionVelocity,
    context: MovementContactContext,
    random: &mut GameRandomStreams,
    slot10: &mut impl ContactedSlot10<S::Error>,
    services: &mut S,
) -> Result<MovementContactOutcome, MovementContactError<S::Error>> {
    let mut next = *words;
    let mut answered_velocity = *contact_velocity;
    if let Some(velocity) = slot10
        .respond(&next, context.raw_edge, &mut answered_velocity, random)
        .map_err(MovementContactError::Contacted)?
    {
        next.body.contact.landing.set_velocity(velocity);
        next.body.contact.contact_velocity = answered_velocity;
        if !matches!(next.body.contact.landing.entry.word_8c, 0x7c..=0x7e) {
            movement_contact_facing(&mut next, context);
        }
        *words = next;
        *contact_velocity = answered_velocity;
        return Ok(MovementContactOutcome::Reflected);
    }
    let landing = next.body.contact.landing;
    let result = body_contact_position(
        BodyPositionWords {
            position: landing.position,
            wake_f4: landing.wake_f4,
            velocity: landing.velocity(),
            contact_velocity: *contact_velocity,
        },
        context.raw_edge,
        next.body.contact.response_word_88,
        next.body.contact.parameters,
        |_, requested| services.accept_position(requested),
    )
    .map_err(MovementContactError::Base)?;
    next.body.contact.landing.position = result.position;
    next.body.contact.landing.wake_f4 = result.wake_f4;
    next.body.contact.landing.set_velocity(result.velocity);
    next.body.contact.contact_velocity = result.contact_velocity;
    if !matches!(next.body.contact.landing.entry.word_8c, 0x7c..=0x7e) {
        movement_contact_facing(&mut next, context);
    }
    *words = next;
    *contact_velocity = result.contact_velocity;
    Ok(MovementContactOutcome::Reflected)
}

/// The damageable enclosure performs its post-response entry before this suffix.
pub(crate) fn movement_contact_facing(
    words: &mut WormMovementWords,
    context: MovementContactContext,
) {
    if context
        .accepted_counter_268
        .wrapping_sub(words.body.contact.word_19c)
        > 10
        && !matches!(words.body.contact.landing.entry.word_8c, 0x76 | 0x7a)
    {
        if words.body.contact.landing.velocity_x < -0x6666 {
            words.body.contact.word_1a0 = u32::MAX;
            words.body.contact.word_19c = context.accepted_counter_268;
        }
        if words.body.contact.landing.velocity_x > 0x6666 {
            words.body.contact.word_1a0 = 1;
            words.body.contact.word_19c = context.accepted_counter_268;
        }
    }
}

#[cfg(test)]
mod tests;
