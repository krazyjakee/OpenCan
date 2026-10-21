//! Ordered position-service branch of original414090, within base414200.
//! This is not the enclosing worm ceiling/landing response.

use super::{BodyContactError, BodyContactParameters, body_contact, stop_small_velocity};
use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use core::fmt;

const ONE: i32 = 0x10000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyPositionWords {
    pub position: GroundPosition,
    pub wake_f4: u32,
    pub velocity: MotionVelocity,
    pub contact_velocity: MotionVelocity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyPositionError<E> {
    Position(E),
    Base(BodyContactError),
}
impl<E: fmt::Display> fmt::Display for BodyPositionError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Position(error) => write!(f, "body position service: {error}"),
            Self::Base(error) => error.fmt(f),
        }
    }
}
impl<E: core::error::Error + 'static> core::error::Error for BodyPositionError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Position(error) => Some(error),
            Self::Base(error) => Some(error),
        }
    }
}

/// Complete nonzero response88 on full raw edges2/4 through at most two requests.
/// Other profiles delegate the existing arithmetic and never request a position.
/// The service only answers acceptance; this owner commits an accepted pose and
/// clears F4. It must not separately mutate these supplied scalar words.
/// A callback error returns no output, while external request observations remain.
/// Current initial signed VX selects the diagonal sign independently of the edge.
pub fn body_contact_position<E>(
    words: BodyPositionWords,
    raw_edge: u32,
    response_word: u32,
    parameters: BodyContactParameters,
    mut accept: impl FnMut(&BodyPositionWords, GroundPosition) -> Result<bool, E>,
) -> Result<BodyPositionWords, BodyPositionError<E>> {
    if response_word == 0 || !matches!(raw_edge, 2 | 4) {
        let response = body_contact(
            words.velocity,
            words.contact_velocity,
            raw_edge,
            response_word,
            parameters,
        )
        .map_err(BodyPositionError::Base)?;
        return Ok(BodyPositionWords {
            velocity: response.velocity,
            contact_velocity: response.contact_velocity,
            ..words
        });
    }
    let mut next = words;
    let direction = if next.velocity.x >= 0 { ONE } else { -ONE };
    let first = GroundPosition::new(
        next.position.x.wrapping_add(direction),
        next.position.y.wrapping_sub(ONE),
    );
    let accepted = if accept(&next, first).map_err(BodyPositionError::Position)? {
        Some(first)
    } else {
        let second = GroundPosition::new(
            next.position.x.wrapping_add(direction),
            next.position.y.wrapping_add(ONE),
        );
        if accept(&next, second).map_err(BodyPositionError::Position)? {
            Some(second)
        } else {
            None
        }
    };
    if let Some(position) = accepted {
        next.position = position;
        next.wake_f4 = 0;
        let coefficient = parameters.tangent_scale.wrapping_mul(30) / 32;
        next.velocity.x = fixed_mul(next.velocity.x, coefficient);
    } else {
        next.velocity.x = fixed_mul(next.velocity.x, parameters.horizontal_scale).wrapping_neg();
        next.velocity.y = fixed_mul(next.velocity.y, parameters.tangent_scale);
    }
    next.velocity = stop_small_velocity(next.velocity);
    next.contact_velocity = stop_small_velocity(next.contact_velocity);
    Ok(next)
}

#[cfg(test)]
mod terrain_tests;

