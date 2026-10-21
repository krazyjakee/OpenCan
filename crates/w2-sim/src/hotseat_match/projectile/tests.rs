use super::*;
use crate::terrain::{MaskLayout, MonoMask};
use crate::worm_movement::MovementTerrain;
use core::convert::Infallible;

mod wide;

const ONE: i32 = 65536;
struct Contacts<'a> {
    terrain: MovementTerrain<'a>,
    query_velocities: [MotionVelocity; 32],
    count: usize,
    stores: usize,
}
impl ProjectileContacts for Contacts<'_> {
    type Error = Infallible;
    fn prepare(&mut self, _: &BallisticBody) -> Result<(), Self::Error> {
        Ok(())
    }
    fn query(
        &mut self,
        body: &BallisticBody,
        position: GroundPosition,
    ) -> Result<Option<ContactBody>, Self::Error> {
        if self.count < 32 {
            self.query_velocities[self.count] = body.velocity;
        }
        self.count += 1;
        Ok(self
            .terrain
            .contact(position)
            .unwrap()
            .then_some(ContactBody {
                slot: 18,
                category: 18,
                velocity: MotionVelocity { x: 0, y: 0 },
            }))
    }
    fn set_contact_velocity(&mut self, slot: usize, velocity: MotionVelocity) {
        assert_eq!(slot, 18);
        assert_eq!(velocity, MotionVelocity { x: 0, y: 0 });
        self.stores += 1;
    }
}
fn contacts(rows: &[u8]) -> Contacts<'_> {
    Contacts {
        terrain: MovementTerrain::new(
            MonoMask::new(MaskLayout::packed(32, 32).unwrap(), rows).unwrap(),
            MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &[1]).unwrap(),
            0,
            0,
        ),
        query_velocities: [MotionVelocity { x: 0, y: 0 }; 32],
        count: 0,
        stores: 0,
    }
}
fn body(
    grenade: bool,
    position: GroundPosition,
    velocity: MotionVelocity,
    fuse: i32,
) -> BallisticBody {
    BallisticBody::new(
        [
            1,
            1,
            position.x as u32,
            position.y as u32,
            velocity.x as u32,
            velocity.y as u32,
            0,
            0,
            0,
            30,
            fuse as u32,
        ],
        BallisticProfile {
            force_velocity_percent: 100,
            force_wind_percent: if grenade { 0 } else { 100 },
            force_random_percent: 0,
            force_gravity_percent: 100,
            bounce_percent: if grenade { 0 } else { 1 },
            friction_percent: if grenade { 100 } else { 0 },
            collision_mask: 0xe44e00,
            impact_detonation_mask: if grenade { 0 } else { 1 << 18 },
            primary_fuse_ms: if grenade { 0 } else { 9000 },
            secondary_fuse_ms: 0,
            late_fuse_notice: grenade,
        },
        25,
    )
}
fn forces() -> ProjectileForces {
    ProjectileForces {
        vertical: 0x3d70,
        horizontal: 0x1234,
        friction_byte: 25,
        registry_counter: 0,
        registry_slot: 0,
        dry_boundary: 696,
        deletion_boundary: 896,
    }
}

#[test]
fn projectile_contact_detonates_bazooka_and_reflects_grenade_with_packet_bounce() {
    let mut rows = [0; 128];
    rows[40..44].fill(0xff);
    let mut random = GameRandomStreams::new(0);
    for grenade in [false, true] {
        let mut projectile = body(
            grenade,
            GroundPosition::new(4 * ONE, 9 * ONE),
            MotionVelocity { x: ONE, y: 2 * ONE },
            3000,
        );
        let mut world = contacts(&rows);
        let report = projectile
            .advance(forces(), &mut random, &mut world)
            .unwrap();
        if grenade {
            assert_eq!(report.bounces, 1);
            assert!(!report.exploded);
            assert!(projectile.velocity.y < 0);
            assert_eq!(world.stores, 1);
            assert_eq!(projectile.primary_fuse_ms, 2980);
        } else {
            assert!(report.exploded);
            assert!(!projectile.enabled);
            assert_eq!(world.stores, 0);
        }
    }
}

