//! Spectators (#143) follow the host's ordered batches and controls without
//! readying, framing or being waited for.
use super::*;
use crate::test_support;
use alloc::{vec, vec::Vec};

fn config() -> SessionConfig {
    SessionConfig {
        session: SessionId([8; 16]),
        seed: 321,
        peers: vec![PeerId(10), PeerId(20)],
        teams: vec![Controller::Human(PeerId(10)), Controller::Human(PeerId(20))],
        ..test_support::config(1, b"synthetic terrain")
    }
}

fn started() -> Vec<Coordinator> {
    test_support::start_all(&config())
}

#[test]
fn a_spectator_follows_host_batches_without_readying_framing_or_being_awaited() {
    let c = config();
    assert_eq!(
        Coordinator::observe(c.clone(), PeerId(20)).err(),
        Some(Error::UnauthenticatedPeer),
        "a player is not a spectator"
    );
    assert!(Coordinator::observe(c.clone(), PeerId(0)).is_err());
    let mut peers = started();
    let mut spectator = Coordinator::observe(c.clone(), PeerId(40)).unwrap();
    assert!(spectator.is_observer() && !peers[1].is_observer());
    assert_eq!(spectator.phase(), Phase::Running);
    // It cannot frame, and the host refuses its readiness.
    assert_eq!(
        spectator.make_frame(None, Vec::new()).err(),
        Some(Error::UnauthenticatedPeer)
    );
    assert_eq!(
        spectator
            .ready_message(c.rules, &c.assets, c.initial_state)
            .err(),
        Some(Error::AlreadyStarted)
    );
    let forged = Ready {
        session: c.session,
        revision: c.revision,
        fingerprint: c.fingerprint().unwrap(),
        peer: PeerId(40),
    };
    assert!(peers[0].accept_ready(PeerId(40), forged).is_err());
    for tick in 0..6u8 {
        // Only the players' frames are needed for the host to order a tick.
        let owner = Owner {
            team: 1,
            worm: 0,
            turn_revision: 2,
        };
        let left = peers[0].make_frame(Some(owner), vec![vec![tick]]).unwrap();
        let right = peers[1].make_frame(None, Vec::new()).unwrap();
        peers[0]
            .queue_frame(PeerId(20), right, Some(owner))
            .unwrap();
        peers[0].queue_frame(PeerId(10), left, Some(owner)).unwrap();
        let batch = peers[0].prepare_tick().unwrap();
        // Only the host can advance a spectator.
        assert!(spectator.acknowledge_tick(PeerId(20), &batch).is_err());
        for peer in &mut peers {
            peer.acknowledge_tick(PeerId(10), &batch).unwrap();
        }
        spectator.acknowledge_tick(PeerId(10), &batch).unwrap();
        assert_eq!(spectator.checkpoint_digest(), peers[1].checkpoint_digest());
    }
    assert_eq!(spectator.next_tick(), peers[1].next_tick());
    let pause = peers[0]
        .control_message(SessionControl::Pause(true))
        .unwrap();
    peers[0].accept_control(PeerId(10), pause).unwrap();
    spectator.accept_control(PeerId(10), pause).unwrap();
    assert!(spectator.paused());
    // A spectator joining a running match recovers as an observer too.
    assert!(
        Coordinator::for_recovery(c, PeerId(50))
            .unwrap()
            .is_observer()
    );
}
