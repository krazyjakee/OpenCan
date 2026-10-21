use super::*;
use crate::test_support::{self, owner};
use alloc::{vec, vec::Vec};

fn config(delay: u8) -> SessionConfig {
    test_support::config(delay, b"synthetic resources")
}
fn started(delay: u8) -> Vec<Coordinator> {
    test_support::start_all(&config(delay))
}
/// One host-ordered tick; player 10 sends an action on every third tick.
fn step(peers: &mut [Coordinator]) -> TickBatch {
    let tick = peers[0].next_tick().0;
    for i in 0..2 {
        let frame = if i == 0 && tick.is_multiple_of(3) {
            peers[i]
                .make_frame(Some(owner()), vec![vec![1, tick as u8]])
                .unwrap()
        } else {
            peers[i].make_frame(None, vec![]).unwrap()
        };
        let peer = frame.peer;
        peers[0].queue_frame(peer, frame, Some(owner())).unwrap();
    }
    let batch = peers[0].prepare_tick().unwrap();
    for peer in peers.iter_mut() {
        peer.acknowledge_tick(PeerId(10), &batch).unwrap();
    }
    batch
}
fn digest(tick: u64, salt: u8) -> [u8; 32] {
    let mut d = [salt; 32];
    d[..8].copy_from_slice(&tick.to_le_bytes());
    d
}

#[test]
fn injected_divergence_is_reported_at_its_exact_first_tick_by_both_sides() {
    let c = config(2);
    let mut host = HashLedger::new(&c, PeerId(10)).unwrap();
    let mut peer = HashLedger::new(&c, PeerId(20)).unwrap();
    let mut host_reports = Vec::new();
    let mut peer_reports = Vec::new();
    for tick in 0..48 {
        let shared = digest(tick, 1);
        host_reports.extend(host.record(TickIndex(tick), shared).unwrap());
        // Every digest from the injected tick onward differs on the replica.
        let local = if tick >= 37 { digest(tick, 2) } else { shared };
        peer_reports.extend(peer.record(TickIndex(tick), local).unwrap());
    }
    assert_eq!(host_reports.len(), 3);
    assert!(host_reports.iter().all(|r| r.digests.len() == 16));
    for report in peer_reports {
        let Message::Hash(report) =
            Message::decode(&Message::Hash(report).encode().unwrap()).unwrap()
        else {
            panic!("hash")
        };
        host.accept_report(PeerId(20), report).unwrap();
    }
    for report in host_reports {
        peer.accept_report(PeerId(10), report).unwrap();
    }
    let seen = host.divergence(PeerId(20)).unwrap();
    assert_eq!(seen.tick, TickIndex(37));
    assert_eq!((seen.local, seen.remote), (digest(37, 1), digest(37, 2)));
    assert_eq!(peer.divergence(PeerId(10)).unwrap().tick, TickIndex(37));
    assert_eq!(host.verified(PeerId(20)), Some(TickIndex(36)));
}

#[test]
fn reports_ahead_are_buffered_within_bounds_and_spoofed_or_malformed_reports_reject() {
    let c = config(0);
    let mut host = HashLedger::new(&c, PeerId(10)).unwrap();
    let mut peer = HashLedger::new(&c, PeerId(20)).unwrap();
    let mut early = Vec::new();
    for tick in 0..(16 * (MAX_PENDING_REPORTS as u64 + 1)) {
        early.extend(peer.record(TickIndex(tick), digest(tick, 1)).unwrap());
    }
    let before = host.clone();
    let mut spoof = early[0].clone();
    spoof.peer = PeerId(30);
    assert_eq!(
        host.accept_report(PeerId(20), spoof),
        Err(Error::UnauthenticatedPeer)
    );
    let mut wrong = early[0].clone();
    wrong.session = SessionId([8; 16]);
    assert_eq!(
        host.accept_report(PeerId(20), wrong),
        Err(Error::SessionMismatch)
    );
    let mut wrong = early[0].clone();
    wrong.first_tick = TickIndex(3);
    assert_eq!(host.accept_report(PeerId(20), wrong), Err(Error::Bounds));
    let mut wrong = early[0].clone();
    wrong.digests.push([0; 32]);
    assert_eq!(
        host.accept_report(PeerId(20), wrong.clone()),
        Err(Error::Bounds)
    );
    assert!(Message::Hash(wrong).encode().is_err());
    assert_eq!(host, before);
    // The host has not reached these ticks: retain, then compare on arrival.
    for report in early.iter().take(MAX_PENDING_REPORTS) {
        host.accept_report(PeerId(20), report.clone()).unwrap();
    }
    assert_eq!(
        host.accept_report(PeerId(20), early[MAX_PENDING_REPORTS].clone()),
        Err(Error::Bounds)
    );
    for tick in 0..(16 * MAX_PENDING_REPORTS as u64) {
        host.record(TickIndex(tick), digest(tick, 1)).unwrap();
    }
    assert_eq!(host.divergence(PeerId(20)), None);
    assert_eq!(
        host.verified(PeerId(20)),
        Some(TickIndex(16 * MAX_PENDING_REPORTS as u64 - 1))
    );
    assert_eq!(host.record(TickIndex(0), [0; 32]), Err(Error::Sequence));
}

