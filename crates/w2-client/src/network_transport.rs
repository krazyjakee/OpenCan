//! Payload-agnostic session transport seam.
//!
//! The lobby and the lockstep session exchange opaque messages
//! through [`SessionTransport`]. The native ENet/Noray transport and the
//! in-memory loopback network used by two-peer tests implement it. Peers form
//! a star: joiners talk only to the host, which relays what others must see.
//!
//! Peer identities come from the transport. The host is [`HOST_PEER`]; joiners
//! receive 2, 3, … in connection order and an identity is never reused. A
//! per-join reconnect token stays inside the transport, so lobby metadata and
//! diagnostics never carry credentials.
use std::{cell::RefCell, collections::VecDeque, fmt, rc::Rc};
use w2_net::{MAX_FRAME_BYTES, PeerId};

/// The hosting peer's identity on every transport.
pub const HOST_PEER: PeerId = PeerId(1);

fn check_size(bytes: &[u8]) -> Result<(), TransportError> {
    if bytes.len() > MAX_FRAME_BYTES {
        return Err(TransportError::MessageTooLarge { bytes: bytes.len() });
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Ordered and retransmitted: lobby, setup, lockstep frames and control.
    Reliable,
    /// Best effort: presence or other replaceable state.
    Unreliable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisconnectReason {
    /// The remote peer closed the connection deliberately.
    Closed,
    /// The transport stopped hearing from the peer within its bounded timeout.
    TimedOut,
    /// The local side closed the connection.
    Local,
    /// The connection was refused or could not be established.
    Refused(String),
}

impl fmt::Display for DisconnectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("the other player left"),
            Self::TimedOut => f.write_str("the connection timed out"),
            Self::Local => f.write_str("you left the session"),
            Self::Refused(reason) => write!(f, "the connection was refused: {reason}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeerEvent {
    /// A peer connected. `reconnect` means the transport rebound an earlier
    /// identity through its private per-join token.
    Connected { peer: PeerId, reconnect: bool },
    Message {
        peer: PeerId,
        channel: Channel,
        bytes: Vec<u8>,
    },
    Disconnected {
        peer: PeerId,
        reason: DisconnectReason,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// One message may not exceed [`MAX_FRAME_BYTES`] on any transport.
    MessageTooLarge {
        bytes: usize,
    },
    UnknownPeer(PeerId),
    /// No connection to the host (or to any peer) is open.
    NotConnected,
    /// This transport was closed locally and cannot send again.
    Closed,
    /// A discovery, relay or punch-through service could not be reached.
    ServiceUnavailable {
        service: &'static str,
        detail: String,
    },
    /// An operating-system or protocol failure, already made readable.
    Failed(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MessageTooLarge { bytes } => write!(
                f,
                "a network message of {bytes} bytes exceeds the {MAX_FRAME_BYTES}-byte limit"
            ),
            Self::UnknownPeer(peer) => write!(f, "player {} is not connected", peer.0),
            Self::NotConnected => f.write_str("not connected to a game"),
            Self::Closed => f.write_str("the connection has been closed"),
            Self::ServiceUnavailable { service, detail } => {
                write!(f, "the {service} service is unavailable: {detail}")
            }
            Self::Failed(detail) => f.write_str(detail),
        }
    }
}

/// One endpoint of a session. Implementations never block: `poll` drains what
/// has already arrived and `send` queues for delivery.
pub trait SessionTransport {
    /// This endpoint's identity; `None` until a joiner has been admitted.
    fn local_peer(&self) -> Option<PeerId>;
    /// Measured direct-link RTT, if this endpoint has that connection. A star
    /// joiner does not invent a direct measurement for other joiners.
    fn round_trip_time(&self, _peer: PeerId) -> Option<std::time::Duration> {
        None
    }
    /// `to = None` sends to every connected peer (for a joiner, the host).
    fn send(
        &mut self,
        to: Option<PeerId>,
        channel: Channel,
        bytes: &[u8],
    ) -> Result<(), TransportError>;
    /// Append every event that has arrived since the previous poll.
    fn poll(&mut self, out: &mut Vec<PeerEvent>) -> Result<(), TransportError>;
    /// Close one connection, or every connection when `peer` is `None`.
    fn disconnect(&mut self, peer: Option<PeerId>);
}

impl<T: SessionTransport + ?Sized> SessionTransport for Box<T> {
    fn round_trip_time(&self, peer: PeerId) -> Option<std::time::Duration> {
        (**self).round_trip_time(peer)
    }
    fn local_peer(&self) -> Option<PeerId> {
        (**self).local_peer()
    }
    fn send(
        &mut self,
        to: Option<PeerId>,
        channel: Channel,
        bytes: &[u8],
    ) -> Result<(), TransportError> {
        (**self).send(to, channel, bytes)
    }
    fn poll(&mut self, out: &mut Vec<PeerEvent>) -> Result<(), TransportError> {
        (**self).poll(out)
    }
    fn disconnect(&mut self, peer: Option<PeerId>) {
        (**self).disconnect(peer);
    }
}

/// Events retained for a view that is not being polled.
pub const SHARED_VIEW_EVENTS: usize = 1024;

struct Shared {
    inner: Box<dyn SessionTransport>,
    lobby: VecDeque<PeerEvent>,
    session: VecDeque<PeerEvent>,
    /// Live session views. Chat belongs to the match driver while one
    /// exists and to the lobby otherwise.
    sessions: usize,
}

impl Shared {
    fn pull(&mut self) -> Result<(), TransportError> {
        let mut events = Vec::new();
        self.inner.poll(&mut events)?;
        for event in events {
            let lobby = match &event {
                PeerEvent::Message { bytes, .. } => Some(
                    w2_net::lobby::LobbyMessage::is_lobby(bytes)
                        || (self.sessions == 0 && w2_net::Message::is_chat(bytes)),
                ),
                _ => None,
            };
            // A player's deliberate leave also reaches a running match, so
            // that machine forfeits at once.
            let leave = self.sessions > 0
                && matches!(&event, PeerEvent::Message { bytes, .. }
                    if w2_net::lobby::LobbyMessage::decode(bytes)
                        == Ok(w2_net::lobby::LobbyMessage::Leave));
            match lobby {
                Some(true) if leave => {
                    bounded(&mut self.lobby, event.clone());
                    bounded(&mut self.session, event);
                }
                Some(true) => bounded(&mut self.lobby, event),
                Some(false) => bounded(&mut self.session, event),
                // Connection events before any match view exists belong to
                // the lobby only: a driver created later must not mistake a
                // lobby-time join for a mid-match identity.
                None if self.sessions == 0 => bounded(&mut self.lobby, event),
                None => {
                    bounded(&mut self.lobby, event.clone());
                    bounded(&mut self.session, event);
                }
            }
        }
        Ok(())
    }
}

fn bounded(queue: &mut VecDeque<PeerEvent>, event: PeerEvent) {
    if queue.len() == SHARED_VIEW_EVENTS {
        queue.pop_front();
    }
    queue.push_back(event);
}

/// One connection shared by the multiplayer lobby and the match it starts.
/// Each view receives every connection event but only its own messages: the
/// lobby view gets lobby-codec messages, the session view lockstep messages.
pub struct SharedTransport {
    shared: Rc<RefCell<Shared>>,
    lobby: bool,
}

impl SharedTransport {
    /// The lobby view of a new shared connection.
    pub fn new(inner: Box<dyn SessionTransport>) -> Self {
        Self {
            shared: Rc::new(RefCell::new(Shared {
                inner,
                lobby: VecDeque::new(),
                session: VecDeque::new(),
                sessions: 0,
            })),
            lobby: true,
        }
    }
    /// The lockstep session view of the same connection.
    pub fn session(&self) -> Self {
        self.shared.borrow_mut().sessions += 1;
        Self {
            shared: Rc::clone(&self.shared),
            lobby: false,
        }
    }
}

impl Clone for SharedTransport {
    fn clone(&self) -> Self {
        if self.lobby {
            Self {
                shared: Rc::clone(&self.shared),
                lobby: true,
            }
        } else {
            self.session()
        }
    }
}

impl Drop for SharedTransport {
    fn drop(&mut self) {
        if !self.lobby {
            let mut shared = self.shared.borrow_mut();
            shared.sessions = shared.sessions.saturating_sub(1);
        }
    }
}

impl fmt::Debug for SharedTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedTransport")
            .field("peer", &self.local_peer())
            .field("lobby", &self.lobby)
            .finish_non_exhaustive()
    }
}

impl SessionTransport for SharedTransport {
    fn round_trip_time(&self, peer: PeerId) -> Option<std::time::Duration> {
        self.shared.borrow().inner.round_trip_time(peer)
    }
    fn local_peer(&self) -> Option<PeerId> {
        self.shared.borrow().inner.local_peer()
    }
    fn send(
        &mut self,
        to: Option<PeerId>,
        channel: Channel,
        bytes: &[u8],
    ) -> Result<(), TransportError> {
        self.shared.borrow_mut().inner.send(to, channel, bytes)
    }
    fn poll(&mut self, out: &mut Vec<PeerEvent>) -> Result<(), TransportError> {
        let mut shared = self.shared.borrow_mut();
        shared.pull()?;
        let queue = if self.lobby {
            &mut shared.lobby
        } else {
            &mut shared.session
        };
        out.extend(queue.drain(..));
        Ok(())
    }
    fn disconnect(&mut self, peer: Option<PeerId>) {
        self.shared.borrow_mut().inner.disconnect(peer);
    }
}

pub mod enet;
#[cfg(test)]
mod loopback;
#[cfg(test)]
pub use loopback::{LoopbackNetwork, LoopbackTransport};

pub mod noray;

impl std::error::Error for TransportError {}
