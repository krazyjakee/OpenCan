// Synthetic fixed-storage compositions; the 2x2 stamp is not a recovered worm
// footprint or default.

use crate::body_contact::{BodyContactParameters, BodyPositionWords, body_contact_position};
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::overlap::{MonoStamp, nonzero_overlap};
use crate::terrain::{MaskLayout, MonoMask};
use core::convert::Infallible;

const TERRAIN_TEST_ONE: i32 = 0x10000;

#[test]
fn actual_mono_terrain_blocks_first_diagonal_and_accepts_second_for_opposite_velocity_signs() {
    const ONE: i32 = TERRAIN_TEST_ONE;
    // In each row only the first two source bits are logical pixels; high bits
    // and all three extra bytes are opaque padding, deliberately nonzero.
    let source_rows = [0xff, 0xa5, 0x5a, 0xff, 0xff, 0x3c, 0xc3, 0xff];
    let source_before = source_rows;
    let source = MonoMask::new(MaskLayout::new(2, 2, 4).unwrap(), &source_rows).unwrap();
    let stamp = MonoStamp::new(source, 2, 2, 0, 0).unwrap();
    // VX>0 on edge4 still chooses +X; VX<0 on edge2 still chooses -X.
    // Positive: first footprint x4..5/y2..3 hits (5,3), second y4..5 is clear.
    // Negative: first footprint x2..3/y2..3 hits (2,3), second y4..5 is clear.
    // Both chosen cells are outside the original footprint x3..4/y3..4.
    for (edge, vx, requested_x, solid_x, expected_vx) in [
        (4, 2 * ONE, 4 * ONE, 5_u32, 0x1e000),
        (2, -2 * ONE, 2 * ONE, 2_u32, -0x1e000),
    ] {
        let mut terrain_rows = [
            0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0,
            0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff,
        ];
        terrain_rows[3 * 4] = 1_u8 << solid_x;
        let terrain_before = terrain_rows;
        let terrain = MonoMask::new(MaskLayout::new(8, 8, 4).unwrap(), &terrain_rows).unwrap();
        assert_eq!(terrain.get(solid_x as i32, 3), 1);
        assert!(!nonzero_overlap(&terrain, &stamp, 3, 3));
        let input = BodyPositionWords {
            position: GroundPosition::new(3 * ONE, 3 * ONE),
            wake_f4: 0x89abcdef,
            velocity: MotionVelocity { x: vx, y: ONE },
            contact_velocity: MotionVelocity { x: 4 * ONE, y: 0 },
        };
        let parameters = BodyContactParameters {
            horizontal_scale: 0x8000,
            vertical_scale: ONE,
            tangent_scale: ONE,
        };
        let mut requests = [None; 2];
        let mut count = 0;
        let output =
            body_contact_position(input, edge, u32::MAX, parameters, |snapshot, position| {
                let blocked = nonzero_overlap(&terrain, &stamp, position.x >> 16, position.y >> 16);
                requests[count] = Some((*snapshot, position, blocked));
                count += 1;
                Ok::<bool, Infallible>(!blocked)
            })
            .unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            requests,
            [
                Some((input, GroundPosition::new(requested_x, 2 * ONE), true)),
                Some((input, GroundPosition::new(requested_x, 4 * ONE), false)),
            ]
        );
        assert_eq!(
            output,
            BodyPositionWords {
                position: GroundPosition::new(requested_x, 4 * ONE),
                wake_f4: 0,
                velocity: MotionVelocity::new(expected_vx, ONE),
                contact_velocity: input.contact_velocity,
            }
        );
        // BC*30/32 = 0xf000; fixed +/-2*ONE times it = +/-0x1e000.
        assert_eq!(terrain.rows(), &terrain_before);
        assert_eq!(terrain_rows, terrain_before);
        assert_eq!(source.rows(), &source_before);
        assert_eq!(source_rows, source_before);
        assert_eq!(input.position, GroundPosition::new(3 * ONE, 3 * ONE));
        assert_eq!(input.wake_f4, 0x89abcdef);
    }
}

#[test]
fn actual_mono_terrain_blocks_both_diagonals_before_reflection_and_independent_strict_stops() {
    const ONE: i32 = TERRAIN_TEST_ONE;
    let source_rows = [0xff, 0xa5, 0x5a, 0xff, 0xff, 0x3c, 0xc3, 0xff];
    let source_before = source_rows;
    let source = MonoMask::new(MaskLayout::new(2, 2, 4).unwrap(), &source_rows).unwrap();
    let stamp = MonoStamp::new(source, 2, 2, 0, 0).unwrap();
    let mut terrain_rows = [
        0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0,
        0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff, 0, 0xa5, 0x5a, 0xff,
    ];
    // First requested footprint x4..5/y2..3 hits (5,3); second x4..5/y4..5
    // hits (5,5). Neither cell overlaps the original x3..4/y3..4 footprint.
    terrain_rows[3 * 4] = 1 << 5;
    terrain_rows[5 * 4] = 1 << 5;
    let terrain_before = terrain_rows;
    let terrain = MonoMask::new(MaskLayout::new(8, 8, 4).unwrap(), &terrain_rows).unwrap();
    assert_eq!(terrain.get(5, 3), 1);
    assert_eq!(terrain.get(5, 5), 1);
    assert!(!nonzero_overlap(&terrain, &stamp, 3, 3));
    // B4=one-half: 0xcccc reflects to -0x6666 (equality keeps actor), whereas
    // 0xccca reflects to -0x6665 (strictly smaller stops actor). Contacted-body
    // velocity is thresholded independently, with no reflection.
    for (vx, contacted_x, expected_actor, expected_contacted) in [
        (
            0xcccc,
            0x6665,
            MotionVelocity { x: -0x6666, y: 0 },
            MotionVelocity { x: 0, y: 0 },
        ),
        (
            0xccca,
            0x6666,
            MotionVelocity { x: 0, y: 0 },
            MotionVelocity { x: 0x6666, y: 0 },
        ),
    ] {
        let input = BodyPositionWords {
            position: GroundPosition::new(3 * ONE, 3 * ONE),
            wake_f4: 0x89abcdef,
            velocity: MotionVelocity { x: vx, y: 0 },
            contact_velocity: MotionVelocity::new(contacted_x, 0),
        };
        let parameters = BodyContactParameters {
            horizontal_scale: 0x8000,
            vertical_scale: ONE,
            tangent_scale: ONE,
        };
        let mut requests = [None; 2];
        let mut count = 0;
        let output =
            body_contact_position(input, 2, 0x80000000, parameters, |snapshot, position| {
                let blocked = nonzero_overlap(&terrain, &stamp, position.x >> 16, position.y >> 16);
                requests[count] = Some((*snapshot, position, blocked));
                count += 1;
                Ok::<bool, Infallible>(!blocked)
            })
            .unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            requests,
            [
                Some((input, GroundPosition::new(4 * ONE, 2 * ONE), true)),
                Some((input, GroundPosition::new(4 * ONE, 4 * ONE), true)),
            ]
        );
        assert_eq!(
            output,
            BodyPositionWords {
                velocity: expected_actor,
                contact_velocity: expected_contacted,
                ..input
            }
        );
        assert_eq!(output.position, input.position);
        assert_eq!(output.wake_f4, input.wake_f4);
        assert_eq!(terrain.rows(), &terrain_before);
        assert_eq!(terrain_rows, terrain_before);
        assert_eq!(source.rows(), &source_before);
        assert_eq!(source_rows, source_before);
    }
}
