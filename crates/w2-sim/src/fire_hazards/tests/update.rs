use super::fixture::{Host, Visit, flame};
use super::*;

#[test]
fn both_siblings_use_the_mutated_packet_and_constructor_draws_before_the_next_child() {
    let mut state = flame();
    state.strength = 0x1999;
    state.decay = 1;
    let mut host = Host::new();
    assert!(!state.advance(&mut host).unwrap());
    assert_eq!(
        &host.log[..],
        &[
            Visit::Activity,
            Visit::Construct,
            Visit::Construct,
            Visit::Notice
        ]
    );
    let first = host.children[0];
    let second = host.children[1];
    assert_eq!(first.seed.words[4], -1);
    assert_eq!(second.seed.words[4], 1);
    assert_eq!(first.seed.words[9], 0);
    assert_eq!(second.seed.words[9], 0);
    assert!(first.position.x < state.position.x);
    assert!(second.position.x > first.position.x);
    assert_eq!(first.velocity, MotionVelocity { x: -5, y: 5 });
    assert_eq!(second.velocity, first.velocity);
    let mut expected = GameRandomStreams::new(7);
    let left = (expected.next_u32(GameRandomStream::State1138) & 3) as i32 + 3;
    expected.next_u32(GameRandomStream::State1138);
    expected.next_u32(GameRandomStream::State1138);
    let right = (expected.next_u32(GameRandomStream::State1138) & 3) as i32 + 3;
    expected.next_u32(GameRandomStream::State1138);
    expected.next_u32(GameRandomStream::State1138);
    expected.next_u32(GameRandomStream::State1138);
    expected.next_u32(GameRandomStream::State1138);
    assert_eq!(first.position.x, (10 - left) << 16);
    assert_eq!(second.position.x, (10 - left + right) << 16);
    assert_eq!(host.random, expected);
    assert_eq!((state.elapsed, state.strength), (-1, 0x1998));
}

#[test]
fn cooldown_and_frame_phase_gate_only_the_first_eligible_contact() {
    let mut state = flame();
    state.seed.words[9] = 0;
    state.cooldown = 40;
    let mut host = Host::new();
    for index in 0..2 {
        host.candidates[index] = Some(FireCandidate {
            key: index,
            category: 9,
            position: state.position,
        });
    }
    state.advance(&mut host).unwrap();
    assert_eq!(state.cooldown, 20);
    assert!(host.hits.is_empty());
    host.clear_visit();
    state.advance(&mut host).unwrap();
    assert_eq!(host.hits.len(), 1);
    assert_eq!(host.hits[0].0, 0);
    assert!((100..=227).contains(&state.cooldown));
    host.clear_visit();
    state.cooldown = 0;
    host.frame = 16;
    state.advance(&mut host).unwrap();
    assert!(host.hits.is_empty());
}

#[test]
fn contact_is_kind1_upward_biased_seed_damage_with_cooldown_and_spark_after_delivery() {
    let mut state = flame();
    state.seed.words[6] = 3;
    let mut host = Host::new();
    host.candidates[0] = Some(FireCandidate {
        key: 23,
        category: 20,
        position: state.position,
    });
    host.candidates[1] = Some(FireCandidate {
        key: 8,
        category: 9,
        position: state.position,
    });
    state.contact(&mut host).unwrap();
    let hit = host.hits[0];
    assert_eq!(hit.0, 8);
    assert_eq!(hit.1.damage, 3);
    assert_eq!(hit.1.impulse, MotionVelocity { x: 0, y: -0x14ccc });
    assert_eq!(FireHit::KIND, 1);
    assert_eq!(&host.log[..], &[Visit::Contact(8), Visit::Particle(0x27b)]);
    let mut expected = GameRandomStreams::new(7);
    let cooldown = (expected.next_u32(GameRandomStream::State1138) & 127) as i32 + 100;
    for _ in 0..3 {
        expected.next_u32(GameRandomStream::State113c);
    }
    assert_eq!(state.cooldown, cooldown);
    assert_eq!(host.random, expected);
}

#[test]
fn contact_strict_bounds_and_category_filter_do_not_consume_receiver_draws() {
    let mut state = flame();
    let mut host = Host::new();
    let extent = state.strength * 15 + 0x50000;
    host.candidates[0] = Some(FireCandidate {
        key: 0,
        category: 19,
        position: state.position,
    });
    host.candidates[1] = Some(FireCandidate {
        key: 1,
        category: 9,
        position: GroundPosition::new(state.position.x + extent, state.position.y),
    });
    let before = host.random;
    state.contact(&mut host).unwrap();
    assert!(host.hits.is_empty());
    assert_eq!(host.random, before);
}

