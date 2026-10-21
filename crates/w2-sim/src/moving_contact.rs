//! Contacted-side body responses from original `0x414330` and `0x418d30`.
//!
//! The registry sweep's dispatch `0x414600` first asks the contacted body's
//! slot 10 (`+0x28`). Only a zero return runs the mover's own base response
//! (`0x414200`, [`crate::body_contact`]); a nonzero return means the contacted
//! handler already changed both velocities. Ordinary bodies return zero. The
//! worm's handler `0x418d30` bowls, knocks or exchanges momentum through
//! `0x414330`, which the body, grave, projectile and mine classes also use.

use core::fmt;

use crate::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

const STOP_THRESHOLD: i32 = 0x6666;

/// The words `0x414330` reads from one body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovingBody {
    pub velocity: MotionVelocity,
    /// Body `+0x94`.
    pub mass_94: i32,
    /// Body `+0xbc`; only the contacted body's word is used.
    pub tangent_bc: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovingContactResponse {
    pub contacted: MotionVelocity,
    pub mover: MotionVelocity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovingContactError {
    /// The original reads an uninitialised local for other edge words.
    UnsupportedEdge(u32),
    /// The original divide faults on a zero mass or an overflowing quotient.
    Mass(FixedDivError),
}

impl fmt::Display for MovingContactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedEdge(edge) => write!(f, "moving contact edge {edge} is unsupported"),
            Self::Mass(error) => write!(f, "moving contact mass division failed: {error:?}"),
        }
    }
}

impl core::error::Error for MovingContactError {}

fn sign(word: i32) -> i32 {
    word.signum()
}

fn stop_small(velocity: MotionVelocity) -> MotionVelocity {
    if velocity
        .x
        .wrapping_abs()
        .wrapping_add(velocity.y.wrapping_abs())
        < STOP_THRESHOLD
    {
        MotionVelocity { x: 0, y: 0 }
    } else {
        velocity
    }
}

/// `0x414330`: momentum exchange along the edge's normal axis.
///
/// Edges 1/3 exchange along y and scale the mover's x by the contacted
/// tangent; edges 2/4 swap the axes. The tangent scaling (and its stop test)
/// happens before the same-direction early return, which leaves everything
/// else unchanged when both momenta share a sign and the contacted body is at
/// least as fast. Otherwise the momentum difference, halved once it reaches
/// `0x6666`, is added to the contacted body and taken from the mover, each
/// divided by its own mass. Both bodies then take the stop threshold, mover
/// first. Arithmetic is wrapping 32-bit with the original fixed helpers.
pub fn moving_body_contact(
    contacted: MovingBody,
    mover: MovingBody,
    raw_edge: u32,
) -> Result<MovingContactResponse, MovingContactError> {
    let axis = match raw_edge {
        1 | 3 => 1,
        2 | 4 => 0,
        edge => return Err(MovingContactError::UnsupportedEdge(edge)),
    };
    let component = |velocity: MotionVelocity, axis: usize| {
        if axis == 0 { velocity.x } else { velocity.y }
    };
    let set = |velocity: &mut MotionVelocity, axis: usize, word: i32| {
        if axis == 0 {
            velocity.x = word;
        } else {
            velocity.y = word;
        }
    };
    let tangent_axis = 1 - axis;
    let mut mover_velocity = mover.velocity;
    let mut contacted_velocity = contacted.velocity;
    let mover_momentum = fixed_mul(component(mover_velocity, axis), mover.mass_94);
    let contacted_momentum = fixed_mul(component(contacted_velocity, axis), contacted.mass_94);
    let tangent = fixed_mul(
        component(mover_velocity, tangent_axis),
        contacted.tangent_bc,
    );
    set(
        &mut mover_velocity,
        tangent_axis,
        if tangent.wrapping_abs() < STOP_THRESHOLD {
            0
        } else {
            tangent
        },
    );
    if sign(mover_momentum) == sign(contacted_momentum)
        && component(mover_velocity, axis).wrapping_abs()
            <= component(contacted_velocity, axis).wrapping_abs()
    {
        return Ok(MovingContactResponse {
            contacted: contacted_velocity,
            mover: mover_velocity,
        });
    }
    let mut transfer = mover_momentum.wrapping_sub(contacted_momentum);
    if transfer.wrapping_abs() > STOP_THRESHOLD - 1 {
        transfer = fixed_mul(transfer, 0x8000);
    }
    let contacted_share =
        checked_fixed_div(transfer, contacted.mass_94).map_err(MovingContactError::Mass)?;
    let mover_share =
        checked_fixed_div(transfer, mover.mass_94).map_err(MovingContactError::Mass)?;
    let contacted_axis = component(contacted_velocity, axis).wrapping_add(contacted_share);
    let mover_axis = component(mover_velocity, axis).wrapping_sub(mover_share);
    set(&mut contacted_velocity, axis, contacted_axis);
    set(&mut mover_velocity, axis, mover_axis);
    Ok(MovingContactResponse {
        mover: stop_small(mover_velocity),
        contacted: stop_small(contacted_velocity),
    })
}