#[test]
fn digests_outside_local_retention_cannot_be_confirmed_and_recovery_resets_a_peer() {
    let c = config(0);
    let mut host = HashLedger::new(&c, PeerId(10)).unwrap();
    let mut peer = HashLedger::new(&c, PeerId(20)).unwrap();
    let mut old = None;
    for tick in 0..(HASH_RETENTION + 32) {
        host.record(TickIndex(tick), digest(tick, 1)).unwrap();
        if let Some(r) = peer.record(TickIndex(tick), digest(tick, 3)).unwrap() {
            old.get_or_insert(r);
        }
    }
    assert_eq!(
        host.accept_report(PeerId(20), old.unwrap()),
        Err(Error::OutOfWindow)
    );
    let mut fresh = HashReport {
        session: c.session,
        revision: c.revision,
        peer: PeerId(20),
        first_tick: TickIndex(HASH_RETENTION),
        digests: (HASH_RETENTION..HASH_RETENTION + 16)
            .map(|t| digest(t, 3))
            .collect(),
    };
    host.accept_report(PeerId(20), fresh.clone()).unwrap();
    assert_eq!(
        host.divergence(PeerId(20)).unwrap().tick,
        TickIndex(HASH_RETENTION)
    );
    // A verified recovery compares that peer again only from its new tick.
    host.recovered(PeerId(20), TickIndex(HASH_RETENTION + 16));
    assert_eq!(host.divergence(PeerId(20)), None);
    host.accept_report(PeerId(20), fresh.clone()).unwrap();
    assert_eq!(host.divergence(PeerId(20)), None);
    fresh.first_tick = TickIndex(HASH_RETENTION + 16);
    fresh.digests = (HASH_RETENTION + 16..HASH_RETENTION + 32)
        .map(|t| digest(t, 1))
        .collect();
    host.accept_report(PeerId(20), fresh).unwrap();
    assert_eq!(host.divergence(PeerId(20)), None);
    assert_eq!(
        host.verified(PeerId(20)),
        Some(TickIndex(HASH_RETENTION + 31))
    );
}

#[test]
fn snapshot_rebuilds_every_delivered_batch_and_the_exact_session_checkpoint() {
    for delay in [0, 2, 5] {
        let c = config(delay);
        let mut peers = started(delay);
        let mut delivered = Vec::new();
        for _ in 0..530 {
            delivered.push(step(&mut peers));
        }
        let history: Vec<_> = delivered
            .iter()
            .flat_map(|b| b.work.command.iter().filter(|f| !f.actions.is_empty()))
            .cloned()
            .collect();
        assert!(!history.is_empty());
        let replica = &peers[1];
        let snapshot = RecoverySnapshot {
            session: c.session,
            revision: c.revision,
            config_fingerprint: c.fingerprint().unwrap(),
            tick: replica.next_tick(),
            control_serial: replica.control_serial(),
            paused: replica.paused(),
            disconnected: replica.disconnected().collect(),
            history,
            pending: replica.agreed_pending(),
            checkpoints: vec![(TickIndex(249), [1; 32]), (TickIndex(499), [2; 32])],
            canonical: [3; 32],
            session_digest: [4; 32],
        };
        snapshot.validate(&c).unwrap();
        assert_eq!(snapshot.pending.len(), 2 * usize::from(delay));
        let bytes = snapshot.encode().unwrap();
        assert_eq!(RecoverySnapshot::decode(&bytes).unwrap(), snapshot);
        for end in [0, 6, bytes.len() / 2, bytes.len() - 1] {
            assert!(RecoverySnapshot::decode(&bytes[..end]).is_err());
        }
        let mut rebuilt = Coordinator::for_recovery(c.clone(), PeerId(30)).unwrap();
        for (tick, original) in delivered.iter().enumerate() {
            let batch = snapshot.batch(&c, TickIndex(tick as u64)).unwrap();
            assert_eq!(&batch, original, "delay {delay} tick {tick}");
            rebuilt.acknowledge_tick(PeerId(10), &batch).unwrap();
        }
        rebuilt.finish_recovery(&snapshot).unwrap();
        assert_eq!(
            rebuilt.checkpoint_digest().unwrap(),
            peers[2].checkpoint_digest().unwrap()
        );
        assert_eq!(rebuilt.agreed_pending(), peers[2].agreed_pending());
        assert_eq!(snapshot.batch(&c, snapshot.tick), Err(Error::OutOfWindow));
    }
}

