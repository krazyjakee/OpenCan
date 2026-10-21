//! Scoped free-body position sweep from original registry helper `0x450290`.
//!
//! Callers supply raw signed 16.16 velocity and remaining-fraction words, and
//! own collision identities and responses. This leaf does not apply forces,
//! alter velocity, prepare contacts, dispatch callbacks or schedule updates.

use core::fmt;

use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;

pub const MAX_MOTION_PIXELS: u32 = 64;
pub const MAX_MOTION_QUERIES: usize = 2 * (MAX_MOTION_PIXELS as usize + 1);
///A signed16.16 displacement with representable positive magnitude can cross
///at most32768 pixel boundaries, including its fractional endpoint. The
///original negative-floor trial can add one final fractional iteration.
pub const MAX_BALLISTIC_MOTION_PIXELS: u32 = 32768;
pub const MAX_BALLISTIC_MOTION_QUERIES: usize = 2 * (MAX_BALLISTIC_MOTION_PIXELS as usize + 1);
const ONE: i32 = 0x1_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionVelocity {
    pub x: i32,
    pub y: i32,
}

impl MotionVelocity {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionStep<T> {
    pub position: GroundPosition,
    pub remaining: u32,
    pub contact: Option<T>,
    /// Original written edge word: negative Y=1, positive X=2, positive Y=3,
    /// negative X=4. A clear sweep leaves the caller's edge word unwritten.
    pub edge_word: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionStepError<E> {
    RemainingOutOfRange {
        remaining: u32,
    },
    DisplacementExceeded {
        x: i32,
        y: i32,
        maximum_pixels: u32,
    },
    ///450290 uses signed absolute magnitudes. INT_MIN has no positive signed
    ///magnitude; its distinct wrapping branch is outside the ballistic domain.
    SignedMagnitudeOverflow,
    CoordinateOverflow,
    Contact(E),
}

impl<E: fmt::Display> fmt::Display for MotionStepError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RemainingOutOfRange { remaining } => {
                write!(f, "Motion remaining fraction {remaining} exceeds 65536")
            }
            Self::DisplacementExceeded {
                x,
                y,
                maximum_pixels,
            } => {
                write!(
                    f,
                    "Motion displacement ({x}, {y}) exceeds {maximum_pixels} pixels"
                )
            }
            Self::CoordinateOverflow => f.write_str("Motion position overflows its signed word"),
            Self::SignedMagnitudeOverflow => {
                f.write_str("Motion displacement has no positive signed magnitude")
            }
            Self::Contact(error) => write!(f, "Motion contact query failed: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for MotionStepError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Contact(error) => Some(error),
            _ => None,
        }
    }
}

/// Sweep one explicitly supplied fraction of a raw velocity vector.
///
/// The supported fraction is 0..=65536. Each scaled displacement is at most
/// 64 pixels and the endpoint must fit i32. These defensive bounds reject before
/// any query; they do not reproduce unchecked original overflow profiles.
/// Intermediates remain between the starting/ending integer pixel bounds.
///
/// If both endpoint integer pixels are unchanged, commit fractions without a
/// query. Otherwise choose Y only when its displacement magnitude is greater
/// than X's; ties choose X. Query the dominant trial first at the retained minor
/// coordinate, then interpolate the minor coordinate from original position
/// and the accepted dominant progress. Query the minor trial only when its
/// integer pixel changes. All queries use complete signed 16.16 words.
///
/// Contact snaps the previously clear coordinate to its lower integer boundary
/// for negative motion or its upper fraction 65535 for positive motion. A
/// dominant contact consumes only the previously accepted progress; a minor
/// contact consumes the just-accepted dominant progress. The returned identity
/// belongs to the caller; no response callback runs here.
///
/// Errors return no committed state. Contact callback side effects remain the
/// caller's responsibility. At most 130 contact queries can occur in scope.
pub fn motion_step<T, E>(
    position: GroundPosition,
    velocity: MotionVelocity,
    remaining: u32,
    contact: impl FnMut(i32, i32) -> Result<Option<T>, E>,
) -> Result<MotionStep<T>, MotionStepError<E>> {
    motion_step_in(position, velocity, remaining, SweepDomain::Scoped, contact)
}

