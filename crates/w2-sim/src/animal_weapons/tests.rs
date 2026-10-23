use super::*;
use crate::cluster_weapons::RemoteSelector;
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};
mod movement;

#[test]
fn physical_ids_keep_copied_templates_and_unbound_rows_distinct() {
    for raw in [19, 20, 35, 39, 41, 42, 43] {
        let id = AnimalId::from_physical_id(raw).unwrap();
        assert_eq!(id.physical_id(), raw);
        assert_eq!(id.wep_row().is_none(), matches!(raw, 35 | 39 | 43));
    }
    for raw in [0, 18, 21, 49, 0x10013, u32::MAX] {
        assert_eq!(AnimalId::from_physical_id(raw), None);
    }
    assert_ne!(AnimalId::Sheep, AnimalId::ClonedSheep);
    assert_eq!(AnimalId::ConfusedSheepStrike.dispatch(), [3, 0, 508]);
}

#[test]
fn flight_controls_precede_remote_selector_and_rejected_owner_or_wet_is_draw_free() {
    let mut state = AnimalState::new(MotionVelocity { x: 0, y: 0 }, 5000);
    let mut remote = RemoteSelector::RandomFuse;
    let mut random = GameRandomStreams::new(123);
    let before = random;
    assert_eq!(
        state.remote_intent(&mut remote, 7, 8, false, true, &mut random),
        AnimalRemoteIntent::Ignored
    );
    assert_eq!(
        state.remote_intent(&mut remote, 7, 7, true, true, &mut random),
        AnimalRemoteIntent::Ignored
    );
    assert_eq!(
        state.remote_intent(&mut remote, 7, 7, false, true, &mut random),
        AnimalRemoteIntent::BeginFlight
    );
    state.phase = AnimalPhase::Flight;
    assert_eq!(
        state.remote_intent(&mut remote, 7, 7, false, true, &mut random),
        AnimalRemoteIntent::RetireFlight
    );
    assert_eq!(random, before);
    assert_eq!(state.control_word_bc, 5000);
    state.phase = AnimalPhase::RetiredFlight;
    let mut expected = before;
    let draw = expected.next_u32(GameRandomStream::State1138);
    assert_eq!(
        state.remote_intent(&mut remote, 7, 7, false, true, &mut random),
        AnimalRemoteIntent::ReplaceFuse {
            milliseconds: ((draw & 0xffff) % 500) as i32
        }
    );
    assert_eq!(remote, RemoteSelector::None);
    assert_eq!(random, expected);
    assert_eq!(state.control_word_bc, 0);
}

#[test]
fn steering_wraps_only_for_the_current_flying_owner() {
    let mut state = AnimalState::new(MotionVelocity { x: -1, y: 0 }, 5000);
    assert!(!state.steer(7, 7, Steering::Add));
    state.phase = AnimalPhase::Flight;
    assert!(!state.steer(7, 8, Steering::Add));
    state.steering_word = i32::MAX;
    assert!(state.steer(7, 7, Steering::Add));
    assert_eq!(state.steering_word, i32::MAX.wrapping_add(0x5b0));
    assert!(state.steer(7, 7, Steering::Subtract));
    assert_eq!(state.steering_word, i32::MAX);
}

#[test]
fn flight_retirement_preserves_signed_velocity_and_low_word_facing() {
    for (angle, facing) in [(0, 1), (0x7fff, 1), (0x8000, -1), (-1, -1), (0x10000, 1)] {
        let mut state = AnimalState::new(MotionVelocity { x: 0, y: 0 }, 5000);
        state.phase = AnimalPhase::Flight;
        state.steering_word = angle;
        let result = state.retire_flight(7, MotionVelocity { x: -8, y: i32::MIN });
        assert_eq!(result.velocity, MotionVelocity::new(-2, i32::MIN / 3));
        assert_eq!(result.hold_word, 0);
        assert!(result.restore_owner_input);
        assert_eq!(state.phase, AnimalPhase::RetiredFlight);
        assert_eq!(state.facing, facing);
    }
}