#[test]
fn fuse_expiry_waits_until_following_accepted_tick_and_boundary_removal_precedes_blast() {
    let rows = [0; 128];
    let mut world = contacts(&rows);
    let mut random = GameRandomStreams::new(7);
    let mut projectile = body(
        true,
        GroundPosition::new(4 * ONE, 4 * ONE),
        MotionVelocity { x: 0, y: 0 },
        20,
    );
    let report = projectile
        .advance(forces(), &mut random, &mut world)
        .unwrap();
    assert!(!report.exploded);
    assert_eq!(report.late_fuse_notice, Some(0));
    assert_eq!(random.states().state_1138, 0x9ccc_40fc);
    assert_eq!(projectile.primary_fuse_ms, 0);
    assert!(
        projectile
            .advance(forces(), &mut random, &mut world)
            .unwrap()
            .exploded
    );
    let mut below = body(
        true,
        GroundPosition::new(4 * ONE, 896 * ONE),
        MotionVelocity { x: 0, y: 0 },
        0,
    );
    let report = below.advance(forces(), &mut random, &mut world).unwrap();
    assert!(report.removed_below_boundary);
    assert!(!report.exploded);
}

#[test]
fn shallow_water_skip_precedes_dry_force_and_submerged_body_freezes_fuse() {
    let rows = [0; 128];
    let mut world = contacts(&rows);
    let mut random = GameRandomStreams::new(0);
    let mut skip = body(
        true,
        GroundPosition::new(4 * ONE, 697 * ONE),
        MotionVelocity { x: 7 * ONE, y: ONE },
        3000,
    );
    let report = skip.advance(forces(), &mut random, &mut world).unwrap();
    assert!(report.skipped_water);
    assert_eq!(skip.wet_word, 0);
    assert_eq!(skip.velocity.y, -ONE + 0x3d70);
    assert_eq!(skip.primary_fuse_ms, 2980);
    let mut sink = body(
        true,
        GroundPosition::new(4 * ONE, 697 * ONE),
        MotionVelocity { x: ONE, y: 3 * ONE },
        3000,
    );
    let report = sink.advance(forces(), &mut random, &mut world).unwrap();
    assert!(report.water_changed);
    assert!(!report.skipped_water);
    assert_eq!(sink.wet_word, 1);
    assert_eq!(sink.primary_fuse_ms, 3000);
    assert_eq!(sink.velocity.y, fixed_mul(3 * ONE, 0xcccc) + 0x3d70);
}

#[test]
fn horizontal_force_query_observes_vertical_store_before_velocity_scale() {
    let rows = [0; 128];
    let mut world = contacts(&rows);
    let mut random = GameRandomStreams::new(0);
    let mut projectile = body(
        false,
        GroundPosition::new(4 * ONE, 4 * ONE),
        MotionVelocity { x: ONE, y: ONE },
        3000,
    );
    projectile
        .advance(forces(), &mut random, &mut world)
        .unwrap();
    assert_eq!(
        world.query_velocities[0],
        MotionVelocity::new(ONE, ONE + 0x3d70)
    );
}

#[test]
fn actual_floor_response_consumes_contact_draw_before_event_draws_and_grave_base_has_none() {
    let mut rows = [0; 128];
    rows[40..44].fill(255);
    let mut projectile = body(
        true,
        GroundPosition::new(4 * ONE, 9 * ONE),
        MotionVelocity { x: ONE, y: 2 * ONE },
        3000,
    );
    let mut random = GameRandomStreams::new(123);
    let mut expected = random;
    expected.next_u32(GameRandomStream::State1138);
    let report = projectile
        .advance_physics(forces(), &mut random, &mut contacts(&rows))
        .unwrap();
    assert_eq!(report.bounces, 1);
    assert_eq!(
        random, expected,
        "floor edge3 consumes exactly one contact draw even at zero chance"
    );
    expected.next_u32(GameRandomStream::State1138);
    expected.next_u32(GameRandomStream::State1138);
    projectile.advance_event(forces(), &mut random);
    assert_eq!(
        random, expected,
        "ordinary event perturbation follows the contact draw"
    );

    let mut grave =
        crate::hotseat_match::Grave::new(GroundPosition::new(4 * ONE, 9 * ONE), 1, 1, 25);
    grave.body.velocity = MotionVelocity { x: ONE, y: 2 * ONE };
    let before = random;
    assert!(grave.body.contact.is_none());
    grave
        .body
        .advance_physics(forces(), &mut random, &mut contacts(&rows))
        .unwrap();
    assert_eq!(
        random, before,
        "grave base414600 never runs projectile4363a0's chance branch"
    );
}