#[test]
fn invalid_snapshots_reject_before_rebuild_and_the_host_cannot_be_recovered() {
    let c = config(2);
    let mut peers = started(2);
    for _ in 0..40 {
        step(&mut peers);
    }
    let base = RecoverySnapshot {
        session: c.session,
        revision: c.revision,
        config_fingerprint: c.fingerprint().unwrap(),
        tick: peers[1].next_tick(),
        control_serial: 0,
        paused: false,
        disconnected: vec![],
        history: vec![],
        pending: peers[1].agreed_pending(),
        checkpoints: vec![],
        canonical: [0; 32],
        session_digest: [0; 32],
    };
    base.validate(&c).unwrap();
    let mut s = base.clone();
    s.config_fingerprint[0] ^= 1;
    assert_eq!(s.validate(&c), Err(Error::InitialStateMismatch));
    let mut s = base.clone();
    s.pending.pop();
    assert_eq!(s.validate(&c), Err(Error::Sequence));
    let mut s = base.clone();
    let mut empty = s.pending[0].clone();
    empty.tick = TickIndex(10);
    s.history.push(empty);
    assert_eq!(s.validate(&c), Err(Error::Sequence));
    let mut s = base.clone();
    s.disconnected = vec![PeerId(10)];
    assert_eq!(s.validate(&c), Err(Error::InvalidConfig));
    let mut s = base.clone();
    s.checkpoints = vec![(TickIndex(10), [0; 32])];
    assert_eq!(s.validate(&c), Err(Error::Sequence));
    let mut s = base.clone();
    s.tick = TickIndex(MAX_RECOVERY_TICKS + 1);
    assert_eq!(s.validate(&c), Err(Error::Bounds));
    assert_eq!(
        Coordinator::for_recovery(c.clone(), PeerId(10)).unwrap_err(),
        Error::HostOnly
    );
    let mut fresh = Coordinator::for_recovery(c, PeerId(20)).unwrap();
    assert_eq!(fresh.finish_recovery(&base), Err(Error::Sequence));
}

#[test]
fn chunked_snapshots_reassemble_in_any_order_and_tampering_rejects() {
    let c = config(1);
    let mut peers = started(1);
    for _ in 0..700 {
        step(&mut peers);
    }
    let history: Vec<_> = (0..700u64)
        .filter(|t| *t >= 1 && t.is_multiple_of(3))
        .map(|t| {
            let mut f = peers[0].agreed_pending()[0].clone();
            f.tick = TickIndex(t);
            f.observed_tick = TickIndex(t - 1);
            f.sequence = t + 1;
            f.owner = Some(owner());
            f.actions = vec![vec![1; MAX_ACTION_BYTES]; MAX_ACTIONS];
            f
        })
        .collect();
    let snapshot = RecoverySnapshot {
        session: c.session,
        revision: c.revision,
        config_fingerprint: c.fingerprint().unwrap(),
        tick: peers[1].next_tick(),
        control_serial: 0,
        paused: true,
        disconnected: vec![PeerId(20)],
        history,
        pending: peers[1].agreed_pending(),
        checkpoints: vec![(TickIndex(249), [5; 32]), (TickIndex(499), [6; 32])],
        canonical: [7; 32],
        session_digest: [8; 32],
    };
    let chunks = snapshot.chunks().unwrap();
    assert!(chunks.len() > 2);
    let mut assembler = RecoveryAssembler::default();
    let mut order: Vec<_> = (0..chunks.len()).rev().collect();
    order.swap(0, 1);
    let mut result = None;
    for i in order {
        let Message::RecoveryChunk(chunk) =
            Message::decode(&Message::RecoveryChunk(chunks[i].clone()).encode().unwrap()).unwrap()
        else {
            panic!("chunk")
        };
        assert!(
            Message::RecoveryChunk(chunk.clone())
                .encode()
                .unwrap()
                .len()
                <= MAX_FRAME_BYTES
        );
        assert!(result.is_none());
        result = assembler.accept(&c, PeerId(10), chunk).unwrap();
    }
    assert_eq!(result, Some(snapshot.clone()));
    let mut assembler = RecoveryAssembler::default();
    assert_eq!(
        assembler.accept(&c, PeerId(20), chunks[0].clone()),
        Err(Error::HostOnly)
    );
    assembler.accept(&c, PeerId(10), chunks[0].clone()).unwrap();
    assert_eq!(
        assembler.accept(&c, PeerId(10), chunks[0].clone()),
        Err(Error::Duplicate)
    );
    let mut assembler = RecoveryAssembler::default();
    let mut tampered = chunks.clone();
    tampered[1].bytes[0] ^= 1;
    let mut last = Ok(None);
    for chunk in tampered {
        last = assembler.accept(&c, PeerId(10), chunk);
    }
    assert_eq!(last, Err(Error::InitialStateMismatch));
    let mut oversized = chunks[0].clone();
    oversized.bytes = vec![0; RECOVERY_CHUNK_BYTES + 1];
    assert!(Message::RecoveryChunk(oversized.clone()).encode().is_err());
    assert_eq!(
        RecoveryAssembler::default().accept(&c, PeerId(10), oversized),
        Err(Error::Bounds)
    );
    let confirm = RecoveryConfirm {
        session: c.session,
        revision: c.revision,
        peer: PeerId(20),
        tick: snapshot.tick,
        session_digest: [8; 32],
    };
    let bytes = Message::RecoveryConfirm(confirm).encode().unwrap();
    assert_eq!(
        Message::decode(&bytes).unwrap(),
        Message::RecoveryConfirm(confirm)
    );
    for end in 0..bytes.len() {
        assert!(Message::decode(&bytes[..end]).is_err());
    }
}