#[test]
fn waterline_retirement_keeps_twelve_visual_draws_even_when_effects_are_reduced() {
    let mut visible = flame();
    visible.seed.words[9] = 0;
    let mut hidden = visible;
    let mut draw = Host::new();
    draw.waterline = 20;
    let mut skip = Host::new();
    skip.waterline = 20;
    skip.draw_visuals = false;
    assert!(visible.advance(&mut draw).unwrap());
    assert!(hidden.advance(&mut skip).unwrap());
    assert_eq!(visible, hidden);
    assert_eq!(draw.random, skip.random);
    assert_eq!((draw.particles, skip.particles), (4, 0));
    assert_eq!(draw.log.last(), Some(&Visit::Effect(0x17)));
    let mut expected = GameRandomStreams::new(7);
    for _ in 0..12 {
        expected.next_u32(GameRandomStream::State113c);
    }
    assert_eq!(draw.random, expected);
}

#[test]
fn exhausted_strength_retires_before_collision_effects_or_alive_jitter() {
    let mut state = flame();
    state.seed.words[9] = 0;
    state.strength = 1;
    state.decay = 2;
    let mut host = Host::new();
    host.frame = 0;
    let before = host.random;
    let phase = state.phase;
    assert!(state.advance(&mut host).unwrap());
    assert_eq!((state.strength, state.phase), (-1, phase));
    assert_eq!(host.random, before);
    assert_eq!(host.log, [Visit::Activity]);
}

#[test]
fn terrain_accumulation_selects_all_four_raw_masks_after_the_threshold_only() {
    for (strength, tier) in [
        (0xc000, FireMaskTier::Strong),
        (0x8000, FireMaskTier::Medium),
        (0x4000, FireMaskTier::Weak),
        (0x3fff, FireMaskTier::Faint),
    ] {
        let mut state = flame();
        state.strength = strength;
        state.terrain_accumulator = 65535 - strength / 40;
        let mut host = Host::new();
        state.accumulate_terrain(&mut host).unwrap();
        assert!(host.stamps.is_empty());
        state.accumulate_terrain(&mut host).unwrap();
        assert_eq!(host.stamps[0], (tier, 10, 20));
        assert!(state.terrain_accumulator < 65536);
    }
}

#[test]
fn airborne_sweep_stops_at_last_clear_fraction_and_zeroes_velocity_on_contact() {
    let mut state = flame();
    state.velocity = MotionVelocity { x: 100 << 16, y: 0 };
    let mut host = Host::new();
    host.floor = None;
    host.wall = Some(40);
    host.random = GameRandomStreams::new(0);
    assert!(state.advance_motion(&mut host).unwrap());
    assert_eq!(state.velocity, MotionVelocity { x: 0, y: 0 });
    assert_eq!(&host.queries[..], &[(10, 21), (28, 19), (37, 19), (46, 19)]);
    assert!(((37 << 16)..(38 << 16)).contains(&state.position.x));
    let mut expected = GameRandomStreams::new(0);
    expected.next_u32(GameRandomStream::State1138);
    expected.next_u32(GameRandomStream::State1138);
    assert_eq!(host.random, expected);
}

#[test]
fn supported_floor_skips_all_airborne_draws_and_preserves_physical_velocity() {
    let mut state = flame();
    let before = state;
    let mut host = Host::new();
    let random = host.random;
    assert!(!state.advance_motion(&mut host).unwrap());
    assert_eq!(state, before);
    assert_eq!(host.random, random);
    assert_eq!(host.queries, [(10, 21)]);
}

#[test]
fn cached_event_and_all_streams_are_independent_of_render_poll_frequency() {
    let mut baseline = flame();
    baseline.seed.words[9] = 0;
    baseline.decay = 1;
    let mut baseline_host = Host::new();
    for _ in 0..50 {
        baseline_host.clear_visit();
        baseline.advance(&mut baseline_host).unwrap();
    }
    for fps in [0, 30, 60, 144, 240] {
        let mut state = flame();
        state.seed.words[9] = 0;
        state.decay = 1;
        let mut host = Host::new();
        host.draw_visuals = fps != 0;
        for tick in 0..50 {
            host.clear_visit();
            let before = state.canonical_words();
            for _ in tick * fps / 50..(tick + 1) * fps / 50 {
                let _ = state.presentation_words();
            }
            assert_eq!(state.canonical_words(), before);
            state.advance(&mut host).unwrap();
        }
        assert_eq!(state.canonical_words(), baseline.canonical_words());
        assert_eq!(host.random, baseline_host.random);
    }
}