#[test]
fn impact_category_and_mode2_bypass_the_mode3_floor_draw() {
    let mut rows = [0; 128];
    rows[40..44].fill(255);
    for impact in [true, false] {
        let mut projectile = body(
            false,
            GroundPosition::new(4 * ONE, 9 * ONE),
            MotionVelocity { x: ONE, y: 2 * ONE },
            3000,
        );
        if !impact {
            projectile.profile.impact_detonation_mask = 0;
            projectile.contact = None;
        }
        let mut random = GameRandomStreams::new(123);
        let before = random;
        projectile
            .advance_physics(forces(), &mut random, &mut contacts(&rows))
            .unwrap();
        assert_eq!(random, before);
        assert_eq!(projectile.detonation_requested, impact);
    }
}

#[test]
fn borrowed_contact_boundary_delegates_the_same_sweeps_queries_and_draws() {
    let mut rows = [0; 128];
    rows[40..44].fill(255);
    for impact in [false, true] {
        let original = body(
            !impact,
            GroundPosition::new(4 * ONE, 9 * ONE),
            MotionVelocity { x: ONE, y: 2 * ONE },
            3000,
        );
        let mut ordinary = original;
        let mut delegated = original;
        let mut ordinary_random = GameRandomStreams::new(123);
        let mut delegated_random = ordinary_random;
        let mut ordinary_world = contacts(&rows);
        let mut delegated_world = contacts(&rows);
        let ordinary_report = ordinary
            .advance_physics(forces(), &mut ordinary_random, &mut ordinary_world)
            .unwrap();
        let mut observed = 0;
        let delegated_report = delegated
            .advance_physics_with_contact(
                forces(),
                &mut delegated_world,
                |body, world, hit, edge| {
                    observed += 1;
                    assert_eq!((hit.category, edge), (18, 3));
                    // The boundary itself has not admitted this impact. A second
                    // remaining sweep observes the detonation from our first call.
                    assert_eq!(body.detonation_requested, impact && observed > 1);
                    assert_eq!(body.enabled, !(impact && observed > 1));
                    Ok(body.respond_to_contact(hit, edge, &mut delegated_random, world))
                },
            )
            .unwrap();
        assert_eq!(observed, if impact { 2 } else { 1 });
        assert_eq!(delegated, ordinary);
        assert_eq!(delegated_random, ordinary_random);
        assert_eq!(delegated_report, ordinary_report);
        assert_eq!(delegated_world.count, ordinary_world.count);
        assert_eq!(
            delegated_world.query_velocities,
            ordinary_world.query_velocities
        );
        assert_eq!(delegated_world.stores, ordinary_world.stores);
    }
}

#[test]
fn installed_contact_prefix_can_detonate_before_the_base_response_or_any_chance_draw() {
    let mut rows = [0; 128];
    rows[40..44].fill(255);
    let mut projectile = body(
        true,
        GroundPosition::new(4 * ONE, 9 * ONE),
        MotionVelocity { x: ONE, y: 2 * ONE },
        3000,
    );
    let mut world = contacts(&rows);
    let mut visits = 0;
    let report = projectile
        .advance_physics_with_contact(forces(), &mut world, |body, _, hit, edge| {
            visits += 1;
            assert_eq!((hit.category, edge), (18, 3));
            body.enabled = false;
            body.detonation_requested = true;
            body.velocity = MotionVelocity { x: 0, y: 0 };
            Ok(false)
        })
        .unwrap();
    assert_eq!(visits, 1);
    assert_eq!(report.bounces, 0);
    assert_eq!(world.stores, 0);
    assert!(projectile.detonation_requested);
}

