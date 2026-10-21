//! The selected 16.16 vector domain of original 42c650/42c6d0/42c6f0.

use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NormalizedVector {
    pub direction: MotionVelocity,
    pub magnitude: u32,
}

/// Normalize a nonzero signed vector with truncation toward zero. Magnitude
/// remains in the input's units. Zero has no direction; no x87 invalid value
/// is manufactured by this checked boundary.
pub fn normalize_vector(vector: MotionVelocity) -> Option<NormalizedVector> {
    let x = u128::from(vector.x.unsigned_abs());
    let y = u128::from(vector.y.unsigned_abs());
    let square = x * x + y * y;
    if square == 0 {
        return None;
    }
    let component = |absolute: u128, negative: bool| {
        let value = integer_sqrt(((absolute * absolute) << 32) / square) as i32;
        if negative { -value } else { value }
    };
    Some(NormalizedVector {
        direction: MotionVelocity::new(component(x, vector.x < 0), component(y, vector.y < 0)),
        magnitude: integer_sqrt(square) as u32,
    })
}

fn integer_sqrt(mut remainder: u128) -> u128 {
    let mut result = 0;
    let mut bit = 1_u128 << 126;
    while bit > remainder {
        bit >>= 2;
    }
    while bit != 0 {
        if remainder >= result + bit {
            remainder -= result + bit;
            result = (result >> 1) + bit;
        } else {
            result >>= 1;
        }
        bit >>= 2;
    }
    result
}

/// Phase zero points up, quarter phase points right. Return the original
/// signed 16.16 sine and negated cosine words for a bounded full-circle phase.
/// Floating operations are local scalar arithmetic, never a host math call.
pub fn phase_vector(phase: u16) -> MotionVelocity {
    MotionVelocity::new(phase_sine(phase), -phase_sine(phase.wrapping_add(0x4000)))
}

/// Original42c710: signed clockwise phase measured from the positive Y axis.
/// Inputs retain their signed 16.16 units; only their ratio affects the phase.
/// Zero is rejected because the airborne caller explicitly skips that case.
pub fn vector_phase(x: i32, y: i32) -> Option<u16> {
    if x == 0 && y == 0 {
        return None;
    }
    let ax = f64::from(x.unsigned_abs());
    let ay = f64::from(y.unsigned_abs());
    let mut angle = if ax <= ay {
        atan_ratio(ax / ay)
    } else {
        core::f64::consts::FRAC_PI_2 - atan_ratio(ay / ax)
    };
    if y < 0 {
        angle = core::f64::consts::PI - angle;
    }
    if x < 0 {
        angle = -angle;
    }
    // Original binary64 reciprocal-circle coefficient, then fixed units and
    // truncation toward zero. Do not round a negative angle before wrapping.
    Some((angle * 0.15915494309189535 * 65536.0) as i32 as u16)
}

fn atan_ratio(mut ratio: f64) -> f64 {
    let offset = if ratio > core::f64::consts::SQRT_2 - 1.0 {
        ratio = (ratio - 1.0) / (ratio + 1.0);
        core::f64::consts::FRAC_PI_4
    } else {
        0.0
    };
    let square = ratio * ratio;
    let mut term = ratio;
    let mut sum = term;
    for index in 1..=32 {
        term *= -square;
        sum += term / f64::from(2 * index + 1);
    }
    offset + sum
}

fn phase_sine(phase: u16) -> i32 {
    let signed = i32::from(phase);
    let (offset, negative) = match signed {
        0..=0x4000 => (signed, false),
        0x4001..=0x8000 => (0x8000 - signed, false),
        0x8001..=0xc000 => (signed - 0x8000, true),
        _ => (0x10000 - signed, true),
    };
    if offset == 0x4000 {
        return if negative { -65536 } else { 65536 };
    }
    // The original helpers multiply by this binary64 full-circle coefficient
    // before FSIN/FCOS, then multiply by65536 and truncate through45f508.
    let angle = f64::from(offset) * 9.587379924285257e-5;
    let square = angle * angle;
    let mut term = angle;
    let mut sine = term;
    for index in 1..=13 {
        let denominator = f64::from((2 * index) * (2 * index + 1));
        term *= -square / denominator;
        sine += term;
    }
    let magnitude = (sine * 65536.0) as i32;
    if negative { -magnitude } else { magnitude }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_preserve_axes_quadrants_and_fixed_output_units() {
        for (phase, x, y) in [
            (0, 0, -65536),
            (0x4000, 65536, 0),
            (0x8000, 0, 65536),
            (0xc000, -65536, 0),
            (0x2000, 46340, -46340),
            (0x6000, 46340, 46340),
        ] {
            assert_eq!(phase_vector(phase), MotionVelocity { x, y });
        }
    }

    #[test]
    fn normalization_handles_signs_zero_and_full_word_products_without_overflow() {
        assert_eq!(normalize_vector(MotionVelocity { x: 0, y: 0 }), None);
        for (vector, direction, magnitude) in [
            (
                MotionVelocity { x: 3, y: 4 },
                MotionVelocity { x: 39321, y: 52428 },
                5,
            ),
            (
                MotionVelocity { x: -3, y: -4 },
                MotionVelocity::new(-39321, -52428),
                5,
            ),
            (
                MotionVelocity { x: i32::MIN, y: 0 },
                MotionVelocity { x: -65536, y: 0 },
                0x8000_0000,
            ),
        ] {
            assert_eq!(
                normalize_vector(vector),
                Some(NormalizedVector {
                    direction,
                    magnitude
                })
            );
        }
    }

    #[test]
    fn inverse_phase_preserves_signed_axes_diagonals_and_full_word_inputs() {
        assert_eq!(vector_phase(0, 0), None);
        for (x, y, phase) in [
            (0, 1, 0),
            (1, 0, 0x4000),
            (0, -1, 0x8000),
            (-1, 0, 0xc000),
            (1, 1, 0x2000),
            (1, -1, 0x6000),
            (-1, -1, 0xa000),
            (-1, 1, 0xe000),
            (i32::MIN, 0, 0xc000),
            (0, i32::MIN, 0x8000),
        ] {
            assert_eq!(vector_phase(x, y), Some(phase), "({x},{y})");
        }
    }
}
