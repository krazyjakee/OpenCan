//! Scoped ordinary-body update tail from original `0x450d49..=0x450de8`.
//!
//! This profile uses the signed clamp at `0x42c6b0` and the exact five-word
//! predicate at `0x40a8c0`. Callers retain actor identity, contact exclusions,
//! registry ownership and query providers. Other virtual predicate profiles
//! are outside this API; no landing response or update schedule is supplied.

use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

const VELOCITY_LIMIT: i32 = 0x20_0000;
const ONE: i32 = 0x1_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionTailStep {
    /// Original body +0xcc/+0xd0, retained without a position commit.
    pub position: GroundPosition,
    /// Original body +0xd8/+0xdc, independently clamped X then Y.
    pub velocity: MotionVelocity,
    /// Complete original body +0xf8 word; only tested for nonzero here.
    pub delta_f8: u32,
    /// Complete original body +0xfc word; only tested for nonzero here.
    pub delta_fc: u32,
    /// Original body +0x100 word; a support hit writes exactly zero.
    pub active_word: u32,
    /// Original body +0xf4 word; a false predicate writes exactly one.
    pub sleep_word: u32,
    /// Original body +0x128 query word, forwarded unchanged to the provider.
    pub query_word_128: u32,
    /// Original body +0x7c mask word, forwarded unchanged to the provider.
    pub mask_word_7c: u32,
}

