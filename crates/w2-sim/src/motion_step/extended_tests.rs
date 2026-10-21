use super::*;
use core::convert::Infallible;

#[test]
fn ballistic_entry_sweeps_65_80_and_397_pixels_on_both_axes_and_signs() {
    for pixels in [65_i32, 80, 397] {
        for sign in [-1, 1] {
            for y_axis in [false, true] {
                let velocity = axis_position(y_axis, pixels * sign * ONE, 0);
                let mut count = 0;
                let result = ballistic_motion_step(
                    GroundPosition { x: 0, y: 0 },
                    MotionVelocity::new(velocity.x, velocity.y),
                    ONE as u32,
                    |x, y| {
                        count += 1;
                        let expected = axis_position(y_axis, count * sign * ONE, 0);
                        assert_eq!((x, y), (expected.x, expected.y));
                        Ok::<Option<u8>, Infallible>(None)
                    },
                )
                .unwrap();
                assert_eq!(count, pixels);
                assert_eq!(result.position, velocity);
                assert_eq!(
                    (result.remaining, result.contact, result.edge_word),
                    (0, None, None)
                );
            }
        }
    }
}

#[test]
fn wide_diagonal_keeps_dominant_then_minor_order_and_contact_fraction() {
    let mut count = 0;
    // Original4503ea fixed-div truncates1/80 to819, then4503fc fixed-mul
    // gives65520.45040f keeps that first minor result inside pixel0: no
    // query at(ONE,ONE). Next progress words1638/2457 give131040/196560.
    let expected = [
        (ONE, 0),
        (2 * ONE, 65520),
        (2 * ONE, 131040),
        (3 * ONE, 131040),
        (3 * ONE, 196560),
    ];
    let result = ballistic_motion_step(
        GroundPosition { x: 0, y: 0 },
        MotionVelocity::new(80 * ONE, 80 * ONE),
        ONE as u32,
        |x, y| {
            assert_eq!((x, y), expected[count]);
            count += 1;
            Ok::<_, Infallible>((count == 5).then_some(71))
        },
    )
    .unwrap();
    assert_eq!(count, 5);
    // Minor contact consumes the accepted third dominant step: progress2457,
    // remaining65536-2457=63079.4504fb..50b masks previous minor131040
    // (0x1ffe0) to0x10000, then adds0xffff:0x1ffff, not0x2ffff.
    assert_eq!(result.position, GroundPosition::new(3 * ONE, ONE + 0xffff));
    assert_eq!(
        (result.remaining, result.contact, result.edge_word),
        (63079, Some(71), Some(3))
    );
}

#[test]
fn wide_dominant_hit_retains_previously_accepted_progress_and_supplied_remaining_fraction() {
    for (velocity, remaining, left) in [(80 * ONE, 65536, 820), (160 * ONE, 32768, 410)] {
        let mut count = 0;
        let result = ballistic_motion_step(
            GroundPosition { x: 0, y: 0 },
            MotionVelocity { x: velocity, y: 0 },
            remaining,
            |x, y| {
                count += 1;
                assert_eq!((x, y), (count * ONE, 0));
                Ok::<_, Infallible>((count == 80).then_some(17))
            },
        )
        .unwrap();
        assert_eq!(count, 80);
        assert_eq!(result.position, GroundPosition::new(79 * ONE + 0xffff, 0));
        assert_eq!(
            (result.remaining, result.contact, result.edge_word),
            (left, Some(17), Some(2))
        );
    }
}

#[test]
fn wide_negative_fraction_preserves_floor_trial_then_final_fraction_without_substeps() {
    let mut count = 0;
    let result = ballistic_motion_step(
        GroundPosition { x: 0x4000, y: 0 },
        MotionVelocity { x: -80 * ONE, y: 0 },
        ONE as u32,
        |x, y| {
            count += 1;
            //450397 compares remaining distance BEFORE the floor trial.
            // After -79px only0.75px remains, so4503aa takes the endpoint;
            // no -80px floor query occurs for this positive-fraction origin.
            let expected = if count <= 79 {
                -count * ONE
            } else {
                -80 * ONE + 0x4000
            };
            assert_eq!((x, y), (expected, 0));
            Ok::<Option<u8>, Infallible>(None)
        },
    )
    .unwrap();
    assert_eq!(count, 80);
    assert_eq!(result.position, GroundPosition::new(-80 * ONE + 0x4000, 0));
    assert_eq!(
        (result.remaining, result.contact, result.edge_word),
        (0, None, None)
    );
}

