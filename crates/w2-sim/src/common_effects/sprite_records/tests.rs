use super::*;
use crate::test_support::Trace as Log;

fn packet(identity: u32, phase: i32, limit: i32, delta: i32) -> CommonExplosion {
    CommonExplosion {
        words: [
            identity,
            10,
            20,
            30,
            40,
            50,
            60,
            70,
            0x28d,
            phase as u32,
            limit as u32,
            delta as u32,
        ],
    }
}

#[test]
fn every_input_word_maps_to_original_retained_slot_and_readonly_draw_argument() {
    let packet = CommonExplosion {
        words: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
    };
    let record = CommonSpriteRecord::from_packet(packet);
    assert_eq!(record.words, [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 9]);
    let before = record;
    for _ in 0..144 {
        assert_eq!(record.presentation_words(), [1, 2, 3, 4, 9, 10]);
    }
    assert_eq!(record, before);
    let record = CommonSpriteRecord::from_packet(CommonExplosion {
        words: [
            u32::MAX,
            0x8000_0000,
            0xffff,
            0x8000_0001,
            5,
            6,
            7,
            8,
            0x4028d,
            u32::MAX,
            11,
            12,
        ],
    });
    assert_eq!(
        record.presentation_words(),
        [-1, i32::MIN, 0xffff, i32::MIN + 1, 0x4028d, -1]
    );
}

#[test]
fn empty_constructor_and_exact64_capacity_ignore_overflow_atomically() {
    let mut state = CommonSpriteRecords::new();
    assert!(state.is_empty());
    assert_eq!(state.len(), 0);
    assert_eq!(state.canonical_words().collect::<Log<_>>(), [0]);
    assert_eq!(state.advance(), 0);
    for identity in 0..64 {
        assert!(state.append(packet(identity, 0, 1000, 1)));
    }
    assert_eq!(state.len(), MAX_COMMON_SPRITE_RECORDS);
    let before = state;
    assert!(!state.append(packet(u32::MAX, i32::MAX, i32::MIN, i32::MAX)));
    assert_eq!(state, before);
    assert_eq!(
        state
            .records()
            .iter()
            .map(|record| record.words[0])
            .collect::<Log<_>>(),
        (0..64).collect::<Log<_>>()
    );
    assert_eq!(state.canonical_words().count(), 1 + 64 * 12);
    assert_eq!(
        (COMMON_SPRITE_TASK_CATEGORY, COMMON_SPRITE_TASK_ADDRESS),
        (10, [7, 0])
    );
}

#[test]
fn update_uses_old_velocity_wrapping_position_acceleration_and_phase() {
    let mut state = CommonSpriteRecords::new();
    assert!(state.append(CommonExplosion {
        words: [
            1,
            i32::MAX as u32,
            i32::MIN as u32,
            0xabcd,
            1,
            u32::MAX,
            i32::MAX as u32,
            0x8000_0000,
            0x28d,
            i32::MAX as u32,
            0,
            1
        ],
    }));
    assert_eq!(
        state.advance(),
        0,
        "wrapped negative phase remains below zero"
    );
    assert_eq!(
        state.records()[0].words,
        [
            1,
            i32::MIN as u32,
            i32::MAX as u32,
            0xabcd,
            i32::MIN as u32,
            i32::MAX as u32,
            i32::MAX as u32,
            0x8000_0000,
            i32::MIN as u32,
            0,
            1,
            0x28d,
        ]
    );
}

#[test]
fn signed_raw_phase_limit_comparison_retires_equality_without_masking() {
    for (phase, limit, delta, removed) in [
        (9, 10, 0, 0),
        (9, 10, 1, 1),
        (10, 10, 0, 1),
        (11, 10, 0, 1),
        (-2, -1, 0, 0),
        (-2, -1, 1, 1),
        (0, -1, 0, 1),
        (i32::MAX, 0, 1, 0),
        (0xffff, 0x10000, 0, 0),
        (0xffff, 0x10000, 1, 1),
    ] {
        let mut state = CommonSpriteRecords::new();
        assert!(state.append(packet(1, phase, limit, delta)));
        assert_eq!(
            state.advance(),
            removed,
            "phase{phase},limit{limit},delta{delta}"
        );
        assert_eq!(state.len(), 1 - removed);
    }
}

#[test]
fn all_records_update_before_last_record_swap_and_same_hole_is_rechecked() {
    let mut state = CommonSpriteRecords::new();
    for (identity, phase, limit) in [(1, 9, 10), (2, 0, 100), (3, 9, 10), (4, 0, 100), (5, 9, 10)] {
        assert!(state.append(packet(identity, phase, limit, 1)));
    }
    assert_eq!(state.advance(), 3);
    //A dies->E(already dead) moves->D moves; C dies, leaving[D,B].
    assert_eq!(
        state
            .records()
            .iter()
            .map(|record| record.words[0])
            .collect::<Log<_>>(),
        [4, 2]
    );
    for record in state.records() {
        assert_eq!(
            record.words,
            [
                record.words[0],
                50,
                70,
                30,
                100,
                120,
                60,
                70,
                1,
                100,
                1,
                0x28d
            ]
        );
    }
    assert_eq!(state.advance(), 0);
    for record in state.records() {
        assert_eq!(
            (
                record.words[1],
                record.words[2],
                record.words[4],
                record.words[5],
                record.words[8]
            ),
            (150, 190, 160, 190, 2)
        );
    }
}

#[test]
fn append_after_compaction_overwrites_new_slot_and_new_expired_record_draws_until_update() {
    let mut state = CommonSpriteRecords::new();
    assert!(state.append(packet(1, 0, 1, 1)));
    assert!(state.append(packet(2, 0, 20, 1)));
    assert_eq!(state.advance(), 1);
    assert!(state.append(packet(3, 10, 10, 0)));
    assert_eq!(
        state.records()[1],
        CommonSpriteRecord::from_packet(packet(3, 10, 10, 0))
    );
    assert_eq!(state.records()[1].presentation_words()[5], 10);
    assert_eq!(state.advance(), 1);
    assert_eq!(state.len(), 1);
    assert_eq!(state.records()[0].words[0], 2);
}

#[test]
fn final_terrain_explosion_packet_advances_to_exact_retirement_visit() {
    let mut state = CommonSpriteRecords::new();
    let explosion = CommonExplosion {
        words: [0x60000, 7, 9, 0, 0, 0, 0, 0, 0x28d, 0, 0x10000, 0x1999],
    };
    assert!(state.append(explosion));
    for visit in 0..=10 {
        assert_eq!(
            state.records()[0].presentation_words(),
            [0x60000, 7, 9, 0, 0x28d, visit * 0x1999]
        );
        assert_eq!(state.advance(), if visit == 10 { 1 } else { 0 });
    }
    assert!(state.is_empty());
    assert_eq!(state.advance(), 0);
    assert_eq!(state.canonical_words().collect::<Log<_>>(), [0]);
}
