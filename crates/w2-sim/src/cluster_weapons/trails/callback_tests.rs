use super::*;
use crate::test_support::Trace as Log;

#[test]
fn common_trail_metadata_follows_the_descriptor_trail_words() {
    assert_eq!(
        common_primary_trail(1),
        Some((
            ClusterTrailProfile {
                dry_rate: 50,
                wet_rate: 50
            },
            0x275,
            100
        ))
    );
    assert_eq!(
        common_primary_trail(5),
        Some((
            ClusterTrailProfile {
                dry_rate: 0,
                wet_rate: 50
            },
            0x275,
            100
        ))
    );
    for physical in [0, 2, 4, 6, 38, 48, u32::MAX] {
        assert_eq!(common_primary_trail(physical), None);
    }
    //42cde0: Mortar copies Bazooka's trail words, Petrol Bomb Grenade's.
    assert_eq!(common_primary_trail(3), common_primary_trail(1));
    assert_eq!(common_primary_trail(37), common_primary_trail(5));
    assert_eq!(
        common_trail(3, true),
        Some((
            ClusterTrailProfile {
                dry_rate: 20,
                wet_rate: 50
            },
            0x275,
            100
        ))
    );
    for physical in [1, 5, 37] {
        assert_eq!(common_trail(physical, true), None);
    }
}

