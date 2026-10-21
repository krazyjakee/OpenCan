//! Deterministic malformed-input corpus for the replay codec (#115).
//!
//! Synthetic valid logs and action packets are mutated with bit flips,
//! boundary bytes, inflated 32-bit counts/offsets, truncation, trailing data,
//! duplicated regions and deletions. Every decode must return without panicking
//! within its limits; any accepted input must re-encode to a value that
//! decodes identically. No original data, fuzz dependency or I/O is used.
use w2_replay::{AcceptedCommand, Action, Control, Header, Limits, ReplayLog, Snapshot};

mod support;
use support::{CASES_PER_SEED, Rng, mutate};

fn header() -> Header {
    Header {
        profile: 0x0102_0304_0506_0708,
        seed: 0x1122_3344,
        configuration: [0x11; 32],
        resources: [0x22; 32],
        snapshot_version: 1,
    }
}

fn command(tick: u64, receipt: u64, input_ordinal: Option<u64>, action: Action) -> AcceptedCommand {
    AcceptedCommand {
        tick,
        receipt,
        input_ordinal,
        epoch: 3,
        action,
    }
}

fn logs() -> Vec<Vec<u8>> {
    let actions = [
        Action::Press(Control::Fire),
        Action::Release(Control::Fire),
        Action::SelectWeapon(0x1234_5678),
        Action::SetTarget {
            owner: [1, 2],
            position: [-40, 900],
        },
        Action::SetStrikeDirection(-1),
        Action::SetBounce(true),
        Action::Classic(21),
        Action::EnvironmentBase(Some([1 << 16, 2])),
        Action::EnvironmentBase(None),
        Action::Surrender,
    ];
    let commands: Vec<_> = actions
        .iter()
        .enumerate()
        .map(|(n, action)| {
            command(
                5 + n as u64 / 3,
                40 + n as u64,
                (n % 2 == 0).then_some(n as u64),
                *action,
            )
        })
        .collect();
    let snapshots = vec![
        Snapshot {
            tick: 5,
            payload: vec![1, 2, 3, 4],
        },
        Snapshot {
            tick: 9,
            payload: vec![0xaa; 40],
        },
    ];
    let full = ReplayLog::new(header(), commands, snapshots, Limits::default()).unwrap();
    let empty = ReplayLog::new(
        header(),
        Vec::new(),
        vec![Snapshot {
            tick: 0,
            payload: Vec::new(),
        }],
        Limits::default(),
    )
    .unwrap();
    [full, empty]
        .iter()
        .map(|log| log.encode(Limits::default()).unwrap())
        .collect()
}

#[test]
fn mutated_replay_logs_reject_or_round_trip_without_panicking() {
    let tight = Limits {
        log_bytes: 64 * 1024,
        commands: 64,
        snapshots: 8,
        snapshot_bytes: 4096,
    };
    let mut accepted = 0;
    for (index, seed) in logs().iter().enumerate() {
        assert!(ReplayLog::decode(seed, header(), Limits::default()).is_ok());
        let mut rng = Rng(0x5eed_0000 + index as u64);
        for case in 0..CASES_PER_SEED {
            let input = mutate(seed, &mut rng);
            for limits in [Limits::default(), tight] {
                if let Ok(log) = ReplayLog::decode(&input, header(), limits) {
                    accepted += 1;
                    let again = log.encode(limits).unwrap_or_else(|error| {
                        panic!("seed {index} case {case}: re-encode {error:?}")
                    });
                    assert_eq!(
                        ReplayLog::decode(&again, header(), limits).as_ref(),
                        Ok(&log),
                        "seed {index} case {case}: accepted log is not a stable round trip"
                    );
                }
            }
        }
    }
    // Some single-bit payload/receipt changes stay valid; most inputs reject.
    assert!(accepted < 2 * 2 * CASES_PER_SEED as usize);
}

#[test]
fn a_mismatched_expected_header_rejects_every_otherwise_valid_log() {
    for seed in logs() {
        let mut other = header();
        other.seed ^= 1;
        assert!(ReplayLog::decode(&seed, other, Limits::default()).is_err());
    }
}

#[test]
fn mutated_action_packets_reject_or_round_trip_without_panicking() {
    let seeds: Vec<Vec<u8>> = [
        Action::Press(Control::Jump),
        Action::SelectWeapon(7),
        Action::SetTarget {
            owner: [3, 4],
            position: [5, -6],
        },
        Action::Classic(22),
        Action::EnvironmentBase(Some([0, 1])),
        Action::CycleWorm,
    ]
    .iter()
    .map(|action| action.encode_packet().unwrap())
    .collect();
    for (index, seed) in seeds.iter().enumerate() {
        let mut rng = Rng(0xac71_0000 + index as u64);
        for case in 0..CASES_PER_SEED {
            let input = mutate(seed, &mut rng);
            if let Ok(action) = Action::decode_packet(&input) {
                assert!(input.len() <= Action::MAX_PACKET_BYTES);
                let again = action.encode_packet().unwrap_or_else(|error| {
                    panic!("packet {index} case {case}: re-encode {error:?}")
                });
                assert_eq!(
                    Action::decode_packet(&again),
                    Ok(action),
                    "packet {index} case {case}"
                );
            }
        }
    }
}