/// The contacted worm in `0x418d30` (`this`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactedWorm {
    /// Mode through virtual `+0x7c` (actor `+0x8c`).
    pub mode: u32,
    pub position: GroundPosition,
    pub body: MovingBody,
}

/// The sweeping body that hit the worm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactMover {
    /// Registry category through virtual `+0x50`.
    pub category: u32,
    /// Mode through virtual `+0x7c`; only read for category 10.
    pub mode: u32,
    pub position: GroundPosition,
    pub body: MovingBody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactedWormOutcome {
    /// Return 0: the mover runs its own base response.
    Base,
    /// A knocked worm (category 10, mode `7c..7e`) bowls into this one: it
    /// receives the mover's x velocity through virtual `+0x114(vx, 0, 0)`,
    /// enters the mover's mode when different, and replaces its `+0x318`
    /// speech loop with team sample `0x26 + (draw & 0xff) % 3` after one
    /// `45ca70` draw, which the caller performs.
    Bowl { velocity_x: i32, mode: Option<u32> },
    /// A parachuting worm (category 11) lands more than 8 px below and steeply:
    /// this worm enters `7d` and virtual `+0x100(0, vy)` sets its velocity.
    Knock { velocity_y: i32 },
    /// This worm is airborne (`76`, `7b..7e`): `0x414330` exchanges momentum.
    Momentum(MovingContactResponse),
}

/// `0x418d30`, the worm's slot-10 handler. Every outcome except `Base` is a
/// nonzero return that skips the mover's own response.
pub fn contacted_worm_response(
    contacted: ContactedWorm,
    mover: ContactMover,
    raw_edge: u32,
) -> Result<ContactedWormOutcome, MovingContactError> {
    let dx = mover.position.x.wrapping_sub(contacted.position.x);
    let dy = mover.position.y.wrapping_sub(contacted.position.y);
    match mover.category {
        10 if (0x7c..=0x7e).contains(&mover.mode) => {
            return Ok(ContactedWormOutcome::Bowl {
                velocity_x: mover.body.velocity.x,
                mode: (contacted.mode != mover.mode).then_some(mover.mode),
            });
        }
        11 if dy > 0x8_0000
            && checked_fixed_div(dx, dy)
                .map_err(MovingContactError::Mass)?
                .wrapping_abs()
                < 0x1_0000 =>
        {
            return Ok(ContactedWormOutcome::Knock {
                velocity_y: mover.body.velocity.y,
            });
        }
        _ => {}
    }
    if contacted.mode == 0x76 || (0x7b..=0x7e).contains(&contacted.mode) {
        return moving_body_contact(contacted.body, mover.body, raw_edge)
            .map(ContactedWormOutcome::Momentum);
    }
    Ok(ContactedWormOutcome::Base)
}

#[cfg(test)]
mod tests;
