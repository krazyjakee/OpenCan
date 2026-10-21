//! Signed42c6d0/42c6f0 scalar argument, independent of host floating math.
//!
//! Original: FILD signed32; FMUL binary64(TAU/65536); FCOS/FSIN;
//! FMUL65536; truncating45f508. The accepted single-circle capture uses FINIT
//! (037f), rounding arithmetic to nearest with a64-bit significand. This is
//! that observed numeric profile, not a recovered global game control word.
//! Argument reduction keeps
//! the resulting product rather than reducing the incoming phase word.

use super::ConstraintCoefficients;

// Exact46b940 binary64 value: significand times2^-66. Multiplying its53-bit
// significand by any signed32 fits85 bits, comfortably inside this i128.
const CIRCLE_SIGNIFICAND: i128 = 0x0019_21fb_5444_2d18;
// First96 fractional bits of mathematical2*pi, independent of the original
// rounded binary64 circle. Maximum reduction error over signed32 phases is
// below32769/2^96 radians. Keeping this distinction preserves full-turn drift.
const TAU_Q96: i128 = 0x0006_487e_d511_0b46_11a6_2633_145c;
const PI_Q96: i128 = TAU_Q96 / 2;
const QUARTER_Q96: i128 = TAU_Q96 / 4;
const ONE_Q60: i128 = 1_i128 << 60;

pub(super) fn signed_phase(phase: i32) -> ConstraintCoefficients {
    let angle = original_argument_q96(phase);
    //At these exact integer axes the retained full argument differs from its
    //mathematical extremum by at most9e-12 radians. FSIN/FCOS therefore round
    //to exactly+/-1 at64-bit precision before the final fixed-unit multiply.
    //This explicit extremum rule does not reduce other arguments to16 bits.
    let residue = phase.rem_euclid(0x10000);
    let sine_extremum = match residue {
        0x4000 => Some(65536),
        0xc000 => Some(-65536),
        _ => None,
    };
    let cosine_extremum = match residue {
        0 => Some(65536),
        0x8000 => Some(-65536),
        _ => None,
    };
    ConstraintCoefficients {
        sine: sine_fixed(angle, sine_extremum),
        cosine: sine_fixed(angle + QUARTER_Q96, cosine_extremum),
    }
}

fn original_argument_q96(phase: i32) -> i128 {
    let product = i128::from(phase) * CIRCLE_SIGNIFICAND;
    let mut magnitude = product.unsigned_abs();
    let bits = u128::BITS - magnitude.leading_zeros();
    if bits > 64 {
        let discarded = bits - 64;
        let low = magnitude & ((1_u128 << discarded) - 1);
        let midpoint = 1_u128 << (discarded - 1);
        let mut significand = magnitude >> discarded;
        if low > midpoint || (low == midpoint && significand & 1 != 0) {
            significand += 1;
        }
        magnitude = significand << discarded;
    }
    let rounded = if product < 0 {
        -(magnitude as i128)
    } else {
        magnitude as i128
    };
    //The original exact product uses66 fractional bits; the guarded
    //significand rounding above retains that scale. Q96 leaves30 more bits
    //for reduction against mathematical pi. Maximum magnitude is115 bits.
    rounded << 30
}

fn sine_fixed(angle: i128, extremum: Option<i32>) -> i32 {
    if let Some(value) = extremum {
        return value;
    }
    let mut angle = angle.rem_euclid(TAU_Q96);
    if angle > PI_Q96 {
        angle -= TAU_Q96;
    }
    let negative = angle < 0;
    let mut angle = angle.abs();
    if angle > QUARTER_Q96 {
        angle = PI_Q96 - angle;
    }
    //Nearest conversion Q96->Q60. All following products fit signed128:
    //the argument is bounded bypi/2; even the first term*square is<2^123.
    let angle = (angle + (1_i128 << 35)) >> 36;
    let square = angle * angle / ONE_Q60;
    let mut term = angle;
    let mut sine = term;
    for index in 1..=15_i128 {
        term = -(term * square / ONE_Q60) / ((2 * index) * (2 * index + 1));
        if term == 0 {
            break;
        }
        sine += term;
    }
    //The31st-order series remainder on this bounded interval is<1e-30;
    //fixed-point roundoff stays below2e-17, far below one16.16 unit.
    let fixed = (sine * 65536 / ONE_Q60) as i32;
    if negative { -fixed } else { fixed }
}
