//! Deterministic malformed-input corpus for session messages (#115).
//!
//! Remote peers control these bytes. Synthetic valid messages of every kind are
//! mutated with bit flips, boundary bytes, inflated 32-bit counts, truncation,
//! trailing data, duplicated regions and deletions. Decoding must return
//! without panicking, refuse anything above the frame bound, and re-encode any
//! accepted message to an identical decode. No socket or original data is used.
use w2_net::*;

mod support;
use support::{CASES_PER_SEED, Rng, mutate};

const SESSION: SessionId = SessionId([7; 16]);

fn config() -> SessionConfig {
    SessionConfig {
        session: SESSION,
        host: PeerId(10),
        revision: 1,
        seed: 123,
        tick_rate: 50,
        input_delay: 2,
        camera: CameraPolicy::Unrestricted,
        victories: 3,
        rules: RulesIdentity {
            protocol: PROTOCOL_VERSION,
            rules: 1,
            snapshot: 30,
            command_codec: 1,
            ai: [9; 32],
        },
        initial_state: [13; 32],
        peers: vec![PeerId(10), PeerId(20), PeerId(30)],
        teams: vec![
            Controller::Human(PeerId(10)),
            Controller::Human(PeerId(20)),
            Controller::Cpu { skill: 50 },
        ],
        assets: vec![AssetIdentity::from_bytes(
            1,
            b"synthetic terrain and resources",
        )],
    }
}

fn frame(peer: u32, tick: u64) -> PeerFrame {
    PeerFrame {
        session: SESSION,
        revision: 1,
        peer: PeerId(peer),
        observed_tick: TickIndex(tick - 2),
        tick: TickIndex(tick),
        sequence: tick + 1,
        owner: Some(Owner {
            team: 1,
            worm: 0,
            turn_revision: 2,
        }),
        actions: vec![vec![9, 1], vec![3, 0x78, 0x56, 0x34, 0x12]],
    }
}

fn control(action: SessionControl) -> Message {
    Message::Control(ControlMessage {
        session: SESSION,
        revision: 1,
        serial: 4,
        tick: TickIndex(40),
        action,
    })
}

fn seeds() -> Vec<Vec<u8>> {
    let messages = vec![
        Message::Offer(config()),
        Message::Ready(Ready {
            session: SESSION,
            revision: 1,
            fingerprint: [5; 32],
            peer: PeerId(20),
        }),
        Message::Start(StartBarrier {
            session: SESSION,
            revision: 1,
            fingerprint: [6; 32],
        }),
        Message::Frame(frame(20, 12)),
        Message::Tick(TickBatch {
            session: SESSION,
            revision: 1,
            // The wire leaves out the frames a batch delivers; peers
            // restore them, so a decoded batch never carries any.
            work: TickCommand {
                tick: TickIndex(10),
                command: vec![],
            },
            future: vec![frame(10, 12)],
        }),
        control(SessionControl::Pause(true)),
        control(SessionControl::PeerDisconnected {
            peer: PeerId(30),
            timeout: true,
        }),
        control(SessionControl::End(EndReason::MatchComplete)),
        Message::Hash(HashReport {
            session: SESSION,
            revision: 1,
            peer: PeerId(20),
            first_tick: TickIndex(0),
            digests: vec![[1; 32], [2; 32], [3; 32]],
        }),
        Message::RecoveryChunk(RecoveryChunk {
            session: SESSION,
            revision: 1,
            tick: TickIndex(64),
            index: 0,
            count: 2,
            total: 96,
            digest: [8; 32],
            bytes: vec![0x5a; 48],
        }),
        Message::RecoveryConfirm(RecoveryConfirm {
            session: SESSION,
            revision: 1,
            peer: PeerId(20),
            tick: TickIndex(64),
            session_digest: [4; 32],
        }),
        Message::Pace {
            session: SESSION,
            revision: 1,
            slack: -1,
        },
    ];
    messages
        .iter()
        .map(|message| {
            let bytes = message.encode().unwrap();
            assert_eq!(Message::decode(&bytes).as_ref(), Ok(message));
            bytes
        })
        .collect()
}

#[test]
fn mutated_session_messages_reject_or_round_trip_without_panicking() {
    for (index, seed) in seeds().iter().enumerate() {
        let mut rng = Rng(0x7e70_0000 + index as u64);
        for case in 0..CASES_PER_SEED {
            let input = mutate(seed, &mut rng);
            if let Ok(message) = Message::decode(&input) {
                assert!(input.len() <= MAX_FRAME_BYTES, "seed {index} case {case}");
                let again = message.encode().unwrap_or_else(|error| {
                    panic!("seed {index} case {case}: re-encode {error:?}")
                });
                assert_eq!(
                    Message::decode(&again).as_ref(),
                    Ok(&message),
                    "seed {index} case {case}: accepted message is not a stable round trip"
                );
            }
        }
    }
}

#[test]
fn oversized_and_wrong_version_frames_reject_before_parsing() {
    let seed = seeds().remove(0);
    let mut oversized = seed.clone();
    oversized.resize(MAX_FRAME_BYTES + 1, 0);
    assert_eq!(Message::decode(&oversized), Err(Error::Bounds));
    let mut version = seed;
    version[4..6].copy_from_slice(&(PROTOCOL_VERSION + 1).to_le_bytes());
    assert_eq!(Message::decode(&version), Err(Error::Version));
}
