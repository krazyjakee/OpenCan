use super::*;

#[test]
fn construction_keeps_two_gameplay_draws_all_seed_words_and_low_byte_appearance() {
    let seed = FlameSeed {
        words: [1, 2, 3, 4, -1, 6, 7, 1000, 9, 10],
    };
    let mut random = GameRandomStreams::new(0);
    let flame = FlameState::construct(seed, 0x1ff, &mut random).unwrap();
    assert_eq!(flame.seed, seed);
    assert_eq!(
        (flame.phase, flame.decay, flame.strength, flame.appearance),
        (62303, 1331, 65535, 255)
    );
    assert_eq!(flame.position, GroundPosition { x: 1, y: 2 });
    assert_eq!(flame.velocity, MotionVelocity { x: 3, y: 4 });
    assert_eq!(random.states().state_1138, 1196435762);
    assert_eq!(random.states().state_113c, 0);
    assert_eq!(random.states().state_30c8, 0);
    assert_eq!(
        &flame.canonical_words()[..10],
        &seed.words.map(|w| w as u32)
    );
}

#[test]
fn synchronous_blast_uses_flame_radius_and_exact_center_exclusion() {
    let seed = FlameSeed {
        words: [100 << 16, 100 << 16, 0, 0, 0, 0, 0, 1000, 0, 0],
    };
    let mut flame = FlameState::construct(seed, 0, &mut GameRandomStreams::new(0)).unwrap();
    flame.strength = 40000;
    let before = flame;
    flame.receive_blast(10, flame.position).unwrap();
    flame
        .receive_blast(10, GroundPosition::new(-1 << 16, 100 << 16))
        .unwrap();
    assert_eq!(flame, before);
    flame
        .receive_blast(10, GroundPosition::new(90 << 16, 100 << 16))
        .unwrap();
    assert_eq!(flame.strength, 45242);
    assert_eq!(flame.velocity, MotionVelocity { x: 4 << 16, y: 0 });
    flame.strength = 65530;
    flame
        .receive_blast(10, GroundPosition::new(90 << 16, 100 << 16))
        .unwrap();
    assert_eq!(flame.strength, 65535);
}

mod emission;
mod fixture;
mod sparks;
mod update;

#[test]
fn constructor_uses_unsigned_draw_quotient_and_preserves_draws_on_invalid_span() {
    let mut seed = FlameSeed {
        words: [0, 0, 0, 0, 0, 0, 0, 1000, 0, 0],
    };
    // Known shared LCG words:3c6ef35f then47502932. The second low word
    // is10546;41f07c copies the quotient21, not the remainder46.
    let mut random = GameRandomStreams::new(0);
    let state = FlameState::construct(seed, 0, &mut random).unwrap();
    assert_eq!(state.decay, 65_536_000 / 50_000 + 21);
    seed.words[7] = 0;
    let mut invalid_random = GameRandomStreams::new(0);
    assert_eq!(
        FlameState::construct(seed, 0, &mut invalid_random),
        Err(FlameError::Numeric(FixedDivError::DivideByZero))
    );
    assert_eq!(invalid_random, random);
}

#[test]
fn presentation_retains_original_order_strength_phase_and_fractional_position() {
    let seed = FlameSeed {
        words: [100 << 16, -3, 0, 0, 0, 0, 0, 1000, 0, 0],
    };
    let mut state = FlameState::construct(seed, 0x1ff, &mut GameRandomStreams::new(0)).unwrap();
    state.visual_offset = MotionVelocity { x: -1, y: 7 };
    state.phase = 0x1234;
    assert_eq!(
        state.presentation_words(),
        [0xe00ff, (100 << 16) - 1, 4, 0, 0x255, 0x1234]
    );
    state.strength = 40000;
    assert_eq!(state.presentation_words()[4], 0x256);
    state.strength = 0;
    assert_eq!(state.presentation_words()[4], 0x258);
}

#[test]
fn flame_blast_receiver_at_radius_has_zero_impulse_and_left_impulse_keeps_sign() {
    let seed = FlameSeed {
        words: [100 << 16, 100 << 16, 0, 0, 0, 0, 0, 1000, 0, 0],
    };
    let mut state = FlameState::construct(seed, 0, &mut GameRandomStreams::new(0)).unwrap();
    let before = state;
    state
        .receive_blast(10, GroundPosition { x: 0, y: 100 << 16 })
        .unwrap();
    assert_eq!(state, before);
    state
        .receive_blast(10, GroundPosition::new(110 << 16, 100 << 16))
        .unwrap();
    assert_eq!(state.velocity, MotionVelocity { x: -4 << 16, y: 0 });
    assert_eq!(state.strength, 0xffff);
}
