use super::*;
use crate::test_support::Trace;

mod action;
mod original_cases;
mod principals;

fn candidate(entity: u32, x: i32, y: i32) -> ContactCandidate {
    ContactCandidate {
        entity,
        category: 9,
        position: [x, y],
        filtered: false,
    }
}

fn prod() -> ProdProfile {
    ProdProfile {
        damage: 7,
        strength: 10,
        angle_degrees: 90,
    }
}

#[test]
fn canonical_melee_identity_is_independent_of_task_classes() {
    assert_eq!(MeleeId::from_raw(13), Some(MeleeId::FirePunch));
    assert_eq!(MeleeId::from_raw(14), Some(MeleeId::DragonBall));
    assert_eq!(MeleeId::from_raw(16), Some(MeleeId::Prod));
    assert_eq!(MeleeId::from_raw(28), Some(MeleeId::BaseballBat));
    assert_eq!(
        MeleeId::from_raw(0x14),
        None,
        "Dragon Ball's task class is not its weapon ID"
    );
    assert_eq!(MeleeId::from_raw(0x6c), None);
    assert_eq!(MeleeId::Prod.discriminators(), [4, 8, 0]);
}

#[test]
fn checked_profiles_accept_configured_damage_without_changing_weapon_identity() {
    for id in MeleeId::ALL {
        let profile = MeleeProfile::initialized(id);
        assert_eq!(profile.checked(id.factory_kind()), Ok(profile));
        assert_eq!(profile.checked([1, 1]), Err(MeleeProfileError::FactoryKind));
    }
    let profile = MeleeProfile::Prod(ProdProfile {
        damage: 255,
        strength: 255,
        angle_degrees: 255,
    });
    assert_eq!(profile.checked([4, 8]), Ok(profile));
    assert_eq!(
        MeleeProfile::Prod(ProdProfile {
            damage: 256,
            ..prod()
        })
        .checked([4, 8]),
        Err(MeleeProfileError::ByteSetting)
    );
    let MeleeProfile::DragonBall(mut dragon) = MeleeProfile::initialized(MeleeId::DragonBall)
    else {
        panic!()
    };
    dragon.active_ms = 65535;
    assert!(MeleeProfile::DragonBall(dragon).checked([4, 3]).is_ok());
    dragon.active_ms = 65536;
    assert_eq!(
        MeleeProfile::DragonBall(dragon).checked([4, 3]),
        Err(MeleeProfileError::Lifetime)
    );
}

#[test]
fn ordinary_melee_aim_produces_the_original_packet_not_screen_velocity() {
    for id in [MeleeId::BaseballBat, MeleeId::Kamikaze] {
        let profile = MeleeProfile::initialized(id);
        for facing in [-1, 1] {
            assert_eq!(profile.packet_direction(0, facing), Ok([0, 65536]));
            assert_eq!(
                profile.packet_direction(0x8000, facing),
                Ok([facing * 65536, 0])
            );
            assert_eq!(profile.packet_direction(0x10000, facing), Ok([0, -65536]));
        }
    }
    assert_eq!(
        MeleeProfile::initialized(MeleeId::DragonBall).packet_direction(0x4000, -1),
        Ok([-65536, 0])
    );
    for id in [MeleeId::FirePunch, MeleeId::Prod] {
        assert_eq!(
            MeleeProfile::initialized(id).packet_direction(0x4000, -1),
            Ok([0, 0])
        );
    }
}

#[test]
fn dragon_ball_moves_before_expiration_and_never_contacts_on_terminal_visit() {
    let MeleeProfile::DragonBall(mut profile) = MeleeProfile::initialized(MeleeId::DragonBall)
    else {
        panic!()
    };
    profile.active_ms = 41;
    let mut packet = [0; 11];
    packet[2] = 100 << 16;
    packet[3] = 70 << 16;
    packet[4] = -65536;
    let mut task = DragonBallTask::new(profile, packet);
    assert!(task.begin_visit());
    assert_eq!(
        (task.position, task.phase, task.remaining_ms),
        ([94 << 16, 70 << 16], 0x1999, 21)
    );
    assert!(task.begin_visit());
    assert_eq!(task.remaining_ms, 1);
    assert!(!task.begin_visit());
    assert_eq!(
        (task.position, task.phase, task.remaining_ms),
        ([82 << 16, 70 << 16], 0x1999 * 3, 0)
    );
    assert_eq!(task.presentation().resource, profile.resource | 0x40000);
    task.position[0] = -32 << 16;
    assert!(!task.beyond_horizontal_limit(0, 1920 << 16));
    task.position[0] -= 1;
    assert!(task.beyond_horizontal_limit(0, 1920 << 16));
}

