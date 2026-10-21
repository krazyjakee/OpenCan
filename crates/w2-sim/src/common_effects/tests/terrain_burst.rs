use super::*;

fn world_for(power: i32, prefix: &[u32], word: u32) -> World {
    let count = power / 10 + 3;
    let mut draws: Log<_> = prefix
        .iter()
        .map(|&value| (GameRandomStream::State113c, value))
        .collect();
    draws.extend(core::iter::repeat_n(
        (GameRandomStream::State113c, word),
        (power / 6 * 4 + count * 2) as usize,
    ));
    World {
        draws,
        ..World::default()
    }
}

#[test]
fn invalid_power_rejects_before_audio_terrain_constructor_or_random() {
    for power in [i32::MIN, -1, 256, i32::MAX] {
        let mut world = World::default();
        let before = world.clone();
        assert_eq!(
            emit_terrain_burst(
                1,
                power,
                GroundPosition { x: 1, y: 2 },
                &mut world,
                |_| panic!("invalid power applied terrain"),
                |_, _| panic!("invalid power constructed debris")
            ),
            Err(TerrainBurstError::PowerOutsideProfile(power))
        );
        assert_eq!(world, before);
    }
}

#[test]
fn effect1_audio_precedes_terrain_then_all_debris_then_both_rings() {
    let position = GroundPosition { x: 3, y: -4 };
    let mut world = world_for(6, &[0x1234_56ff], 0);
    let terrain_called = core::cell::Cell::new(false);
    let mut constructed: Log<_> = Log::new();
    let result = emit_terrain_burst(
        1,
        6,
        position,
        &mut world,
        |world| {
            assert_eq!(world.consumed, 1);
            assert_eq!(
                world.effects,
                [FireEffect {
                    position,
                    words: [0x25, 7, 0x10000, 0x10000, 0],
                }]
            );
            assert!(world.ring_particles.is_empty());
            terrain_called.set(true);
            Ok(())
        },
        |world, debris| {
            assert!(terrain_called.get());
            assert_eq!(world.consumed, 5);
            assert!(world.ring_particles.is_empty());
            constructed.push(debris);
            Ok(true)
        },
    )
    .unwrap();
    assert_eq!(
        constructed,
        [CommonDebris::construct([
            3, -4, -24577, -73731, 0x40251, 0x28f,
        ])]
    );
    assert_eq!(result.debris_insertions, 1);
    assert_eq!(result.ring_attempts, 6);
    assert_eq!(world.ring_particles.len(), 6);
    assert_eq!(world.consumed, 11);
    assert!(world.particles.is_empty());
    assert_eq!(
        result.explosion,
        Some(CommonExplosion {
            words: [
                0x60000,
                3,
                (-4_i32) as u32,
                0,
                0,
                0,
                0,
                0,
                0x28d,
                0,
                0x10000,
                0x1999
            ],
        })
    );
}

#[test]
fn effect_branches_preserve_exact113c_draw_admission_and_audio_words() {
    for (effect, prefix, cue, priority) in [
        (1, Some(1), Some(0x26), 7),
        (1, Some(2), Some(0x27), 7),
        (2, None, None, 0),
        (3, Some(0x1230), Some(0x33), 6),
        (4, Some(0), Some(0x33), 6),
        (5, Some(16), Some(0x33), 6),
        (3, Some(1), None, 0),
        (4, Some(15), None, 0),
        (5, Some(0xffff), None, 0),
        (-1, None, None, 0),
        (0, None, None, 0),
        (6, None, None, 0),
    ] {
        let storage = [prefix.unwrap_or(0)];
        let prefix = &storage[..usize::from(prefix.is_some())];
        let mut world = world_for(0, prefix, 0);
        let result = emit_terrain_burst(
            effect,
            0,
            GroundPosition { x: 7, y: 9 },
            &mut world,
            |world| {
                assert_eq!(world.consumed, prefix.len());
                Ok(())
            },
            |_, _| panic!("zero power has no debris attempts"),
        )
        .unwrap();
        let expected: Log<_> = cue
            .into_iter()
            .map(|cue| FireEffect {
                position: GroundPosition { x: 7, y: 9 },
                words: [cue, priority, 0x10000, 0x10000, 0],
            })
            .collect();
        assert_eq!(world.effects, expected);
        assert_eq!(world.consumed, prefix.len() + 6);
        assert_eq!(result.ring_attempts, 6);
        assert_eq!(result.explosion.is_some(), (1..=5).contains(&effect));
    }
}

