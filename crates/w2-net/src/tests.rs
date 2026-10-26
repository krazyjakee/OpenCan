use super::*;
use crate::test_support::{self, owner};
use alloc::{string::ToString, vec, vec::Vec};

fn config(delay: u8) -> SessionConfig {
    test_support::config(delay, b"synthetic terrain and required resources")
}
fn ready(coordinator: &Coordinator) -> Ready {
    let c = coordinator.config();
    coordinator
        .ready_message(c.rules, &c.assets, c.initial_state)
        .unwrap()
}
fn started(delay: u8) -> Vec<Coordinator> {
    test_support::start_all(&config(delay))
}

#[test]
fn local_rules_assets_and_initial_state_mismatches_have_specific_rejections() {
    let c = config(2);
    let peer = Coordinator::new(c.clone(), PeerId(20)).unwrap();
    let mut rules = c.rules;
    rules.snapshot += 1;
    assert_eq!(
        peer.ready_message(rules, &c.assets, c.initial_state),
        Err(Error::RulesMismatch)
    );
    let mut assets = c.assets.clone();
    assets[0].digest[0] ^= 1;
    assert_eq!(
        peer.ready_message(c.rules, &assets, c.initial_state),
        Err(Error::AssetsMismatch)
    );
    assert_eq!(
        peer.ready_message(c.rules, &c.assets, [0; 32]),
        Err(Error::InitialStateMismatch)
    );
    assert!(
        Error::AssetsMismatch
            .to_string()
            .contains("never transferred")
    );
}

#[test]
fn start_barrier_requires_every_ready_peer() {
    let c = config(2);
    let mut host = Coordinator::new(c.clone(), c.host).unwrap();
    host.accept_ready(c.host, ready(&host)).unwrap();
    let forged = StartBarrier {
        session: c.session,
        revision: c.revision,
        fingerprint: c.fingerprint().unwrap(),
    };
    assert_eq!(host.accept_start(c.host, forged), Err(Error::NotReady));
    assert_eq!(host.start_barrier(), Err(Error::NotReady));
}

#[test]
fn host_orders_complete_delayed_frames_independently_of_arrival_or_presentation_timing() {
    let mut peers = started(2);
    let mut alternative_host = peers[0].clone();
    let mut payloads = Vec::new();
    for tick in 0..9 {
        let left = peers[0]
            .make_frame(Some(owner()), vec![vec![tick as u8 + 1]])
            .unwrap();
        let right = peers[1].make_frame(None, vec![]).unwrap();
        // Opposite receive order, with arbitrary repeated read-only observation.
        for _ in 0..17 {
            assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
        }
        peers[0].queue_frame(PeerId(20), right.clone()).unwrap();
        peers[0].queue_frame(PeerId(10), left.clone()).unwrap();
        alternative_host.queue_frame(PeerId(10), left).unwrap();
        alternative_host.queue_frame(PeerId(20), right).unwrap();
        let batch = peers[0].prepare_tick().unwrap();
        assert_eq!(batch, alternative_host.prepare_tick().unwrap());
        if tick < 2 {
            assert!(batch.work.command.is_empty());
        }
        for frame in &batch.work.command {
            payloads.extend(frame.actions.clone());
        }
        for peer in &mut peers {
            peer.acknowledge_tick(PeerId(10), &batch).unwrap();
        }
        alternative_host
            .acknowledge_tick(PeerId(10), &batch)
            .unwrap();
        assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
    }
    assert_eq!(payloads, (1..=7).map(|n| vec![n]).collect::<Vec<_>>());
}

#[test]
fn malformed_spoofed_out_of_turn_duplicate_and_out_of_window_frames_never_mutate_host() {
    let mut peers = started(0);
    let mut host = peers.remove(0);
    let frame = host.make_frame(Some(owner()), vec![vec![1, 0]]).unwrap();
    let before = host.clone();
    assert_eq!(
        host.queue_frame(PeerId(20), frame.clone()),
        Err(Error::UnauthenticatedPeer)
    );
    assert_eq!(host, before);
    let mut wrong = frame.clone();
    wrong.owner.as_mut().unwrap().team = 2;
    assert_eq!(host.queue_frame(PeerId(10), wrong), Err(Error::OutOfTurn));
    assert_eq!(host, before);
    let mut wrong = frame.clone();
    wrong.actions[0] = vec![0; MAX_ACTION_BYTES + 1];
    assert_eq!(host.queue_frame(PeerId(10), wrong), Err(Error::Bounds));
    assert_eq!(host, before);
    let mut wrong = frame.clone();
    wrong.observed_tick = TickIndex(32);
    wrong.tick = TickIndex(32);
    wrong.sequence = 33;
    assert_eq!(host.queue_frame(PeerId(10), wrong), Err(Error::OutOfWindow));
    assert_eq!(host, before);
    host.queue_frame(PeerId(10), frame.clone()).unwrap();
    let before = host.clone();
    assert_eq!(host.queue_frame(PeerId(10), frame), Err(Error::Duplicate));
    assert_eq!(host, before);
    assert_eq!(host.prepare_tick(), Err(Error::WaitingFor(PeerId(20))));
}

