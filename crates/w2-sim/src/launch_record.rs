//! Pure eleven-word launch record from original `0x423b70`.
//!
//! The original four incoming words supply position followed by velocity.
//! Callers supply descriptor and actor words explicitly. This packet does not
//! identify a weapon, select launch input, dispatch an event, allocate an actor,
//! validate placement or supply gameplay defaults.

use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchRecordInput {
    /// First two incoming signed words, copied to packet words 2 and 3.
    pub position: GroundPosition,
    /// Third/fourth incoming signed words, selected for packet words 4 and 5.
    pub velocity: MotionVelocity,
    /// Complete descriptor +0x64 word; only exact classes 1 through 4 branch.
    pub descriptor_class: u32,
    /// Complete descriptor +0x6c word, used only by class 1.
    pub descriptor_subtype: u32,
    /// Complete descriptor +0x68 word, used only by class 4.
    pub descriptor_kind: u32,
    /// Original actor +0x21c coefficient for the selected scaled routes.
    pub actor_21c: i32,
    /// Supplied actor +0x134/+0x138 words, copied to packet words 0 and 1.
    pub identity: [u32; 2],
    /// Supplied actor +0x2b0/+0x2b4 words, copied to packet words 6 and 7.
    pub auxiliary: [u32; 2],
    /// Original actor +0x294 word; selects literal packet metadata 30 or 60.
    pub selector_294: i32,
    /// Original actor +0x290 signed word; only 0 through 4 select metadata.
    pub selector_290: i32,
}

/// Construct the complete zero-initialized packet without inferred field units.
///
/// Class 1/subtype 1 and class 3 copy velocity. Class 1/subtype 2 and every
/// class 2 route scale each component independently with fixed_mul(component,
/// actor_21c), then wrapping-multiply the narrowed result by 24. Class 4 copies
/// only for kind 1..=8 or 10..=16. All other complete class/subtype/kind words
/// leave the two velocity words zero; low-bit aliases do not select a route.
///
/// Position, identity and auxiliary words retain every supplied bit. Word 8
/// remains zero. Word 9 is 30 for selector_294==0, 60 for ==1, otherwise zero.
/// Word 10 is (selector_290+1)*1000 for signed 0..=4, otherwise zero.
/// Original constructor `0x435b40` consumes packet position words 2/3 and
/// velocity words 4/5. This boundary supplies no constructor side effects.
pub fn launch_record_words(input: LaunchRecordInput) -> [u32; 11] {
    let velocity = match input.descriptor_class {
        1 => match input.descriptor_subtype {
            1 => input.velocity,
            2 => scaled_velocity(input.velocity, input.actor_21c),
            _ => MotionVelocity { x: 0, y: 0 },
        },
        2 => scaled_velocity(input.velocity, input.actor_21c),
        3 => input.velocity,
        4 if matches!(input.descriptor_kind, 1..=8 | 10..=16) => input.velocity,
        _ => MotionVelocity { x: 0, y: 0 },
    };
    let mut record = [0; 11];
    record[0] = input.identity[0];
    record[1] = input.identity[1];
    record[2] = input.position.x as u32;
    record[3] = input.position.y as u32;
    record[4] = velocity.x as u32;
    record[5] = velocity.y as u32;
    record[6] = input.auxiliary[0];
    record[7] = input.auxiliary[1];
    record[9] = match input.selector_294 {
        0 => 30,
        1 => 60,
        _ => 0,
    };
    record[10] = match input.selector_290 {
        0..=4 => ((input.selector_290 + 1) * 1000) as u32,
        _ => 0,
    };
    record
}