#[test]
fn common_dry_emits_two_exact_records_from_first_vertical_second_horizontal_draws() {
    let (profile, resource, lifetime) = common_primary_trail(1).unwrap();
    let position = GroundPosition { x: 7, y: -2 };
    let mut state = ClusterTrailState::default();
    let mut random = GameRandomStreams::new(0);
    let mut emissions: Log<_> = Log::new();
    state
        .advance_with(profile, true, &mut random, |emission| {
            emissions.push(emission);
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(
        emissions,
        [
            ClusterTrailEmission::Dry {
                vertical_draw: 0x3c6ef35f,
                horizontal_draw: 0x47502932
            },
            ClusterTrailEmission::Dry {
                vertical_draw: 0xd1ccf6e9,
                horizontal_draw: 0xaaf95334
            },
        ]
    );
    assert_eq!(
        emissions[0].sprite_words(position, resource, lifetime),
        Some([
            0x60000,
            7,
            (-2_i32) as u32,
            0,
            (-22222_i32) as u32,
            29535,
            0,
            0,
            0x275,
            0,
            0x10000,
            0x147a,
        ])
    );
    assert_eq!(state.accumulator, 0);
    assert_eq!(random.states().state_113c, 0xaaf95334);
    assert_eq!(random.states().state_1138, 0);
    assert_eq!(random.states().state_30c8, 0);
    assert_eq!(emissions[0].bubble_words(position), None);
}

#[test]
fn common_grenade_has_no_dry_draw_and_wet_fourth_visit_uses_high16_modulo3() {
    let (profile, _, _) = common_primary_trail(5).unwrap();
    let mut state = ClusterTrailState::default();
    let mut random = GameRandomStreams::new(0);
    for _ in 0..100 {
        state
            .advance_with::<()>(profile, true, &mut random, |_| {
                panic!("grenade dry rate is zero")
            })
            .unwrap();
    }
    for visit in 1..=3 {
        state
            .advance_with::<()>(profile, false, &mut random, |_| {
                panic!("wet fraction has not crossed one")
            })
            .unwrap();
        assert_eq!(state.accumulator, visit * 0x4000);
        assert_eq!(random, GameRandomStreams::new(0));
    }
    let mut emitted = None;
    state
        .advance_with(profile, false, &mut random, |emission| {
            emitted = Some(emission);
            Ok::<_, ()>(())
        })
        .unwrap();
    let emitted = emitted.unwrap();
    assert_eq!(emitted, ClusterTrailEmission::Wet { draw: 0x3c6ef35f });
    assert_eq!(
        emitted.bubble_words(GroundPosition::new(i32::MIN, i32::MAX)),
        Some([i32::MIN, i32::MAX, 0, 0, 3,])
    );
    assert_eq!(
        emitted.sprite_words(GroundPosition { x: 0, y: 0 }, 0x275, 100),
        None
    );
    assert_eq!(state.accumulator, 0);
    assert_eq!(random.states().state_113c, 0x3c6ef35f);
    assert_eq!(random.states().state_30c8, 0);
}

#[test]
fn callback_refusal_keeps_original_stream_and_counter_chronology_without_redraw() {
    let (profile, _, _) = common_primary_trail(1).unwrap();
    let mut legacy = ClusterTrailState::default();
    let mut retained = legacy;
    let mut refused = legacy;
    let mut legacy_random = GameRandomStreams::new(123);
    let mut retained_random = legacy_random;
    let mut refused_random = legacy_random;
    let mut packets: Log<_> = Log::new();
    for dry in [true, false, false, true, false, true, false] {
        legacy.advance(profile, dry, &mut legacy_random);
        retained
            .advance_with(profile, dry, &mut retained_random, |packet| {
                packets.push(packet);
                Ok::<_, ()>(())
            })
            .unwrap();
        //Allocation refusal returns success: the original wrapper/scene cap
        //does not undo its producer's draw or prevent fractional subtraction.
        refused
            .advance_with(profile, dry, &mut refused_random, |_| Ok::<_, ()>(()))
            .unwrap();
        assert_eq!(retained, legacy);
        assert_eq!(refused, legacy);
        assert_eq!(retained_random, legacy_random);
        assert_eq!(refused_random, legacy_random);
    }
    assert!(!packets.is_empty());
    assert_eq!(legacy_random.states().state_1138, 123);
    assert_eq!(legacy_random.states().state_30c8, 123);
}

#[test]
fn callback_error_stops_after_its_own_draws_before_subtraction_or_later_emissions() {
    let (profile, _, _) = common_primary_trail(1).unwrap();
    let mut state = ClusterTrailState::default();
    let mut random = GameRandomStreams::new(0);
    let mut calls = 0;
    assert_eq!(
        state.advance_with(profile, true, &mut random, |emission| {
            calls += 1;
            assert_eq!(
                emission,
                ClusterTrailEmission::Dry {
                    vertical_draw: 0x3c6ef35f,
                    horizontal_draw: 0x47502932,
                }
            );
            Err("actual owner failed")
        }),
        Err("actual owner failed")
    );
    assert_eq!(calls, 1);
    assert_eq!(random.states().state_113c, 0x47502932);
    assert_eq!(state.accumulator, 0x20000);
}

#[test]
fn packet_mapping_keeps_full_signed_positions_low16_velocity_and_all_twelve_words() {
    let packet = ClusterTrailEmission::Dry {
        vertical_draw: 0xabcd0000,
        horizontal_draw: 0x1234ffff,
    }
    .sprite_words(GroundPosition::new(i32::MIN, i32::MAX), 0x40275, 100)
    .unwrap();
    assert_eq!(
        packet,
        [
            0x60000,
            i32::MIN as u32,
            i32::MAX as u32,
            0,
            0x7fff,
            (-0x8000_i32) as u32,
            0,
            0,
            0x40275,
            0,
            0x10000,
            0x147a
        ]
    );
    for (draw, kind) in [(0, 1), (0x0001ffff, 2), (0x00020000, 3), (0xffff0000, 1)] {
        assert_eq!(
            ClusterTrailEmission::Wet { draw }.bubble_words(GroundPosition { x: 1, y: 2 }),
            Some([1, 2, 0, 0, kind])
        );
    }
}

#[test]
fn existing_family_rates_retain_all_collected_words_and_selected_twenty_percent_lifetime() {
    //The Ming visual's100 dry rate emits four records in this one visit;
    //the MB visual's20 lifetime scales the SAME generic packet to delta418.
    let mut state = ClusterTrailState::default();
    let mut random = GameRandomStreams::new(0);
    let mut emissions: Log<_> = Log::new();
    state
        .advance_with(
            ClusterTrailProfile {
                dry_rate: 100,
                wet_rate: 50,
            },
            true,
            &mut random,
            |packet| {
                emissions.push(packet);
                Ok::<_, ()>(())
            },
        )
        .unwrap();
    assert_eq!(emissions.len(), 4);
    assert_eq!(state.accumulator, 0);
    assert_eq!(
        emissions[0].sprite_words(GroundPosition { x: 3, y: 4 }, 0x276, 100),
        Some([
            0x60000,
            3,
            4,
            0,
            (-22222_i32) as u32,
            29535,
            0,
            0,
            0x276,
            0,
            0x10000,
            0x147a
        ])
    );
    assert_eq!(
        emissions[0].sprite_words(GroundPosition { x: 3, y: 4 }, 0x277, 20),
        Some([
            0x60000,
            3,
            4,
            0,
            (-22222_i32) as u32,
            29535,
            0,
            0,
            0x277,
            0,
            0x10000,
            0x418
        ])
    );
    let mut expected = GameRandomStreams::new(0);
    for _ in 0..8 {
        expected.next_u32(GameRandomStream::State113c);
    }
    assert_eq!(random, expected);
    assert_eq!(
        (random.states().state_30c8, random.states().state_1138),
        (0, 0)
    );
}

#[test]
fn zero_lifetime_is_preserved_but_unknown_negative_or_overflow_packets_are_not_guessed() {
    let emission = ClusterTrailEmission::Dry {
        vertical_draw: 0,
        horizontal_draw: 0,
    };
    let position = GroundPosition { x: 0, y: 0 };
    assert_eq!(emission.sprite_words(position, 0x275, 0).unwrap()[11], 0);
    for lifetime in [-1, i32::MIN, i32::MAX] {
        assert_eq!(emission.sprite_words(position, 0x275, lifetime), None);
    }
}

#[test]
fn motion_contact_trail_keeps_four_draw_packet_order_and_decays_only_after_emission() {
    let mut state = ProjectileMotionTrail {
        fraction: 0xfff0,
        rate: 0,
    };
    state.add_contact(crate::motion_step::MotionVelocity::new(-0x20000, 0x20000));
    assert_eq!(state.rate, 0x20000);
    let mut random = GameRandomStreams::new(0);
    let mut packets: Log<_> = Log::new();
    state
        .advance_with(
            0x01000000,
            GroundPosition::new(i32::MAX, i32::MIN),
            &mut random,
            |packet| {
                packets.push(packet);
                Ok::<_, ()>(())
            },
        )
        .unwrap();
    assert_eq!(packets.len(), 2);
    //Independent literal first four113c outputs, including X/Y draw order.
    assert_eq!(
        packets[0],
        [
            0xc0000,
            i32::MAX.wrapping_add(0x5334 * 4).wrapping_sub(0x20000) as u32,
            i32::MIN.wrapping_add(0xf6e9 * 4).wrapping_sub(0x20000) as u32,
            0,
            (-22222_i32) as u32,
            29535,
            0,
            0,
            0x1f9,
            0,
            0x10000,
            0x51e,
        ]
    );
    assert_eq!(
        state,
        ProjectileMotionTrail {
            fraction: 0xfff0,
            rate: 0x10000
        }
    );
    let mut expected = GameRandomStreams::new(0);
    for _ in 0..8 {
        expected.next_u32(GameRandomStream::State113c);
    }
    assert_eq!(random, expected);
    assert_eq!(random.states().state_1138, 0);
    assert_eq!(random.states().state_30c8, 0);
}

#[test]
fn motion_trail_flag_and_fraction_boundaries_keep_the_original_unsigned_guard() {
    for flags in [0, 0x80000000, 0x00ffffff, 0xfeffffff] {
        let mut state = ProjectileMotionTrail {
            fraction: -1,
            rate: 0x20000,
        };
        let before = state;
        let mut random = GameRandomStreams::new(7);
        let original = random;
        state
            .advance_with::<()>(flags, GroundPosition { x: 0, y: 0 }, &mut random, |_| {
                panic!("unflagged")
            })
            .unwrap();
        assert_eq!(state, before);
        assert_eq!(random, original);
    }
    for (fraction, rate, count, remaining, next_rate) in [
        (0xffff, 0, 0, 0xffff, 0),
        (0xffff, 1, 1, 0, 0),
        (0, 0xccc, 0, 0xccc, 0),
        (0, 0xccd, 0, 0xccd, 1),
        //Negative fractions test a nonzero unsigned high word. Bound the
        //otherwise65535-particle case by wrapping -1+1 to zero instead.
        (-1, 1, 0, 0, 0),
        (i32::MAX, i32::MIN + 1, 0, 0, 0x10000),
    ] {
        let mut state = ProjectileMotionTrail { fraction, rate };
        let mut random = GameRandomStreams::new(1);
        let mut emitted = 0;
        state
            .advance_with(
                0x01000000,
                GroundPosition { x: 0, y: 0 },
                &mut random,
                |_| {
                    emitted += 1;
                    Ok::<_, ()>(())
                },
            )
            .unwrap();
        assert_eq!(
            (emitted, state.fraction, state.rate),
            (count, remaining, next_rate)
        );
    }
}

#[test]
fn motion_contact_wraps_before_signed_division_and_callback_failure_precedes_fraction_subtract() {
    let mut state = ProjectileMotionTrail::default();
    state.add_contact(crate::motion_step::MotionVelocity { x: i32::MIN, y: 3 });
    assert_eq!(state.rate, (i32::MIN + 3) / 2);
    state = ProjectileMotionTrail {
        fraction: 0xffff,
        rate: 1,
    };
    let mut random = GameRandomStreams::new(0);
    assert_eq!(
        state.advance_with(
            0x01000000,
            GroundPosition { x: 0, y: 0 },
            &mut random,
            |_| Err("owner failed")
        ),
        Err("owner failed")
    );
    assert_eq!(
        state,
        ProjectileMotionTrail {
            fraction: 0x10000,
            rate: 1
        }
    );
    let mut expected = GameRandomStreams::new(0);
    for _ in 0..4 {
        expected.next_u32(GameRandomStream::State113c);
    }
    assert_eq!(random, expected);
}

#[test]
fn motion_trail_negative_fraction_still_attempts_its_unsigned_first_particle() {
    let mut state = ProjectileMotionTrail {
        fraction: -1,
        rate: 0,
    };
    let mut random = GameRandomStreams::new(0);
    let result = state.advance_with(
        0x01000000,
        GroundPosition { x: 0, y: 0 },
        &mut random,
        |_| Err("stop after first original emission"),
    );
    assert_eq!(result, Err("stop after first original emission"));
    assert_eq!(state.fraction, -1);
    let mut expected = GameRandomStreams::new(0);
    for _ in 0..4 {
        expected.next_u32(GameRandomStream::State113c);
    }
    assert_eq!(random, expected);
}