#[test]
fn peer_rejects_nonhost_malformed_order_and_duplicate_commits_before_advancement() {
    let mut peers = started(0);
    let f = peers[0]
        .make_frame(Some(owner()), vec![vec![1, 0]])
        .unwrap();
    peers[0].queue_frame(PeerId(10), f).unwrap();
    let f = peers[1].make_frame(None, vec![]).unwrap();
    peers[0].queue_frame(PeerId(20), f).unwrap();
    let batch = peers[0].prepare_tick().unwrap();
    let before = peers[1].clone();
    assert_eq!(
        peers[1].acknowledge_tick(PeerId(20), &batch),
        Err(Error::HostOnly)
    );
    assert_eq!(peers[1], before);
    let mut wrong = batch.clone();
    wrong.work.command.reverse();
    assert_eq!(
        peers[1].acknowledge_tick(PeerId(10), &wrong),
        Err(Error::Sequence)
    );
    assert_eq!(peers[1], before);
    peers[1].acknowledge_tick(PeerId(10), &batch).unwrap();
    let before = peers[1].clone();
    assert_eq!(
        peers[1].acknowledge_tick(PeerId(10), &batch),
        Err(Error::Sequence)
    );
    assert_eq!(peers[1], before);
}

#[test]
fn delay_requires_every_future_commit_and_late_or_rewritten_inputs_cannot_bypass_it() {
    let mut peers = started(2);
    assert_eq!(peers[0].prepare_tick(), Err(Error::WaitingFor(PeerId(10))));
    let original = peers[0]
        .make_frame(Some(owner()), vec![vec![1, 0]])
        .unwrap();
    for frame in [original.clone(), peers[1].make_frame(None, vec![]).unwrap()] {
        peers[0].queue_frame(frame.peer, frame).unwrap();
    }
    let batch = peers[0].prepare_tick().unwrap();
    assert!(batch.work.command.is_empty());
    assert_eq!(batch.future[0], original);
    for peer in &mut peers {
        peer.acknowledge_tick(PeerId(10), &batch).unwrap();
    }
    let before = peers[0].clone();
    let mut late = original;
    late.actions[0][0] ^= 1;
    assert_eq!(
        peers[0].queue_frame(PeerId(10), late),
        Err(Error::OutOfWindow)
    );
    assert_eq!(peers[0], before);
    for _ in 0..2 {
        for frame in [
            peers[0].make_frame(None, vec![]).unwrap(),
            peers[1].make_frame(None, vec![]).unwrap(),
        ] {
            peers[0].queue_frame(frame.peer, frame).unwrap();
        }
        let batch = peers[0].prepare_tick().unwrap();
        if batch.work.tick == TickIndex(2) {
            let mut rewritten = batch.clone();
            rewritten.work.command[0].actions[0][0] ^= 1;
            let before = peers[1].clone();
            assert_eq!(
                peers[1].acknowledge_tick(PeerId(10), &rewritten),
                Err(Error::Sequence)
            );
            assert_eq!(peers[1], before);
        }
        for peer in &mut peers {
            peer.acknowledge_tick(PeerId(10), &batch).unwrap();
        }
    }
}