#[test]
fn animal_fuses_expire_before_the_later_detonation_or_flight_retirement_visit() {
    for phase in [
        AnimalPhase::Ground,
        AnimalPhase::Flight,
        AnimalPhase::RetiredFlight,
    ] {
        for flight in [false, true] {
            let (mut primary, mut secondary, mut cue) = (20, 0, false);
            let first = advance_animal_fuse(
                phase,
                flight,
                false,
                true,
                false,
                &mut primary,
                &mut secondary,
                &mut cue,
            );
            assert_eq!(primary, 0);
            assert!(first.stop_primary_loop);
            assert_eq!(first.action, AnimalFuseAction::None);
            let next = advance_animal_fuse(
                phase,
                flight,
                false,
                true,
                false,
                &mut primary,
                &mut secondary,
                &mut cue,
            );
            let expected = if !flight {
                AnimalFuseAction::Detonate
            } else if phase == AnimalPhase::Flight {
                AnimalFuseAction::RetireFlight
            } else {
                AnimalFuseAction::None
            };
            assert_eq!(next.action, expected);
            assert!(!next.stop_primary_loop);
        }
    }
}

#[test]
fn secondary_timer_pauses_for_wet_or_required_motion_then_emits_one_cue() {
    let (mut primary, mut secondary, mut cue) = (0, 40, false);
    for (wet, active) in [(true, false), (true, true), (false, true)] {
        assert_eq!(
            advance_animal_fuse(
                AnimalPhase::Ground,
                false,
                wet,
                active,
                true,
                &mut primary,
                &mut secondary,
                &mut cue
            ),
            AnimalFuseOutcome::default()
        );
        assert_eq!(secondary, 40);
        assert!(!cue);
    }
    let first = advance_animal_fuse(
        AnimalPhase::Ground,
        false,
        false,
        false,
        true,
        &mut primary,
        &mut secondary,
        &mut cue,
    );
    assert!(first.start_secondary_cue);
    assert_eq!(secondary, 20);
    assert!(cue);
    let second = advance_animal_fuse(
        AnimalPhase::Ground,
        false,
        false,
        false,
        true,
        &mut primary,
        &mut secondary,
        &mut cue,
    );
    assert!(!second.start_secondary_cue);
    assert_eq!(secondary, 0);
    assert_eq!(second.action, AnimalFuseAction::None);
    assert_eq!(
        advance_animal_fuse(
            AnimalPhase::Ground,
            false,
            false,
            false,
            true,
            &mut primary,
            &mut secondary,
            &mut cue
        )
        .action,
        AnimalFuseAction::Detonate
    );
}

#[test]
fn primary_fuse_freezes_submerged_and_preserves_signed_wrapping_before_clamp() {
    let (mut primary, mut secondary, mut cue) = (i32::MIN, 100, false);
    assert_eq!(
        advance_animal_fuse(
            AnimalPhase::Ground,
            false,
            true,
            false,
            false,
            &mut primary,
            &mut secondary,
            &mut cue
        ),
        AnimalFuseOutcome::default()
    );
    assert_eq!(primary, i32::MIN);
    advance_animal_fuse(
        AnimalPhase::Ground,
        false,
        false,
        false,
        false,
        &mut primary,
        &mut secondary,
        &mut cue,
    );
    assert_eq!(primary, i32::MIN.wrapping_sub(20));
    assert_eq!(secondary, 100);
    assert!(!cue);
}

#[test]
fn retired_flight_contacts_detonate_before_ground_probe_and_facing_rng() {
    for phase in [
        AnimalPhase::Ground,
        AnimalPhase::Flight,
        AnimalPhase::RetiredFlight,
    ] {
        assert_eq!(
            animal_contact_action(phase, 1 << 5, 5),
            AnimalContactAction::Detonate
        );
        assert_eq!(
            animal_contact_action(phase, 1 << 5, 37),
            AnimalContactAction::Detonate
        );
        assert_eq!(
            animal_contact_action(phase, 0, 20),
            if phase == AnimalPhase::RetiredFlight {
                AnimalContactAction::Detonate
            } else {
                AnimalContactAction::ProbeGround
            }
        );
    }
    assert_eq!(animal_contact_motion(MotionVelocity { x: 7, y: -4 }), 5);
    assert_eq!(
        animal_contact_motion(MotionVelocity { x: i32::MIN, y: 3 }),
        i32::MIN.wrapping_add(3) / 2
    );
}

#[test]
fn mode4_contact_suffix_draws_once_and_uses_pre_response_x_for_facing() {
    let mut selected = 0;
    let mut rejected = 0;
    for seed in [0, 1, 5, 100, 1234, 2000, 0xffff_ffff] {
        for velocity in [
            MotionVelocity { x: -1, y: 999 },
            MotionVelocity { x: 0, y: -999 },
        ] {
            let mut state = AnimalState::new(MotionVelocity { x: 0, y: 0 }, 5000);
            state.facing = 42;
            let mut random = GameRandomStreams::new(seed);
            let mut expected = random;
            let draw = expected.next_u32(GameRandomStream::State1138);
            if draw & 0xf0000000 == 0 {
                selected += 1;
            } else {
                rejected += 1;
            }
            state.finish_contact(velocity, &mut random);
            assert_eq!(random, expected);
            assert_eq!(
                state.facing,
                if draw & 0xf0000000 != 0 {
                    42
                } else if velocity.x < 0 {
                    -1
                } else {
                    1
                }
            );
        }
    }
    assert!(selected > 0 && rejected > 0);
}