/// Clamp velocity and complete the exact supported support/predicate sequence.
///
/// Clamp signed X and then signed Y to -0x200000..=0x200000. Only when both
/// resulting words are zero, query once at the retained X and wrapping Y+65536,
/// supplying query_word_128 and mask_word_7c in that order. A hit clears the
/// full active word to zero; a clear query retains it. A zero mask still reaches
/// the provider, whose own query policy belongs to the caller.
///
/// Then the selected predicate is true iff any clamped velocity component,
/// delta_f8, delta_fc or resulting active_word is nonzero. A false predicate
/// sets sleep_word to one; a true predicate retains its complete supplied value,
/// including an existing one. Angular +0xe0/+0xd4 are not predicate inputs.
/// Position, delta and query metadata are retained in the returned snapshot.
///
/// A callback error returns no committed output. Provider side effects remain
/// the caller's responsibility. There is at most one callback and no allocation,
/// inferred mask selection, default force, host input or wake-state policy.
pub fn motion_tail<E>(
    mut step: MotionTailStep,
    mut support: impl FnMut(GroundPosition, u32, u32) -> Result<bool, E>,
) -> Result<MotionTailStep, E> {
    step.velocity.x = step.velocity.x.clamp(-VELOCITY_LIMIT, VELOCITY_LIMIT);
    step.velocity.y = step.velocity.y.clamp(-VELOCITY_LIMIT, VELOCITY_LIMIT);
    if step.velocity.x == 0 && step.velocity.y == 0 {
        let query = GroundPosition::new(step.position.x, step.position.y.wrapping_add(ONE));
        if support(query, step.query_word_128, step.mask_word_7c)? {
            step.active_word = 0;
        }
    }
    if step.velocity.x == 0
        && step.velocity.y == 0
        && step.delta_f8 == 0
        && step.delta_fc == 0
        && step.active_word == 0
    {
        step.sleep_word = 1;
    }
    Ok(step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::convert::Infallible;

    fn step(velocity: MotionVelocity) -> MotionTailStep {
        MotionTailStep {
            position: GroundPosition::new(-0x1_2345, 0x2_3456),
            velocity,
            delta_f8: 0,
            delta_fc: 0,
            active_word: 0x8000_0001,
            sleep_word: 0xfeed_cafe,
            query_word_128: 0xdead_beef,
            mask_word_7c: 0xffff_ffff,
        }
    }

    #[test]
    fn clamp_bounds_are_signed_inclusive_and_independent_for_both_axes() {
        for (word, clamped) in [
            (i32::MIN, -VELOCITY_LIMIT),
            (-VELOCITY_LIMIT - 1, -VELOCITY_LIMIT),
            (-VELOCITY_LIMIT, -VELOCITY_LIMIT),
            (-1, -1),
            (0, 0),
            (1, 1),
            (VELOCITY_LIMIT, VELOCITY_LIMIT),
            (VELOCITY_LIMIT + 1, VELOCITY_LIMIT),
            (i32::MAX, VELOCITY_LIMIT),
        ] {
            for (velocity, expected_velocity) in [
                (
                    MotionVelocity { x: word, y: 1 },
                    MotionVelocity { x: clamped, y: 1 },
                ),
                (
                    MotionVelocity { x: -1, y: word },
                    MotionVelocity { x: -1, y: clamped },
                ),
            ] {
                let supplied = step(velocity);
                let result = motion_tail(supplied, |_, _, _| {
                    panic!("nonzero clamped velocity must skip support")
                });
                assert_eq!(
                    result,
                    Ok::<_, Infallible>(MotionTailStep {
                        velocity: expected_velocity,
                        ..supplied
                    })
                );
            }
        }
    }

    #[test]
    fn any_nonzero_component_skips_support_and_retains_full_active_and_sleep_words() {
        for velocity in [
            MotionVelocity { x: 1, y: 0 },
            MotionVelocity { x: 0, y: -1 },
            MotionVelocity::new(i32::MIN, i32::MAX),
        ] {
            for sleep_word in [0, 1, 0x8000_0000, u32::MAX] {
                let supplied = MotionTailStep {
                    active_word: 0,
                    sleep_word,
                    ..step(velocity)
                };
                let actual = motion_tail(supplied, |_, _, _| {
                    panic!("moving tail must not ask for support")
                })
                .unwrap_or_else(|error: Infallible| match error {});
                assert_eq!(actual.active_word, 0);
                assert_eq!(actual.sleep_word, sleep_word);
                assert_eq!(actual.position, supplied.position);
                assert_eq!(actual.query_word_128, supplied.query_word_128);
                assert_eq!(actual.mask_word_7c, supplied.mask_word_7c);
            }
        }
    }

    #[test]
    fn zero_velocity_queries_once_with_wrapping_y_and_unchanged_metadata_in_order() {
        for position in [
            GroundPosition { x: 0, y: 0 },
            GroundPosition::new(i32::MIN + 0x1234, i32::MAX - 0x1234),
            GroundPosition::new(i32::MAX, i32::MIN),
        ] {
            for (query_word_128, mask_word_7c) in [(0, 0), (u32::MAX, 0x8000_0001)] {
                let supplied = MotionTailStep {
                    position,
                    query_word_128,
                    mask_word_7c,
                    ..step(MotionVelocity { x: 0, y: 0 })
                };
                let mut observed = None;
                let actual = motion_tail(supplied, |query, query_word, mask| {
                    assert!(observed.is_none());
                    observed = Some((query, query_word, mask));
                    Ok::<_, Infallible>(false)
                })
                .unwrap();
                assert_eq!(
                    observed,
                    Some((
                        GroundPosition::new(position.x, position.y.wrapping_add(ONE)),
                        query_word_128,
                        mask_word_7c,
                    ))
                );
                assert_eq!(actual, supplied);
            }
        }
    }

    #[test]
    fn support_hit_clears_active_before_the_five_word_predicate() {
        for active_word in [0, 1, 0x8000_0000, u32::MAX] {
            let supplied = MotionTailStep {
                active_word,
                ..step(MotionVelocity { x: 0, y: 0 })
            };
            let hit = motion_tail(supplied, |_, _, _| Ok::<_, Infallible>(true)).unwrap();
            assert_eq!(
                hit,
                MotionTailStep {
                    active_word: 0,
                    sleep_word: 1,
                    ..supplied
                }
            );
            let clear = motion_tail(supplied, |_, _, _| Ok::<_, Infallible>(false)).unwrap();
            assert_eq!(clear.active_word, active_word);
            assert_eq!(
                clear.sleep_word,
                if active_word == 0 {
                    1
                } else {
                    supplied.sleep_word
                }
            );
        }
    }

    #[test]
    fn either_delta_word_prevents_sleep_even_after_active_is_cleared() {
        for word in [1, 0x8000_0000, u32::MAX] {
            for (delta_f8, delta_fc) in [(word, 0), (0, word), (word, word)] {
                let supplied = MotionTailStep {
                    delta_f8,
                    delta_fc,
                    ..step(MotionVelocity { x: 0, y: 0 })
                };
                let mut queries = 0;
                let actual = motion_tail(supplied, |_, _, _| {
                    queries += 1;
                    Ok::<_, Infallible>(true)
                })
                .unwrap();
                assert_eq!(queries, 1);
                assert_eq!(
                    actual,
                    MotionTailStep {
                        active_word: 0,
                        ..supplied
                    }
                );
            }
        }
    }

    #[test]
    fn false_predicate_writes_one_and_true_predicate_never_clears_retained_sleep() {
        for sleep_word in [0, 1, 0x8000_0001, u32::MAX] {
            let supplied = MotionTailStep {
                active_word: 0,
                sleep_word,
                ..step(MotionVelocity { x: 0, y: 0 })
            };
            let asleep = motion_tail(supplied, |_, _, _| Ok::<_, Infallible>(false)).unwrap();
            assert_eq!(asleep.sleep_word, 1);
            let active = MotionTailStep {
                active_word: 1,
                ..supplied
            };
            let retained = motion_tail(active, |_, _, _| Ok::<_, Infallible>(false)).unwrap();
            assert_eq!(retained.sleep_word, sleep_word);
        }
    }

    #[test]
    fn retained_angular_words_do_not_participate_in_the_selected_predicate() {
        use crate::angular_motion::{AngularMotionInput, angular_motion_words};

        let angular = angular_motion_words(AngularMotionInput {
            velocity: MotionVelocity { x: 1, y: 6 },
            coefficient_98: 1,
            previous_e0: 0,
            previous_d4: 0x1234_0000,
        })
        .unwrap();
        assert_ne!(angular.word_e0, 0);
        assert_ne!(angular.word_d4, 0);
        // These independently supplied angular words are deliberately absent
        // from this five-word profile; no enclosing response order is inferred.
        let supplied = MotionTailStep {
            active_word: 0,
            ..step(MotionVelocity { x: 0, y: 0 })
        };
        let actual = motion_tail(supplied, |_, _, _| Ok::<_, Infallible>(false)).unwrap();
        assert_eq!(actual.sleep_word, 1);
    }

    #[test]
    fn provider_error_returns_no_output_and_retains_input_and_observed_call() {
        let supplied = step(MotionVelocity { x: 0, y: 0 });
        let original = supplied;
        let mut calls = 0;
        let result = motion_tail(supplied, |query, query_word, mask| {
            calls += 1;
            assert_eq!(
                query,
                GroundPosition::new(supplied.position.x, supplied.position.y.wrapping_add(ONE))
            );
            assert_eq!(
                (query_word, mask),
                (supplied.query_word_128, supplied.mask_word_7c)
            );
            Err("support provider failed")
        });
        assert_eq!(result, Err("support provider failed"));
        assert_eq!(calls, 1);
        assert_eq!(supplied, original);
    }
}
