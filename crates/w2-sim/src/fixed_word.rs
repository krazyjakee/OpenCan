//! Explicit signed fixed-word arithmetic from original helpers `0x4023fc`
//! and `0x40240d`. Inputs and outputs retain their raw 32-bit word semantics.

use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixedDivError {
    DivideByZero,
    QuotientOverflow,
}

impl fmt::Display for FixedDivError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DivideByZero => f.write_str("fixed division denominator is zero"),
            Self::QuotientOverflow => f.write_str("fixed division quotient exceeds a signed word"),
        }
    }
}

impl core::error::Error for FixedDivError {}

/// Multiply signed words, shift the signed product right by 16, and retain
/// the low 32 bits. Negative fractional products round toward negative infinity.
pub fn fixed_mul(left: i32, right: i32) -> i32 {
    ((i64::from(left) * i64::from(right)) >> 16) as i32
}

/// Divide the signed numerator shifted left by 16 by the signed denominator.
///
/// Division rounds toward zero. The original helper traps for a zero divisor
/// or a quotient outside the signed 32-bit range; this portable boundary
/// reports those domains explicitly without returning a narrowed quotient.
pub fn checked_fixed_div(numerator: i32, denominator: i32) -> Result<i32, FixedDivError> {
    if denominator == 0 {
        return Err(FixedDivError::DivideByZero);
    }
    let quotient = (i64::from(numerator) << 16) / i64::from(denominator);
    i32::try_from(quotient).map_err(|_| FixedDivError::QuotientOverflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: i32 = 0x1_0000;

    #[test]
    fn division_truncates_signed_fractions_toward_zero() {
        for (numerator, denominator, expected) in [
            (1, 3, 21845),
            (-1, 3, -21845),
            (1, -3, -21845),
            (-1, -3, 21845),
            (1, 65537, 0),
            (-1, 65537, 0),
            (1, -65537, 0),
            (-1, -65537, 0),
            (1, ONE, 1),
            (-1, ONE, -1),
            (1, -ONE, -1),
            (-1, -ONE, 1),
        ] {
            assert_eq!(checked_fixed_div(numerator, denominator), Ok(expected));
        }
    }

    #[test]
    fn division_preserves_full_signed_words_at_unit_denominator() {
        assert_eq!(checked_fixed_div(i32::MIN, ONE), Ok(i32::MIN));
        assert_eq!(checked_fixed_div(i32::MAX, ONE), Ok(i32::MAX));
        assert_eq!(checked_fixed_div(i32::MAX, -ONE), Ok(-i32::MAX));
        assert_eq!(
            checked_fixed_div(i32::MIN, -ONE),
            Err(FixedDivError::QuotientOverflow)
        );
    }

    #[test]
    fn division_rejects_quotients_just_outside_each_signed_boundary() {
        for (numerator, denominator, expected) in [
            (32767, 1, Ok(0x7fff_0000)),
            (32768, 1, Err(FixedDivError::QuotientOverflow)),
            (-32768, 1, Ok(i32::MIN)),
            (-32769, 1, Err(FixedDivError::QuotientOverflow)),
            (32768, -1, Ok(i32::MIN)),
            (32769, -1, Err(FixedDivError::QuotientOverflow)),
            (-32767, -1, Ok(0x7fff_0000)),
            (-32768, -1, Err(FixedDivError::QuotientOverflow)),
            (i32::MIN, -1, Err(FixedDivError::QuotientOverflow)),
            (i32::MAX, 1, Err(FixedDivError::QuotientOverflow)),
        ] {
            assert_eq!(checked_fixed_div(numerator, denominator), expected);
        }
    }

    #[test]
    fn zero_numerators_return_zero_and_every_zero_divisor_rejects() {
        for denominator in [1, -1, ONE, -ONE, i32::MIN, i32::MAX] {
            assert_eq!(checked_fixed_div(0, denominator), Ok(0));
        }
        for numerator in [0, 1, -1, ONE, -ONE, i32::MIN, i32::MAX] {
            assert_eq!(
                checked_fixed_div(numerator, 0),
                Err(FixedDivError::DivideByZero)
            );
        }
    }

    #[test]
    fn extreme_divisors_keep_signed_quotients_without_intermediate_overflow() {
        for (numerator, denominator, expected) in [
            (i32::MAX, i32::MAX, ONE),
            (i32::MIN, i32::MIN, ONE),
            (i32::MAX, i32::MIN, -65535),
            (i32::MIN, i32::MAX, -ONE),
            (-i32::MAX, i32::MIN, 65535),
            (-i32::MAX, i32::MAX, -ONE),
            (i32::MIN, -i32::MAX, ONE),
        ] {
            assert_eq!(checked_fixed_div(numerator, denominator), Ok(expected));
        }
    }

    #[test]
    fn multiplication_floors_negative_fractional_products() {
        for (left, right, expected) in [
            (1, 0x8000, 0),
            (-1, 0x8000, -1),
            (1, -0x8000, -1),
            (-1, -0x8000, 0),
            (-1, i32::MAX, -32768),
            (1, i32::MIN, -32768),
            (0, i32::MIN, 0),
        ] {
            assert_eq!(fixed_mul(left, right), expected);
            assert_eq!(fixed_mul(right, left), expected);
        }
    }

    #[test]
    fn multiplication_narrows_the_shifted_product_instead_of_saturating() {
        for (left, right, expected) in [
            (i32::MAX, ONE, i32::MAX),
            (i32::MIN, ONE, i32::MIN),
            (i32::MAX, 4 * ONE, -4),
            (i32::MIN, -ONE, i32::MIN),
            (i32::MIN, i32::MIN, 0),
            (i32::MAX, i32::MAX, -ONE),
            (i32::MIN, i32::MAX, 32768),
        ] {
            assert_eq!(fixed_mul(left, right), expected);
            assert_eq!(fixed_mul(right, left), expected);
        }
    }
}