#[test]
fn pause_disconnect_timeout_and_explicit_reconnect_preserve_fixed_cpu_roles_and_tick() {
    let mut peers = started(0);
    let original = peers[0].config().teams.clone();
    let control = peers[0]
        .control_message(SessionControl::PeerDisconnected {
            peer: PeerId(20),
            timeout: true,
        })
        .unwrap();
    for peer in &mut peers {
        peer.accept_control(PeerId(10), control).unwrap();
    }
    assert_eq!(peers[0].prepare_tick(), Err(Error::Paused));
    let resume = peers[0]
        .control_message(SessionControl::Pause(false))
        .unwrap();
    let before = peers[0].clone();
    assert_eq!(
        peers[0].accept_control(PeerId(10), resume),
        Err(Error::Disconnected)
    );
    assert_eq!(peers[0], before);
    for action in [
        SessionControl::PeerReconnected(PeerId(20)),
        SessionControl::Pause(false),
    ] {
        let control = peers[0].control_message(action).unwrap();
        for peer in &mut peers {
            peer.accept_control(PeerId(10), control).unwrap();
            assert_eq!(peer.next_tick(), TickIndex(0));
            assert_eq!(peer.config().teams, original);
        }
    }
    assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
}

#[test]
fn checkpoint_binds_agreed_future_bytes_but_excludes_uncommitted_packet_arrival() {
    let mut hashes = Vec::new();
    for direction in [0, 1] {
        let mut peers = started(2);
        let initial = peers[0].checkpoint_digest().unwrap();
        let frames = [
            peers[1].make_frame(None, vec![]).unwrap(),
            peers[0]
                .make_frame(Some(owner()), vec![vec![1, direction]])
                .unwrap(),
        ];
        for frame in frames {
            peers[0].queue_frame(frame.peer, frame).unwrap();
            assert_eq!(peers[0].checkpoint_digest().unwrap(), initial);
        }
        let batch = peers[0].prepare_tick().unwrap();
        assert!(batch.work.command.is_empty());
        for peer in &mut peers {
            peer.acknowledge_tick(PeerId(10), &batch).unwrap();
        }
        assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
        hashes.push(peers[0].checkpoint_digest().unwrap());
    }
    assert_ne!(
        hashes[0], hashes[1],
        "different agreed delayed input must have different checkpoints before delivery"
    );
}

#[test]
fn deliberate_or_confirmed_host_departure_ends_in_place_without_election_or_fallback() {
    for reason in [EndReason::HostLeft, EndReason::HostConnectionLost] {
        let mut peers = started(0);
        let message = peers[0]
            .control_message(SessionControl::End(reason))
            .unwrap();
        for peer in &mut peers {
            peer.accept_control(PeerId(10), message).unwrap();
            let before = peer.clone();
            assert_eq!(
                peer.prepare_tick(),
                if peer.is_host() {
                    Err(Error::Ended)
                } else {
                    Err(Error::HostOnly)
                }
            );
            assert_eq!(peer.phase(), Phase::Ended(reason));
            assert_eq!(peer.next_tick(), TickIndex(0));
            assert_eq!(peer.config().host, PeerId(10));
            assert_eq!(*peer, before);
            peer.stop_local(EndReason::SimulationFault);
            assert_eq!(*peer, before);
        }
    }
}

#[test]
fn wire_roundtrips_every_packet_and_rejects_every_truncation_trailing_version_and_size_violation() {
    let mut peers = started(0);
    let c = peers[0].config().clone();
    let frame = peers[0]
        .make_frame(Some(owner()), vec![vec![1, 0]])
        .unwrap();
    peers[0].queue_frame(PeerId(10), frame.clone()).unwrap();
    let other = peers[1].make_frame(None, vec![]).unwrap();
    peers[0].queue_frame(PeerId(20), other).unwrap();
    let batch = peers[0].prepare_tick().unwrap();
    let messages = [
        Message::Offer(c.clone()),
        Message::Ready(Ready {
            session: c.session,
            revision: c.revision,
            fingerprint: c.fingerprint().unwrap(),
            peer: c.host,
        }),
        Message::Start(StartBarrier {
            session: c.session,
            revision: c.revision,
            fingerprint: c.fingerprint().unwrap(),
        }),
        Message::Frame(frame),
        Message::Tick(batch.clone()),
        Message::Control(
            peers[0]
                .control_message(SessionControl::Pause(true))
                .unwrap(),
        ),
        Message::Pace {
            session: c.session,
            revision: c.revision,
            slack: -1,
        },
    ];
    for message in messages {
        let bytes = message.encode().unwrap();
        assert_eq!(&bytes[..4], b"W2NS");
        assert_eq!(bytes[4..6], PROTOCOL_VERSION.to_le_bytes());
        match (Message::decode(&bytes).unwrap(), &message) {
            // A batch's delivered frames stay off the wire; peers restore them.
            (Message::Tick(received), Message::Tick(sent)) => {
                assert!(received.work.command.is_empty());
                assert_eq!(peers[1].restore_work(&received).as_ref(), Some(sent));
            }
            (decoded, _) => assert_eq!(decoded, message),
        }
        for end in 0..bytes.len() {
            assert!(Message::decode(&bytes[..end]).is_err());
        }
        let mut wrong = bytes.clone();
        wrong.push(0);
        assert_eq!(Message::decode(&wrong), Err(Error::TrailingData));
        let mut wrong = bytes;
        wrong[4] ^= 0xff;
        assert_eq!(Message::decode(&wrong), Err(Error::Version));
    }
    assert_eq!(
        Message::decode(&vec![0; MAX_FRAME_BYTES + 1]),
        Err(Error::Bounds)
    );
    let mut invalid = c;
    invalid.peers = vec![PeerId(10); MAX_PEERS + 1];
    assert!(Message::Offer(invalid).encode().is_err());
}

