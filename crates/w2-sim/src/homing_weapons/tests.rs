use super::*;

#[test]
fn mortar_stops_below_vertical_before_quantizing_and_other_weapons_keep_vertical() {
    for aim in [0xfc00, 0xfe00, 0x10000, i32::MAX] {
        assert_eq!(quantized_aim(aim, true), MORTAR_MAX_AIM);
    }
    assert_eq!(quantized_aim(0x10000, false), 0x10000);
    assert_eq!(quantized_aim(-1, true), 0);
    assert_eq!(quantized_aim(0xfbff, true), 0xfa00);
}

#[test]
fn world_targets_reject_bounds_without_snapping_or_losing_fractional_world_bits() {
    let point = GroundPosition::new((1919 << 16) + 65535, (695 << 16) + 32768);
    assert_eq!(
        WorldTarget::checked(point, 1920, 696).unwrap().point(),
        point
    );
    for (x, y) in [
        (-1, 0),
        (0, -1),
        (1920 << 16, 0),
        (0, 696 << 16),
        (i32::MAX, i32::MAX),
    ] {
        assert!(WorldTarget::checked(GroundPosition { x, y }, 1920, 696).is_none());
    }
    assert!(WorldTarget::checked(GroundPosition { x: 0, y: 0 }, 0, 696).is_none());
}

#[test]
fn mortar_children_preserve_owner_target_metadata_and_consume_both_draws_in_order() {
    let profile = MortarChildren {
        count: 3,
        power_percent: 50,
        power_variation_percent: 30,
        angle_degrees: -1,
        spread_degrees: 90,
    };
    let parent = [2, 3, 0, 0, 0, 0, 123 << 16, 456 << 16, 0, 30, 3000];
    let origin = GroundPosition::new(100 << 16, 90 << 16);
    let mut random = GameRandomStreams::new(456);
    let mut expected = random;
    assert_eq!(
        profile.packet(
            parent,
            0,
            origin,
            MotionVelocity { x: 1, y: 2 },
            &mut random
        ),
        None
    );
    assert_eq!(random, expected);
    for ordinal in 1..=3 {
        let packet = profile
            .packet(
                parent,
                ordinal,
                origin,
                MotionVelocity { x: 1, y: 2 },
                &mut random,
            )
            .unwrap();
        assert_eq!(packet[0..2], parent[0..2]);
        assert_eq!(packet[6..8], parent[6..8]);
        assert_eq!(packet[9..], parent[9..]);
        assert_eq!(packet[8], u32::from(ordinal));
        expected.next_u32(GameRandomStream::State1138);
        expected.next_u32(GameRandomStream::State1138);
        assert_eq!(random, expected);
    }
    assert!(
        profile
            .packet(
                parent,
                4,
                origin,
                MotionVelocity { x: 0, y: 0 },
                &mut random
            )
            .is_none()
    );
    assert_eq!(random, expected);
}

#[test]
fn mortar_child_contact_quadrants_change_direction_even_without_spread() {
    let p = MortarChildren {
        count: 1,
        power_percent: 50,
        power_variation_percent: 0,
        angle_degrees: -1,
        spread_degrees: 0,
    };
    let mut rng = GameRandomStreams::new(7);
    for (incoming, expected) in [
        (MotionVelocity { x: 1, y: 2 }, (0, -12)),
        (MotionVelocity { x: 1, y: -2 }, (0, 12)),
        (MotionVelocity { x: 2, y: 1 }, (-12, 0)),
        (MotionVelocity { x: -2, y: 1 }, (12, 0)),
    ] {
        let packet = p
            .packet(
                [0; 11],
                1,
                GroundPosition { x: 0, y: 0 },
                incoming,
                &mut rng,
            )
            .unwrap();
        assert_eq!(
            (packet[4] as i32, packet[5] as i32),
            (expected.0 << 16, expected.1 << 16)
        );
    }
}

#[test]
fn steering_delay_expiration_does_not_steer_until_the_following_event_and_duration_resets_latch() {
    let position = GroundPosition::new(100 << 16, 100 << 16);
    let velocity = MotionVelocity { x: 0, y: -2 << 16 };
    let mut state = HomingState::new(
        GroundPosition::new(300 << 16, 100 << 16),
        HomingProfile {
            kind: 1,
            delay_ms: 21,
            duration_ms: 21,
        },
    );
    let original = state;
    for (delay, expired) in [(1, false), (0, true)] {
        let step = state
            .advance(position, velocity, false, 0, |_, _| {
                panic!("missile has no terrain probe")
            })
            .unwrap();
        assert_eq!(step.velocity, velocity);
        assert!(!step.wrote_velocity);
        assert_eq!(step.delay_expired, expired);
        assert_eq!(state.delay_ms, delay);
        assert_eq!(state.remaining_ms, original.remaining_ms);
    }
    let step = state
        .advance(position, velocity, false, 0, |_, _| false)
        .unwrap();
    assert!(step.wrote_velocity);
    assert!(step.velocity.x > 0);
    assert_eq!(state.remaining_ms, 1);
    state
        .advance(position, velocity, false, 0, |_, _| false)
        .unwrap();
    assert_eq!(state.remaining_ms, 0);
    assert!(!state.initialized);
    assert!(
        !state
            .advance(position, velocity, false, 0, |_, _| false)
            .unwrap()
            .wrote_velocity
    );
}

