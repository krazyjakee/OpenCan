//! Scoped body contact response from original `0x414200` and `0x414090`.
//!
//! This profile requires distinct bodies, actor response word `+0x88` equal
//! to zero, or any complete response word on edges other than 2/4, and a
//! contacted body whose `+0x28` method returns zero. Callers
//! supply the raw scale words and velocities. Position, contact discovery,
//! cadence, state transitions and sound remain outside this leaf.

use core::fmt;

use crate::fixed_word::fixed_mul;
use crate::motion_step::MotionVelocity;

mod position_response;
pub use position_response::{BodyPositionError, BodyPositionWords, body_contact_position};

const STOP_THRESHOLD: i32 = 0x6666;

/// Raw signed scale words retained by the actor; no default values are implied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyContactParameters {
    /// Actor field `+0xb4`.
    pub horizontal_scale: i32,
    /// Actor field `+0xb8`.
    pub vertical_scale: i32,
    /// Actor field `+0xbc`.
    pub tangent_scale: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyContactResponse {
    pub velocity: MotionVelocity,
    pub contact_velocity: MotionVelocity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyContactError {
    /// Nonzero actor field `+0x88` on edge 2/4 needs position services.
    UnsupportedResponseWord(u32),
}

impl fmt::Display for BodyContactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedResponseWord(word) => {
                write!(f, "body contact response word {word:#010x} is unsupported")
            }
        }
    }
}

impl core::error::Error for BodyContactError {}

/// Apply the supported response and independently threshold both velocities.
///
/// Raw edges 1/3 scale the actor's horizontal word and negate its scaled
/// vertical word. Edges 2/4 negate the scaled horizontal word and scale the
/// vertical word. Other edge words leave both actor words unchanged before
/// thresholding. The contact velocity is thresholded without reflection.
///
/// Multiplication uses a signed 64-bit product, arithmetic shift by 16 and
/// narrowing to the low 32 bits. Negation, absolute values and their sum wrap.
/// The threshold comparison is signed and strictly below `0x6666`.
///
/// Nonzero response words on edges 2/4 reject before arithmetic. Their original
/// position-service branch remains outside this pure boundary. Other edges
/// have the same arithmetic and independent thresholds as the zero-word path.
/// The caller owns the distinct-body and contacted-body `+0x28 == 0` profile.
pub fn body_contact(
    velocity: MotionVelocity,
    contact_velocity: MotionVelocity,
    raw_edge: u32,
    response_word: u32,
    parameters: BodyContactParameters,
) -> Result<BodyContactResponse, BodyContactError> {
    if response_word != 0 && matches!(raw_edge, 2 | 4) {
        return Err(BodyContactError::UnsupportedResponseWord(response_word));
    }

    let velocity = match raw_edge {
        1 | 3 => MotionVelocity::new(
            fixed_mul(velocity.x, parameters.tangent_scale),
            fixed_mul(velocity.y, parameters.vertical_scale).wrapping_neg(),
        ),
        2 | 4 => MotionVelocity::new(
            fixed_mul(velocity.x, parameters.horizontal_scale).wrapping_neg(),
            fixed_mul(velocity.y, parameters.tangent_scale),
        ),
        _ => velocity,
    };

    let velocity = stop_small_velocity(velocity);
    let contact_velocity = stop_small_velocity(contact_velocity);
    Ok(BodyContactResponse {
        velocity,
        contact_velocity,
    })
}

