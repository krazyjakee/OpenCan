//! Real UDP on 127.0.0.1: admission, limits, timeouts and reconnection.
use super::*;
use std::net::Ipv4Addr;

fn limits() -> Limits {
    Limits {
        handshake: Duration::from_millis(400),
        peer_timeout_min: Duration::from_millis(300),
        peer_timeout_max: Duration::from_millis(600),
        connect: Duration::from_millis(1500),
        ..Limits::default()
    }
}
fn loopback() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
}
fn address(host: &EnetTransport) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, host.local_addr().port()))
}
/// Poll every endpoint until `done` holds or a bounded deadline passes.
fn pump(
    endpoints: &mut [&mut EnetTransport],
    events: &mut [Vec<PeerEvent>],
    seconds: f32,
    mut done: impl FnMut(&[Vec<PeerEvent>]) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs_f32(seconds);
    while Instant::now() < deadline {
        for (endpoint, out) in endpoints.iter_mut().zip(events.iter_mut()) {
            endpoint.poll(out).unwrap();
        }
        if done(events) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    false
}

fn joined(host: &mut EnetTransport, limits: Limits) -> EnetTransport {
    let mut joiner = EnetTransport::connect(address(host), limits).unwrap();
    let mut events = [Vec::new(), Vec::new()];
    assert!(pump(&mut [host, &mut joiner], &mut events, 5.0, |e| {
        e[1].iter()
            .any(|x| matches!(x, PeerEvent::Connected { .. }))
            && e[0]
                .iter()
                .any(|x| matches!(x, PeerEvent::Connected { .. }))
    }));
    joiner
}

#[test]
fn same_client_hosts_and_two_joiners_exchange_reliable_and_unreliable_messages() {
    let mut host = EnetTransport::host(loopback(), limits()).unwrap();
    assert_eq!(host.local_peer(), Some(HOST_PEER));
    let mut first = joined(&mut host, limits());
    let mut second = joined(&mut host, limits());
    assert_eq!(first.local_peer(), Some(PeerId(2)));
    assert_eq!(second.local_peer(), Some(PeerId(3)));
    first
        .send(None, Channel::Reliable, b"frame from 2")
        .unwrap();
    second
        .send(Some(HOST_PEER), Channel::Unreliable, b"presence 3")
        .unwrap();
    host.send(Some(PeerId(3)), Channel::Reliable, b"tick for 3")
        .unwrap();
    host.send(None, Channel::Reliable, &[7; MAX_FRAME_BYTES])
        .unwrap();
    let mut events = [Vec::new(), Vec::new(), Vec::new()];
    assert!(pump(
        &mut [&mut host, &mut first, &mut second],
        &mut events,
        5.0,
        |e| { e[0].len() >= 2 && !e[1].is_empty() && e[2].len() >= 2 }
    ));
    assert!(events[0].contains(&PeerEvent::Message {
        peer: PeerId(2),
        channel: Channel::Reliable,
        bytes: b"frame from 2".to_vec()
    }));
    assert!(events[0].contains(&PeerEvent::Message {
        peer: PeerId(3),
        channel: Channel::Unreliable,
        bytes: b"presence 3".to_vec()
    }));
    assert_eq!(
        events[2][0],
        PeerEvent::Message {
            peer: HOST_PEER,
            channel: Channel::Reliable,
            bytes: b"tick for 3".to_vec()
        }
    );
    // A fragmented message at exactly the limit arrives whole.
    assert!(
        matches!(&events[1][0], PeerEvent::Message { bytes, .. } if bytes.len() == MAX_FRAME_BYTES)
    );
    assert_eq!(
        first.send(Some(PeerId(3)), Channel::Reliable, b"x"),
        Err(TransportError::UnknownPeer(PeerId(3)))
    );
}