#[test]
fn finished_notice_is_bounded_versioned_metadata_without_commands() {
    let notice = Message::Finished {
        session: SessionId([9; 16]),
        revision: 1,
        peer: PeerId(2),
        tick: TickIndex(51),
    };
    let bytes = notice.encode().unwrap();
    assert_eq!(bytes.len(), 43);
    assert_eq!(bytes[6], 11);
    assert_eq!(Message::decode(&bytes).unwrap(), notice);
    for end in 0..bytes.len() {
        assert!(Message::decode(&bytes[..end]).is_err());
    }
    let mut extra = bytes.clone();
    extra.push(0);
    assert_eq!(Message::decode(&extra), Err(Error::TrailingData));
    let mut zero_peer = bytes.clone();
    zero_peer[31..35].fill(0);
    assert_eq!(Message::decode(&zero_peer), Err(Error::Bounds));
    let mut old = bytes;
    old[4..6].copy_from_slice(&6u16.to_le_bytes());
    assert_eq!(Message::decode(&old), Err(Error::Version));
    assert!(
        Message::Finished {
            session: SessionId([0; 16]),
            revision: 1,
            peer: PeerId(2),
            tick: TickIndex(0)
        }
        .encode()
        .is_err()
    );
}

#[test]
fn frames_sent_ahead_let_the_host_order_ticks_without_a_round_trip_each() {
    let mut peers = started(2);
    assert_eq!(
        peers[1].make_frame_at(TickIndex(1), None, vec![]),
        Err(Error::OutOfWindow)
    );
    assert_eq!(
        peers[1].make_frame_at(TickIndex(FUTURE_TICKS), None, vec![]),
        Err(Error::OutOfWindow)
    );
    // The joiner frames six open ticks before the host orders any of them.
    for tick in 2..8 {
        let frame = peers[1]
            .make_frame_at(TickIndex(tick), None, vec![])
            .unwrap();
        peers[0].queue_frame(PeerId(20), frame).unwrap();
    }
    for _ in 0..6 {
        let own = peers[0].make_frame(None, vec![]).unwrap();
        peers[0].queue_frame(PeerId(10), own).unwrap();
        let batch = peers[0].prepare_tick().unwrap();
        for peer in &mut peers {
            peer.acknowledge_tick(PeerId(10), &batch).unwrap();
        }
        // Frames queued ahead stay out of the shared session digest.
        assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
    }
    let own = peers[0].make_frame(None, vec![]).unwrap();
    peers[0].queue_frame(PeerId(10), own).unwrap();
    assert_eq!(peers[0].prepare_tick(), Err(Error::WaitingFor(PeerId(20))));
}

#[test]
fn a_departed_players_unagreed_frames_are_forgotten_so_it_frames_afresh() {
    let mut peers = started(1);
    for tick in 1..4 {
        let frame = peers[1]
            .make_frame_at(TickIndex(tick), None, vec![])
            .unwrap();
        peers[0].queue_frame(PeerId(20), frame).unwrap();
    }
    let own = peers[0].make_frame(None, vec![]).unwrap();
    peers[0].queue_frame(PeerId(10), own).unwrap();
    let batch = peers[0].prepare_tick().unwrap();
    for peer in &mut peers {
        peer.acknowledge_tick(PeerId(10), &batch).unwrap();
    }
    for action in [
        SessionControl::PeerDisconnected {
            peer: PeerId(20),
            timeout: true,
        },
        SessionControl::PeerReconnected(PeerId(20)),
    ] {
        let control = peers[0].control_message(action).unwrap();
        for peer in &mut peers {
            peer.accept_control(PeerId(10), control).unwrap();
        }
        assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
    }
    // The agreed frame for tick 1 survives; ticks 2 and 3 are open again.
    assert_eq!(peers[0].agreed_pending(), peers[1].agreed_pending());
    assert_eq!(peers[0].agreed_pending().len(), 2);
    for tick in 2..4 {
        let frame = peers[1]
            .make_frame_at(TickIndex(tick), None, vec![])
            .unwrap();
        peers[0].queue_frame(PeerId(20), frame).unwrap();
    }
}