#[test]
fn attack_trails_consume_only_the_four_existing113c_draws_in_original_order() {
    use crate::random::{GameRandomStream, GameRandomStreams};
    let mut random = GameRandomStreams::new(7);
    let mut expected = random;
    let draws = core::array::from_fn::<_, 4, _>(|_| {
        (expected.next_u32(GameRandomStream::State113c) & 0xffff) as i32
    });
    let trail = MeleeTrail::fire_punch([100 << 16, 200 << 16], &mut random);
    assert_eq!(
        trail.words(),
        [
            0xc0000,
            (100 << 16) + draws[3] * 4 - 0x20000,
            (200 << 16) + draws[2] * 4 - 0x20000,
            0,
            draws[1] - 0x8000,
            draws[0] - 0x8000,
            0,
            0,
            0x1f9,
            0,
            0x10000,
            0x51e
        ]
    );
    assert_eq!(random.states(), expected.states());
    let before = random;
    let a = MeleeTrail::kamikaze([0, 0], &mut random);
    let mut mirrored = before;
    let b = MeleeTrail::fire_punch([0, 0], &mut mirrored);
    assert_eq!(a.layer, 0x60000);
    assert_eq!(
        a.position,
        [b.position[0] + 0x20000, b.position[1] + 0x20000]
    );
    assert_eq!(a.velocity, b.velocity);
    assert_eq!(random.states(), mirrored.states());
}

#[test]
fn kamikaze_direction_thresholds_diagonal_speed_and_pixel_rounding_are_exact() {
    for (input, expected) in [
        ([0x8000, -0x8000], [0, 0]),
        ([0x8001, 0], [65536, 0]),
        ([-0x8001, 0], [-65536, 0]),
        ([65536, -65536], [39321, -39321]),
        ([-65536, 65536], [-39321, 39321]),
    ] {
        assert_eq!(kamikaze_direction(input), expected);
    }
    assert_eq!(
        kamikaze_next_position([(100 << 16) + 17, (200 << 16) + 65535], [39321, -39321]),
        [(100 << 16) + 39321 * 16, (200 << 16) - 39321 * 16]
    );
    assert_eq!(
        kamikaze_entry_position([-1, -1], false, false),
        [-65536, -65536]
    );
    assert_eq!(
        kamikaze_entry_position([-1, -1], true, false),
        [24 << 16, 24 << 16]
    );
    assert_eq!(
        kamikaze_entry_position([2000 << 16, 900 << 16], true, false),
        [1896 << 16, 672 << 16]
    );
    assert_eq!(
        kamikaze_entry_position([-1, -1], false, true),
        [-65536, 24 << 16]
    );
}

#[test]
fn kamikaze_terrain_erasure_stops_before_the_timer_expiration_visit() {
    let MeleeProfile::Kamikaze(mut profile) = MeleeProfile::initialized(MeleeId::Kamikaze) else {
        panic!()
    };
    profile.dig_ms = 41;
    let mut action = KamikazeAction::new(profile);
    assert!(action.advance_dig());
    assert_eq!(action.remaining_dig_ms, 21);
    assert!(action.advance_dig());
    assert_eq!(action.remaining_dig_ms, 1);
    assert!(!action.advance_dig());
    assert_eq!(action.remaining_dig_ms, 0);
    assert!(!action.advance_dig());
}

#[test]
fn prod_mirrors_contact_and_impulse_and_keeps_strict_fractional_edges() {
    for facing in [-1, 1] {
        let spec = prod().contact([100 << 16, 200 << 16], facing).unwrap();
        assert_eq!(spec.center, [(100 + facing * 6) << 16, 200 << 16]);
        assert_eq!(spec.impulse, [facing * 65536, 0]);
        let [x, y] = spec.center;
        assert!(
            spec.hit_for(0, candidate(1, x + (12 << 16) - 1, y))
                .is_some()
        );
        assert!(spec.hit_for(0, candidate(1, x + (12 << 16), y)).is_none());
        assert!(spec.hit_for(0, candidate(1, x - (12 << 16), y)).is_none());
        assert!(
            spec.hit_for(0, candidate(1, x, y + (12 << 16) - 1))
                .is_some()
        );
        assert!(spec.hit_for(0, candidate(1, x, y + (12 << 16))).is_none());
        assert!(spec.hit_for(0, candidate(0, x, y)).is_none());
        let mut moving = candidate(1, x, y);
        moving.filtered = true;
        assert!(spec.hit_for(0, moving).is_none());
    }
}

#[test]
fn bat_uses_actual_packet_direction_and_its_distinct_volume_and_payload() {
    let spec = BatProfile {
        damage: 30,
        strength: 20,
    }
    .contact([0, 0], -1, [-46340, -46340])
    .unwrap();
    assert_eq!(spec.center, [-26 << 16, 0]);
    assert_eq!(spec.half_extent, [26 << 16, 30 << 16]);
    let hit = spec.hit_for(7, candidate(2, -1, -(30 << 16) + 1)).unwrap();
    assert_eq!(hit.words(), [6, -26 << 16, 0, -92680, -92680, 30]);
    assert!(spec.hit_for(7, candidate(2, 0, 0)).is_none());
    assert!(spec.hit_for(7, candidate(2, -1, -(30 << 16))).is_none());
}