#[test]
fn nonzero_response_uses_the_same_position_registry_and_clears_sleep_only_on_acceptance() {
    for blocked in [false, true] {
        let mut rows = [0; 128];
        if blocked {
            rows[8 * 4] = 1 << 5;
            rows[10 * 4] = 1 << 5;
        }
        let mut projectile = body(
            true,
            GroundPosition::new(4 * ONE, 9 * ONE),
            MotionVelocity { x: ONE, y: 2 * ONE },
            3000,
        );
        projectile.sleeping = 0xabcdef01;
        let initial = projectile;
        let mut world = contacts(&rows);
        projectile
            .base_contact_with_position(
                ContactBody {
                    slot: 18,
                    category: 18,
                    velocity: MotionVelocity { x: 0, y: 0 },
                },
                2,
                1,
                &mut world,
            )
            .unwrap();
        assert_eq!(world.count, if blocked { 2 } else { 1 });
        assert_eq!(world.stores, 1);
        assert_eq!(
            projectile.position,
            if blocked {
                initial.position
            } else {
                GroundPosition::new(5 * ONE, 8 * ONE)
            }
        );
        assert_eq!(
            projectile.sleeping,
            if blocked { initial.sleeping } else { 0 }
        );
        assert_eq!(projectile.motion, initial.motion);
        assert_eq!(projectile.angular_phase, initial.angular_phase);
        assert_eq!(projectile.angular_velocity, initial.angular_velocity);
        assert_eq!(projectile.primary_fuse_ms, initial.primary_fuse_ms);
        assert_eq!(projectile.secondary_fuse_ms, initial.secondary_fuse_ms);
        assert_eq!(
            projectile.velocity.y,
            if blocked {
                crate::fixed_word::fixed_mul(initial.velocity.y, initial.motion.contact_bc)
            } else {
                initial.velocity.y
            }
        );
    }
}

#[test]
fn held_physics_skips_before_wake_and_shared_impulse_preserves_nonmotion_words() {
    let rows = [0; 128];
    for held in [1, u32::MAX] {
        let mut projectile = body(
            true,
            GroundPosition::new(4 * ONE, 9 * ONE),
            MotionVelocity { x: ONE, y: 2 * ONE },
            3000,
        );
        projectile.held_word = held;
        projectile.sleeping = 0x87654321;
        projectile.active_force = 17;
        projectile.angular_velocity = -123;
        projectile.angular_phase = 0x12345678;
        let before = projectile;
        let mut random = GameRandomStreams::new(123);
        let initial_random = random;
        let mut world = contacts(&rows);
        let report = projectile
            .advance_physics(forces(), &mut random, &mut world)
            .unwrap();
        assert_eq!(report, BallisticReport::default());
        assert_eq!(world.count, 0);
        assert_eq!(world.stores, 0);
        assert_eq!(projectile, before);
        assert_eq!(random, initial_random);
        assert!(!projectile.add_impulse(MotionVelocity { x: ONE, y: -ONE }, 1234));
        assert_eq!(projectile, before);
    }
    let mut projectile = body(
        true,
        GroundPosition { x: 0, y: 0 },
        MotionVelocity { x: 17, y: 23 },
        3000,
    );
    projectile.impulse_scale = ONE / 2;
    projectile.sleeping = 0x87654321;
    projectile.active_force = 17;
    projectile.angular_velocity = i32::MAX;
    projectile.angular_phase = 0x12345678;
    let before = projectile;
    assert!(projectile.add_impulse(MotionVelocity::new(-3 * ONE, 5 * ONE), 1));
    assert_eq!(
        projectile.velocity,
        MotionVelocity::new(17 - 3 * ONE / 2, 23 + 5 * ONE / 2)
    );
    assert_eq!(projectile.angular_velocity, i32::MIN);
    assert_eq!(projectile.sleeping, before.sleeping);
    assert_eq!(projectile.active_force, before.active_force);
    assert_eq!(projectile.angular_phase, before.angular_phase);
    assert_eq!(projectile.position, before.position);
    assert_eq!(projectile.primary_fuse_ms, before.primary_fuse_ms);
}