#[test]
fn canonical_state_retains_signed_control_words_and_the_one_shot_secondary_cue() {
    let state = AnimalState {
        phase: AnimalPhase::RetiredFlight,
        steering_word: i32::MIN,
        facing: -1,
        secondary_cue_started: true,
        control_word_bc: 5000,
        last_sound_tick: u32::MAX,
        contact_motion_rate: i32::MIN,
        animation_phase: -3,
        animation_rate: 65536,
    };
    assert_eq!(
        state.canonical_words(),
        [
            ("phase", 2),
            ("steering", 0x80000000),
            ("facing", 0xffffffff),
            ("secondary_cue_started", 1),
            ("control_word_bc", 5000),
            ("last_sound_tick", u32::MAX),
            ("contact_motion_rate", 0x80000000),
            ("animation_phase", (-3_i32) as u32),
            ("animation_rate", 65536)
        ]
    );
}

#[test]
fn animal_admission_uses_fixed_class2_power_and_quantity_only_for_herd_entries() {
    for raw in [19, 20, 35, 41, 42, 43] {
        let id = AnimalId::from_physical_id(raw).unwrap();
        let launch = animal_launch_admission(id, 5, 3).unwrap();
        assert_eq!(launch.charge, 3276);
        assert_eq!(launch.ordinal, 1);
        assert_eq!(
            launch.quantity,
            if matches!(id, AnimalId::MadCow | AnimalId::ClonedSheep) {
                3
            } else {
                1
            }
        );
    }
    assert_eq!(
        animal_launch_admission(AnimalId::ConfusedSheepStrike, 5, 3),
        None
    );
}

#[test]
fn animal_packet_keeps_pose_and_auxiliary_and_uses_fixed_facing_direction() {
    for id in [
        AnimalId::Sheep,
        AnimalId::SuperSheep,
        AnimalId::SalvationArmy,
        AnimalId::MadCow,
        AnimalId::OldWoman,
        AnimalId::ClonedSheep,
    ] {
        for facing in [-1, 0, 1] {
            let packet = animal_launch_packet(AnimalLaunchInput {
                id,
                position: crate::ground_step::GroundPosition::new(123456, -987654),
                facing,
                charge: 3276,
                identity: [7, 3],
                auxiliary: [0x87654321, 0x12345678],
                fuse_choice: 4,
                bounce_choice: 1,
            })
            .unwrap();
            assert_eq!(
                [packet[0], packet[1], packet[2], packet[3]],
                [7, 3, 123456, (-987654_i32) as u32]
            );
            assert_eq!(packet[6..], [0x87654321, 0x12345678, 0, 60, 5000]);
            assert_eq!((packet[4] as i32).is_negative(), facing < 0);
            assert!((packet[5] as i32) < 0);
        }
    }
}

#[test]
fn herd_waits_twenty_five_visits_between_constructors_and_finishes_on_next_boundary() {
    let mut words = AnimalHerdWords {
        total: 3,
        next_ordinal: 2,
        delay_ms: 500,
    };
    for ordinal in [2, 3] {
        for _ in 0..24 {
            let step = advance_animal_herd(words);
            words = step.words;
            assert_eq!(step.effect, AnimalHerdEffect::None);
        }
        let step = advance_animal_herd(words);
        words = step.words;
        assert_eq!(step.effect, AnimalHerdEffect::Launch { ordinal, total: 3 });
        assert_eq!(
            words.next_ordinal, ordinal,
            "constructor observes the current ordinal"
        );
        assert_eq!(words.delay_ms, 500);
        //The real adapter writes the actor fields, calls the actual synchronous
        //constructor, then increments the freshly read actor29c on return.
        words.next_ordinal = words.next_ordinal.wrapping_add(1);
    }
    for _ in 0..24 {
        words = advance_animal_herd(words).words;
    }
    let step = advance_animal_herd(words);
    assert_eq!(step.effect, AnimalHerdEffect::Finish);
    assert_eq!(
        step.words,
        AnimalHerdWords {
            total: 0,
            next_ordinal: 0,
            delay_ms: 500
        }
    );
    assert_eq!(
        advance_animal_herd(step.words).effect,
        AnimalHerdEffect::None
    );
}