#[test]
fn terrain_is_always_excluded_and_category_shift_uses_low_five_bits() {
    let mut spec = prod().contact([0, 0], 1).unwrap();
    spec.category_mask = u32::MAX;
    let mut target = candidate(1, 0, 0);
    target.category = 18;
    assert!(spec.hit_for(0, target).is_none());
    target.category = 50;
    assert!(spec.hit_for(0, target).is_none());
    target.category = 41;
    assert!(spec.hit_for(0, target).is_some());
}

#[test]
fn area_mode_has_original_near_plateau_and_integer_manhattan_falloff() {
    let mut spec = prod().contact([0, 0], 1).unwrap();
    spec.center = [0, 0];
    spec.direct = false;
    spec.damage = 24;
    // Source and virtualf0 gates apply only to direct mode.
    let mut target = candidate(0, 7 << 16, 0);
    target.filtered = true;
    assert_eq!(spec.hit_for(0, target).unwrap().damage, 24);
    target.position[0] = 8 << 16;
    assert_eq!(spec.hit_for(0, target).unwrap().damage, 20);
    target.position = [11 << 16, 11 << 16];
    assert_eq!(spec.hit_for(0, target).unwrap().damage, 6);
}

#[derive(Default)]
struct World {
    candidates: [Option<ContactCandidate>; 4],
    /// Four candidates can each emit one receiver, sound and effect.
    events: Trace<(u32, u32), 12>,
    move_after_first: bool,
    sounds: Trace<(u32, u32), 12>,
}

impl MeleeContacts for World {
    type Cursor = usize;
    type Error = ();
    fn begin(&mut self) -> Result<usize, ()> {
        Ok(0)
    }
    fn next(&mut self, cursor: &mut usize) -> Result<Option<ContactCandidate>, ()> {
        while *cursor < self.candidates.len() {
            let next = self.candidates[*cursor];
            *cursor += 1;
            if next.is_some() {
                return Ok(next);
            }
        }
        Ok(None)
    }
    fn hit(&mut self, _: u32, target: u32, _: ContactHit) -> Result<(), ()> {
        self.events.push((0x426, target));
        if self.move_after_first {
            self.candidates[1].as_mut().unwrap().position = [1000 << 16, 0];
        }
        Ok(())
    }
    fn sound(&mut self, _: u32, cue: u32, kind: u32) -> Result<(), ()> {
        self.sounds.push((cue, kind));
        self.events.push((1, cue));
        Ok(())
    }
    fn effect(&mut self, _: u32, _: [i32; 2], resource: u32) -> Result<(), ()> {
        self.events.push((2, resource));
        Ok(())
    }
}

#[test]
fn all_contacts_apply_in_live_order_with_effects_after_each_receiver() {
    let spec = BatProfile {
        damage: 30,
        strength: 20,
    }
    .contact([0, 0], 1, [65536, 0])
    .unwrap();
    let mut world = World {
        candidates: [
            Some(candidate(4, 1, 0)),
            Some(candidate(2, 2, 0)),
            None,
            None,
        ],
        ..World::default()
    };
    assert_eq!(visit_contacts(&mut world, 0, spec).unwrap().deliveries, 2);
    assert_eq!(
        world.events,
        [
            (0x426, 4),
            (1, 0x41),
            (2, 0x1fa),
            (0x426, 2),
            (1, 0x41),
            (2, 0x1fa)
        ]
    );
    assert_eq!(world.sounds, [(0x41, 3), (0x41, 3)]);
    world.events.clear();
    world.move_after_first = true;
    assert_eq!(visit_contacts(&mut world, 0, spec).unwrap().deliveries, 1);
    assert_eq!(world.events, [(0x426, 4), (1, 0x41), (2, 0x1fa)]);
}

#[test]
fn zero_damage_prod_still_delivers_the_authoritative_impulse_receiver() {
    let MeleeProfile::Prod(profile) = MeleeProfile::initialized(MeleeId::Prod) else {
        panic!()
    };
    let spec = profile.contact([0, 0], 1).unwrap();
    assert_eq!(spec.damage, 0);
    assert_ne!(spec.impulse, [0, 0]);
    let mut world = World {
        candidates: [Some(candidate(1, 12 << 16, 0)), None, None, None],
        ..World::default()
    };
    assert_eq!(visit_contacts(&mut world, 0, spec).unwrap().deliveries, 1);
    assert_eq!(world.events, [(0x426, 1)]);
}

#[test]
fn invalid_geometry_and_facing_are_diagnostic_before_contact() {
    assert_eq!(prod().contact([0, 0], 0), Err(ContactError::Facing));
    let mut spec = prod().contact([0, 0], 1).unwrap();
    spec.half_extent[0] = 0;
    assert_eq!(spec.checked(), Err(ContactError::Extent));
    spec.half_extent = [1, 1];
    spec.direct = false;
    assert_eq!(spec.checked(), Err(ContactError::FalloffDenominator));
}
