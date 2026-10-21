use super::*;

#[test]
fn retained_fire_spark_lifetime_and_rng_survive_hidden_drawing_at_every_frame_rate() {
    for delta in [0x20c, 700, 0x353] {
        let packet = FireParticle {
            words: [0xdff00, 10 << 16, 20 << 16, -32768, 32767, 0x281, delta],
        };
        let lifetime = (65536 + delta - 1) / delta;
        let mut baseline = None;
        for fps in [0, 30, 60, 144, 240] {
            let mut spark = FireSparkState::construct(packet);
            let mut random = GameRandomStreams::new(123);
            for tick in 0..lifetime {
                let before = (spark, random);
                for _ in tick * fps / 50..(tick + 1) * fps / 50 {
                    let _ = spark.presentation_words();
                }
                assert_eq!((spark, random), before);
                assert_eq!(spark.advance(&mut random), tick + 1 == lifetime);
            }
            assert_eq!(random.states().state_1138, 123);
            assert_eq!(random.states().state_113c, 123);
            let mut expected = GameRandomStreams::new(123);
            for _ in 0..lifetime * 2 {
                expected.next_u32(GameRandomStream::State30c8);
            }
            assert_eq!(random, expected);
            if let Some(expected) = baseline {
                assert_eq!((spark, random), expected);
            } else {
                baseline = Some((spark, random));
            }
        }
    }
}

#[test]
fn sprite_task_phase_retirement_is_signed_high_word_and_position_uses_old_velocity() {
    let mut spark = FireSparkState::construct(FireParticle {
        words: [0xdff00, -1, 2, -7, 7, 0x27b, 0x20c],
    });
    spark.phase = 65535;
    assert!(spark.advance(&mut GameRandomStreams::new(0)));
    assert_eq!(spark.position, GroundPosition { x: -8, y: 9 });
    assert_eq!(spark.presentation_words()[4], 0x80027b);
    spark.phase = i32::MAX;
    assert!(
        !spark.advance(&mut GameRandomStreams::new(0)),
        "wrapped negative high words do not retire"
    );
    assert_eq!(FIRE_SPARK_CATEGORY, 17);
    assert_eq!(MAX_FIRE_SPARKS, 24);
}
