use super::*;

#[test]
fn fire_punch_launch_and_live_ascending_volume_use_the_captured_actor_contract() {
    let MeleeProfile::FirePunch(mut punch) = MeleeProfile::initialized(MeleeId::FirePunch) else {
        panic!()
    };
    assert_eq!(punch.launch_velocity(), [0, -0x60000]);
    punch.jump_percent = 255;
    assert_eq!(punch.launch_velocity(), [0, -1_002_700]);
    for facing in [-1, 1] {
        let spec = punch.contact([100 << 16, 200 << 16], facing).unwrap();
        assert_eq!(
            (
                spec.center,
                spec.half_extent,
                spec.category_mask,
                spec.direct
            ),
            (
                [(100 + facing * 8) << 16, 200 << 16],
                [16 << 16, 30 << 16],
                0x802600,
                true
            )
        );
        assert_eq!((spec.kind, spec.sound, spec.effect), (8, 0x44, 0x1f8));
        let [x, y] = spec.center;
        assert!(
            spec.hit_for(7, candidate(8, x + (16 << 16) - 1, y))
                .is_some()
        );
        assert!(spec.hit_for(7, candidate(8, x + (16 << 16), y)).is_none());
        assert!(spec.hit_for(7, candidate(8, x, y + (30 << 16))).is_none());
        assert!(spec.hit_for(7, candidate(7, x, y)).is_none());
    }
    assert_eq!(
        fire_punch_erase_position([(100 << 16) + 19, (200 << 16) + 31], [0, -0x60000]),
        Some([100, 192])
    );
    assert_eq!(fire_punch_erase_position([0, 0], [1, 0]), None);
}

#[test]
fn kamikaze_contact_follows_new_position_and_has_its_own_payload_kind() {
    let MeleeProfile::Kamikaze(kami) = MeleeProfile::initialized(MeleeId::Kamikaze) else {
        panic!()
    };
    for facing in [-1, 1] {
        let center = kamikaze_next_position([100 << 16, 200 << 16], [facing << 16, 0]);
        let spec = kami.contact(center, facing).unwrap();
        assert_eq!(
            (
                spec.center,
                spec.half_extent,
                spec.category_mask,
                spec.direct
            ),
            (center, [24 << 16, 24 << 16], 0x802600, true)
        );
        assert_eq!(
            (spec.kind, spec.damage, spec.sound, spec.effect),
            (4, 30, 0x44, 0x1f8)
        );
        assert_eq!(spec.impulse, directed_impulse(30, 120, facing).unwrap());
        assert!(
            spec.hit_for(0, candidate(1, center[0] - (24 << 16), center[1]))
                .is_none()
        );
    }
}

#[test]
fn kamikaze_full_recovered_byte_settings_and_unsigned16_timer_are_admitted() {
    let MeleeProfile::Kamikaze(mut kami) = MeleeProfile::initialized(MeleeId::Kamikaze) else {
        panic!()
    };
    kami.dig_ms = 65535;
    kami.blast_power = 255;
    kami.damage = 7;
    assert_eq!(
        MeleeProfile::Kamikaze(kami).checked([4, 4]),
        Ok(MeleeProfile::Kamikaze(kami))
    );
    kami.dig_ms = 65536;
    assert_eq!(
        MeleeProfile::Kamikaze(kami).checked([4, 4]),
        Err(MeleeProfileError::Lifetime)
    );
    kami.dig_ms = 0;
    kami.blast_power = 256;
    assert_eq!(
        MeleeProfile::Kamikaze(kami).checked([4, 4]),
        Err(MeleeProfileError::ByteSetting)
    );
}

#[test]
fn dragon_ball_hits_first_eligible_moving_contact_with_distinct_angle_and_strength() {
    let profile = DragonBallProfile {
        initial_sound: 66,
        contact_sound: 67,
        resource: 503,
        damage: 23,
        angle_degrees: 90,
        strength: 10,
        active_ms: 500,
    };
    let mut packet = [0; 11];
    packet[4] = -65536;
    let task = DragonBallTask::new(profile, packet);
    let mut first = candidate(7, 0, (20 << 16) - 1);
    first.filtered = true;
    let hit = task.hit_for(first).unwrap();
    assert_eq!(hit.words(), [5, 0, 0, -65536, 0, 23]);
    first.position[1] = 20 << 16;
    assert!(task.hit_for(first).is_none());
    first.position = [4 << 16, 0];
    assert!(task.hit_for(first).is_none());
    first.position = [(4 << 16) - 1, 0];
    assert!(task.hit_for(first).is_some());
    let mut world = World {
        candidates: [Some(first), Some(candidate(8, 0, 0)), None, None],
        ..World::default()
    };
    assert_eq!(task.visit_contact(&mut world, 7), Ok(true));
    assert_eq!(
        world.events,
        [(0x426, 7), (1, 67)],
        "source and moving filters are absent"
    );
    assert_eq!(world.sounds, [(67, 5)]);
}

#[test]
fn kamikaze_held_aim_reuses_authoritative_common_repeat_gates() {
    use crate::movement_common::CommonControlWords;
    let mut common = CommonControlWords {
        word_1a8: 0,
        word_1ac: 0,
        word_1c4: 0,
        word_1c8: 0,
        word_1d0: 0,
    };
    let mut aim = MeleeId::Kamikaze
        .adjust_aim(0x8000, true, false, &mut common)
        .unwrap();
    assert_eq!((aim, common.word_1a8), (0xc000, 16));
    for remaining in (1..16).rev() {
        common.word_1a8 = remaining;
        aim = MeleeId::Kamikaze
            .adjust_aim(aim, true, false, &mut common)
            .unwrap();
        assert_eq!(aim, 0xc000);
    }
    common.word_1a8 = 0;
    aim = MeleeId::Kamikaze
        .adjust_aim(aim, true, false, &mut common)
        .unwrap();
    assert_eq!(aim, 0x10000);
    assert_eq!(
        MeleeId::Kamikaze.adjust_aim(aim, false, true, &mut common),
        Ok(0xc000)
    );
    assert_eq!(common.word_1ac, 16);
    for id in [MeleeId::FirePunch, MeleeId::DragonBall, MeleeId::Prod] {
        assert_eq!(id.adjust_aim(0x8000, true, false, &mut common), Ok(0x8000));
    }
    assert_eq!(
        MeleeId::BaseballBat.adjust_aim(0x8000, false, true, &mut common),
        Ok(0x8000)
    );
    assert_eq!(
        MeleeId::BaseballBat.adjust_aim(0xd800, true, false, &mut common),
        Ok(0xd800)
    );
}