#[test]
fn the_offer_carries_a_checked_victories_target_in_its_fingerprint() {
    let c = config(2);
    for victories in MIN_VICTORIES..=MAX_VICTORIES {
        let offer = SessionConfig {
            victories,
            ..c.clone()
        };
        let bytes = Message::Offer(offer.clone()).encode().unwrap();
        assert_eq!(
            Message::decode(&bytes).unwrap(),
            Message::Offer(offer.clone())
        );
        assert!(offer.fingerprint().is_ok());
    }
    // A changed target is a different offer every peer confirms again.
    let other = SessionConfig {
        victories: c.victories + 1,
        ..c.clone()
    };
    assert_ne!(c.fingerprint().unwrap(), other.fingerprint().unwrap());
    // Locate the target byte without assuming the layout, then corrupt it.
    let good = Message::Offer(c.clone()).encode().unwrap();
    let changed = Message::Offer(other).encode().unwrap();
    let differing: Vec<usize> = (0..good.len())
        .filter(|index| good[*index] != changed[*index])
        .collect();
    assert_eq!(differing.len(), 1, "one byte carries the target");
    for invalid in [0, MAX_VICTORIES + 1, u8::MAX] {
        let mut wire = good.clone();
        wire[differing[0]] = invalid;
        assert_eq!(Message::decode(&wire), Err(Error::Bounds));
        let offer = SessionConfig {
            victories: invalid,
            ..c.clone()
        };
        assert_eq!(offer.validate(), Err(Error::InvalidConfig));
        assert!(Message::Offer(offer).encode().is_err());
    }
}

#[test]
fn idle_lockstep_traffic_is_compact_and_batches_omit_the_frames_peers_hold() {
    let mut peers = started(2);
    let mut sizes = Vec::new();
    for _ in 0..4 {
        for (index, peer) in [(0, PeerId(10)), (1, PeerId(20))] {
            let frame = peers[index].make_frame(None, vec![]).unwrap();
            let bytes = Message::Frame(frame.clone()).encode().unwrap();
            sizes.push(("frame", bytes.len()));
            assert_eq!(Message::decode(&bytes).unwrap(), Message::Frame(frame));
            let Message::Frame(frame) = Message::decode(&bytes).unwrap() else {
                unreachable!()
            };
            peers[0].queue_frame(peer, frame).unwrap();
        }
        let batch = peers[0].prepare_tick().unwrap();
        let bytes = Message::Tick(batch.clone()).encode().unwrap();
        sizes.push(("tick", bytes.len()));
        let Message::Tick(received) = Message::decode(&bytes).unwrap() else {
            unreachable!()
        };
        for peer in &mut peers[1..] {
            // Before the delay elapses a batch delivers nothing to restore.
            let complete = peer
                .restore_work(&received)
                .unwrap_or_else(|| received.clone());
            assert_eq!(complete, batch);
            peer.acknowledge_tick(PeerId(10), &complete).unwrap();
        }
        peers[0].acknowledge_tick(PeerId(10), &batch).unwrap();
        assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
    }
    // An empty frame is 46 bytes (61 in version 9) and a two-player idle
    // batch 53 (257 in version 9, which repeated every delivered frame).
    assert!(sizes.contains(&("frame", 46)) && sizes.contains(&("tick", 53)));
    assert!(sizes.iter().all(|(_, size)| *size <= 53), "{sizes:?}");
    // A frame whose implied sequence disagrees has no compact form.
    let mut frame = peers[0].make_frame(None, vec![]).unwrap();
    frame.sequence += 1;
    assert_eq!(Message::Frame(frame).encode(), Err(Error::Sequence));
}

