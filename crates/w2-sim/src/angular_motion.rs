//! Explicit ordinary-body angular words from original `0x450cb9..=0x450d48`.
//!
//! Callers supply velocity after their chosen contact response. This fragment
//! precedes the original velocity clamp; it supplies no defaults, wake state,
//! contact behavior, position, entity identity or update cadence.

use crate::fixed_word::{FixedDivError, checked_fixed_div, fixed_mul};
use crate::motion_step::MotionVelocity;

const ANGULAR_MULTIPLIER: i32 = 0x6487e;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AngularMotionInput {
    /// Supplied post-response body +0xd8/+0xdc words, before any later clamp.
    pub velocity: MotionVelocity,
    /// Original body +0x98 word, with no inferred default or allowed range.
    pub coefficient_98: i32,
    /// Retained body +0xe0 word, preserved only when coefficient_98 is zero.
    pub previous_e0: i32,
    /// Retained body +0xd4 word, updated with wrapping addition when enabled.
    pub previous_d4: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AngularMotionWords {
    pub word_e0: i32,
    pub word_d4: i32,
}

/// Compute the exact two angular words of the ordinary-body numeric fragment.
///
/// A zero coefficient retains both words without division. Otherwise compute
/// wrapping_abs(vy)/3 using signed division toward zero. Compare that signed
/// result with wrapping_abs(vx): only a strictly smaller X magnitude selects
/// the Y-derived numerator. INT_MIN remains negative after wrapping_abs.
///
/// The denominator is fixed_mul(coefficient_98, 0x6487e), retaining its narrowed
/// signed word. Divide the selected numerator by that denominator in 16.16;
/// negate the quotient with wrapping only for a selected Y numerator and
/// negative vx. Write the resulting +0xe0 and wrapping-add it to +0xd4 without
/// masking either word. Supplied velocity is never normalized or clamped here.
///
/// The portable divide boundary reports a zero divisor or signed quotient
/// overflow instead of trapping. Errors return no committed output. This does
/// not prescribe the original engine's divide-fault handling.
pub fn angular_motion_words(
    input: AngularMotionInput,
) -> Result<AngularMotionWords, FixedDivError> {
    if input.coefficient_98 == 0 {
        return Ok(AngularMotionWords {
            word_e0: input.previous_e0,
            word_d4: input.previous_d4,
        });
    }
    let vertical = input.velocity.y.wrapping_abs() / 3;
    let steep = input.velocity.x.wrapping_abs() < vertical;
    let numerator = if steep { vertical } else { input.velocity.x };
    let denominator = fixed_mul(input.coefficient_98, ANGULAR_MULTIPLIER);
    let quotient = checked_fixed_div(numerator, denominator)?;
    let word_e0 = if steep && input.velocity.x < 0 {
        quotient.wrapping_neg()
    } else {
        quotient
    };
    Ok(AngularMotionWords {
        word_e0,
        word_d4: input.previous_d4.wrapping_add(word_e0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(x: i32, y: i32, coefficient_98: i32) -> AngularMotionInput {
        AngularMotionInput {
            velocity: MotionVelocity { x, y },
            coefficient_98,
            previous_e0: 0x1234_5678,
            previous_d4: 0,
        }
    }

    #[test]
    fn zero_coefficient_retains_both_full_words_before_velocity_arithmetic() {
        for velocity in [
            MotionVelocity { x: 0, y: 0 },
            MotionVelocity::new(i32::MIN, i32::MIN),
            MotionVelocity::new(i32::MAX, i32::MAX),
        ] {
            let supplied = AngularMotionInput {
                velocity,
                coefficient_98: 0,
                previous_e0: i32::MIN,
                previous_d4: i32::MAX,
            };
            assert_eq!(
                angular_motion_words(supplied),
                Ok(AngularMotionWords {
                    word_e0: i32::MIN,
                    word_d4: i32::MAX
                })
            );
        }
    }

    #[test]
    fn x_dominant_numerator_is_raw_signed_x_not_the_denominator() {
        for (x, expected) in [(1, 10922), (-1, -10922), (3, 32768), (-3, -32768)] {
            assert_eq!(
                angular_motion_words(input(x, 0, 1)),
                Ok(AngularMotionWords {
                    word_e0: expected,
                    word_d4: expected
                })
            );
        }
    }

    #[test]
    fn steep_numerator_uses_truncated_absolute_y_and_sign_of_x() {
        for y in [-6, 6, -8, 8] {
            for (x, expected) in [(0, 21845), (1, 21845), (-1, -21845)] {
                assert_eq!(
                    angular_motion_words(input(x, y, 1)).unwrap().word_e0,
                    expected
                );
            }
        }
        // At abs(x)==abs(y)/3 the strict comparison selects the X path.
        for y in [-3, 3, -5, 5] {
            for (x, expected) in [(1, 10922), (-1, -10922)] {
                assert_eq!(
                    angular_motion_words(input(x, y, 1)).unwrap().word_e0,
                    expected
                );
            }
        }
    }

    #[test]
    fn negative_coefficient_keeps_signed_division_and_steep_negation_order() {
        // fixed_mul(-1, 0x6487e) floors to -7, rather than -6.
        for (x, y, expected) in [
            (1, 0, -9362),
            (-1, 0, 9362),
            (1, 6, -18724),
            (-1, 6, 18724),
            (0, -6, -18724),
        ] {
            assert_eq!(
                angular_motion_words(input(x, y, -1)).unwrap().word_e0,
                expected
            );
        }
        for (coefficient, expected) in [(0x8000, 2), (-0x8000, -2)] {
            assert_eq!(
                angular_motion_words(input(7, 0, coefficient))
                    .unwrap()
                    .word_e0,
                expected
            );
        }
    }

    #[test]
    fn signed_wrapping_absolute_values_keep_int_min_branch_behavior() {
        // wrapping_abs(INT_MIN) is negative and selects the steep zero numerator.
        assert_eq!(
            angular_motion_words(input(i32::MIN, 0, 1)).unwrap().word_e0,
            0
        );
        // The negative wrapped Y magnitude divided by three keeps the X path.
        assert_eq!(
            angular_motion_words(input(1, i32::MIN, 1)).unwrap().word_e0,
            10922
        );
        assert_eq!(
            angular_motion_words(input(0, i32::MIN, 1)).unwrap().word_e0,
            0
        );
        // Both wrapped magnitudes select the negative Y numerator; dividing it
        // over the small denominator faults before the later wrapping NEG.
        assert_eq!(
            angular_motion_words(input(i32::MIN, i32::MIN, 1)),
            Err(FixedDivError::QuotientOverflow)
        );
    }

    #[test]
    fn multiply_narrowing_preserves_extreme_coefficient_words() {
        assert_eq!(fixed_mul(i32::MAX, ANGULAR_MULTIPLIER), 0x243e_fff9);
        assert_eq!(fixed_mul(i32::MIN, ANGULAR_MULTIPLIER), -0x243f_0000);
        assert_eq!(
            angular_motion_words(input(0x10000, 0, i32::MAX))
                .unwrap()
                .word_e0,
            7
        );
        assert_eq!(
            angular_motion_words(input(0x10000, 0, i32::MIN))
                .unwrap()
                .word_e0,
            -7
        );
    }

    #[test]
    fn nonzero_coefficient_overwrites_e0_and_adds_without_a_sixteen_bit_mask() {
        let stationary = AngularMotionInput {
            previous_d4: i32::MIN,
            ..input(0, 0, 1)
        };
        assert_eq!(
            angular_motion_words(stationary),
            Ok(AngularMotionWords {
                word_e0: 0,
                word_d4: i32::MIN
            })
        );
        let wrapping = AngularMotionInput {
            previous_d4: i32::MAX,
            ..input(3, 0, 1)
        };
        assert_eq!(
            angular_motion_words(wrapping),
            Ok(AngularMotionWords {
                word_e0: 32768,
                word_d4: i32::MIN + 32767
            })
        );
    }

    #[test]
    fn quotient_boundaries_reject_without_returning_committed_words() {
        let exact = input(-196608, 0, 1);
        assert_eq!(
            angular_motion_words(exact),
            Ok(AngularMotionWords {
                word_e0: i32::MIN,
                word_d4: i32::MIN
            })
        );
        for supplied in [
            input(196608, 0, 1),
            input(-196609, 0, 1),
            input(1, i32::MAX, 1),
        ] {
            let original = supplied;
            assert_eq!(
                angular_motion_words(supplied),
                Err(FixedDivError::QuotientOverflow)
            );
            assert_eq!(supplied, original);
        }
    }

    #[test]
    fn exact_multiplier_has_no_nonzero_i32_zero_denominator() {
        // A narrowed zero requires a shifted product to equal a multiple of
        // 2^32. For this multiplier and i32 domain, only multiples +/-1..3
        // are possible away from zero. An integer coefficient would have to
        // put its product within one 65536-wide interval around that multiple.
        let multiplier = i64::from(ANGULAR_MULTIPLIER);
        assert!(multiplier > 65536);
        assert!(i64::from(i32::MAX) * multiplier < (4_i64 << 48));
        assert!(-i64::from(i32::MIN) * multiplier < (4_i64 << 48));
        for (multiple, expected_remainder) in [(1_i64, 91138), (2, 182276), (3, 273414)] {
            let target = multiple << 48;
            let below = target / multiplier;
            let remainder = target % multiplier;
            assert_eq!(remainder, expected_remainder);
            assert!(remainder >= 65536);
            assert!(multiplier - remainder >= 65536);
            for magnitude in [below, below + 1] {
                let coefficient = i32::try_from(magnitude).unwrap();
                assert_ne!(fixed_mul(coefficient, ANGULAR_MULTIPLIER), 0);
                assert_ne!(fixed_mul(-coefficient, ANGULAR_MULTIPLIER), 0);
            }
        }
        // Coefficient zero is the sole zero-product input and the public leaf
        // returns retained words before asking the checked divider to use it.
        assert_eq!(fixed_mul(0, ANGULAR_MULTIPLIER), 0);
    }
}
