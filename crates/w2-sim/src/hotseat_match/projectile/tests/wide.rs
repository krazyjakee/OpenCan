use super::*;

#[test]
fn actual_ballistic_visit_sweeps_wide_incoming_velocity_before_tail32_and_keeps_event_rng_order() {
    for incoming in [
        65 * ONE,
        80 * ONE,
        397 * ONE,
        -80 * ONE,
        -397 * ONE,
        -5_258_384,
        -26_015_224,
    ] {
        let mut projectile = body(
            true,
            GroundPosition::new(4 * ONE, 4 * ONE),
            MotionVelocity { x: 0, y: incoming },
            3000,
        );
        let mut random = GameRandomStreams::new(7);
        let before = random;
        let mut expected = random;
        expected.next_u32(GameRandomStream::State1138);
        expected.next_u32(GameRandomStream::State1138);
        let rows = [0; 128];
        let mut world = contacts(&rows);
        let force = ProjectileForces {
            vertical: 0,
            horizontal: 0,
            ..forces()
        };
        let angular = angular_motion_words(AngularMotionInput {
            velocity: MotionVelocity { x: 0, y: incoming },
            coefficient_98: 0x10_0000,
            previous_e0: 0,
            previous_d4: 0,
        })
        .unwrap();
        let physics = projectile
            .advance_physics(force, &mut random, &mut world)
            .unwrap();
        assert_eq!(
            projectile.position,
            GroundPosition::new(4 * ONE, 4 * ONE + incoming)
        );
        assert_eq!(
            projectile.velocity,
            MotionVelocity::new(0, incoming.clamp(-32 * ONE, 32 * ONE))
        );
        assert_eq!(
            (projectile.angular_velocity, projectile.angular_phase),
            (angular.word_e0, angular.word_d4)
        );
        assert_eq!(physics.sweeps, 1);
        assert_eq!(physics.bounces, 0);
        assert!(world.count > 64);
        assert_eq!(
            world.query_velocities[0],
            MotionVelocity { x: 0, y: incoming }
        );
        assert_eq!(world.stores, 0);
        assert_eq!(
            random, before,
            "the physics visit introduces no random words"
        );
        let event = projectile.advance_event(force, &mut random);
        assert!(!event.exploded && !event.removed_below_boundary);
        assert_eq!(projectile.primary_fuse_ms, 2980);
        assert_eq!(
            random, expected,
            "the existing event's two1138 draws stay ordered after physics"
        );
    }
}