#[test]
fn a_players_input_takes_the_earliest_unordered_tick_exactly_once() {
    for delay in [0, 2] {
        let mut peers = started(delay);
        let joiner = Owner { team: 2, ..owner() };
        let input = |peers: &[Coordinator], tick: u64, byte: u8| {
            peers[1]
                .make_frame_at(TickIndex(tick), Some(joiner), vec![vec![byte]])
                .unwrap()
        };
        let mut delivered = Vec::new();
        // The host frames and orders its next tick; the joiner restores it
        // from the wire as it would over a transport.
        let mut order = |peers: &mut [Coordinator]| {
            let own = peers[0].make_frame(None, vec![]).unwrap();
            peers[0].queue_frame(PeerId(10), own).unwrap();
            let batch = peers[0].prepare_tick().unwrap();
            let bytes = Message::Tick(batch.clone()).encode().unwrap();
            let Message::Tick(received) = Message::decode(&bytes).unwrap() else {
                unreachable!()
            };
            let complete = peers[1].restore_work(&received).unwrap_or(received);
            assert_eq!(complete, batch);
            for frame in batch.work.command.iter().filter(|f| f.peer == PeerId(20)) {
                delivered.extend(frame.actions.iter().map(|action| action[0]));
            }
            peers[0].acknowledge_tick(PeerId(10), &batch).unwrap();
            peers[1].acknowledge_tick(PeerId(10), &complete).unwrap();
            assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
        };
        let first = u64::from(delay);
        // The joiner sends empty frames for four ticks ahead.
        for tick in first..first + 4 {
            let frame = peers[1]
                .make_frame_at(TickIndex(tick), None, vec![])
                .unwrap();
            peers[0].queue_frame(PeerId(20), frame).unwrap();
        }
        // Input for an unordered tick replaces its empty frame; more input
        // made for the same tick takes the next one.
        let (a, b) = (input(&peers, first, 1), input(&peers, first, 2));
        assert_eq!(peers[0].place_input(PeerId(20), a), Ok(TickIndex(first)));
        assert_eq!(
            peers[0].place_input(PeerId(20), b),
            Ok(TickIndex(first + 1))
        );
        // Input made for `first` that arrives once three ticks are ordered
        // (and, with delay, agreed) lands in the next unordered tick; the
        // next lands past the joiner's last frame and absorbs the empty
        // frame it sends there later.
        let late = [input(&peers, first, 3), input(&peers, first, 4)];
        for _ in 0..3 {
            order(&mut peers);
        }
        let open = peers[0].first_open_tick().unwrap();
        assert_eq!(open, TickIndex(first + 3));
        let [c, d] = late;
        assert_eq!(peers[0].place_input(PeerId(20), c), Ok(open));
        assert_eq!(
            peers[0].place_input(PeerId(20), d),
            Ok(TickIndex(first + 4))
        );
        let after = peers[1]
            .make_frame_at(TickIndex(first + 4), None, vec![])
            .unwrap();
        peers[0].queue_frame(PeerId(20), after).unwrap();
        // Input is checked like any frame and placed only within the window.
        let before = peers[0].clone();
        let mut spoofed = input(&peers, first + 3, 5);
        assert_eq!(
            peers[0].place_input(PeerId(10), spoofed.clone()),
            Err(Error::UnauthenticatedPeer)
        );
        spoofed.owner = Some(owner());
        assert_eq!(
            peers[0].place_input(PeerId(20), spoofed),
            Err(Error::OutOfTurn)
        );
        let empty = peers[1]
            .make_frame_at(TickIndex(first + 5), None, vec![])
            .unwrap();
        assert_eq!(
            peers[0].place_input(PeerId(20), empty),
            Err(Error::Sequence)
        );
        assert_eq!(peers[0], before);
        let edge = TickIndex(peers[0].next_tick().0 + FUTURE_TICKS - 1);
        let (fills, last) = (input(&peers, edge.0, 5), input(&peers, edge.0, 6));
        assert_eq!(peers[0].place_input(PeerId(20), fills), Ok(edge));
        assert_eq!(
            peers[0].place_input(PeerId(20), last),
            Err(Error::OutOfWindow)
        );
        peers[0] = before;
        // Every input reaches the match once, in order, on both peers.
        while peers[0].next_tick().0 <= first + 4 {
            let open = peers[0].first_open_tick().unwrap();
            if open.0 > first + 4 {
                let frame = peers[1].make_frame_at(open, None, vec![]).unwrap();
                peers[0].queue_frame(PeerId(20), frame).unwrap();
            }
            order(&mut peers);
        }
        assert_eq!(delivered, [1, 2, 3, 4], "input delay {delay}");
    }
}
