use super::*;
use alloc::{string::ToString, vec};

fn roster() -> Roster {
    Roster {
        revision: 7,
        members: vec![
            Member {
                peer: PeerId(1),
                name: "Host".into(),
                nation: 1,
                ready: true,
            },
            Member {
                peer: PeerId(2),
                name: "Zoë".into(),
                nation: 49,
                ready: false,
            },
        ],
        slots: vec![
            Slot {
                owner: SlotOwner::Peer(PeerId(1)),
            },
            Slot {
                owner: SlotOwner::Open,
            },
            Slot {
                owner: SlotOwner::Cpu,
            },
        ],
        setup: [9; 32],
        setup_bytes: 40_000,
        policy: RoomPolicy {
            open: true,
            protected: true,
            teams_per_player: 2,
            victories: 5,
        },
        started: true,
        continues_series: true,
    }
}

#[test]
fn every_lobby_message_roundtrips_with_the_shared_protocol_version() {
    let messages = vec![
        LobbyMessage::Hello {
            rules: 9,
            name: "Player".into(),
            nation: 7,
            proof: None,
        },
        LobbyMessage::Hello {
            rules: 9,
            name: "Player".into(),
            nation: 7,
            proof: Some(password_proof(&[3; 16], "secret")),
        },
        LobbyMessage::Challenge {
            salt: [5; 16],
            password: true,
        },
        LobbyMessage::Waiting(vec![PeerId(2), PeerId(3)]),
        LobbyMessage::Waiting(Vec::new()),
        LobbyMessage::Refuse(Refusal::PasswordRequired),
        LobbyMessage::Refuse(Refusal::WrongPassword),
        LobbyMessage::Refuse(Refusal::Full),
        LobbyMessage::Refuse(Refusal::Dismissed),
        LobbyMessage::Roster(roster()),
        LobbyMessage::SetupChunk {
            setup: [3; 32],
            index: 1,
            total: 4,
            bytes: vec![5; MAX_CHUNK_BYTES],
        },
        LobbyMessage::Claim { slot: 1 },
        LobbyMessage::Release { slot: 5 },
        LobbyMessage::Ready {
            revision: 7,
            setup: [9; 32],
            ready: true,
        },
        LobbyMessage::Chat {
            from: PeerId(2),
            text: "gg".into(),
        },
        LobbyMessage::Starting {
            session: SessionId([4; 16]),
            revision: 7,
        },
        LobbyMessage::Leave,
        LobbyMessage::AnnounceGame(None),
        LobbyMessage::AnnounceGame(Some(RoomGame {
            host: PeerId(3),
            name: "Room game".into(),
            address: "enet://10.0.0.2:27215".into(),
            players: 2,
            capacity: 8,
            protected: true,
            open: false,
        })),
        LobbyMessage::RoomGames(vec![RoomGame {
            host: PeerId(1),
            name: "Host's game".into(),
            address: "noray://127.0.0.1/oid1".into(),
            players: 1,
            capacity: 8,
            protected: false,
            open: true,
        }]),
    ];
    for message in messages {
        let bytes = message.encode().unwrap();
        assert!(LobbyMessage::is_lobby(&bytes));
        assert_eq!(&bytes[4..6], &PROTOCOL_VERSION.to_le_bytes());
        assert!(bytes.len() <= MAX_FRAME_BYTES);
        assert_eq!(LobbyMessage::decode(&bytes).unwrap(), message);
    }
}

