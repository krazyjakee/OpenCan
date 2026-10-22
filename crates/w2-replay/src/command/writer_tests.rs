use super::*;

fn header() -> Header {
    Header {
        profile: 1,
        seed: 2,
        configuration: [3; 32],
        resources: [4; 32],
        snapshot_version: 1,
    }
}

fn command(receipt: u64) -> AcceptedCommand {
    AcceptedCommand {
        tick: receipt,
        receipt,
        input_ordinal: if receipt.is_multiple_of(2) {
            Some(receipt)
        } else {
            None
        },
        epoch: 1,
        action: if receipt.is_multiple_of(3) {
            Action::SetTarget {
                owner: [1, 2],
                position: [-3, 4],
            }
        } else {
            Action::Press(Control::Fire)
        },
    }
}

fn assert_accounting(writer: &LogWriter) {
    assert_eq!(writer.encoded_bytes, writer.log.encoded_len().unwrap());
    assert_eq!(
        writer.snapshot_payload_capacity,
        writer
            .log
            .snapshots
            .iter()
            .map(|snapshot| snapshot.payload.capacity())
            .sum::<usize>(),
    );
    for extra in [0, 7, 1024] {
        assert_eq!(
            writer.allocation_len(
                writer.log.commands.capacity(),
                writer.log.snapshots.capacity(),
                extra,
            ),
            writer.log.allocation_len(
                writer.log.commands.capacity(),
                writer.log.snapshots.capacity(),
                extra,
            ),
        );
    }
}

#[test]
fn append_accounting_matches_retained_log_through_vector_growth() {
    let mut writer = LogWriter::new(header(), Limits::default()).unwrap();
    assert_accounting(&writer);
    let mut command_growth = 0;
    let mut snapshot_growth = 0;
    for receipt in 1..=128 {
        let before = writer.log.commands.capacity();
        writer.push_command(command(receipt)).unwrap();
        command_growth += usize::from(writer.log.commands.capacity() > before);
        assert_accounting(&writer);
        if receipt.is_multiple_of(4) {
            let mut payload = Vec::with_capacity(receipt as usize + 17);
            payload.resize(receipt as usize % 19, receipt as u8);
            let before = writer.log.snapshots.capacity();
            writer
                .push_snapshot(Snapshot {
                    tick: receipt,
                    payload,
                })
                .unwrap();
            snapshot_growth += usize::from(writer.log.snapshots.capacity() > before);
            assert_accounting(&writer);
        }
    }
    assert!(command_growth > 1);
    assert!(snapshot_growth > 1);
    let mut cloned = writer.clone();
    assert_eq!(cloned.log, writer.log);
    assert_accounting(&cloned);
    cloned.push_command(command(129)).unwrap();
    cloned
        .push_snapshot(Snapshot {
            tick: 129,
            payload: Vec::new(),
        })
        .unwrap();
    assert_accounting(&cloned);
    let log = writer.finish();
    assert_eq!(
        log.encode(Limits::default()).unwrap().len(),
        log.encoded_len().unwrap()
    );
}

#[test]
fn rejected_order_and_count_leave_append_accounting_unchanged() {
    let limits = Limits {
        commands: 1,
        snapshots: 1,
        ..Limits::default()
    };
    let mut writer = LogWriter::new(header(), limits).unwrap();
    writer.push_command(command(1)).unwrap();
    writer
        .push_snapshot(Snapshot {
            tick: 1,
            payload: Vec::new(),
        })
        .unwrap();
    let before = writer.log.clone();
    assert_eq!(
        writer.push_command(command(1)),
        Err(ReplayError::ReceiptOrder {
            previous: 1,
            actual: 1
        }),
    );
    assert_eq!(
        writer.push_command(command(2)),
        Err(ReplayError::Limit {
            actual: 2,
            maximum: 1
        }),
    );
    assert_eq!(
        writer.push_snapshot(Snapshot {
            tick: 1,
            payload: Vec::new()
        }),
        Err(ReplayError::TickOrder {
            previous: 1,
            actual: 1
        }),
    );
    assert_eq!(
        writer.push_snapshot(Snapshot {
            tick: 2,
            payload: Vec::new()
        }),
        Err(ReplayError::Limit {
            actual: 2,
            maximum: 1
        }),
    );
    assert_eq!(writer.log, before);
    assert_accounting(&writer);
}

