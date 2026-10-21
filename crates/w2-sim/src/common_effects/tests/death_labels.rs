use super::*;

fn world_for(labels: usize, quota_full: bool) -> World {
    let values = [0, 100, 65535, 0xffff0000, 10000, u32::MAX];
    World {
        draws: values
            .into_iter()
            .cycle()
            .take(labels * 6)
            .map(|word| (GameRandomStream::State113c, word))
            .collect(),
        spark_quota_full: quota_full,
        ..World::default()
    }
}

#[test]
fn nul_length_and_twelve_byte_boundaries_choose_exact_label_positions_and_full_packets() {
    let three: &[i32] = &[-0x180000, 0, 0x180000];
    let five: &[i32] = &[-0x300000, -0x180000, 0, 0x180000, 0x300000];
    let seven: &[i32] = &[
        -0x480000, -0x300000, -0x180000, 0, 0x180000, 0x300000, 0x480000,
    ];
    let mut nul = [b'y'; 52];
    nul[..11].fill(b'x');
    nul[11] = 0;
    for (name, offsets) in [
        (&[][..], three),
        (&[0, b'x'][..], three),
        (&[b'x'; 11][..], three),
        (&nul[..], three),
        (&[b'x'; 12][..], five),
        (&[b'x'; 23][..], five),
        (&[b'x'; 24][..], seven),
        (&[b'x'; 35][..], seven),
    ] {
        let position = GroundPosition::new(i32::MIN + 3, i32::MIN + 7);
        let mut world = world_for(offsets.len(), false);
        let mut packets: Log<_> = Log::new();
        let count = emit_death_labels(name, position, &mut world, |world, packet| {
            let index = packets.len();
            assert_eq!(
                world.consumed,
                (index + 1) * 6,
                "the SAME113c draws for both rings precede this label's42e"
            );
            assert_eq!(world.ring_particles.len(), (index + 1) * 6);
            packets.push(packet);
            Ok(())
        })
        .unwrap();
        assert_eq!(count, offsets.len());
        assert_eq!(world.consumed, offsets.len() * 6);
        for (packet, offset) in packets.iter().zip(offsets) {
            assert_eq!(
                packet.words,
                [
                    0x60000,
                    position.x.wrapping_add(*offset) as u32,
                    position.y.wrapping_sub(0x210000) as u32,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0x28d,
                    0,
                    0x10000,
                    0x1999,
                ]
            );
        }
        for (label, offset) in offsets.iter().enumerate() {
            let x = position.x.wrapping_add(*offset);
            let y = position.y.wrapping_sub(0x210000);
            for (index, phase) in [0x666, 0x667, 0x8f5, 0x3d7, 0x43b, 0x666]
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    world.ring_particles[label * 6 + index].words,
                    [0x60001 + (index as i32 % 3) * 3, x, y, 0, 0, 0x27b, phase,]
                );
            }
        }
        assert!(
            world.effects.is_empty(),
            "death labels emit no duplicate terrain-burst audio"
        );
        assert!(
            world.particles.is_empty(),
            "death labels never enter debris or helper-quota constructors"
        );
        assert!(
            world.queries.is_empty(),
            "death labels never query or change collision terrain"
        );
    }
}

#[test]
fn every_label_consumes_exactly_six113c_draws_even_when_helper_spark_quota_is_full() {
    let position = GroundPosition { x: 123, y: -456 };
    let mut available = world_for(5, false);
    let mut full = world_for(5, true);
    let mut accepted_packets: Log<_> = Log::new();
    let mut full_packets: Log<_> = Log::new();
    assert_eq!(
        emit_death_labels(&[b'x'; 12], position, &mut available, |_, packet| {
            accepted_packets.push(packet);
            Ok(())
        })
        .unwrap(),
        5
    );
    assert_eq!(
        emit_death_labels(&[b'x'; 12], position, &mut full, |_, packet| {
            full_packets.push(packet);
            Ok(())
        })
        .unwrap(),
        5
    );
    assert_eq!(available.consumed, 30);
    assert_eq!(full.consumed, 30);
    assert_eq!(full.ring_particles, available.ring_particles);
    assert_eq!(full.retained_particles, available.retained_particles);
    assert_eq!(
        full.retained_particles.len(),
        30,
        "direct45c470 rings bypass45c3d0's helper24 quota"
    );
    assert_eq!(full_packets, accepted_packets);
    assert!(full.effects.is_empty());
    assert!(full.particles.is_empty());
    assert!(full.queries.is_empty());
}

#[test]
fn failed_label_packet_keeps_its_exact_six_draw_prefix_and_never_starts_the_next_label() {
    let mut world = world_for(3, true);
    let mut attempted: Log<_> = Log::new();
    assert_eq!(
        emit_death_labels(
            b"",
            GroundPosition { x: 0, y: 0 },
            &mut world,
            |world, packet| {
                assert_eq!(world.consumed, 6);
                attempted.push(packet);
                Err("shared42e receipt rejected")
            }
        ),
        Err(TerrainBurstError::World("shared42e receipt rejected"))
    );
    assert_eq!(world.consumed, 6);
    assert_eq!(world.ring_particles.len(), 6);
    assert_eq!(
        attempted,
        [CommonExplosion {
            words: [
                0x60000,
                (-0x180000_i32) as u32,
                (-0x210000_i32) as u32,
                0,
                0,
                0,
                0,
                0,
                0x28d,
                0,
                0x10000,
                0x1999,
            ]
        }]
    );
    assert!(world.effects.is_empty());
    assert!(world.particles.is_empty());
    assert!(world.queries.is_empty());
}

#[test]
fn factored_ring_kernel_rejects_invalid_power_before_any_random_or_world_service() {
    for power in [i32::MIN, -1, 256, i32::MAX] {
        let mut world = World::default();
        let before = world.clone();
        assert_eq!(
            emit_blast_rings(1, power, GroundPosition { x: 1, y: 2 }, &mut world),
            Err(TerrainBurstError::PowerOutsideProfile(power))
        );
        assert_eq!(world, before);
    }
}