#[test]
fn direct_rings_use_cosine_x_sine_y_integer_scale_first_and_wrapped_coordinates() {
    let position = GroundPosition { x: -7, y: i32::MAX };
    let mut world = world_for(150, &[], 0xffff);
    world.spark_quota_full = true;
    let mut attempts = 0;
    let result = emit_terrain_burst(
        2,
        150,
        position,
        &mut world,
        |_| Ok(()),
        |_, _| {
            attempts += 1;
            Ok(false)
        },
    )
    .unwrap();
    assert_eq!(attempts, 25);
    assert_eq!(result.debris_insertions, 0);
    assert_eq!(result.ring_attempts, 36);
    //index4 of18 has exact angle4000: positive cosine0, positive sine10000.
    assert_eq!(
        world.ring_particles[4].words,
        [
            0x60009,
            -7,
            i32::MAX.wrapping_add(2 * 0x10000),
            0,
            5 * 0x10000,
            0x27d,
            0x8f5,
        ]
    );
    assert_eq!(
        world.ring_particles[18 + 4].words,
        [
            0x60009,
            -7,
            i32::MAX.wrapping_add(0x10000),
            0,
            10 * 0x10000,
            0x27d,
            0x666,
        ]
    );
    assert_eq!(world.consumed, 25 * 4 + 36);
    assert_eq!(
        world.retained_particles.len(),
        36,
        "direct rings bypass helper24 quota"
    );
    assert!(world.particles.is_empty());
}

#[test]
fn ring_order_resource_phase_and_final_packet_cover_original_power_thresholds() {
    for (power, ring_resource, explosion_resource) in [
        (0, 0x27b, 0x28d),
        (29, 0x27b, 0x28d),
        (30, 0x27c, 0x28d),
        (39, 0x27c, 0x28d),
        (40, 0x27c, 0x28e),
        (44, 0x27c, 0x28e),
        (45, 0x27d, 0x28e),
        (59, 0x27d, 0x28e),
        (60, 0x27d, 0x28f),
        (79, 0x27d, 0x28f),
        (80, 0x27d, 0x290),
        (255, 0x27d, 0x290),
    ] {
        let mut world = world_for(power, &[0], 100);
        let result = emit_terrain_burst(
            1,
            power,
            GroundPosition { x: 0, y: 0 },
            &mut world,
            |_| Ok(()),
            |_, _| Ok(false),
        )
        .unwrap();
        let count = (power / 10 + 3) as usize;
        assert_eq!(world.ring_particles.len(), count * 2);
        for (index, packet) in world.ring_particles.iter().enumerate() {
            assert_eq!(
                packet.words[0],
                0x60001 + ((index % count) * count) as i32 % 32
            );
            assert_eq!(packet.words[5], ring_resource);
            assert_eq!(packet.words[6], if index < count { 0x667 } else { 0x3d8 });
        }
        assert_eq!(world.consumed, 1 + (power / 6 * 4) as usize + 2 * count);
        assert_eq!(
            result.explosion.unwrap().words,
            [
                0x60000,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                explosion_resource,
                0,
                0x10000,
                0x1999,
            ]
        );
    }
}

#[test]
fn every_defined_effect_has_exact_twelve_word_explosion_packet_and_unknown_has_none() {
    for (effect, resource, phase_delta) in [
        (2, 0x295, 0x51e),
        (3, 0x291, 0x1999),
        (4, 0x291, 0x1999),
        (5, 0x291, 0x1999),
    ] {
        let prefix: &[u32] = if effect == 2 { &[] } else { &[1] };
        let mut world = world_for(0, prefix, 0);
        let result = emit_terrain_burst(
            effect,
            0,
            GroundPosition { x: -1, y: 2 },
            &mut world,
            |_| Ok(()),
            |_, _| Ok(false),
        )
        .unwrap();
        assert_eq!(
            result.explosion.unwrap().words,
            [
                0x60000,
                u32::MAX,
                2,
                0,
                0,
                0,
                0,
                0,
                resource,
                0,
                0x10000,
                phase_delta,
            ]
        );
    }
    let mut world = world_for(0, &[], 0);
    assert!(
        emit_terrain_burst(
            99,
            0,
            GroundPosition { x: 0, y: 0 },
            &mut world,
            |_| Ok(()),
            |_, _| Ok(false)
        )
        .unwrap()
        .explosion
        .is_none()
    );
}

#[test]
fn terrain_or_constructor_error_preserves_exact_ordered_prefix_without_later_draws() {
    let mut world = world_for(6, &[0], 0);
    assert_eq!(
        emit_terrain_burst(
            1,
            6,
            GroundPosition { x: 0, y: 0 },
            &mut world,
            |_| Err("terrain failed"),
            |_, _| panic!("failed terrain constructed debris")
        ),
        Err(TerrainBurstError::World("terrain failed"))
    );
    assert_eq!(world.consumed, 1);
    assert_eq!(world.effects.len(), 1);
    assert!(world.ring_particles.is_empty());
    let mut world = world_for(6, &[0], 0);
    assert_eq!(
        emit_terrain_burst(
            1,
            6,
            GroundPosition { x: 0, y: 0 },
            &mut world,
            |_| Ok(()),
            |_, _| Err("allocation owner failed")
        ),
        Err(TerrainBurstError::World("allocation owner failed"))
    );
    assert_eq!(world.consumed, 5);
    assert!(world.ring_particles.is_empty());
}
