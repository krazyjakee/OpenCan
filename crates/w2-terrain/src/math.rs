//! Integer implementation of the observed x87 square/sum/sqrt/divide sequence.
//! Precision is explicit: this does not infer the original process control word.
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MathProfile {
    Significand53 = 53,
    Significand64 = 64,
}
impl MathProfile {
    pub const fn bits(self) -> u32 {
        match self {
            Self::Significand53 => 53,
            Self::Significand64 => 64,
        }
    }
}

fn round_integer(value: u128, bits: u32) -> u128 {
    let length = 128 - value.leading_zeros();
    if length <= bits {
        return value;
    }
    let shift = length - bits;
    let mantissa = value >> shift;
    let remainder = value & ((1_u128 << shift) - 1);
    let halfway = 1_u128 << (shift - 1);
    (mantissa + u128::from(remainder > halfway || (remainder == halfway && mantissa & 1 != 0)))
        << shift
}

/// Truncating signed 16.16 components and length after individually rounded
/// products, rounded addition, rounded square root, and rounded divisions.
/// All values are exact integers with explicit binary scaling; host FP, fused
/// multiply-add, libm and processor floating-control state cannot affect them.
pub(crate) fn normalize(delta: [i32; 2], profile: MathProfile) -> Result<([i32; 2], i32), Error> {
    let bits = profile.bits();
    let squares = delta.map(|value| {
        let word = u128::from(value.unsigned_abs());
        round_integer(word * word, bits)
    });
    let squared = round_integer(squares[0] + squares[1], bits);
    if squared == 0 {
        return Ok(([0, 0], 0));
    }
    let exponent = (127 - squared.leading_zeros()) / 2;
    let scale = bits - 1 - exponent;
    let radicand = squared.checked_shl(scale * 2).ok_or(Error::Arithmetic)?;
    let root = radicand.isqrt();
    // For an integer radicand the exact half-ULP square has a .25 fraction,
    // so a square-root tie cannot occur. Compare residual to root exactly.
    let mut mantissa = root + u128::from(radicand - root * root > root);
    let mut root_scale = scale;
    if mantissa == 1_u128 << bits {
        mantissa >>= 1;
        root_scale -= 1;
    }
    let length = i32::try_from(mantissa >> root_scale).map_err(|_| Error::Arithmetic)?;
    let mut normal = [0; 2];
    for axis in 0..2 {
        let word = u128::from(delta[axis].unsigned_abs());
        if word == 0 {
            continue;
        }
        let numerator = word.checked_shl(root_scale + 16).ok_or(Error::Arithmetic)?;
        let mut exponent =
            (127 - numerator.leading_zeros()) as i32 - (127 - mantissa.leading_zeros()) as i32;
        if if exponent >= 0 {
            numerator < mantissa << exponent
        } else {
            numerator << -exponent < mantissa
        } {
            exponent -= 1;
        }
        let shift = (bits as i32 - 1 - exponent) as u32;
        let scaled = numerator.checked_shl(shift).ok_or(Error::Arithmetic)?;
        let quotient = scaled / mantissa;
        let remainder = scaled % mantissa;
        let rounded = quotient
            + u128::from(
                remainder * 2 > mantissa || (remainder * 2 == mantissa && quotient & 1 != 0),
            );
        let value = i32::try_from(rounded >> shift).map_err(|_| Error::Arithmetic)?;
        normal[axis] = if delta[axis] < 0 { -value } else { value };
    }
    Ok((normal, length))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_axes_and_three_four_five_preserve_signed_truncation() {
        for profile in [MathProfile::Significand53, MathProfile::Significand64] {
            assert_eq!(
                normalize([3 * 65536, 4 * 65536], profile),
                Ok(([39321, 52428], 5 * 65536))
            );
            assert_eq!(
                normalize([-3 * 65536, 4 * 65536], profile),
                Ok(([-39321, 52428], 5 * 65536))
            );
            assert_eq!(normalize([0, -65536], profile), Ok(([0, -65536], 65536)));
            assert_eq!(normalize([0, 0], profile), Ok(([0, 0], 0)));
        }
    }
    #[test]
    fn integer_significand_rounding_uses_nearest_even() {
        let p = 1_u128 << 53;
        assert_eq!(round_integer(p + 1, 53), p);
        assert_eq!(round_integer(p + 3, 53), p + 4);
        assert_eq!(round_integer(p + 3, 64), p + 3);
    }
}