fn stop_small_velocity(velocity: MotionVelocity) -> MotionVelocity {
    let magnitude = velocity
        .x
        .wrapping_abs()
        .wrapping_add(velocity.y.wrapping_abs());
    if magnitude < STOP_THRESHOLD {
        MotionVelocity { x: 0, y: 0 }
    } else {
        velocity
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::UNIT_CONTACT as IDENTITY;

    const ONE: i32 = 0x1_0000;
    const ZERO: MotionVelocity = MotionVelocity { x: 0, y: 0 };

    #[test]
    fn all_four_edges_select_actor_scales_without_reflecting_contact_velocity() {
        let parameters = BodyContactParameters {
            horizontal_scale: 0x8000,
            vertical_scale: 0x1_8000,
            tangent_scale: 2 * ONE,
        };
        let actor = MotionVelocity::new(3 * ONE, -2 * ONE);
        let contact = MotionVelocity::new(5 * ONE, -7 * ONE);
        for (edge, expected) in [
            (1, MotionVelocity::new(6 * ONE, 3 * ONE)),
            (2, MotionVelocity::new(-0x1_8000, -4 * ONE)),
            (3, MotionVelocity::new(6 * ONE, 3 * ONE)),
            (4, MotionVelocity::new(-0x1_8000, -4 * ONE)),
        ] {
            assert_eq!(
                body_contact(actor, contact, edge, 0, parameters),
                Ok(BodyContactResponse {
                    velocity: expected,
                    contact_velocity: contact,
                })
            );
        }
    }

    #[test]
    fn out_of_range_raw_edges_skip_scaling_but_still_apply_stop_threshold() {
        let actor = MotionVelocity { x: ONE, y: -ONE };
        let parameters = BodyContactParameters {
            horizontal_scale: 0,
            vertical_scale: i32::MIN,
            tangent_scale: 0,
        };
        for edge in [0, 5, u32::MAX, 0x8000_0000] {
            let actual = body_contact(actor, ZERO, edge, 0, parameters).unwrap();
            assert_eq!(actual.velocity, actor);
            assert_eq!(actual.contact_velocity, ZERO);

            let small = MotionVelocity { x: -0x6665, y: 0 };
            assert_eq!(
                body_contact(small, actor, edge, 0, parameters).unwrap(),
                BodyContactResponse {
                    velocity: ZERO,
                    contact_velocity: actor,
                }
            );
        }
    }

    #[test]
    fn stop_threshold_is_strict_signed_manhattan_sum_after_reflection() {
        for (velocity, expected) in [
            (MotionVelocity { x: 0x6665, y: 0 }, ZERO),
            (MotionVelocity { x: -0x6665, y: 0 }, ZERO),
            (MotionVelocity::new(0x4000, -0x2665), ZERO),
            (
                MotionVelocity { x: 0x6666, y: 0 },
                MotionVelocity { x: 0x6666, y: 0 },
            ),
            (
                MotionVelocity { x: -0x6666, y: 0 },
                MotionVelocity { x: -0x6666, y: 0 },
            ),
            (
                MotionVelocity { x: 0x6667, y: 0 },
                MotionVelocity { x: 0x6667, y: 0 },
            ),
            (
                MotionVelocity { x: -0x6667, y: 0 },
                MotionVelocity { x: -0x6667, y: 0 },
            ),
            (
                MotionVelocity::new(0x4000, -0x2666),
                MotionVelocity::new(0x4000, -0x2666),
            ),
        ] {
            let response = body_contact(velocity, velocity, 0, 0, IDENTITY).unwrap();
            assert_eq!(response.velocity, expected);
            assert_eq!(response.contact_velocity, expected);
        }

        let parameters = BodyContactParameters {
            horizontal_scale: 0x8000,
            ..IDENTITY
        };
        let boundary = MotionVelocity { x: 0x6666, y: 0 };
        assert_eq!(
            body_contact(boundary, boundary, 2, 0, parameters).unwrap(),
            BodyContactResponse {
                velocity: ZERO,
                contact_velocity: boundary,
            }
        );
    }

    #[test]
    fn signed_fractional_products_round_down_before_wrapping_negation() {
        let parameters = BodyContactParameters {
            horizontal_scale: 0x8000,
            vertical_scale: 0x8000,
            tangent_scale: ONE,
        };
        for (edge, actor, expected) in [
            (
                1,
                MotionVelocity { x: ONE, y: -1 },
                MotionVelocity { x: ONE, y: 1 },
            ),
            (
                3,
                MotionVelocity { x: ONE, y: 1 },
                MotionVelocity { x: ONE, y: 0 },
            ),
            (
                2,
                MotionVelocity { x: -1, y: ONE },
                MotionVelocity { x: 1, y: ONE },
            ),
            (
                4,
                MotionVelocity { x: 1, y: ONE },
                MotionVelocity { x: 0, y: ONE },
            ),
        ] {
            assert_eq!(
                body_contact(actor, ZERO, edge, 0, parameters)
                    .unwrap()
                    .velocity,
                expected
            );
        }
        let negative_scale = BodyContactParameters {
            horizontal_scale: -0x8000,
            ..IDENTITY
        };
        assert_eq!(
            body_contact(MotionVelocity { x: 1, y: ONE }, ZERO, 2, 0, negative_scale)
                .unwrap()
                .velocity,
            MotionVelocity { x: 1, y: ONE }
        );
    }

    #[test]
    fn products_narrow_to_low_word_and_minimum_negation_wraps() {
        let parameters = BodyContactParameters {
            horizontal_scale: 4 * ONE,
            ..IDENTITY
        };
        assert_eq!(
            body_contact(MotionVelocity::new(i32::MAX, ONE), ZERO, 2, 0, parameters)
                .unwrap()
                .velocity,
            MotionVelocity { x: 4, y: ONE }
        );
        let contact = MotionVelocity { x: i32::MAX, y: 0 };
        assert_eq!(
            body_contact(MotionVelocity::new(i32::MIN, ONE), contact, 2, 0, IDENTITY).unwrap(),
            BodyContactResponse {
                velocity: ZERO,
                contact_velocity: contact,
            }
        );
    }

    #[test]
    fn wrapped_absolute_values_and_overflowed_sums_use_signed_stop_comparison() {
        for actor in [
            MotionVelocity { x: i32::MIN, y: 0 },
            MotionVelocity::new(i32::MIN, i32::MIN),
            MotionVelocity { x: i32::MAX, y: 1 },
            MotionVelocity::new(-0x4000_0000, 0x4000_0000),
        ] {
            let response = body_contact(actor, actor, 0, 0, IDENTITY).unwrap();
            assert_eq!(response.velocity, ZERO);
            assert_eq!(response.contact_velocity, ZERO);
        }
        let maximum = MotionVelocity { x: i32::MAX, y: 0 };
        assert_eq!(
            body_contact(maximum, maximum, 0, 0, IDENTITY).unwrap(),
            BodyContactResponse {
                velocity: maximum,
                contact_velocity: maximum,
            }
        );
    }

    #[test]
    fn actor_and_contact_stop_independently() {
        let moving = MotionVelocity { x: ONE, y: 0 };
        let small = MotionVelocity { x: 1, y: -1 };
        let response = body_contact(moving, small, 2, 0, IDENTITY).unwrap();
        assert_eq!(response.velocity, MotionVelocity { x: -ONE, y: 0 });
        assert_eq!(response.contact_velocity, ZERO);

        let parameters = BodyContactParameters {
            horizontal_scale: 0,
            ..IDENTITY
        };
        assert_eq!(
            body_contact(moving, moving, 2, 0, parameters).unwrap(),
            BodyContactResponse {
                velocity: ZERO,
                contact_velocity: moving,
            }
        );
    }

    #[test]
    fn unsupported_response_words_return_no_output_and_preserve_all_inputs() {
        let actor = MotionVelocity::new(i32::MIN, i32::MAX);
        let contact = MotionVelocity::new(i32::MAX, i32::MIN);
        let parameters = BodyContactParameters {
            horizontal_scale: i32::MIN,
            vertical_scale: i32::MAX,
            tangent_scale: i32::MIN,
        };
        let inputs = (actor, contact, parameters);
        for word in [1, 0x8000_0000, u32::MAX] {
            assert_eq!(
                body_contact(actor, contact, 2, word, parameters),
                Err(BodyContactError::UnsupportedResponseWord(word))
            );
            assert_eq!(inputs, (actor, contact, parameters));
        }
    }

    #[test]
    fn nonzero_response_words_preserve_vertical_edge_and_unknown_edge_contracts() {
        let parameters = BodyContactParameters {
            horizontal_scale: i32::MIN,
            vertical_scale: -0x8000,
            tangent_scale: 0x1_8000,
        };
        for word in [1, 0x100, 0x8000_0000, u32::MAX] {
            for edge in [0, 1, 3, 5, 0x1_0003, u32::MAX] {
                for actor in [
                    MotionVelocity { x: ONE, y: -ONE },
                    MotionVelocity { x: 0x6665, y: 0 },
                    MotionVelocity::new(i32::MIN, i32::MAX),
                ] {
                    let contact = MotionVelocity { x: 0, y: 0x6666 };
                    assert_eq!(
                        body_contact(actor, contact, edge, word, parameters),
                        body_contact(actor, contact, edge, 0, parameters)
                    );
                }
            }
            for edge in [2, 4] {
                assert_eq!(
                    body_contact(ZERO, ZERO, edge, word, parameters),
                    Err(BodyContactError::UnsupportedResponseWord(word))
                );
            }
        }
    }
}
