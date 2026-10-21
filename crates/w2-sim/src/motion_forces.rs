//! Explicit free-body force/contact helper from original `0x450870`.
//!
//! All numeric words and the retained active word come from the caller. This
//! leaf supplies no defaults, world rules, motion response or update schedule.

use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionForceParameters {
    /// Original registry +0x338 word.
    pub vertical: i32,
    /// Original registry +0x33c word.
    pub horizontal: i32,
    /// Original body +0xa8 coefficient.
    pub vertical_scale: i32,
    /// Original body +0xa4 coefficient.
    pub horizontal_scale: i32,
    /// Original body +0xa0 coefficient, applied to both resulting velocities.
    pub velocity_scale: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionForceStep {
    pub velocity: MotionVelocity,
    /// Original body +0x100 word. Early exits retain its complete raw value.
    pub active_word: u32,
    /// Original EAX result: false=0, true=1.
    pub applied: bool,
}

/// Apply the supplied numeric words through the exact bounded query sequence.
///
/// Signed multiplication keeps the low 32 bits of an arithmetic product shift
/// by sixteen. Word additions and one-pixel query coordinates wrap as i32.
/// There are no inferred parameter restrictions or gameplay units.
///
/// A zero scaled vertical word returns unchanged before horizontal work,
/// scaling or queries. At rest, query one pixel along the vertical word's sign;
/// contact returns unchanged. A moving body skips that support query.
///
/// Add the vertical word, then query one pixel right only when the scaled
/// horizontal word is positive, otherwise left, including when it is zero.
/// Add horizontal only on a clear query. Scale both resulting velocity words,
/// set the active word to exactly one and return applied=true.
///
/// At most two callbacks run. An error returns no committed output; the caller
/// retains ownership of any callback side effects. Position, source masks and
/// registry state are not mutated by this helper.
pub fn motion_forces<E>(
    position: GroundPosition,
    velocity: MotionVelocity,
    active_word: u32,
    parameters: MotionForceParameters,
    mut contact: impl FnMut(i32, i32) -> Result<bool, E>,
) -> Result<MotionForceStep, E> {
    let unchanged = MotionForceStep {
        velocity,
        active_word,
        applied: false,
    };
    let vertical = fixed_mul(parameters.vertical, parameters.vertical_scale);
    if vertical == 0 {
        return Ok(unchanged);
    }
    if velocity.x == 0 && velocity.y == 0 {
        let offset = if vertical < 0 { -0x1_0000 } else { 0x1_0000 };
        if contact(position.x, position.y.wrapping_add(offset))? {
            return Ok(unchanged);
        }
    }
    let mut next = MotionVelocity::new(velocity.x, velocity.y.wrapping_add(vertical));
    let horizontal = fixed_mul(parameters.horizontal, parameters.horizontal_scale);
    let offset = if horizontal > 0 { 0x1_0000 } else { -0x1_0000 };
    if !contact(position.x.wrapping_add(offset), position.y)? {
        next.x = next.x.wrapping_add(horizontal);
    }
    next.x = fixed_mul(next.x, parameters.velocity_scale);
    next.y = fixed_mul(next.y, parameters.velocity_scale);
    Ok(MotionForceStep {
        velocity: next,
        active_word: 1,
        applied: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{MaskLayout, MonoMask};
    use core::convert::Infallible;

    const ONE: i32 = 0x1_0000;
    const POSITION: GroundPosition = GroundPosition::new(3 * ONE + 0x8000, 4 * ONE + 0xffff);

    fn parameters(vertical: i32, horizontal: i32) -> MotionForceParameters {
        MotionForceParameters {
            vertical,
            horizontal,
            vertical_scale: ONE,
            horizontal_scale: ONE,
            velocity_scale: ONE,
        }
    }

    struct Observed {
        step: MotionForceStep,
        calls: [[i32; 2]; 2],
        count: usize,
    }

    fn run(
        position: GroundPosition,
        velocity: MotionVelocity,
        active_word: u32,
        words: MotionForceParameters,
        answers: &[bool],
    ) -> Observed {
        let mut calls = [[0; 2]; 2];
        let mut count = 0;
        let step = motion_forces(position, velocity, active_word, words, |x, y| {
            calls[count] = [x, y];
            let hit = answers[count];
            count += 1;
            Ok::<_, Infallible>(hit)
        })
        .unwrap();
        assert_eq!(count, answers.len());
        Observed { step, calls, count }
    }

    #[test]
    fn zero_vertical_product_retains_raw_flag_and_bypasses_horizontal_scaling_and_queries() {
        let velocity = MotionVelocity::new(-ONE, 2 * ONE);
        for (vertical, scale) in [(0, ONE), (ONE, 0), (1, 1)] {
            for active_word in [0, 0xfeed_cafe] {
                let words = MotionForceParameters {
                    vertical,
                    vertical_scale: scale,
                    horizontal: i32::MAX,
                    horizontal_scale: ONE,
                    velocity_scale: 0,
                };
                let result = motion_forces(POSITION, velocity, active_word, words, |_, _| {
                    panic!("zero vertical product must not query")
                });
                assert_eq!(
                    result,
                    Ok::<_, Infallible>(MotionForceStep {
                        velocity,
                        active_word,
                        applied: false
                    })
                );
            }
        }
    }

    #[test]
    fn at_rest_support_in_either_vertical_direction_returns_unchanged() {
        let velocity = MotionVelocity { x: 0, y: 0 };
        for vertical in [-ONE, ONE] {
            let mut words = parameters(vertical, 7 * ONE);
            words.velocity_scale = 0;
            let actual = run(POSITION, velocity, 0x8000_0001, words, &[true]);
            assert_eq!(actual.count, 1);
            assert_eq!(actual.calls[0], [POSITION.x, POSITION.y + vertical]);
            assert_eq!(
                actual.step,
                MotionForceStep {
                    velocity,
                    active_word: 0x8000_0001,
                    applied: false
                }
            );
        }
    }

    #[test]
    fn clear_rest_queries_vertical_before_horizontal_including_zero_horizontal_left() {
        for horizontal in [-2 * ONE, 0, 2 * ONE] {
            let actual = run(
                POSITION,
                MotionVelocity { x: 0, y: 0 },
                9,
                parameters(ONE, horizontal),
                &[false, false],
            );
            let query_delta = if horizontal > 0 { ONE } else { -ONE };
            assert_eq!(
                actual.calls,
                [
                    [POSITION.x, POSITION.y + ONE],
                    [POSITION.x + query_delta, POSITION.y]
                ]
            );
            assert_eq!(
                actual.step,
                MotionForceStep {
                    velocity: MotionVelocity::new(horizontal, ONE),
                    active_word: 1,
                    applied: true
                }
            );
        }
    }

    #[test]
    fn any_existing_velocity_skips_support_and_queries_only_horizontal() {
        for velocity in [
            MotionVelocity { x: 1, y: 0 },
            MotionVelocity { x: 0, y: -1 },
        ] {
            let actual = run(
                POSITION,
                velocity,
                u32::MAX,
                parameters(-ONE, ONE),
                &[false],
            );
            assert_eq!(actual.count, 1);
            assert_eq!(actual.calls[0], [POSITION.x + ONE, POSITION.y]);
            assert_eq!(
                actual.step,
                MotionForceStep {
                    velocity: MotionVelocity::new(velocity.x + ONE, velocity.y - ONE),
                    active_word: 1,
                    applied: true,
                }
            );
        }
    }

    #[test]
    fn blocked_horizontal_retains_its_old_velocity_then_scales_both_words() {
        let mut words = parameters(ONE, 4 * ONE);
        words.velocity_scale = 0x8000;
        let actual = run(
            POSITION,
            MotionVelocity::new(2 * ONE, 3 * ONE),
            0,
            words,
            &[true],
        );
        assert_eq!(
            actual.step,
            MotionForceStep {
                velocity: MotionVelocity { x: ONE, y: 2 * ONE },
                active_word: 1,
                applied: true
            }
        );
        assert_eq!(actual.calls[0], [POSITION.x + ONE, POSITION.y]);
    }

    #[test]
    fn signed_coefficients_and_subpixel_products_preserve_arithmetic_rounding() {
        let words = MotionForceParameters {
            vertical: ONE,
            vertical_scale: -ONE,
            horizontal: ONE,
            horizontal_scale: -0x8000,
            velocity_scale: -ONE,
        };
        let actual = run(
            POSITION,
            MotionVelocity { x: ONE, y: ONE },
            0,
            words,
            &[false],
        );
        assert_eq!(actual.step.velocity, MotionVelocity { x: -0x8000, y: 0 });
        assert_eq!(actual.calls[0], [POSITION.x - ONE, POSITION.y]);
        let mut words = parameters(1, 0);
        words.velocity_scale = 0x8000;
        let rounded = run(POSITION, MotionVelocity { x: -1, y: 0 }, 19, words, &[true]);
        assert_eq!(
            rounded.step,
            MotionForceStep {
                velocity: MotionVelocity { x: -1, y: 0 },
                active_word: 1,
                applied: true
            }
        );
    }

    #[test]
    fn velocity_additions_and_multiply_narrowing_preserve_full_wrapping_words() {
        let added = run(
            POSITION,
            MotionVelocity::new(i32::MAX, i32::MAX),
            0,
            parameters(1, 1),
            &[false],
        );
        assert_eq!(added.step.velocity, MotionVelocity::new(i32::MIN, i32::MIN));
        let mut words = parameters(1, 0);
        words.velocity_scale = -ONE;
        let narrowed = run(
            POSITION,
            MotionVelocity { x: i32::MIN, y: 0 },
            0,
            words,
            &[false],
        );
        assert_eq!(
            narrowed.step.velocity,
            MotionVelocity { x: i32::MIN, y: -1 }
        );
        let mut words = parameters(i32::MIN, 0);
        words.vertical_scale = -ONE;
        let vertical_narrowed = run(
            POSITION,
            MotionVelocity { x: 0, y: 0 },
            0,
            words,
            &[false, false],
        );
        assert_eq!(vertical_narrowed.calls[0], [POSITION.x, POSITION.y - ONE]);
        assert_eq!(vertical_narrowed.step.velocity.y, i32::MIN);
    }

    #[test]
    fn full_query_coordinates_wrap_at_signed_edges_without_changing_fractional_bits() {
        let position = GroundPosition::new(i32::MIN + 0x1234, i32::MAX - 0x1234);
        let actual = run(
            position,
            MotionVelocity { x: 0, y: 0 },
            7,
            parameters(ONE, -ONE),
            &[false, false],
        );
        assert_eq!(
            actual.calls,
            [
                [position.x, position.y.wrapping_add(ONE)],
                [position.x.wrapping_sub(ONE), position.y]
            ]
        );
        assert_eq!(actual.calls[0][1] & 0xffff, position.y & 0xffff);
        assert_eq!(actual.calls[1][0] & 0xffff, position.x & 0xffff);
        let negative = run(
            GroundPosition::new(i32::MAX, i32::MIN),
            MotionVelocity { x: 0, y: 0 },
            0,
            parameters(-ONE, ONE),
            &[false, false],
        );
        assert_eq!(
            negative.calls,
            [
                [i32::MAX, i32::MIN.wrapping_sub(ONE)],
                [i32::MAX.wrapping_add(ONE), i32::MIN]
            ]
        );
    }

    #[test]
    fn contact_errors_produce_no_commit_and_keep_visible_callback_order() {
        let velocity = MotionVelocity { x: 0, y: 0 };
        let words = parameters(ONE, ONE);
        let first = motion_forces(POSITION, velocity, 17, words, |_, _| Err("support failure"));
        assert_eq!(first, Err("support failure"));
        let mut calls = [[0; 2]; 2];
        let mut count = 0;
        let second = motion_forces(POSITION, velocity, 17, words, |x, y| {
            calls[count] = [x, y];
            count += 1;
            if count == 1 {
                Ok(false)
            } else {
                Err("horizontal failure")
            }
        });
        assert_eq!(second, Err("horizontal failure"));
        assert_eq!(
            calls,
            [
                [POSITION.x, POSITION.y + ONE],
                [POSITION.x + ONE, POSITION.y]
            ]
        );
        assert_eq!(velocity, MotionVelocity { x: 0, y: 0 });
    }

    #[test]
    fn borrowed_support_mask_retains_every_byte_and_raw_active_flag() {
        let layout = MaskLayout::aligned(8, 4).unwrap();
        let rows = [0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0xa5, 0, 0, 0];
        let original = rows;
        let mask = MonoMask::new(layout, &rows).unwrap();
        let velocity = MotionVelocity { x: 0, y: 0 };
        let result = motion_forces(
            GroundPosition { x: 2 * ONE, y: ONE },
            velocity,
            0xfeed_cafe,
            parameters(ONE, ONE),
            |x, y| Ok::<_, Infallible>(mask.get(x >> 16, y >> 16) != 0),
        )
        .unwrap();
        assert_eq!(
            result,
            MotionForceStep {
                velocity,
                active_word: 0xfeed_cafe,
                applied: false
            }
        );
        assert_eq!(rows, original);
    }
}
