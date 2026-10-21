use super::*;

const ONE: i32 = 0x1_0000;

fn body(x: i32, y: i32) -> MovingBody {
    MovingBody {
        velocity: MotionVelocity { x, y },
        mass_94: ONE,
        tangent_bc: ONE,
    }
}

fn v(x: i32, y: i32) -> MotionVelocity {
    MotionVelocity { x, y }
}

#[test]
fn normal_axis_follows_the_edge_and_large_transfers_are_halved() {
    for edge in [1, 3] {
        let response = moving_body_contact(body(0, 0), body(2 * ONE, 3 * ONE), edge).unwrap();
        assert_eq!(response.mover, v(2 * ONE, 0x1_8000));
        assert_eq!(response.contacted, v(0, 0x1_8000));
    }
    for edge in [2, 4] {
        let response = moving_body_contact(body(0, 0), body(2 * ONE, 3 * ONE), edge).unwrap();
        assert_eq!(response.mover, v(ONE, 3 * ONE));
        assert_eq!(response.contacted, v(ONE, 0));
    }
}

#[test]
fn same_direction_early_return_still_scales_the_mover_tangent() {
    let contacted = MovingBody {
        tangent_bc: 0x8000,
        ..body(0, 5 * ONE)
    };
    let response = moving_body_contact(contacted, body(2 * ONE, 3 * ONE), 1).unwrap();
    assert_eq!(response.mover, v(ONE, 3 * ONE));
    assert_eq!(response.contacted, v(0, 5 * ONE));
    // A small scaled tangent stops even on the early return.
    let slow = MovingBody {
        tangent_bc: 0x2000,
        ..contacted
    };
    let response = moving_body_contact(slow, body(2 * ONE, 3 * ONE), 1).unwrap();
    assert_eq!(response.mover, v(0, 3 * ONE));
    // A faster mover in the same direction exchanges instead.
    let response = moving_body_contact(body(0, ONE), body(0, 3 * ONE), 1).unwrap();
    assert_eq!(response.contacted, v(0, 2 * ONE));
    assert_eq!(response.mover, v(0, 2 * ONE));
}

#[test]
fn transfer_halves_from_0x6666_and_both_bodies_take_the_stop_threshold() {
    let below = moving_body_contact(body(4 * ONE, 0), body(4 * ONE, 0x6665), 1).unwrap();
    assert_eq!(below.contacted, v(4 * ONE, 0x6665));
    assert_eq!(below.mover, v(4 * ONE, 0));
    let at = moving_body_contact(body(4 * ONE, 0), body(4 * ONE, 0x6666), 1).unwrap();
    assert_eq!(at.contacted, v(4 * ONE, 0x3333));
    assert_eq!(at.mover, v(4 * ONE, 0x3333));
    // Without a surviving tangent both small results stop.
    let stopped = moving_body_contact(body(0, 0), body(0, 0x6665), 1).unwrap();
    assert_eq!(stopped.contacted, v(0, 0));
    assert_eq!(stopped.mover, v(0, 0));
}

#[test]
fn each_body_divides_by_its_own_mass_and_bad_words_are_typed_errors() {
    let heavy = MovingBody {
        mass_94: 2 * ONE,
        ..body(0, 0)
    };
    let response = moving_body_contact(heavy, body(0, 4 * ONE), 1).unwrap();
    assert_eq!(response.contacted, v(0, ONE));
    assert_eq!(response.mover, v(0, 2 * ONE));
    let massless = MovingBody {
        mass_94: 0,
        ..body(0, 0)
    };
    assert!(matches!(
        moving_body_contact(massless, body(0, 4 * ONE), 1),
        Err(MovingContactError::Mass(_))
    ));
    for edge in [0, 5, u32::MAX] {
        assert_eq!(
            moving_body_contact(body(0, 0), body(ONE, ONE), edge),
            Err(MovingContactError::UnsupportedEdge(edge))
        );
    }
}

fn worm(mode: u32) -> ContactedWorm {
    ContactedWorm {
        mode,
        position: GroundPosition { x: 0, y: 0 },
        body: body(0, 0),
    }
}

fn mover(category: u32, mode: u32, dx: i32, dy: i32) -> ContactMover {
    ContactMover {
        category,
        mode,
        position: GroundPosition { x: dx, y: dy },
        body: body(3 * ONE, 2 * ONE),
    }
}

#[test]
fn knocked_worms_bowl_others_and_inherit_nothing_back() {
    assert_eq!(
        contacted_worm_response(worm(0x65), mover(10, 0x7d, 0, 0), 2),
        Ok(ContactedWormOutcome::Bowl {
            velocity_x: 3 * ONE,
            mode: Some(0x7d),
        })
    );
    assert_eq!(
        contacted_worm_response(worm(0x7d), mover(10, 0x7d, 0, 0), 2),
        Ok(ContactedWormOutcome::Bowl {
            velocity_x: 3 * ONE,
            mode: None,
        })
    );
    // A category-10 mover outside 7c..7e falls through to the mode test.
    assert_eq!(
        contacted_worm_response(worm(0x65), mover(10, 0x74, 0, 0), 2),
        Ok(ContactedWormOutcome::Base)
    );
}

#[test]
fn parachutes_knock_only_from_more_than_eight_pixels_and_inside_one_slope() {
    let knock = Ok(ContactedWormOutcome::Knock {
        velocity_y: 2 * ONE,
    });
    assert_eq!(
        contacted_worm_response(worm(0x65), mover(11, 0x76, 0, 0x8_0001), 1),
        knock
    );
    assert_eq!(
        contacted_worm_response(worm(0x65), mover(11, 0x76, 0x8_0000, 0x8_0001), 1),
        knock
    );
    assert_eq!(
        contacted_worm_response(worm(0x65), mover(11, 0x76, -0x8_0000, 0x8_0001), 1),
        knock
    );
    for (dx, dy) in [(0, 0x8_0000), (0x8_0001, 0x8_0001), (0, -0x10_0000)] {
        assert_eq!(
            contacted_worm_response(worm(0x65), mover(11, 0x76, dx, dy), 1),
            Ok(ContactedWormOutcome::Base)
        );
    }
}

#[test]
fn airborne_contacted_worms_exchange_momentum_and_others_use_the_base() {
    for mode in [0x76, 0x7b, 0x7c, 0x7d, 0x7e] {
        for category in [9, 13, 14, 20, 23] {
            let expected =
                moving_body_contact(worm(mode).body, mover(category, 0, 0, 0).body, 1).unwrap();
            assert_eq!(
                contacted_worm_response(worm(mode), mover(category, 0, 0, 0), 1),
                Ok(ContactedWormOutcome::Momentum(expected))
            );
        }
    }
    for mode in [0x65, 0x66, 0x75, 0x77, 0x7a, 0x7f, 0x80, 0x84] {
        assert_eq!(
            contacted_worm_response(worm(mode), mover(20, 0, 0, 0), 1),
            Ok(ContactedWormOutcome::Base)
        );
    }
    assert_eq!(
        contacted_worm_response(worm(0x7d), mover(20, 0, 0, 0), 9),
        Err(MovingContactError::UnsupportedEdge(9))
    );
}