#[test]
fn representable_signed_maxima_complete_without_storage_and_obey_derived_query_budget() {
    for raw in [i32::MAX, -i32::MAX] {
        for origin in [0, if raw < 0 { 0x8000 } else { -0x8000 }] {
            let mut count = 0_usize;
            let mut last = (0, 0);
            let result = ballistic_motion_step(
                GroundPosition::new(origin, origin),
                MotionVelocity { x: raw, y: raw },
                ONE as u32,
                |x, y| {
                    count += 1;
                    assert!(count <= MAX_BALLISTIC_MOTION_QUERIES);
                    last = (x, y);
                    Ok::<Option<u8>, Infallible>(None)
                },
            )
            .unwrap();
            assert_eq!(
                result.position,
                GroundPosition::new(origin + raw, origin + raw)
            );
            assert_eq!(last, (result.position.x, result.position.y));
            assert!(count > 65500 && count <= 65538);
            assert_eq!(result.remaining, 0);
        }
    }
    assert_eq!(MAX_BALLISTIC_MOTION_QUERIES, 2 * (32768 + 1));
}

#[test]
fn min_magnitude_endpoint_and_fraction_fail_before_any_query_while_scoped_api_stays64() {
    let zero = GroundPosition { x: 0, y: 0 };
    let never = |_, _| -> Result<Option<u8>, Infallible> { panic!("inadmissible sweep queried") };
    for velocity in [
        MotionVelocity { x: i32::MIN, y: 0 },
        MotionVelocity { x: 0, y: i32::MIN },
    ] {
        assert_eq!(
            ballistic_motion_step(zero, velocity, 65536, never),
            Err(MotionStepError::SignedMagnitudeOverflow)
        );
        assert_eq!(
            motion_step(zero, velocity, 65536, never),
            Err(MotionStepError::DisplacementExceeded {
                x: velocity.x,
                y: velocity.y,
                maximum_pixels: 64
            })
        );
    }
    for (position, velocity) in [
        (
            GroundPosition { x: i32::MAX, y: 0 },
            MotionVelocity { x: ONE, y: 0 },
        ),
        (
            GroundPosition { x: i32::MIN, y: 0 },
            MotionVelocity { x: -ONE, y: 0 },
        ),
        (
            GroundPosition { x: 0, y: i32::MAX },
            MotionVelocity { x: 0, y: ONE },
        ),
    ] {
        assert_eq!(
            ballistic_motion_step(position, velocity, 65536, never),
            Err(MotionStepError::CoordinateOverflow)
        );
    }
    assert_eq!(
        ballistic_motion_step(zero, MotionVelocity { x: i32::MIN, y: 0 }, 65537, never),
        Err(MotionStepError::RemainingOutOfRange { remaining: 65537 })
    );
    assert_eq!(
        motion_step(zero, MotionVelocity { x: 65 * ONE, y: 0 }, 65536, never),
        Err(MotionStepError::DisplacementExceeded {
            x: 65 * ONE,
            y: 0,
            maximum_pixels: 64
        })
    );
}

#[test]
fn scaled_min_velocity_is_supported_when_fraction_keeps_its_magnitude_representable() {
    let mut count = 0;
    let result = ballistic_motion_step(
        GroundPosition { x: 0, y: 0 },
        MotionVelocity { x: i32::MIN, y: 0 },
        32768,
        |_, _| {
            count += 1;
            Ok::<Option<u8>, Infallible>(None)
        },
    )
    .unwrap();
    assert_eq!(result.position, GroundPosition::new(-(16384 * ONE), 0));
    assert_eq!(count, 16384);
    let result = ballistic_motion_step(
        GroundPosition::new(i32::MAX, i32::MIN),
        MotionVelocity::new(i32::MIN, i32::MAX),
        0,
        |_, _| -> Result<Option<u8>, Infallible> { panic!("zero fraction queried") },
    )
    .unwrap();
    assert_eq!(result.position, GroundPosition::new(i32::MAX, i32::MIN));
}

#[test]
fn wide_query_failure_returns_no_committed_result_or_following_queries() {
    let mut count = 0;
    let result = ballistic_motion_step(
        GroundPosition { x: 0, y: 0 },
        MotionVelocity { x: 397 * ONE, y: 0 },
        65536,
        |x, _| {
            count += 1;
            if count == 81 {
                Err("actual late contact failure")
            } else {
                assert_eq!(x, count * ONE);
                Ok(None::<u8>)
            }
        },
    );
    assert_eq!(count, 81);
    assert_eq!(
        result,
        Err(MotionStepError::Contact("actual late contact failure"))
    );
}