#[test]
fn submerged_pigeon_disables_mode_before_delay_or_probe_but_missile_mask_retains_steering() {
    let profile = HomingProfile {
        kind: 2,
        delay_ms: 20,
        duration_ms: 100,
    };
    let point = GroundPosition::new(30 << 16, 40 << 16);
    let velocity = MotionVelocity { x: 1 << 16, y: 0 };
    let mut pigeon = HomingState::new(point, profile);
    pigeon
        .advance(point, velocity, true, 0x400000, |_, _| {
            panic!("disabled before query")
        })
        .unwrap();
    assert_eq!(pigeon.mode, 0);
    assert_eq!(pigeon.delay_ms, 20);
    assert_eq!(pigeon.remaining_ms, 100);
    pigeon
        .advance(point, velocity, false, 0, |_, _| {
            panic!("mode stays disabled")
        })
        .unwrap();
    assert_eq!(pigeon.delay_ms, 20);
    let mut missile = HomingState::new(
        point,
        HomingProfile {
            kind: 1,
            delay_ms: 0,
            duration_ms: 40,
        },
    );
    missile
        .advance(
            GroundPosition { x: 0, y: 0 },
            velocity,
            true,
            0xa45e00,
            |_, _| false,
        )
        .unwrap();
    assert_eq!(missile.mode, 2);
    assert_eq!(missile.remaining_ms, 20);
}

#[test]
fn pigeon_obstacle_probe_is_bounded_ordered_and_changes_heading_without_rng() {
    let position = GroundPosition::new(100 << 16, 100 << 16);
    let target = GroundPosition::new(500 << 16, 100 << 16);
    let velocity = MotionVelocity { x: 10 << 16, y: 0 };
    let make = || {
        HomingState::new(
            target,
            HomingProfile {
                kind: 2,
                delay_ms: 0,
                duration_ms: 100,
            },
        )
    };
    let mut clear = make();
    let mut blocked = make();
    let mut queries = [(0, 0); 256];
    let mut query_count = 0;
    let free = clear
        .advance(position, velocity, false, 0, |_, _| false)
        .unwrap();
    let changed = blocked
        .advance(position, velocity, false, 0, |x, y| {
            queries[query_count] = (x, y);
            query_count += 1;
            x >= 120 && (90..=110).contains(&y)
        })
        .unwrap();
    assert_eq!(
        &queries[..8],
        &[
            (100, 95),
            (100, 105),
            (100, 90),
            (100, 110),
            (100, 85),
            (100, 115),
            (100, 80),
            (100, 120)
        ]
    );
    assert!(query_count <= 23);
    assert_eq!(free.velocity.y, 0);
    assert_ne!(free.velocity, changed.velocity);
    assert!(changed.velocity.y < 0);
    assert!(changed.velocity.x.abs() <= 0x100000 && changed.velocity.y.abs() <= 0x100000);
}

#[test]
fn direct_steering_retains_latched_velocity_and_clamps_proportionally_at_sixteen() {
    let mut state = HomingState::new(
        GroundPosition::new(1000 << 16, 1000 << 16),
        HomingProfile {
            kind: 1,
            delay_ms: 0,
            duration_ms: 100,
        },
    );
    let position = GroundPosition::new(100 << 16, 100 << 16);
    let first = state
        .advance(
            position,
            MotionVelocity::new(16 << 16, 8 << 16),
            false,
            0,
            |_, _| false,
        )
        .unwrap();
    assert_eq!(first.velocity.x, 16 << 16);
    assert!(first.velocity.y > 8 << 16);
    let next = state
        .advance(
            position,
            MotionVelocity::new(-10 << 16, -10 << 16),
            false,
            0,
            |_, _| false,
        )
        .unwrap();
    assert!(next.velocity.x > 0 && next.velocity.y > 0);
    assert_eq!(next.velocity, state.steering_velocity);
}

#[test]
fn child_vertical_velocity_negates_after_fixed_multiply_at_the_original_negative_fraction_boundary()
{
    let mut random = GameRandomStreams::new(123);
    let child = MortarChildren {
        count: 3,
        power_percent: 50,
        power_variation_percent: 30,
        angle_degrees: -1,
        spread_degrees: 90,
    };
    let packet = child
        .packet(
            [2, 3, 0, 0, 0, 0, 123 << 16, 456 << 16, 0, 30, 3000],
            1,
            GroundPosition::new(100 << 16, 90 << 16),
            MotionVelocity::new(65536, 131072),
            &mut random,
        )
        .unwrap();
    assert_eq!(packet[4], 219696);
    assert_eq!(packet[5] as i32, -750864);
    assert_eq!(random.states().state_1138, 1868869221);
}