#[test]
fn herd_of_n_spends_n_through_member_debits_and_the_one_final_settlement() {
    //420830 retains2a0 only AFTER the first423b70, so ordinal1's424 carries
    //herd word0; each425520 ordinal2..N carries the retained nonzero total.
    for total in 1..=5 {
        let mut stock = 9_i32;
        let mut pending = false;
        let mut retained = 0_u32;
        for ordinal in 1..=total {
            pending = true;
            if herd_member_debits_stock(retained, ordinal) {
                stock -= 1;
            }
            retained = total as u32;
        }
        //419480/425 -> 4095f0 settles the pending word exactly once.
        if pending {
            stock -= 1;
        }
        assert_eq!(stock, 9 - total);
    }
    //A non-herd launch (retained2a0==0) never takes the member debit, and
    //the first ordinal never does even with a retained word.
    assert!(!herd_member_debits_stock(0, 1));
    assert!(!herd_member_debits_stock(0, 2));
    assert!(!herd_member_debits_stock(3, 1));
    assert!(herd_member_debits_stock(3, 2));
    assert!(!herd_member_debits_stock(3, 0));
    assert!(!herd_member_debits_stock(3, i32::MIN));
}

#[test]
fn herd_keeps_signed_countdown_overflow_and_zero_total_is_not_an_active_timer() {
    let words = AnimalHerdWords {
        total: 0,
        next_ordinal: 9,
        delay_ms: i32::MIN,
    };
    assert_eq!(
        advance_animal_herd(words),
        AnimalHerdStep {
            words,
            effect: AnimalHerdEffect::None
        }
    );
    let step = advance_animal_herd(AnimalHerdWords {
        total: 3,
        next_ordinal: 2,
        delay_ms: i32::MIN,
    });
    assert_eq!(step.words.delay_ms, i32::MIN.wrapping_sub(20));
    assert_eq!(step.effect, AnimalHerdEffect::None);
    let step = advance_animal_herd(AnimalHerdWords {
        total: -1,
        next_ordinal: 2,
        delay_ms: 20,
    });
    assert_eq!(step.effect, AnimalHerdEffect::Finish);
}

#[test]
fn confused_payload_packet_copies_owner_target_choices_and_wraps_signed_horizontal_scaling() {
    for incoming in [i32::MIN, -65536, 0, 65536, i32::MAX] {
        let parent = [
            7,
            3,
            11,
            22,
            incoming as u32,
            66,
            0x12345678,
            0x87654321,
            9,
            60,
            5000,
        ];
        let packet = confused_sheep_packet(
            parent,
            crate::ground_step::GroundPosition { x: -123, y: 456 },
            100,
        );
        assert_eq!(
            packet,
            [
                7,
                3,
                (-123_i32) as u32,
                456,
                (incoming.wrapping_mul(100) / 25) as u32,
                0,
                0x12345678,
                0x87654321,
                0,
                60,
                5000
            ]
        );
    }
}

#[test]
fn constructor_animation_uses_wrapped_position_sum_and_signed_quotients_without_rng() {
    for (x, y, vx, vy) in [
        (0, 0, 0, 0),
        (-257, 0, 7, -9),
        (i32::MAX, 1, i32::MIN, -1),
        (123456, -987654, -7654, 3210),
    ] {
        let state = AnimalState::at(
            crate::ground_step::GroundPosition { x, y },
            MotionVelocity { x: vx, y: vy },
            5000,
        );
        let sum = x.wrapping_add(y);
        assert_eq!(
            state.animation_phase,
            vy.wrapping_add(sum / 25).wrapping_add(vx) & 0xffff
        );
        assert_eq!(
            state.animation_rate,
            (((sum / 256) as u32 & 0xffff) / 20 + 0x10000) as i32
        );
        assert_eq!(state.facing, if vx < 0 { -1 } else { 1 });
        assert_eq!(state.contact_motion_rate, 0);
        assert_eq!(state.last_sound_tick, 0);
    }
}

#[test]
fn phase_marker_preserves_raw_signed_position_as_a_new_single_point_rectangle() {
    for position in [
        crate::ground_step::GroundPosition { x: 0, y: 0 },
        crate::ground_step::GroundPosition::new(i32::MIN, i32::MAX),
        crate::ground_step::GroundPosition { x: -1, y: -65537 },
    ] {
        assert_eq!(
            animal_phase_marker(position),
            [
                1,
                position.x as u32,
                position.y as u32,
                position.x as u32,
                position.y as u32
            ]
        );
    }
}