#[test]
fn lobby_decoding_rejects_versions_bounds_identities_and_control_text() {
    let good = LobbyMessage::Hello {
        rules: 1,
        name: "a".into(),
        nation: 7,
        proof: None,
    }
    .encode()
    .unwrap();
    let mut other_version = good.clone();
    other_version[4] ^= 0xff;
    assert_eq!(LobbyMessage::decode(&other_version), Err(Error::Version));
    let mut trailing = good.clone();
    trailing.push(0);
    assert_eq!(LobbyMessage::decode(&trailing), Err(Error::TrailingData));
    assert_eq!(
        LobbyMessage::decode(&good[..good.len() - 1]),
        Err(Error::Truncated)
    );
    assert!(!LobbyMessage::is_lobby(b"W2NS\x01\x00\x01"));
    for invalid in [
        LobbyMessage::Hello {
            rules: 1,
            name: "line\nbreak".into(),
            nation: 7,
            proof: None,
        },
        LobbyMessage::Hello {
            rules: 1,
            name: "x".repeat(MAX_NAME_BYTES + 1),
            nation: 7,
            proof: None,
        },
        LobbyMessage::Chat {
            from: PeerId(0),
            text: "x".into(),
        },
        LobbyMessage::Chat {
            from: PeerId(2),
            text: "x".repeat(MAX_CHAT_BYTES + 1),
        },
        LobbyMessage::Claim { slot: 6 },
        LobbyMessage::AnnounceGame(Some(RoomGame {
            host: PeerId(3),
            name: "x".into(),
            address: "a".repeat(MAX_ADDRESS_BYTES + 1),
            players: 1,
            capacity: 8,
            protected: false,
            open: true,
        })),
        LobbyMessage::SetupChunk {
            setup: [0; 32],
            index: 2,
            total: 2,
            bytes: vec![],
        },
        LobbyMessage::SetupChunk {
            setup: [0; 32],
            index: 0,
            total: 1,
            bytes: vec![0; MAX_CHUNK_BYTES + 1],
        },
    ] {
        assert_eq!(invalid.encode(), Err(Error::Bounds), "{invalid:?}");
    }
    let mut zero_peer = LobbyMessage::Chat {
        from: PeerId(2),
        text: "x".into(),
    }
    .encode()
    .unwrap();
    zero_peer[7..11].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(LobbyMessage::decode(&zero_peer), Err(Error::Bounds));
    let mut too_many = roster();
    too_many.slots = vec![
        Slot {
            owner: SlotOwner::Open
        };
        MAX_TEAMS + 1
    ];
    assert_eq!(LobbyMessage::Roster(too_many).encode(), Err(Error::Bounds));
    assert_eq!(
        LobbyMessage::Waiting(vec![PeerId(2); MAX_PEERS + 1]).encode(),
        Err(Error::Bounds)
    );
    assert_eq!(
        Refusal::Incompatible.to_string(),
        "the host runs a different game version"
    );
}

#[test]
fn password_proofs_bind_the_salt_and_room_policy_bounds_are_checked() {
    let proof = password_proof(&[1; 16], "worms");
    assert_eq!(proof, password_proof(&[1; 16], "worms"));
    assert_ne!(proof, password_proof(&[2; 16], "worms"));
    assert_ne!(proof, password_proof(&[1; 16], "Worms"));
    // The proof never contains the password bytes.
    assert!(!proof.windows(5).any(|window| window == b"worms"));
    assert_eq!(RoomPolicy::default().teams_per_player, 1);
    assert!(
        !RoomPolicy::default().open,
        "a new game starts with its door closed"
    );
    for teams_per_player in [0, MAX_TEAMS_PER_PLAYER + 1] {
        let mut bad = roster();
        bad.policy.teams_per_player = teams_per_player;
        assert_eq!(LobbyMessage::Roster(bad).encode(), Err(Error::Bounds));
    }
    let mut wire = LobbyMessage::Roster(roster()).encode().unwrap();
    let last = wire.len() - 1;
    wire[last] = MAX_TEAMS_PER_PLAYER + 1;
    assert_eq!(LobbyMessage::decode(&wire), Err(Error::Bounds));
    assert_eq!(RoomPolicy::default().victories, crate::DEFAULT_VICTORIES);
    assert_eq!(
        Refusal::WrongPassword.to_string(),
        "the password is not correct"
    );
}

#[test]
fn the_victories_target_and_series_flag_roundtrip_and_reject_out_of_range_values() {
    for victories in crate::MIN_VICTORIES..=crate::MAX_VICTORIES {
        for continues_series in [false, true] {
            let mut good = roster();
            good.policy.victories = victories;
            good.continues_series = continues_series;
            let message = LobbyMessage::Roster(good);
            let bytes = message.encode().unwrap();
            assert_eq!(LobbyMessage::decode(&bytes).unwrap(), message);
        }
    }
    for victories in [0, crate::MAX_VICTORIES + 1, u8::MAX] {
        let mut bad = roster();
        bad.policy.victories = victories;
        assert_eq!(LobbyMessage::Roster(bad).encode(), Err(Error::Bounds));
    }
    // Wire layout tail: teams per player, victories, started, series flag.
    let wire = LobbyMessage::Roster(roster()).encode().unwrap();
    let at = wire.len() - 3;
    assert_eq!(wire[at], 5, "the fixture's target");
    for invalid in [0, crate::MAX_VICTORIES + 1] {
        let mut corrupt = wire.clone();
        corrupt[at] = invalid;
        assert_eq!(LobbyMessage::decode(&corrupt), Err(Error::Bounds));
    }
    let mut corrupt = wire;
    let last = corrupt.len() - 1;
    corrupt[last] = 2;
    assert_eq!(LobbyMessage::decode(&corrupt), Err(Error::Bounds));
}
