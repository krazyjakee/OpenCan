//! Synthetic session fixtures shared by the crate's unit tests.
use super::*;
use alloc::{vec, vec::Vec};

/// Two human peers and one CPU team over the given synthetic asset bytes.
pub(crate) fn config(delay: u8, asset: &[u8]) -> SessionConfig {
    SessionConfig {
        session: SessionId([7; 16]),
        host: PeerId(10),
        revision: 1,
        seed: 123,
        tick_rate: 50,
        input_delay: delay,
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
        assets: vec![AssetIdentity::from_bytes(1, asset)],
    }
}

/// Ready every configured peer through the host, then start them all.
pub(crate) fn start_all(c: &SessionConfig) -> Vec<Coordinator> {
    let mut peers: Vec<_> = c
        .peers
        .iter()
        .map(|peer| Coordinator::new(c.clone(), *peer).unwrap())
        .collect();
    for index in 0..peers.len() {
        let ready = peers[index]
            .ready_message(c.rules, &c.assets, c.initial_state)
            .unwrap();
        if index != 0 {
            peers[index].accept_ready(ready.peer, ready).unwrap();
        }
        peers[0].accept_ready(ready.peer, ready).unwrap();
    }
    let barrier = peers[0].start_barrier().unwrap();
    for peer in &mut peers {
        peer.accept_start(c.host, barrier).unwrap();
    }
    peers
}

pub(crate) fn owner() -> Owner {
    Owner {
        team: 1,
        worm: 0,
        turn_revision: 2,
    }
}
