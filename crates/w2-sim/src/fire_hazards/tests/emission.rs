use super::fixture::{Host, Visit, flame};
use super::*;

#[test]
fn generation_count_zero_and_four_each_construct_one_initial_petrol_flame_before_cue() {
    for count in [0, 4, 255] {
        let mut host = Host::new();
        let position = GroundPosition { x: -1, y: 123 };
        emit_petrol(
            PetrolFire {
                generation_setting: count,
                decay_span: 5000,
                child_delay_ms: 100,
            },
            position,
            &mut host,
        )
        .unwrap();
        assert_eq!(host.children.len(), 1);
        let initial = host.children[0];
        assert_eq!(
            initial.seed.words,
            [
                -1,
                123,
                0,
                0x40000,
                0,
                8,
                1,
                5000,
                100,
                i32::from(count / 2)
            ]
        );
        assert_eq!(&host.log[..], &[Visit::Construct, Visit::Effect(0x1b)]);
        let mut expected = GameRandomStreams::new(7);
        expected.next_u32(GameRandomStream::State1138);
        expected.next_u32(GameRandomStream::State1138);
        assert_eq!(host.random, expected);
    }
}

#[test]
fn refused_initial_allocation_still_emits_the_native_burst_cue_without_constructor_draws() {
    let mut host = Host::new();
    host.refuse = true;
    let before = host.random;
    emit_petrol(
        PetrolFire {
            generation_setting: 0,
            decay_span: 50,
            child_delay_ms: 100,
        },
        GroundPosition { x: 0, y: 0 },
        &mut host,
    )
    .unwrap();
    assert!(host.children.is_empty());
    assert_eq!(host.random, before);
    assert_eq!(&host.log[..], &[Visit::Construct, Visit::Effect(0x1b)]);
}

#[test]
fn child_count200_admits_the_next_constructor_but201_skips_before_any_draw_or_packet_edit() {
    let mut host = Host::new();
    host.live = 200;
    let mut seed = flame().seed;
    seed.words[4] = -1;
    assert!(spawn_child(&mut seed, &mut host).unwrap());
    assert_eq!(host.live, 201);
    let packet = seed;
    let random = host.random;
    let allocated = host.children.len();
    assert!(!spawn_child(&mut seed, &mut host).unwrap());
    assert_eq!(seed, packet);
    assert_eq!(host.random, random);
    assert_eq!(host.children.len(), allocated);
}

#[test]
fn seven_blocked_child_probes_reflect_orientation_keep_fractional_anchor_and_still_allocate() {
    let mut host = Host::new();
    host.all_solid = true;
    let mut seed = flame().seed;
    seed.words[0] += 123;
    seed.words[1] += 456;
    seed.words[4] = -1;
    let position = seed.position();
    assert!(spawn_child(&mut seed, &mut host).unwrap());
    assert_eq!(host.queries.len(), 7);
    assert_eq!(host.queries[0].1, 20);
    assert_eq!(host.queries[6].1, 14);
    assert_eq!(seed.position(), position);
    assert_eq!(seed.words[4], 1);
    assert_eq!(host.children[0].position, position);
}

#[test]
fn refused_child_keeps_the_placement_draw_and_mutation_without_constructor_draws() {
    let mut host = Host::new();
    host.refuse = true;
    let mut seed = flame().seed;
    seed.words[4] = -1;
    let mut expected = GameRandomStreams::new(7);
    let distance = (expected.next_u32(GameRandomStream::State1138) & 3) as i32 + 3;
    assert!(!spawn_child(&mut seed, &mut host).unwrap());
    assert_eq!(seed.position().x, (10 - distance) << 16);
    assert_eq!(host.random, expected);
    assert!(host.children.is_empty());
}

#[test]
fn oil_boundary_delivers_synchronous_blast_then_four_ordered_native_seeds_then_effect() {
    let mut host = Host::new();
    let position = GroundPosition { x: 123, y: -456 };
    emit_oil_ignition(position, None, &mut host).unwrap();
    assert_eq!(
        &host.log[..],
        &[
            Visit::Blast,
            Visit::Construct,
            Visit::Construct,
            Visit::Construct,
            Visit::Construct,
            Visit::Effect(0x1b)
        ]
    );
    for (state, (x, y)) in host.children[..4].iter().zip([
        (-0x80000, -0x80000),
        (0x80000, -0x80000),
        (-0x80000, 0x80000),
        (0x80000, 0x80000),
    ]) {
        assert_eq!(state.seed.words, [123, -456, x, y, 0, 4, 1, 5000, 100, 15]);
    }
}

#[test]
fn synchronous_oil_contact_updates_the_current_flame_before_cooldown_and_later_child_logic() {
    let mut state = flame();
    state.strength = 20000;
    let before = state;
    let mut host = Host::new();
    host.ignite_oil = true;
    host.candidates[0] = Some(FireCandidate {
        key: 10,
        category: 10,
        position: GroundPosition::new(15 << 16, 20 << 16),
    });
    state.contact(&mut host).unwrap();
    assert!(state.strength > before.strength);
    assert!(state.velocity.x < before.velocity.x);
    assert_eq!(host.children.len(), 4);
    assert_eq!(
        &host.log[..],
        &[
            Visit::Contact(10),
            Visit::Blast,
            Visit::Construct,
            Visit::Construct,
            Visit::Construct,
            Visit::Construct,
            Visit::Effect(0x1b),
            Visit::Particle(0x27b)
        ]
    );
    assert!((100..=227).contains(&state.cooldown));
}