#[cfg(test)]
mod tests {
    use super::*;
    const PARAMETERS: BodyContactParameters = BodyContactParameters {
        horizontal_scale: 0x8000,
        vertical_scale: 0x10000,
        tangent_scale: 0x10000,
    };
    fn words() -> BodyPositionWords {
        BodyPositionWords {
            position: GroundPosition::new(2 * ONE, 3 * ONE),
            wake_f4: 0x89abcdef,
            velocity: MotionVelocity { x: 2 * ONE, y: ONE },
            contact_velocity: MotionVelocity { x: 4 * ONE, y: 0 },
        }
    }
    #[test]
    fn first_second_and_both_rejected_requests_commit_only_the_exact_accepted_pose() {
        for edge in [2, 4] {
            for (answers, expected_calls, accepted) in [
                ([true, true], 1, Some(GroundPosition::new(3 * ONE, 2 * ONE))),
                (
                    [false, true],
                    2,
                    Some(GroundPosition::new(3 * ONE, 4 * ONE)),
                ),
                ([false, false], 2, None),
            ] {
                let input = words();
                let mut calls = [None; 2];
                let mut count = 0;
                let result = body_contact_position(
                    input,
                    edge,
                    u32::MAX,
                    PARAMETERS,
                    |snapshot, position| {
                        calls[count] = Some((*snapshot, position));
                        let answer = answers[count];
                        count += 1;
                        Ok::<_, &'static str>(answer)
                    },
                )
                .unwrap();
                assert_eq!(count, expected_calls);
                assert_eq!(
                    calls[0],
                    Some((input, GroundPosition::new(3 * ONE, 2 * ONE)))
                );
                if count == 2 {
                    assert_eq!(
                        calls[1],
                        Some((input, GroundPosition::new(3 * ONE, 4 * ONE)))
                    );
                }
                assert_eq!(result.position, accepted.unwrap_or(input.position));
                assert_eq!(
                    result.wake_f4,
                    if accepted.is_some() { 0 } else { input.wake_f4 }
                );
                assert_eq!(
                    result.velocity,
                    if accepted.is_some() {
                        MotionVelocity { x: 0x1e000, y: ONE }
                    } else {
                        MotionVelocity { x: -ONE, y: ONE }
                    }
                );
                assert_eq!(result.contact_velocity, input.contact_velocity);
                assert_eq!(input, words());
            }
        }
    }
    #[test]
    fn current_velocity_sign_not_edge_selects_diagonal_and_coordinate_arithmetic_wraps() {
        for edge in [2, 4] {
            for vx in [i32::MIN, -1, 0, 1, i32::MAX] {
                let input = BodyPositionWords {
                    position: GroundPosition::new(i32::MAX, i32::MIN),
                    velocity: MotionVelocity { x: vx, y: 2 * ONE },
                    ..words()
                };
                let mut request = None;
                let result =
                    body_contact_position(input, edge, 1, PARAMETERS, |snapshot, position| {
                        assert_eq!(*snapshot, input);
                        request = Some(position);
                        Ok::<_, &'static str>(true)
                    })
                    .unwrap();
                let expected = GroundPosition {
                    x: i32::MAX.wrapping_add(if vx >= 0 { ONE } else { -ONE }),
                    y: i32::MIN.wrapping_sub(ONE),
                };
                assert_eq!(request, Some(expected));
                assert_eq!(result.position, expected);
                assert_eq!(result.wake_f4, 0);
            }
        }
    }
    #[test]
    fn accepted_coefficient_uses_wrapping_thirty_product_and_signed_truncation_before_multiply() {
        for (raw, expected) in [
            (1, 0),
            (-1, 0),
            (-2, -1),
            (-3, -2),
            (i32::MAX, 0),
            (i32::MIN, 0),
            (0x40000000, -67108864),
            (0x40000001, -67108863),
        ] {
            let input = BodyPositionWords {
                velocity: MotionVelocity { x: ONE, y: 2 * ONE },
                ..words()
            };
            let parameters = BodyContactParameters {
                tangent_scale: raw,
                ..PARAMETERS
            };
            let result =
                body_contact_position(input, 2, 1, parameters, |_, _| Ok::<_, &'static str>(true))
                    .unwrap();
            assert_eq!(result.velocity.x, expected);
            assert_eq!(result.velocity.y, 2 * ONE);
        }
    }
    #[test]
    fn actor_then_contact_thresholds_are_independent_strict_and_use_wrapping_signed_magnitude() {
        for (actor_y, contact, expected_actor, expected_contact) in [
            (
                0x6665,
                MotionVelocity { x: 0x6666, y: 0 },
                MotionVelocity { x: 0, y: 0 },
                MotionVelocity { x: 0x6666, y: 0 },
            ),
            (
                0x6666,
                MotionVelocity { x: 0x6665, y: 0 },
                MotionVelocity { x: 0, y: 0x6666 },
                MotionVelocity { x: 0, y: 0 },
            ),
            (
                i32::MIN,
                MotionVelocity { x: i32::MIN, y: 0 },
                MotionVelocity { x: 0, y: 0 },
                MotionVelocity { x: 0, y: 0 },
            ),
            (
                0x6666,
                MotionVelocity::new(i32::MAX, i32::MAX),
                MotionVelocity { x: 0, y: 0x6666 },
                MotionVelocity { x: 0, y: 0 },
            ),
        ] {
            let input = BodyPositionWords {
                velocity: MotionVelocity { x: 0, y: actor_y },
                contact_velocity: contact,
                ..words()
            };
            let result =
                body_contact_position(input, 4, 1, PARAMETERS, |_, _| Ok::<_, &'static str>(true))
                    .unwrap();
            assert_eq!(result.velocity, expected_actor);
            assert_eq!(result.contact_velocity, expected_contact);
        }
    }
    #[test]
    fn early_late_errors_keep_input_and_delegated_profiles_never_call_position_service() {
        for failure in [0, 1] {
            let input = words();
            let mut calls = [None; 2];
            let mut count = 0;
            let result = body_contact_position(input, 2, 1, PARAMETERS, |snapshot, position| {
                calls[count] = Some((*snapshot, position));
                let index = count;
                count += 1;
                if index == failure {
                    Err("position")
                } else {
                    Ok(false)
                }
            });
            assert_eq!(result, Err(BodyPositionError::Position("position")));
            assert_eq!(count, failure + 1);
            assert_eq!(calls[0].unwrap().0, input);
            if failure == 1 {
                assert_eq!(calls[1].unwrap().0, input);
            }
            assert_eq!(input, words());
        }
        let input = BodyPositionWords {
            velocity: MotionVelocity { x: ONE, y: 2 * ONE },
            ..words()
        };
        let parameters = BodyContactParameters {
            tangent_scale: 0x8000,
            ..PARAMETERS
        };
        for (edge, response, velocity) in [
            (2, 0, MotionVelocity { x: -0x8000, y: ONE }),
            (1, 1, MotionVelocity::new(0x8000, -2 * ONE)),
            (3, u32::MAX, MotionVelocity::new(0x8000, -2 * ONE)),
            (0x10002, 1, input.velocity),
        ] {
            let result = body_contact_position(
                input,
                edge,
                response,
                parameters,
                |_, _| -> Result<bool, &'static str> {
                    panic!("delegation must not request position")
                },
            )
            .unwrap();
            assert_eq!(result.position, input.position);
            assert_eq!(result.wake_f4, input.wake_f4);
            assert_eq!(result.velocity, velocity);
            assert_eq!(result.contact_velocity, input.contact_velocity);
        }
    }
}