#[test]
fn desynchronized_peer_pauses_like_a_disconnection_until_its_verified_return() {
    let mut peers = started(0);
    for _ in 0..20 {
        step(&mut peers);
    }
    let barrier = peers[0].next_tick();
    let bad = peers[0]
        .control_message(SessionControl::PeerDesynchronized {
            peer: PeerId(10),
            tick: TickIndex(3),
        })
        .unwrap();
    assert_eq!(
        peers[1].accept_control(PeerId(10), bad),
        Err(Error::UnauthenticatedPeer)
    );
    let future = peers[0]
        .control_message(SessionControl::PeerDesynchronized {
            peer: PeerId(20),
            tick: barrier,
        })
        .unwrap();
    assert_eq!(
        peers[1].accept_control(PeerId(10), future),
        Err(Error::Sequence)
    );
    let control = peers[0]
        .control_message(SessionControl::PeerDesynchronized {
            peer: PeerId(20),
            tick: TickIndex(barrier.0 - 4),
        })
        .unwrap();
    let Message::Control(control) =
        Message::decode(&Message::Control(control).encode().unwrap()).unwrap()
    else {
        panic!("control")
    };
    for peer in &mut peers {
        peer.accept_control(PeerId(10), control).unwrap();
    }
    assert!(peers[0].paused());
    assert_eq!(
        peers[0].disconnected().collect::<Vec<_>>(),
        vec![PeerId(20)]
    );
    assert_eq!(peers[0].prepare_tick(), Err(Error::Paused));
    let resume = peers[0]
        .control_message(SessionControl::Pause(false))
        .unwrap();
    assert_eq!(
        peers[1].accept_control(PeerId(10), resume),
        Err(Error::Disconnected)
    );
    let back = peers[0]
        .control_message(SessionControl::PeerReconnected(PeerId(20)))
        .unwrap();
    for peer in &mut peers {
        peer.accept_control(PeerId(10), back).unwrap();
    }
    let resume = peers[0]
        .control_message(SessionControl::Pause(false))
        .unwrap();
    for peer in &mut peers {
        peer.accept_control(PeerId(10), resume).unwrap();
    }
    step(&mut peers);
    assert_eq!(peers[0].checkpoint_digest(), peers[1].checkpoint_digest());
}

#[test]
fn desync_capture_roundtrips_without_payload_or_credential_fields() {
    let c = config(0);
    let mut peers = started(0);
    let batch = step(&mut peers);
    let capture = DesyncCapture {
        session: c.session,
        revision: c.revision,
        config_fingerprint: c.fingerprint().unwrap(),
        rules: c.rules,
        local: PeerId(10),
        divergence: Divergence {
            peer: PeerId(20),
            tick: TickIndex(0),
            local: [1; 32],
            remote: [2; 32],
        },
        last_agreed: None,
        ticks: vec![CapturedTick {
            tick: TickIndex(0),
            session_digest: [1; 32],
            canonical_digest: [3; 32],
            rng: [4, 5, 6],
            commands: batch.work.command,
        }],
    };
    let bytes = capture.encode().unwrap();
    assert_eq!(&bytes[..4], b"W2DC");
    assert_eq!(bytes[4..6], PROTOCOL_VERSION.to_le_bytes());
    assert_eq!(DesyncCapture::decode(&bytes).unwrap(), capture);
    for end in 0..bytes.len() {
        assert!(DesyncCapture::decode(&bytes[..end]).is_err());
    }
    let text = alloc::format!("{capture}");
    assert!(text.contains("tick 0") && text.contains("peer 20"));
    let mut big = capture;
    big.ticks = vec![big.ticks[0].clone(); CAPTURE_TICKS as usize + 1];
    assert_eq!(big.encode(), Err(Error::Bounds));
}