fn scaled_velocity(velocity: MotionVelocity, coefficient: i32) -> MotionVelocity {
    MotionVelocity::new(
        fixed_mul(velocity.x, coefficient).wrapping_mul(24),
        fixed_mul(velocity.y, coefficient).wrapping_mul(24),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(descriptor_class: u32) -> LaunchRecordInput {
        LaunchRecordInput {
            position: GroundPosition::new(-0x12345, i32::MIN + 0x3456),
            velocity: MotionVelocity { x: -3, y: 5 },
            descriptor_class,
            descriptor_subtype: 1,
            descriptor_kind: 1,
            actor_21c: 0x8000,
            identity: [0x8000_0001, 0xffff_0002],
            auxiliary: [0xa5a5_a5a5, 0x0102_0304],
            selector_294: 1,
            selector_290: 4,
        }
    }

    fn expected(x: i32, y: i32, metadata_9: u32, metadata_10: u32) -> [u32; 11] {
        [
            0x8000_0001,
            0xffff_0002,
            0xfffe_dcbb,
            0x8000_3456,
            x as u32,
            y as u32,
            0xa5a5_a5a5,
            0x0102_0304,
            0,
            metadata_9,
            metadata_10,
        ]
    }

    #[test]
    fn complete_copy_packet_preserves_positions_identities_auxiliary_and_zero_word() {
        assert_eq!(
            launch_record_words(input(3)),
            [
                0x8000_0001,
                0xffff_0002,
                0xfffe_dcbb,
                0x8000_3456,
                0xffff_fffd,
                5,
                0xa5a5_a5a5,
                0x0102_0304,
                0,
                60,
                5000,
            ]
        );
    }

    #[test]
    fn class_one_selects_only_exact_copy_or_scaled_subtypes() {
        assert_eq!(launch_record_words(input(1)), expected(-3, 5, 60, 5000));
        let scaled = LaunchRecordInput {
            descriptor_subtype: 2,
            ..input(1)
        };
        assert_eq!(launch_record_words(scaled), expected(-48, 48, 60, 5000));
        for descriptor_subtype in [0, 3, u32::MAX, 0x1000_0001, 0x8000_0002] {
            let supplied = LaunchRecordInput {
                descriptor_subtype,
                ..input(1)
            };
            assert_eq!(launch_record_words(supplied), expected(0, 0, 60, 5000));
        }
    }

    #[test]
    fn class_two_scales_independently_of_subtype_and_kind() {
        for (descriptor_subtype, descriptor_kind) in [(0, 0), (1, 9), (2, 17), (u32::MAX, u32::MAX)]
        {
            let supplied = LaunchRecordInput {
                descriptor_subtype,
                descriptor_kind,
                ..input(2)
            };
            assert_eq!(launch_record_words(supplied), expected(-48, 48, 60, 5000));
        }
    }

    #[test]
    fn class_three_copies_full_velocity_ignoring_coefficient_subtype_and_kind() {
        for actor_21c in [0, -1, i32::MIN, i32::MAX] {
            let supplied = LaunchRecordInput {
                descriptor_subtype: u32::MAX,
                descriptor_kind: 9,
                actor_21c,
                velocity: MotionVelocity::new(i32::MIN, i32::MAX),
                ..input(3)
            };
            assert_eq!(
                launch_record_words(supplied),
                expected(i32::MIN, i32::MAX, 60, 5000)
            );
        }
    }

    #[test]
    fn class_four_has_the_exact_kind_nine_gap_and_no_full_word_aliases() {
        for descriptor_kind in [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 16] {
            let supplied = LaunchRecordInput {
                descriptor_kind,
                ..input(4)
            };
            assert_eq!(launch_record_words(supplied), expected(-3, 5, 60, 5000));
        }
        for descriptor_kind in [0, 9, 17, u32::MAX, 0x1000_0001, 0x8000_000a] {
            let supplied = LaunchRecordInput {
                descriptor_kind,
                ..input(4)
            };
            assert_eq!(launch_record_words(supplied), expected(0, 0, 60, 5000));
        }
    }

    #[test]
    fn all_other_complete_descriptor_classes_leave_velocity_zero() {
        for descriptor_class in [
            0,
            5,
            u32::MAX,
            0x8000_0000,
            0x1000_0001,
            0x8000_0002,
            0x1000_0003,
            0x8000_0004,
        ] {
            assert_eq!(
                launch_record_words(input(descriptor_class)),
                expected(0, 0, 60, 5000)
            );
        }
    }

    #[test]
    fn signed_metadata_selectors_use_only_their_exact_supported_ranges() {
        for (selector_294, metadata_9) in [
            (i32::MIN, 0),
            (-1, 0),
            (0, 30),
            (1, 60),
            (2, 0),
            (0x1000_0001, 0),
            (i32::MAX, 0),
        ] {
            let supplied = LaunchRecordInput {
                selector_294,
                ..input(3)
            };
            assert_eq!(
                launch_record_words(supplied),
                expected(-3, 5, metadata_9, 5000)
            );
        }
        for (selector_290, metadata_10) in [
            (i32::MIN, 0),
            (-1, 0),
            (0, 1000),
            (1, 2000),
            (2, 3000),
            (3, 4000),
            (4, 5000),
            (5, 0),
            (0x1000_0004, 0),
            (i32::MAX, 0),
        ] {
            let supplied = LaunchRecordInput {
                selector_290,
                ..input(3)
            };
            assert_eq!(
                launch_record_words(supplied),
                expected(-3, 5, 60, metadata_10)
            );
        }
    }

    #[test]
    fn scaled_velocity_floors_before_multiply_and_narrows_each_wrapping_stage() {
        for (velocity, actor_21c, x, y) in [
            (MotionVelocity { x: 1, y: -1 }, 0x8000, 0, -24),
            (MotionVelocity { x: -1, y: 1 }, -0x10000, 24, -24),
            (MotionVelocity::new(i32::MAX, i32::MIN), 0x10000, -24, 0),
            (MotionVelocity::new(i32::MAX, i32::MIN), 0x40000, -96, 0),
            (MotionVelocity::new(i32::MIN, i32::MAX), -0x10000, 0, 24),
            (MotionVelocity { x: 1, y: -1 }, i32::MIN, -786432, 786432),
        ] {
            let supplied = LaunchRecordInput {
                velocity,
                actor_21c,
                ..input(2)
            };
            assert_eq!(launch_record_words(supplied), expected(x, y, 60, 5000));
        }
    }

    #[test]
    fn zero_coefficient_affects_scaled_routes_only_and_keeps_input_unchanged() {
        for descriptor_class in [1, 2, 3, 4] {
            let supplied = LaunchRecordInput {
                descriptor_subtype: 2,
                actor_21c: 0,
                ..input(descriptor_class)
            };
            let original = supplied;
            let velocity = if descriptor_class <= 2 {
                (0, 0)
            } else {
                (-3, 5)
            };
            assert_eq!(
                launch_record_words(supplied),
                expected(velocity.0, velocity.1, 60, 5000)
            );
            assert_eq!(supplied, original);
        }
    }

    #[test]
    fn zero_supplied_words_still_select_explicit_zero_selector_metadata() {
        let supplied = LaunchRecordInput {
            position: GroundPosition { x: 0, y: 0 },
            velocity: MotionVelocity { x: 0, y: 0 },
            descriptor_class: 0,
            descriptor_subtype: 0,
            descriptor_kind: 0,
            actor_21c: 0,
            identity: [0, 0],
            auxiliary: [0, 0],
            selector_294: 0,
            selector_290: 0,
        };
        assert_eq!(
            launch_record_words(supplied),
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 30, 1000]
        );
    }
}
