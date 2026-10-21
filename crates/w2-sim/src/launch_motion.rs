//! Pure numeric subprofile of original constructor `0x435b40`.
//!
//! The recovered fragment `0x435da5..=0x435e80` copies supplied velocity and
//! derives force/contact words. Callers provide the already selected scheme
//! words and existing base contact words. This does not construct an entity,
//! identify a projectile, place a body, query contacts or schedule a launch.

use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchMotionInput {
    /// Caller record +0x10/+0x14, copied without scaling or normalization.
    pub velocity: MotionVelocity,
    /// Complete original body +0x348 word; only exact values 3 and 4 branch.
    pub raw_mode: u32,
    /// Selected scheme word copied to body +0x31c.
    pub scheme_31c: i32,
    /// Selected scheme word copied to body +0x320.
    pub scheme_320: i32,
    /// Selected scheme word copied to body +0x328.
    pub scheme_328: i32,
    /// Body +0x350 as it reaches this fragment, after any earlier substitution.
    pub scheme_350: i32,
    /// Selected scheme word copied to body +0x354.
    pub scheme_354: i32,
    /// Original shared +0x9b84 byte, zero extended before multiplication.
    pub shared_9b84: u8,
    /// Existing body +0xb8; retained when raw_mode is neither 3 nor 4.
    pub base_b8: i32,
    /// Existing body +0xbc; retained when raw_mode is neither 3 nor 4.
    pub base_bc: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchMotionWords {
    pub velocity: MotionVelocity,
    /// Body +0xa0, used as velocity scale by the separate force helper.
    pub force_a0: i32,
    /// Body +0xa4, used as horizontal scale by the separate force helper.
    pub force_a4: i32,
    /// Body +0xa8, used as vertical scale by the separate force helper.
    pub force_a8: i32,
    /// Body +0xb4, assigned exactly 0x9999 in every branch.
    pub contact_b4: i32,
    /// Body +0xb8, derived for mode 3, zero for mode 4, otherwise retained.
    pub contact_b8: i32,
    /// Body +0xbc, derived for mode 3, zero for mode 4, otherwise retained.
    pub contact_bc: i32,
    /// Body +0x3a8: initial 1, changed to -1 only for mode 4 and negative vx.
    pub direction_word: i32,
}

/// Derive the exact numeric words of the supported constructor fragment.
///
/// Each scheme-to-scale conversion shifts the original i32 word left sixteen
/// with wrapping, then divides that signed result by 100 toward zero. Mode 3
/// additionally wraps the product of the zero-extended shared byte and +0x354,
/// divides by 100, wraps a left shift by sixteen, and divides by 100 again.
/// Widening, combining the divisions or interpreting imported words as bounded
/// percentages would change this contract.
///
/// The supplied base +0xb8/+0xbc words have no defaults here. Direction's initial
/// one is the constant established earlier by this same constructor. Other body
/// fields, including position and active/response words, are outside this API.
/// There are no callbacks, allocation, host inputs or arithmetic failure cases.
pub fn launch_motion_words(input: LaunchMotionInput) -> LaunchMotionWords {
    let (contact_b8, contact_bc, direction_word) = match input.raw_mode {
        3 => {
            let weighted = i32::from(input.shared_9b84).wrapping_mul(input.scheme_354) / 100;
            (scale_word(input.scheme_350), scale_word(weighted), 1)
        }
        4 => (0, 0, if input.velocity.x < 0 { -1 } else { 1 }),
        _ => (input.base_b8, input.base_bc, 1),
    };
    LaunchMotionWords {
        velocity: input.velocity,
        force_a0: scale_word(input.scheme_31c),
        force_a4: scale_word(input.scheme_320),
        force_a8: scale_word(input.scheme_328),
        contact_b4: 0x9999,
        contact_b8,
        contact_bc,
        direction_word,
    }
}

fn scale_word(value: i32) -> i32 {
    value.wrapping_shl(16) / 100
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(raw_mode: u32) -> LaunchMotionInput {
        LaunchMotionInput {
            velocity: MotionVelocity::new(-0x12345, 0x23456),
            raw_mode,
            scheme_31c: 100,
            scheme_320: 25,
            scheme_328: -50,
            scheme_350: 50,
            scheme_354: 20,
            shared_9b84: 25,
            base_b8: i32::MIN,
            base_bc: i32::MAX,
        }
    }

    #[test]
    fn mode_three_derives_words_and_copies_velocity_without_changing_direction() {
        let supplied = input(3);
        let original = supplied;
        assert_eq!(
            launch_motion_words(supplied),
            LaunchMotionWords {
                velocity: supplied.velocity,
                force_a0: 0x10000,
                force_a4: 0x4000,
                force_a8: -0x8000,
                contact_b4: 0x9999,
                contact_b8: 0x8000,
                contact_bc: 3276,
                direction_word: 1,
            }
        );
        assert_eq!(supplied, original);
    }

    #[test]
    fn mode_four_zeros_contact_words_and_tests_supplied_signed_x_only() {
        for (x, direction_word) in [(i32::MIN, -1), (-1, -1), (0, 1), (1, 1), (i32::MAX, 1)] {
            let mut supplied = input(4);
            supplied.velocity = MotionVelocity { x, y: i32::MIN };
            supplied.scheme_350 = i32::MAX;
            supplied.scheme_354 = i32::MIN;
            supplied.shared_9b84 = 255;
            let actual = launch_motion_words(supplied);
            assert_eq!(actual.velocity, supplied.velocity);
            assert_eq!(actual.direction_word, direction_word);
            assert_eq!(actual.contact_b4, 0x9999);
            assert_eq!((actual.contact_b8, actual.contact_bc), (0, 0));
            assert_eq!(
                (actual.force_a0, actual.force_a4, actual.force_a8),
                (0x10000, 0x4000, -0x8000)
            );
        }
    }

    #[test]
    fn other_full_modes_retain_explicit_base_words_even_with_negative_velocity() {
        for raw_mode in [0, 1, 2, 5, u32::MAX, 0x8000_0003, 0x1000_0004] {
            let supplied = input(raw_mode);
            let actual = launch_motion_words(supplied);
            assert_eq!(actual.velocity, supplied.velocity);
            assert_eq!((actual.contact_b8, actual.contact_bc), (i32::MIN, i32::MAX));
            assert_eq!(actual.direction_word, 1);
            assert_eq!(actual.contact_b4, 0x9999);
            assert_eq!(
                (actual.force_a0, actual.force_a4, actual.force_a8),
                (0x10000, 0x4000, -0x8000)
            );
        }
    }

    #[test]
    fn shifts_wrap_before_signed_division_and_negative_results_truncate_toward_zero() {
        for (word, expected) in [
            (0, 0),
            (1, 655),
            (-1, -655),
            (100, 65536),
            (101, 66191),
            (32767, 21474181),
            (32768, -21474836),
            (-32768, -21474836),
            (-32769, 21474181),
            (65535, -655),
            (65536, 0),
            (i32::MAX, -655),
            (i32::MIN, 0),
        ] {
            let mut supplied = input(3);
            supplied.scheme_31c = word;
            supplied.scheme_320 = word;
            supplied.scheme_328 = word;
            supplied.scheme_350 = word;
            let actual = launch_motion_words(supplied);
            assert_eq!(
                (
                    actual.force_a0,
                    actual.force_a4,
                    actual.force_a8,
                    actual.contact_b8
                ),
                (expected, expected, expected, expected),
                "scheme word {word}"
            );
        }
    }

    #[test]
    fn weighted_contact_word_keeps_both_signed_divisions_separate() {
        for (word, expected) in [(-101, -655), (-99, 0), (-1, 0), (1, 0), (99, 0), (101, 655)] {
            let mut supplied = input(3);
            supplied.shared_9b84 = 1;
            supplied.scheme_354 = word;
            assert_eq!(launch_motion_words(supplied).contact_bc, expected);
        }
        let mut supplied = input(3);
        supplied.shared_9b84 = 255;
        for (word, expected) in [(1, 1310), (-1, -1310)] {
            supplied.scheme_354 = word;
            assert_eq!(launch_motion_words(supplied).contact_bc, expected);
        }
    }

    #[test]
    fn shared_byte_multiplication_wraps_before_the_first_division() {
        let mut supplied = input(3);
        supplied.shared_9b84 = 2;
        for word in [i32::MAX, i32::MIN] {
            supplied.scheme_354 = word;
            assert_eq!(launch_motion_words(supplied).contact_bc, 0);
        }
        supplied.shared_9b84 = 0;
        supplied.scheme_354 = i32::MAX;
        assert_eq!(launch_motion_words(supplied).contact_bc, 0);
        assert_eq!(launch_motion_words(supplied).contact_b8, 0x8000);
    }

    #[test]
    fn weighted_shift_wraps_after_the_first_division() {
        let mut supplied = input(3);
        supplied.shared_9b84 = 100;
        for (word, expected) in [(32767, 21474181), (32768, -21474836), (-32769, 21474181)] {
            supplied.scheme_354 = word;
            assert_eq!(launch_motion_words(supplied).contact_bc, expected);
        }
    }

    #[test]
    fn caller_velocity_words_are_preserved_for_every_branch() {
        for raw_mode in [3, 4, u32::MAX] {
            for velocity in [
                MotionVelocity::new(i32::MIN, i32::MAX),
                MotionVelocity::new(i32::MAX, i32::MIN),
                MotionVelocity { x: -1, y: 1 },
            ] {
                let supplied = LaunchMotionInput {
                    velocity,
                    ..input(raw_mode)
                };
                assert_eq!(launch_motion_words(supplied).velocity, velocity);
            }
        }
    }
}