///The ordinary ballistic registry's450290 visit BEFORE its32px tail clamp.
///Admits every scaled axis in[-i32::MAX,i32::MAX], with unchanged checked
///endpoints and0..=65536 remaining fraction. INT_MIN rejects before queries:
///original450338..366 retains a negative wrapped magnitude and its signed
///axis/step branches differ from this positive-progression domain.
///
///This is the same allocation-free pixel/interpolation/contact sequence as
///motion_step, with at most65538 queries. It neither splits time into substeps
///nor clamps velocity, consumes RNG or supplies contact responses.
pub fn ballistic_motion_step<T, E>(
    position: GroundPosition,
    velocity: MotionVelocity,
    remaining: u32,
    contact: impl FnMut(i32, i32) -> Result<Option<T>, E>,
) -> Result<MotionStep<T>, MotionStepError<E>> {
    motion_step_in(
        position,
        velocity,
        remaining,
        SweepDomain::Ballistic,
        contact,
    )
}

#[derive(Clone, Copy)]
enum SweepDomain {
    Scoped,
    Ballistic,
}

fn motion_step_in<T, E>(
    position: GroundPosition,
    velocity: MotionVelocity,
    remaining: u32,
    domain: SweepDomain,
    mut contact: impl FnMut(i32, i32) -> Result<Option<T>, E>,
) -> Result<MotionStep<T>, MotionStepError<E>> {
    if remaining > ONE as u32 {
        return Err(MotionStepError::RemainingOutOfRange { remaining });
    }
    let delta = GroundPosition::new(
        fixed_mul(velocity.x, remaining as i32),
        fixed_mul(velocity.y, remaining as i32),
    );
    let maximum_pixels = match domain {
        SweepDomain::Scoped => MAX_MOTION_PIXELS,
        SweepDomain::Ballistic => {
            if delta.x == i32::MIN || delta.y == i32::MIN {
                return Err(MotionStepError::SignedMagnitudeOverflow);
            }
            MAX_BALLISTIC_MOTION_PIXELS
        }
    };
    let maximum = maximum_pixels << 16;
    if delta.x.unsigned_abs() > maximum || delta.y.unsigned_abs() > maximum {
        return Err(MotionStepError::DisplacementExceeded {
            x: delta.x,
            y: delta.y,
            maximum_pixels,
        });
    }
    let target = GroundPosition {
        x: position
            .x
            .checked_add(delta.x)
            .ok_or(MotionStepError::CoordinateOverflow)?,
        y: position
            .y
            .checked_add(delta.y)
            .ok_or(MotionStepError::CoordinateOverflow)?,
    };
    if same_pixel(position.x, target.x) && same_pixel(position.y, target.y) {
        return Ok(MotionStep {
            position: target,
            remaining: 0,
            contact: None,
            edge_word: None,
        });
    }

    let y_major = delta.x.unsigned_abs() < delta.y.unsigned_abs();
    let (start_major, start_minor, target_major, target_minor, minor_delta) = if y_major {
        (position.y, position.x, target.y, target.x, delta.x)
    } else {
        (position.x, position.y, target.x, target.y, delta.y)
    };
    let major_delta = target_major - start_major;
    let major_magnitude = major_delta.unsigned_abs() as i32;
    let direction = if target_major > start_major {
        ONE
    } else {
        -ONE
    };
    let mut major = start_major;
    let mut minor = start_minor;
    let mut progress = 0;

    //Endpoint admission and non-MIN magnitudes keep every subtraction and
    //interpolated sum representable. Each trial reaches the next integer grid
    //point toward the endpoint, except the original negative floor can pass
    //the endpoint and then take ONE final fractional trial. Thus iteration
    //count is at most ceil(abs(delta)/65536)+1:65 scoped or32769 ballistic.
    while major != target_major {
        let next_major = if (target_major - major).unsigned_abs() >= ONE as u32 {
            (major + direction) & !0xffff
        } else {
            target_major
        };
        let trial = axis_position(y_major, next_major, minor);
        if let Some(identity) = contact(trial.x, trial.y).map_err(MotionStepError::Contact)? {
            return Ok(MotionStep {
                position: axis_position(y_major, snap(major, direction < 0), minor),
                remaining: remaining - fixed_mul(remaining as i32, progress) as u32,
                contact: Some(identity),
                edge_word: Some(edge_word(y_major, direction < 0)),
            });
        }

        let traveled = major_magnitude - (target_major - next_major).unsigned_abs() as i32;
        progress = ((i64::from(traveled) << 16) / i64::from(major_magnitude)) as i32;
        let next_minor = start_minor + fixed_mul(minor_delta, progress);
        if !same_pixel(minor, next_minor) {
            let trial = axis_position(y_major, next_major, next_minor);
            if let Some(identity) = contact(trial.x, trial.y).map_err(MotionStepError::Contact)? {
                let negative = target_minor < start_minor;
                return Ok(MotionStep {
                    position: axis_position(y_major, next_major, snap(minor, negative)),
                    remaining: remaining - fixed_mul(remaining as i32, progress) as u32,
                    contact: Some(identity),
                    edge_word: Some(edge_word(!y_major, negative)),
                });
            }
        }
        major = next_major;
        minor = next_minor;
    }
    Ok(MotionStep {
        position: target,
        remaining: 0,
        contact: None,
        edge_word: None,
    })
}