#[test]
fn rejected_byte_and_capacity_budgets_do_not_charge_future_appends() {
    let first = command(1);
    let encoded_bytes = HEADER_BYTES + 4 + first.payload_len();
    let mut writer = LogWriter::new(
        header(),
        Limits {
            log_bytes: encoded_bytes - 1,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(
        writer.push_command(first),
        Err(ReplayError::Limit {
            actual: encoded_bytes,
            maximum: encoded_bytes - 1
        }),
    );
    assert_accounting(&writer);

    let mut payload = Vec::with_capacity(4096);
    payload.extend_from_slice(&[1, 2, 3]);
    let allocation = allocation_base(0, 1, payload.capacity()).unwrap();
    let maximum = allocation - 1;
    let mut writer = LogWriter::new(
        header(),
        Limits {
            log_bytes: maximum,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(
        writer.push_snapshot(Snapshot { tick: 1, payload }),
        Err(ReplayError::Limit {
            actual: allocation,
            maximum
        }),
    );
    assert_accounting(&writer);
    writer.push_command(first).unwrap();
    writer
        .push_snapshot(Snapshot {
            tick: 1,
            payload: Vec::new(),
        })
        .unwrap();
    assert_accounting(&writer);
}

#[test]
fn full_checkpoints_cross_former_32_mib_boundary_losslessly() {
    let limits = Limits::default();
    assert_eq!(limits.log_bytes, crate::MAX_LOG_BYTES);
    let mut writer = LogWriter::new(header(), limits).unwrap();
    // Distinct full-size payloads forbid an accidental prefix-only success.
    for tick in 0..17 {
        writer.push_command(command(tick + 1)).unwrap();
        writer
            .push_snapshot(Snapshot {
                tick,
                payload: alloc::vec![tick as u8; limits.snapshot_bytes],
            })
            .unwrap();
    }
    let log = writer.finish();
    let bytes = log.encode(limits).unwrap();
    assert!(bytes.len() > 32 * 1024 * 1024);
    let decoded = ReplayLog::decode(&bytes, header(), limits).unwrap();
    assert_eq!(decoded, log);
    assert_eq!(decoded.snapshots().len(), 17);
    assert_eq!(decoded.commands().len(), 17);
    let old = Limits {
        log_bytes: 32 * 1024 * 1024,
        ..limits
    };
    assert!(matches!(log.encode(old), Err(ReplayError::Limit { .. })));
    assert!(matches!(
        ReplayLog::decode(&bytes, header(), old),
        Err(ReplayError::Limit { .. })
    ));
}

#[test]
fn raised_shared_budget_remains_a_hard_bound_before_allocation() {
    let oversized = Limits {
        log_bytes: crate::MAX_LOG_BYTES + 1,
        ..Limits::default()
    };
    assert_eq!(
        LogWriter::new(header(), oversized).unwrap_err(),
        ReplayError::Limit {
            actual: crate::MAX_LOG_BYTES + 1,
            maximum: crate::MAX_LOG_BYTES
        },
    );
    // Count, per-snapshot and retained-capacity limits are independent of the
    // new aggregate ceiling; rejection must preserve the accepted prefix.
    let mut writer = LogWriter::new(
        header(),
        Limits {
            log_bytes: 1024,
            snapshot_bytes: 256,
            snapshots: 2,
            ..Limits::default()
        },
    )
    .unwrap();
    writer
        .push_snapshot(Snapshot {
            tick: 0,
            payload: alloc::vec![7; 256],
        })
        .unwrap();
    let before = writer.log().clone();
    let mut oversized_capacity = Vec::with_capacity(2048);
    oversized_capacity.push(1);
    assert!(matches!(
        writer.push_snapshot(Snapshot {
            tick: 1,
            payload: oversized_capacity
        }),
        Err(ReplayError::Limit { .. })
    ));
    assert_eq!(writer.log(), &before);
    assert_accounting(&writer);
    assert!(matches!(
        writer.push_snapshot(Snapshot {
            tick: 1,
            payload: alloc::vec![0; 257]
        }),
        Err(ReplayError::Limit { .. })
    ));
    assert_eq!(writer.log(), &before);
    writer
        .push_snapshot(Snapshot {
            tick: 1,
            payload: alloc::vec![8; 256],
        })
        .unwrap();
    assert!(matches!(
        writer.push_snapshot(Snapshot {
            tick: 2,
            payload: Vec::new()
        }),
        Err(ReplayError::Limit { .. })
    ));
    assert_accounting(&writer);
}

#[test]
fn pruned_snapshots_keep_the_one_at_or_before_the_tick_and_exact_accounting() {
    let mut writer = LogWriter::new(header(), Limits::default()).unwrap();
    writer.push_command(command(1)).unwrap();
    for tick in [0, 50, 100, 150] {
        writer
            .push_snapshot(Snapshot {
                tick,
                payload: alloc::vec![tick as u8; 64 + tick as usize],
            })
            .unwrap();
    }
    writer.retain_snapshots_from(10);
    assert_eq!(writer.log().snapshots().len(), 4);
    writer.retain_snapshots_from(120);
    let ticks: Vec<_> = writer.log().snapshots().iter().map(|s| s.tick).collect();
    assert_eq!(ticks, [100, 150]);
    assert_eq!(writer.log().commands().len(), 1);
    assert_accounting(&writer);
    writer.retain_snapshots_from(1000);
    assert_eq!(writer.log().snapshots().len(), 1);
    assert_accounting(&writer);
    writer
        .push_snapshot(Snapshot {
            tick: 200,
            payload: alloc::vec![1; 8],
        })
        .unwrap();
    assert_accounting(&writer);
}
