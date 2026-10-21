use super::*;
use alloc::{vec, vec::Vec};
fn header() -> Header {
    Header {
        profile: 0x0102030405060708,
        seed: 0x11223344,
        configuration: [0x11; 32],
        resources: [0x22; 32],
        snapshot_version: 1,
    }
}
fn command(tick: u64, receipt: u64, action: Action) -> AcceptedCommand {
    AcceptedCommand {
        tick,
        receipt,
        epoch: 9,
        input_ordinal: None,
        action,
    }
}
fn fixture() -> ReplayLog {
    ReplayLog::new(
        header(),
        vec![
            AcceptedCommand {
                input_ordinal: Some(500),
                ..command(5, 40, Action::Press(Control::Fire))
            },
            AcceptedCommand {
                input_ordinal: Some(499),
                ..command(5, 45, Action::Release(Control::Fire))
            },
            command(6, 100, Action::SelectWeapon(0x12345678)),
        ],
        vec![
            Snapshot {
                tick: 5,
                payload: vec![1, 2, 3],
            },
            Snapshot {
                tick: 6,
                payload: vec![4, 5],
            },
        ],
        Limits::default(),
    )
    .unwrap()
}
#[test]
fn golden_byte_order_round_trip_preserves_optional_ordinal_and_equal_tick_receipts() {
    let value = fixture();
    let bytes = value.encode(Limits::default()).unwrap();
    assert_eq!(&bytes[..12], b"W2REPLAY\x01\0\x32\0");
    assert_eq!(&bytes[12..20], &[8, 7, 6, 5, 4, 3, 2, 1]);
    assert_eq!(&bytes[20..24], &[0x44, 0x33, 0x22, 0x11]);
    assert_eq!(&bytes[88..100], &[1, 0, 0, 0, 3, 0, 0, 0, 2, 0, 0, 0]);
    assert_eq!(&bytes[100..104], &[35, 0, 0, 0]);
    assert_eq!(&bytes[128..139], &[1, 0xf4, 1, 0, 0, 0, 0, 0, 0, 1, 9]);
    assert_eq!(
        ReplayLog::decode(&bytes, header(), Limits::default()).unwrap(),
        value
    );
    assert_eq!(value.commands()[0].tick, value.commands()[1].tick);
    assert!(value.commands()[0].input_ordinal > value.commands()[1].input_ordinal);
    assert_eq!(value.commands()[2].input_ordinal, None);
}
#[test]
fn every_log_truncation_counted_oversize_and_trailing_data_rejects() {
    let bytes = fixture().encode(Limits::default()).unwrap();
    for end in 0..bytes.len() {
        assert!(
            ReplayLog::decode(&bytes[..end], header(), Limits::default()).is_err(),
            "{end}"
        );
    }
    for offset in [92, 96, 100] {
        let mut bad = bytes.clone();
        bad[offset..offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(ReplayLog::decode(&bad, header(), Limits::default()).is_err());
    }
    let mut bad = bytes;
    bad.push(0);
    assert_eq!(
        ReplayLog::decode(&bad, header(), Limits::default()),
        Err(ReplayError::TrailingData)
    );
}
#[test]
fn versions_rate_identity_optional_and_action_tags_are_explicit() {
    let bytes = fixture().encode(Limits::default()).unwrap();
    for (offset, value) in [
        (0, b'X'),
        (8, 2),
        (10, 60),
        (12, 9),
        (88, 2),
        (128, 2),
        (137, 99),
        (138, 14),
    ] {
        let mut bad = bytes.clone();
        bad[offset] = value;
        assert!(
            ReplayLog::decode(&bad, header(), Limits::default()).is_err(),
            "offset{offset}"
        );
    }
    let mut changed = header();
    changed.seed ^= 1;
    assert_eq!(
        ReplayLog::decode(&bytes, changed, Limits::default()),
        Err(ReplayError::IncompatibleHeader)
    );
}
#[test]
fn all_controls_and_combined_hud_actions_round_trip_without_input_identity() {
    let mut actions = Vec::new();
    for control in Control::ALL {
        actions.extend([Action::Press(control), Action::Release(control)]);
    }
    actions.extend([
        Action::Cancel,
        Action::SelectWeapon(u32::MAX),
        Action::SetTarget {
            owner: [2, 8],
            position: [i32::MIN, i32::MAX],
        },
        Action::SetStrikeDirection(-1),
        Action::SetStrikeDirection(1),
        Action::SetStrikeDirection(i32::MIN),
        Action::SetStrikeDirection(i32::MAX),
        Action::SetGirderVariant(0),
        Action::SetGirderVariant(17),
        Action::SetGirderVariant(i32::MIN),
        Action::SetGirderVariant(i32::MAX),
        Action::AimUp,
        Action::AimDown,
        Action::CycleFuse,
        Action::BeginCharge,
        Action::ReleaseFire,
        Action::SetPaused(true),
        Action::SetPaused(false),
        Action::Skip,
    ]);
    let commands = actions
        .into_iter()
        .enumerate()
        .map(|(n, action)| command(0, n as u64, action))
        .collect();
    let value = ReplayLog::new(header(), commands, vec![], Limits::default()).unwrap();
    assert_eq!(
        ReplayLog::decode(
            &value.encode(Limits::default()).unwrap(),
            header(),
            Limits::default()
        )
        .unwrap(),
        value
    );
    assert!(Control::try_from(14).is_err());
    let paused = ReplayLog::new(
        header(),
        vec![command(0, 0, Action::SetPaused(true))],
        vec![],
        Limits::default(),
    )
    .unwrap();
    let mut bytes = paused.encode(Limits::default()).unwrap();
    *bytes.last_mut().unwrap() = 2;
    assert_eq!(
        ReplayLog::decode(&bytes, header(), Limits::default()),
        Err(ReplayError::InvalidBoolean(2))
    );
}
#[test]
fn duplicate_reverse_receipts_and_ticks_reject_without_changing_prefix() {
    let mut writer = LogWriter::new(header(), Limits::default()).unwrap();
    writer.push_command(command(5, 10, Action::Cancel)).unwrap();
    for bad in [
        command(5, 10, Action::Skip),
        command(5, 9, Action::Skip),
        command(4, 11, Action::Skip),
    ] {
        assert!(writer.push_command(bad).is_err());
        assert_eq!(writer.log().commands().len(), 1);
    }
    writer
        .push_command(command(5, u64::MAX, Action::Skip))
        .unwrap();
    assert!(writer.push_command(command(5, 0, Action::Skip)).is_err());
    let mut bytes = fixture().encode(Limits::default()).unwrap();
    // First command occupies39B; second receipt begins at139+4+8.
    bytes[151..159].copy_from_slice(&40u64.to_le_bytes());
    assert!(matches!(
        ReplayLog::decode(&bytes, header(), Limits::default()),
        Err(ReplayError::ReceiptOrder { .. })
    ));
}
#[test]
fn snapshot_count_individual_and_aggregate_allocation_limits_reject() {
    let limits = Limits {
        commands: 1,
        ..Limits::default()
    };
    assert!(matches!(
        fixture().encode(limits),
        Err(ReplayError::Limit { .. })
    ));
    let limits = Limits {
        snapshot_bytes: 2,
        ..Limits::default()
    };
    assert!(matches!(
        fixture().encode(limits),
        Err(ReplayError::Limit { .. })
    ));
    let limits = Limits {
        log_bytes: 200,
        ..Limits::default()
    };
    assert!(matches!(
        fixture().encode(limits),
        Err(ReplayError::Limit { .. })
    ));
    let mut writer = LogWriter::new(
        header(),
        Limits {
            snapshots: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    writer
        .push_snapshot(Snapshot {
            tick: 0,
            payload: vec![1],
        })
        .unwrap();
    assert!(
        writer
            .push_snapshot(Snapshot {
                tick: 1,
                payload: vec![2]
            })
            .is_err()
    );
    assert_eq!(writer.log().snapshots().len(), 1);
    let bad = Limits {
        log_bytes: usize::MAX,
        ..Limits::default()
    };
    assert!(LogWriter::new(header(), bad).is_err());
    let mut capacity = Vec::with_capacity(4096);
    capacity.push(1);
    assert!(
        ReplayLog::new(
            header(),
            vec![],
            vec![Snapshot {
                tick: 0,
                payload: capacity
            }],
            Limits {
                log_bytes: 1024,
                ..Limits::default()
            }
        )
        .is_err()
    );
}
#[test]
fn first_sampled_tick_byte_prefix_and_missing_tick_side_are_reported() {
    let expected = vec![
        Snapshot {
            tick: 0,
            payload: vec![1, 2],
        },
        Snapshot {
            tick: 1,
            payload: vec![3, 4],
        },
    ];
    let actual = vec![
        expected[0].clone(),
        Snapshot {
            tick: 1,
            payload: vec![3, 9],
        },
    ];
    let difference = first_difference(&expected, &actual, Limits::default())
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            difference.tick,
            difference.byte_offset,
            difference.expected,
            difference.actual
        ),
        (1, Some(1), Some(4), Some(9))
    );
    let actual = vec![
        expected[0].clone(),
        Snapshot {
            tick: 1,
            payload: vec![3],
        },
    ];
    let difference = first_difference(&expected, &actual, Limits::default())
        .unwrap()
        .unwrap();
    assert_eq!((difference.byte_offset, difference.actual), (Some(1), None));
    let difference = first_difference(&expected, &expected[..1], Limits::default())
        .unwrap()
        .unwrap();
    assert_eq!(difference.tick, 1);
    assert!(difference.expected_snapshot_present);
    assert!(!difference.actual_snapshot_present);
    assert_eq!(
        first_difference(&expected, &expected, Limits::default()).unwrap(),
        None
    );
}
#[test]
fn malformed_late_tail_is_validated_before_early_divergence() {
    let expected = vec![
        Snapshot {
            tick: 0,
            payload: vec![1],
        },
        Snapshot {
            tick: 1,
            payload: vec![2],
        },
    ];
    let actual = vec![
        Snapshot {
            tick: 0,
            payload: vec![9],
        },
        Snapshot {
            tick: 0,
            payload: vec![2],
        },
    ];
    assert!(matches!(
        first_difference(&expected, &actual, Limits::default()),
        Err(ReplayError::TickOrder { .. })
    ));
    let actual = vec![
        Snapshot {
            tick: 0,
            payload: vec![9],
        },
        Snapshot {
            tick: 1,
            payload: vec![0; 3],
        },
    ];
    assert!(matches!(
        first_difference(
            &expected,
            &actual,
            Limits {
                snapshot_bytes: 2,
                ..Limits::default()
            }
        ),
        Err(ReplayError::Limit { .. })
    ));
}
#[test]
fn domain_hash_binds_tick_projection_rules_and_resources() {
    let snapshot = Snapshot {
        tick: 12,
        payload: vec![1, 2, 3],
    };
    let digest = snapshot_digest(header(), &snapshot, Limits::default()).unwrap();
    // Python hashlib.sha256 over the v1 domain and independently packed
    // little-endian header, tick, payload length and payload fixes the framing.
    assert_eq!(
        digest,
        [
            0x39, 0x8b, 0x8e, 0xfc, 0xa0, 0xb0, 0x3c, 0xe6, 0xe3, 0xef, 0x51, 0xf7, 0x55, 0x65,
            0xee, 0x5f, 0xcf, 0x4a, 0x8f, 0xb9, 0x6e, 0x2b, 0x84, 0xc3, 0x50, 0x8c, 0x3f, 0xc1,
            0xd1, 0x59, 0xdf, 0xb7,
        ]
    );
    assert_ne!(
        digest,
        snapshot_digest(
            header(),
            &Snapshot {
                tick: 13,
                ..snapshot.clone()
            },
            Limits::default()
        )
        .unwrap()
    );
    let mut changed = header();
    changed.snapshot_version += 1;
    assert_ne!(
        digest,
        snapshot_digest(changed, &snapshot, Limits::default()).unwrap()
    );
    changed = header();
    changed.resources[0] ^= 1;
    assert_ne!(
        digest,
        snapshot_digest(changed, &snapshot, Limits::default()).unwrap()
    );
    changed = header();
    changed.profile ^= 1;
    assert_ne!(
        digest,
        snapshot_digest(changed, &snapshot, Limits::default()).unwrap()
    );
    changed = header();
    changed.seed ^= 1;
    assert_ne!(
        digest,
        snapshot_digest(changed, &snapshot, Limits::default()).unwrap()
    );
    changed = header();
    changed.configuration[0] ^= 1;
    assert_ne!(
        digest,
        snapshot_digest(changed, &snapshot, Limits::default()).unwrap()
    );
    let mut changed_snapshot = snapshot;
    changed_snapshot.payload[0] ^= 1;
    assert_ne!(
        digest,
        snapshot_digest(header(), &changed_snapshot, Limits::default()).unwrap()
    );
}

#[test]
fn domain_hash_matches_independent_empty_and_boundary_vectors() {
    // Reference: Python hashlib.sha256 with struct.pack little-endian fields,
    // using the same header() fixture as the nonempty golden vector above.
    for (tick, payload, expected) in [
        (
            0,
            vec![],
            [
                0xd7, 0x2d, 0xde, 0x62, 0x2b, 0x2d, 0xfc, 0x62, 0xd5, 0x95, 0x01, 0xba, 0x35, 0x6f,
                0x9c, 0x9b, 0x67, 0xf8, 0xda, 0x5e, 0xa3, 0xa1, 0xeb, 0x35, 0xd6, 0x0c, 0x0c, 0x8e,
                0x18, 0xe4, 0xfa, 0x87,
            ],
        ),
        (
            u64::MAX,
            vec![0, 128, 255],
            [
                0x7f, 0x07, 0x27, 0x03, 0xac, 0x10, 0x93, 0xaf, 0xdc, 0xca, 0x9c, 0xb9, 0xd1, 0x6e,
                0xe0, 0x6e, 0x32, 0xf8, 0x53, 0xb2, 0xbb, 0x19, 0x8c, 0x30, 0xc0, 0xbe, 0x75, 0xe3,
                0x3b, 0xe5, 0x49, 0x18,
            ],
        ),
    ] {
        assert_eq!(
            snapshot_digest(header(), &Snapshot { tick, payload }, Limits::default()).unwrap(),
            expected,
            "tick {tick}",
        );
    }
}
#[test]
fn empty_log_encodes_only_its_header() {
    let empty = ReplayLog::new(header(), vec![], vec![], Limits::default()).unwrap();
    assert_eq!(empty.encode(Limits::default()).unwrap().len(), 100);
    assert_eq!(
        ReplayLog::decode(
            &empty.encode(Limits::default()).unwrap(),
            header(),
            Limits::default()
        )
        .unwrap(),
        empty
    );
}

#[test]
fn world_target_preserves_full_coordinate_words_and_rejects_partial_arguments() {
    let value = ReplayLog::new(
        header(),
        vec![command(
            7,
            11,
            Action::SetTarget {
                owner: [2, 8],
                position: [(1919 << 16) + 32768, (695 << 16) + 1],
            },
        )],
        vec![],
        Limits::default(),
    )
    .unwrap();
    let bytes = value.encode(Limits::default()).unwrap();
    assert_eq!(&bytes[100..104], &42u32.to_le_bytes());
    assert_eq!(
        ReplayLog::decode(&bytes, header(), Limits::default()).unwrap(),
        value
    );
    for missing in 1..=16 {
        assert!(
            ReplayLog::decode(&bytes[..bytes.len() - missing], header(), Limits::default())
                .is_err()
        );
    }
    let mut bad = bytes;
    bad[100..104].copy_from_slice(&41u32.to_le_bytes());
    assert!(ReplayLog::decode(&bad, header(), Limits::default()).is_err());
}