#[cfg(test)]
mod extended_tests;

fn same_pixel(left: i32, right: i32) -> bool {
    (left ^ right) & !0xffff == 0
}

fn axis_position(y_major: bool, major: i32, minor: i32) -> GroundPosition {
    if y_major {
        GroundPosition { x: minor, y: major }
    } else {
        GroundPosition { x: major, y: minor }
    }
}

fn snap(previous: i32, negative: bool) -> i32 {
    let integer = previous & !0xffff;
    if negative { integer } else { integer + 0xffff }
}

fn edge_word(y_axis: bool, negative: bool) -> u32 {
    match (y_axis, negative) {
        (true, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
        (false, true) => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{MaskLayout, MonoMask};
    use core::convert::Infallible;

    struct Observed {
        step: MotionStep<u32>,
        calls: [[i32; 2]; MAX_MOTION_QUERIES],
        count: usize,
    }

    fn run(
        position: GroundPosition,
        velocity: MotionVelocity,
        remaining: u32,
        hit: Option<usize>,
    ) -> Observed {
        let mut calls = [[0; 2]; MAX_MOTION_QUERIES];
        let mut count = 0;
        let step = motion_step(position, velocity, remaining, |x, y| {
            calls[count] = [x, y];
            let result = if hit == Some(count) { Some(77) } else { None };
            count += 1;
            Ok::<_, Infallible>(result)
        })
        .unwrap();
        Observed { step, calls, count }
    }

    #[test]
    fn same_pixel_updates_fraction_without_query_and_preserves_unwritten_edge() {
        let position = GroundPosition::new(3 * ONE + 0x4000, 4 * ONE + 0x8000);
        let actual = run(
            position,
            MotionVelocity::new(0x8000, -0x4000),
            ONE as u32,
            Some(0),
        );
        assert_eq!(actual.count, 0);
        assert_eq!(
            actual.step,
            MotionStep {
                position: GroundPosition::new(3 * ONE + 0xc000, 4 * ONE + 0x4000),
                remaining: 0,
                contact: None,
                edge_word: None,
            }
        );
        let zero_time = run(
            position,
            MotionVelocity::new(i32::MIN, i32::MAX),
            0,
            Some(0),
        );
        assert_eq!(zero_time.count, 0);
        assert_eq!(zero_time.step.position, position);
    }

    #[test]
    fn negative_subpixel_multiply_rounds_down_instead_of_toward_zero() {
        let position = GroundPosition::new(ONE + 0x4000, ONE);
        let actual = run(position, MotionVelocity { x: -1, y: 0 }, 0x8000, None);
        assert_eq!(actual.count, 0);
        assert_eq!(actual.step.position.x, position.x - 1);
    }

    #[test]
    fn dominant_then_changed_minor_queries_keep_order_and_ties_choose_x() {
        let origin = GroundPosition { x: 0, y: 0 };
        let x = run(
            origin,
            MotionVelocity { x: 2 * ONE, y: ONE },
            ONE as u32,
            None,
        );
        assert_eq!(
            &x.calls[..x.count],
            &[[ONE, 0], [2 * ONE, 0x8000], [2 * ONE, ONE]]
        );
        let y = run(
            origin,
            MotionVelocity { x: ONE, y: 2 * ONE },
            ONE as u32,
            None,
        );
        assert_eq!(
            &y.calls[..y.count],
            &[[0, ONE], [0x8000, 2 * ONE], [ONE, 2 * ONE]]
        );
        let tie = run(origin, MotionVelocity { x: ONE, y: ONE }, ONE as u32, None);
        assert_eq!(&tie.calls[..tie.count], &[[ONE, 0], [ONE, ONE]]);
        assert_eq!(tie.step.position, GroundPosition { x: ONE, y: ONE });
        assert_eq!(tie.step.remaining, 0);
        assert_eq!(tie.step.edge_word, None);
    }

    #[test]
    fn negative_axes_and_fractional_floor_trial_follow_original_order() {
        // The final negative minor fraction stays in its existing integer pixel.
        let origin = GroundPosition::new(3 * ONE, 3 * ONE);
        let x = run(
            origin,
            MotionVelocity::new(-2 * ONE, -ONE),
            ONE as u32,
            None,
        );
        assert_eq!(
            &x.calls[..x.count],
            &[
                [2 * ONE, 3 * ONE],
                [2 * ONE, 2 * ONE + 0x8000],
                [ONE, 2 * ONE + 0x8000],
            ]
        );
        let y = run(
            origin,
            MotionVelocity::new(-ONE, -2 * ONE),
            ONE as u32,
            None,
        );
        assert_eq!(
            &y.calls[..y.count],
            &[
                [3 * ONE, 2 * ONE],
                [2 * ONE + 0x8000, 2 * ONE],
                [2 * ONE + 0x8000, ONE],
            ]
        );
        let fractional = run(
            GroundPosition::new(ONE + 0x8000, 0),
            MotionVelocity { x: -ONE, y: 0 },
            ONE as u32,
            None,
        );
        assert_eq!(
            &fractional.calls[..fractional.count],
            &[[0, 0], [0x8000, 0]]
        );
        assert_eq!(fractional.step.position.x, 0x8000);
    }

    #[test]
    fn dominant_contacts_write_each_raw_edge_and_retain_unspent_fraction() {
        let position = GroundPosition::new(3 * ONE + 0x4000, 4 * ONE + 0x8000);
        for (velocity, edge, expected) in [
            (
                MotionVelocity { x: 2 * ONE, y: 0 },
                2,
                GroundPosition::new(3 * ONE + 0xffff, position.y),
            ),
            (
                MotionVelocity { x: -2 * ONE, y: 0 },
                4,
                GroundPosition::new(3 * ONE, position.y),
            ),
            (
                MotionVelocity { x: 0, y: 2 * ONE },
                3,
                GroundPosition::new(position.x, 4 * ONE + 0xffff),
            ),
            (
                MotionVelocity { x: 0, y: -2 * ONE },
                1,
                GroundPosition::new(position.x, 4 * ONE),
            ),
        ] {
            let actual = run(position, velocity, ONE as u32, Some(0));
            assert_eq!(actual.count, 1);
            assert_eq!(
                actual.step,
                MotionStep {
                    position: expected,
                    remaining: ONE as u32,
                    contact: Some(77),
                    edge_word: Some(edge)
                }
            );
        }
    }

    #[test]
    fn minor_contacts_consume_accepted_major_progress_and_snap_previous_minor() {
        let position = GroundPosition::new(3 * ONE, 3 * ONE);
        for (y_velocity, edge, snapped) in [(2 * ONE, 3, 3 * ONE + 0xffff), (-2 * ONE, 1, 3 * ONE)]
        {
            let actual = run(
                position,
                MotionVelocity::new(2 * ONE, y_velocity),
                ONE as u32,
                Some(1),
            );
            assert_eq!(actual.count, 2);
            assert_eq!(
                actual.step,
                MotionStep {
                    position: GroundPosition::new(4 * ONE, snapped),
                    remaining: 0x8000,
                    contact: Some(77),
                    edge_word: Some(edge)
                }
            );
        }
        for (x, x_velocity, edge, snapped) in [
            (3 * ONE + 0x8000, ONE, 2, 3 * ONE + 0xffff),
            (3 * ONE, -ONE, 4, 3 * ONE),
        ] {
            let actual = run(
                GroundPosition { x, y: 3 * ONE },
                MotionVelocity::new(x_velocity, 2 * ONE),
                ONE as u32,
                Some(1),
            );
            assert_eq!(
                actual.step,
                MotionStep {
                    position: GroundPosition::new(snapped, 4 * ONE),
                    remaining: 0x8000,
                    contact: Some(77),
                    edge_word: Some(edge)
                }
            );
        }
    }

    #[test]
    fn contact_subtracts_elapsed_fraction_of_the_original_remaining_word() {
        let actual = run(
            GroundPosition { x: 0, y: 0 },
            MotionVelocity { x: 4 * ONE, y: 0 },
            0x8000,
            Some(1),
        );
        assert_eq!(&actual.calls[..actual.count], &[[ONE, 0], [2 * ONE, 0]]);
        assert_eq!(
            actual.step,
            MotionStep {
                position: GroundPosition::new(ONE + 0xffff, 0),
                remaining: 0x4000,
                contact: Some(77),
                edge_word: Some(2)
            }
        );
    }

    #[test]
    fn invalid_fraction_displacement_or_endpoint_rejects_before_queries() {
        let origin = GroundPosition { x: 0, y: 0 };
        let zero = MotionVelocity { x: 0, y: 0 };
        for (position, velocity, remaining, expected) in [
            (
                origin,
                zero,
                0x10001,
                MotionStepError::RemainingOutOfRange { remaining: 0x10001 },
            ),
            (
                origin,
                MotionVelocity { x: 65 * ONE, y: 0 },
                0x10000,
                MotionStepError::DisplacementExceeded {
                    x: 65 * ONE,
                    y: 0,
                    maximum_pixels: 64,
                },
            ),
            (
                origin,
                MotionVelocity { x: 0, y: -65 * ONE },
                0x10000,
                MotionStepError::DisplacementExceeded {
                    x: 0,
                    y: -65 * ONE,
                    maximum_pixels: 64,
                },
            ),
            (
                GroundPosition { x: i32::MAX, y: 0 },
                MotionVelocity { x: 1, y: 0 },
                0x10000,
                MotionStepError::CoordinateOverflow,
            ),
            (
                GroundPosition { x: 0, y: i32::MIN },
                MotionVelocity { x: 0, y: -1 },
                0x10000,
                MotionStepError::CoordinateOverflow,
            ),
        ] {
            let result = motion_step::<u32, Infallible>(position, velocity, remaining, |_, _| {
                panic!("invalid profile queried")
            });
            assert_eq!(result, Err(expected));
        }
        let capped = run(
            origin,
            MotionVelocity::new(64 * ONE, 64 * ONE),
            ONE as u32,
            None,
        );
        assert_eq!(capped.count, 128);
        assert_eq!(
            capped.step.position,
            GroundPosition::new(64 * ONE, 64 * ONE)
        );
    }

    #[test]
    fn failed_later_query_returns_no_committed_state() {
        let position = GroundPosition { x: 0, y: 0 };
        let velocity = MotionVelocity::new(2 * ONE, 2 * ONE);
        let input = (position, velocity, 0x10000);
        let mut calls = [[0; 2]; 2];
        let mut count = 0;
        let result = motion_step::<u32, _>(position, velocity, input.2, |x, y| {
            calls[count] = [x, y];
            count += 1;
            if count == 2 {
                Err("contact failure")
            } else {
                Ok(None)
            }
        });
        assert_eq!(result, Err(MotionStepError::Contact("contact failure")));
        assert_eq!(calls, [[ONE, 0], [ONE, ONE]]);
        assert_eq!(input, (position, velocity, 0x10000));
    }

    #[test]
    fn borrowed_mask_queries_preserve_every_row_byte() {
        let layout = MaskLayout::aligned(32, 4).unwrap();
        let rows = [4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let original = rows;
        let mask = MonoMask::new(layout, &rows).unwrap();
        let result = motion_step(
            GroundPosition { x: 0, y: 0 },
            MotionVelocity { x: 3 * ONE, y: 0 },
            ONE as u32,
            |x, y| {
                Ok::<_, Infallible>(if mask.get(x >> 16, y >> 16) != 0 {
                    Some(2)
                } else {
                    None
                })
            },
        )
        .unwrap();
        assert_eq!(result.contact, Some(2));
        assert_eq!(result.position, GroundPosition::new(ONE + 0xffff, 0));
        assert_eq!(rows, original);
    }
}
