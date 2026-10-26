//! Native ENet session transport: the same client hosts or joins over UDP.
//!
//! Joiners form a star around the host. A small control handshake on its own
//! channel admits each joiner, checks the protocol version and issues a
//! private per-join reconnect token. Messages are capped at
//! [`MAX_FRAME_BYTES`] both ways and joiner traffic is rate limited; a peer
//! that breaks either rule is disconnected with a readable reason.
//!
//! Encryption policy (initial release): ENet traffic is not encrypted. Session
//! content is public lockstep input and digests, authority stays with the
//! host's ordering, and no account credential exists. The reconnect token only
//! binds an interrupted joiner to its old identity; an on-path observer could
//! read it. See docs/NETWORK_TRANSPORT.md.
use super::{Channel, DisconnectReason, HOST_PEER, PeerEvent, SessionTransport, TransportError};
use rusty_enet as enet;
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fmt,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};
use w2_net::{MAX_FRAME_BYTES, MAX_PEERS, PROTOCOL_VERSION, PeerId};

/// Default UDP port for direct/LAN hosting.
pub const DEFAULT_PORT: u16 = 27_215;
/// Joiners a host admits besides itself (the session holds at most 8 peers).
pub const MAX_JOINERS: usize = MAX_PEERS - 1;
const CHANNELS: usize = 3;
const RELIABLE: u8 = 0;
const UNRELIABLE: u8 = 1;
const CONTROL: u8 = 2;
/// ENet disconnect data: why a connection closed.
const LEAVE: u32 = 1;
const HOST_CLOSED: u32 = 3;
const KICKED: u32 = 4;
const REJECT: u32 = 100;
/// Events processed per poll, so one call stays bounded under a flood.
const MAX_EVENTS_PER_POLL: usize = 4096;
/// Host messages a joiner keeps while its welcome is still in flight.
const MAX_EARLY_MESSAGES: usize = 64;
const PUNCH: &[u8] = b"W2PUNCH";

/// Bounded timeouts and rates. Defaults suit Internet play; tests shorten them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_joiners: usize,
    /// Joiner must complete the handshake within this time.
    pub handshake: Duration,
    /// ENet peer timeout window: minimum and maximum silence before loss.
    pub peer_timeout_min: Duration,
    pub peer_timeout_max: Duration,
    /// A joiner that cannot reach the host gives up after this.
    pub connect: Duration,
    /// Per-joiner sustained and burst message rate the host accepts.
    pub messages_per_second: u32,
    pub message_burst: u32,
    pub bytes_per_second: u32,
    pub byte_burst: u32,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_joiners: MAX_JOINERS,
            handshake: Duration::from_secs(5),
            peer_timeout_min: Duration::from_secs(5),
            peer_timeout_max: Duration::from_secs(10),
            connect: Duration::from_secs(10),
            // Lockstep sends 50 frames/s and at most as many input frames;
            // hashes, confirmations and lobby traffic stay far below. Bursts
            // absorb a paused-then-resumed peer.
            messages_per_second: 200,
            message_burst: 400,
            bytes_per_second: 256 * 1024,
            byte_burst: 512 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rejection {
    Version = 1,
    Full = 2,
    Token = 3,
    Closed = 4,
    Handshake = 5,
    TooLarge = 6,
    Rate = 7,
}
impl Rejection {
    fn from_code(code: u32) -> Option<Self> {
        Some(match code.checked_sub(REJECT)? {
            1 => Self::Version,
            2 => Self::Full,
            3 => Self::Token,
            4 => Self::Closed,
            5 => Self::Handshake,
            6 => Self::TooLarge,
            7 => Self::Rate,
            _ => return None,
        })
    }
    fn text(self) -> &'static str {
        match self {
            Self::Version => "the host runs an incompatible game version",
            Self::Full => "the session is full",
            Self::Token => "the reconnection does not match an interrupted player",
            Self::Closed => "the host is not accepting players",
            Self::Handshake => "the connection did not identify itself in time",
            Self::TooLarge => "a network message exceeded the size limit",
            Self::Rate => "too many network messages were sent",
        }
    }
}

/// Opaque proof that lets an interrupted joiner reclaim its identity.
/// Debug output never shows the token.
#[derive(Clone, PartialEq, Eq)]
pub struct ReconnectTicket {
    peer: PeerId,
    token: [u8; 16],
}
impl fmt::Debug for ReconnectTicket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReconnectTicket")
            .field("peer", &self.peer)
            .finish_non_exhaustive()
    }
}

/// Control messages: W2HI hello, W2OK welcome. Rejections use disconnect data.
fn hello(ticket: Option<&ReconnectTicket>) -> Vec<u8> {
    let mut bytes = b"W2HI".to_vec();
    bytes.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    match ticket {
        None => bytes.extend_from_slice(&[0; 21]),
        Some(ticket) => {
            bytes.push(1);
            bytes.extend_from_slice(&ticket.peer.0.to_le_bytes());
            bytes.extend_from_slice(&ticket.token);
        }
    }
    bytes
}
fn parse_hello(bytes: &[u8]) -> Result<Option<ReconnectTicket>, Rejection> {
    if bytes.len() != 27 || &bytes[..4] != b"W2HI" {
        return Err(Rejection::Handshake);
    }
    if u16::from_le_bytes([bytes[4], bytes[5]]) != PROTOCOL_VERSION {
        return Err(Rejection::Version);
    }
    match bytes[6] {
        0 if bytes[7..].iter().all(|b| *b == 0) => Ok(None),
        1 => Ok(Some(ReconnectTicket {
            peer: PeerId(u32::from_le_bytes(
                bytes[7..11].try_into().expect("4 bytes"),
            )),
            token: bytes[11..27].try_into().expect("16 bytes"),
        })),
        _ => Err(Rejection::Handshake),
    }
}
fn welcome(peer: PeerId, token: &[u8; 16], reconnect: bool) -> Vec<u8> {
    let mut bytes = b"W2OK".to_vec();
    bytes.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    bytes.extend_from_slice(&peer.0.to_le_bytes());
    bytes.extend_from_slice(token);
    bytes.push(u8::from(reconnect));
    bytes
}
fn parse_welcome(bytes: &[u8]) -> Option<(ReconnectTicket, bool)> {
    if bytes.len() != 27
        || &bytes[..4] != b"W2OK"
        || u16::from_le_bytes([bytes[4], bytes[5]]) != PROTOCOL_VERSION
        || bytes[26] > 1
    {
        return None;
    }
    let peer = PeerId(u32::from_le_bytes(bytes[6..10].try_into().ok()?));
    if peer.0 < 2 {
        return None;
    }
    Some((
        ReconnectTicket {
            peer,
            token: bytes[10..26].try_into().ok()?,
        },
        bytes[26] == 1,
    ))
}

/// Token bucket over messages and bytes, refilled from the host's clock.
#[derive(Clone, Copy, Debug)]
struct Bucket {
    messages: f64,
    bytes: f64,
    at: Instant,
}
impl Bucket {
    fn full(limits: &Limits, now: Instant) -> Self {
        Self {
            messages: f64::from(limits.message_burst),
            bytes: f64::from(limits.byte_burst),
            at: now,
        }
    }
    fn take(&mut self, limits: &Limits, now: Instant, size: usize) -> bool {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64();
        self.at = now;
        self.messages = (self.messages + elapsed * f64::from(limits.messages_per_second))
            .min(f64::from(limits.message_burst));
        self.bytes = (self.bytes + elapsed * f64::from(limits.bytes_per_second))
            .min(f64::from(limits.byte_burst));
        self.messages -= 1.0;
        self.bytes -= size as f64;
        self.messages >= 0.0 && self.bytes >= 0.0
    }
}

/// Datagrams and bytes one endpoint's UDP socket carried, as ENet framed
/// them: its headers, acknowledgements and keepalive pings included; IP and
/// UDP headers (28 bytes per IPv4 datagram) excluded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub sent_datagrams: u64,
    pub sent_bytes: u64,
    pub received_datagrams: u64,
    pub received_bytes: u64,
}

/// The UDP socket ENet owns, counting what it sends and receives.
struct MeteredSocket {
    socket: UdpSocket,
    traffic: Traffic,
}
impl enet::Socket for MeteredSocket {
    type Address = SocketAddr;
    type Error = std::io::Error;
    fn init(&mut self, options: enet::SocketOptions) -> Result<(), Self::Error> {
        enet::Socket::init(&mut self.socket, options)
    }
    fn send(&mut self, address: SocketAddr, buffer: &[u8]) -> Result<usize, Self::Error> {
        let sent = enet::Socket::send(&mut self.socket, address, buffer)?;
        if sent > 0 {
            self.traffic.sent_datagrams += 1;
            self.traffic.sent_bytes += sent as u64;
        }
        Ok(sent)
    }
    fn receive(
        &mut self,
        buffer: &mut [u8; enet::MTU_MAX],
    ) -> Result<Option<(SocketAddr, enet::PacketReceived)>, Self::Error> {
        let received = enet::Socket::receive(&mut self.socket, buffer)?;
        if let Some((_, enet::PacketReceived::Complete(length))) = &received {
            self.traffic.received_datagrams += 1;
            self.traffic.received_bytes += *length as u64;
        }
        Ok(received)
    }
}

struct Slot {
    token: [u8; 16],
    enet: Option<enet::PeerID>,
    /// Deliberate leave or host removal: the identity can never return.
    retired: bool,
    bucket: Bucket,
}
enum Role {
    Host {
        slots: BTreeMap<PeerId, Slot>,
        by_enet: HashMap<enet::PeerID, PeerId>,
        pending: HashMap<enet::PeerID, Instant>,
        next: u32,
        accepting: bool,
    },
    Joiner {
        host: Option<enet::PeerID>,
        ticket: Option<ReconnectTicket>,
        requested: Option<ReconnectTicket>,
        admitted: bool,
        started: Instant,
    },
}

pub struct EnetTransport {
    enet: enet::Host<MeteredSocket>,
    limits: Limits,
    role: Role,
    events: VecDeque<PeerEvent>,
    /// Joiner: host data that overtook the welcome on another channel; it
    /// is delivered right after `Connected` (ENet orders each channel, not
    /// across channels, so a reordering link can deliver it first).
    early: VecDeque<PeerEvent>,
    local_addr: SocketAddr,
    closed: bool,
}
impl fmt::Debug for EnetTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EnetTransport")
            .field("local_addr", &self.local_addr)
            .field("local_peer", &self.local_peer())
            .finish_non_exhaustive()
    }
}

fn failed(context: &str, error: impl fmt::Display) -> TransportError {
    TransportError::Failed(format!("{context}: {error}"))
}
fn new_token() -> Result<[u8; 16], TransportError> {
    let mut token = [0; 16];
    getrandom::fill(&mut token).map_err(|e| failed("no secure random source", e))?;
    Ok(token)
}
fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

impl EnetTransport {
    fn open(
        socket: UdpSocket,
        peers: usize,
        limits: Limits,
        role: Role,
    ) -> Result<Self, TransportError> {
        let local_addr = socket
            .local_addr()
            .map_err(|e| failed("cannot read the local UDP address", e))?;
        let enet = enet::Host::new(
            MeteredSocket {
                socket,
                traffic: Traffic::default(),
            },
            enet::HostSettings {
                peer_limit: peers,
                channel_limit: CHANNELS,
                ..Default::default()
            },
        )
        .map_err(|e| failed("cannot start the ENet host", format!("{e:?}")))?;
        Ok(Self {
            enet,
            limits,
            role,
            events: VecDeque::new(),
            early: VecDeque::new(),
            local_addr,
            closed: false,
        })
    }
    /// Host on `bind` (for example 0.0.0.0:DEFAULT_PORT) for direct/LAN play.
    pub fn host(bind: SocketAddr, limits: Limits) -> Result<Self, TransportError> {
        let socket =
            UdpSocket::bind(bind).map_err(|e| failed(&format!("cannot host on UDP {bind}"), e))?;
        Self::host_on(socket, limits)
    }
    /// Host on an already bound socket, such as one registered with Noray.
    pub fn host_on(socket: UdpSocket, limits: Limits) -> Result<Self, TransportError> {
        if limits.max_joiners == 0 || limits.max_joiners > MAX_JOINERS {
            return Err(TransportError::Failed(
                "a session holds 2 to 8 players".into(),
            ));
        }
        // Extra slots let the host refuse surplus or stale connections politely.
        let peers = limits.max_joiners * 2 + 2;
        Self::open(
            socket,
            peers,
            limits,
            Role::Host {
                slots: BTreeMap::new(),
                by_enet: HashMap::new(),
                pending: HashMap::new(),
                next: 2,
                accepting: true,
            },
        )
    }
    /// Join a host directly (LAN address, port-forwarded address).
    pub fn connect(host: SocketAddr, limits: Limits) -> Result<Self, TransportError> {
        let socket = UdpSocket::bind(unspecified(host))
            .map_err(|e| failed("cannot open a UDP socket", e))?;
        Self::connect_on(socket, host, None, limits)
    }
    /// Reclaim an interrupted identity while the original host remains active.
    #[cfg(test)]
    pub fn reconnect(
        host: SocketAddr,
        ticket: ReconnectTicket,
        limits: Limits,
    ) -> Result<Self, TransportError> {
        let socket = UdpSocket::bind(unspecified(host))
            .map_err(|e| failed("cannot open a UDP socket", e))?;
        Self::connect_on(socket, host, Some(ticket), limits)
    }
    /// Join from an already bound socket, such as one registered with Noray.
    pub fn connect_on(
        socket: UdpSocket,
        host: SocketAddr,
        ticket: Option<ReconnectTicket>,
        limits: Limits,
    ) -> Result<Self, TransportError> {
        let mut transport = Self::open(
            socket,
            1,
            limits,
            Role::Joiner {
                host: None,
                ticket: None,
                requested: ticket,
                admitted: false,
                started: Instant::now(),
            },
        )?;
        let peer = transport
            .enet
            .connect(host, CHANNELS, u32::from(PROTOCOL_VERSION))
            .map_err(|_| TransportError::Failed("no free connection slot".into()))?;
        peer.set_timeout(
            32,
            millis(limits.peer_timeout_min),
            millis(limits.peer_timeout_max),
        );
        let id = peer.id();
        if let Role::Joiner { host, .. } = &mut transport.role {
            *host = Some(id);
        }
        transport.enet.flush();
        Ok(transport)
    }
    #[cfg(test)]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }
    /// Everything this endpoint's socket has sent and received so far.
    pub fn traffic(&self) -> Traffic {
        self.enet.socket().traffic
    }
    /// Return events a caller drained while waiting for admission.
    pub(super) fn requeue(&mut self, events: Vec<PeerEvent>) {
        for event in events.into_iter().rev() {
            self.events.push_front(event);
        }
    }
    /// Admitted joiner's private ticket for a later reconnection.
    #[cfg(test)]
    pub fn ticket(&self) -> Option<ReconnectTicket> {
        match &self.role {
            Role::Joiner {
                ticket,
                admitted: true,
                ..
            } => ticket.clone(),
            _ => None,
        }
    }
    /// Send a few raw datagrams to open this socket's NAT mapping toward a
    /// peer or relay port introduced by Noray. ENet ignores them on receipt.
    pub fn punch(&mut self, to: SocketAddr) -> Result<(), TransportError> {
        for _ in 0..3 {
            self.enet
                .socket_mut()
                .socket
                .send_to(PUNCH, to)
                .map_err(|e| failed(&format!("cannot reach {to}"), e))?;
        }
        Ok(())
    }
    fn host_event(&mut self, event: enet::EventNoRef, now: Instant) {
        let Self {
            enet,
            limits,
            role,
            events,
            ..
        } = self;
        let limits = *limits;
        let Role::Host {
            slots,
            by_enet,
            pending,
            next,
            accepting,
        } = role
        else {
            return;
        };
        match event {
            enet::EventNoRef::Connect { peer, data } => {
                if data != u32::from(PROTOCOL_VERSION) {
                    reject(enet, pending, peer, Rejection::Version);
                } else if !*accepting {
                    reject(enet, pending, peer, Rejection::Closed);
                } else {
                    pending.insert(peer, now);
                    if let Some(p) = enet.get_peer_mut(peer) {
                        p.set_timeout(
                            32,
                            millis(limits.peer_timeout_min),
                            millis(limits.peer_timeout_max),
                        );
                    }
                }
            }
            enet::EventNoRef::Disconnect { peer, data } => {
                pending.remove(&peer);
                if let Some(id) = by_enet.remove(&peer) {
                    let slot = slots.get_mut(&id).expect("admitted slot");
                    slot.enet = None;
                    let reason = if data == LEAVE {
                        slot.retired = true;
                        DisconnectReason::Closed
                    } else {
                        DisconnectReason::TimedOut
                    };
                    events.push_back(PeerEvent::Disconnected { peer: id, reason });
                }
            }
            enet::EventNoRef::Receive {
                peer,
                channel_id,
                packet,
            } => {
                let bytes = packet.data();
                if let Some(id) = by_enet.get(&peer).copied() {
                    let slot = slots.get_mut(&id).expect("admitted slot");
                    let violation = if bytes.len() > MAX_FRAME_BYTES {
                        Some(Rejection::TooLarge)
                    } else if !slot.bucket.take(&limits, now, bytes.len()) {
                        Some(Rejection::Rate)
                    } else if channel_id == CONTROL {
                        Some(Rejection::Handshake)
                    } else {
                        None
                    };
                    if let Some(why) = violation {
                        slot.enet = None;
                        slot.retired = true;
                        by_enet.remove(&peer);
                        events.push_back(PeerEvent::Disconnected {
                            peer: id,
                            reason: DisconnectReason::Refused(why.text().into()),
                        });
                        reject(enet, pending, peer, why);
                        return;
                    }
                    events.push_back(PeerEvent::Message {
                        peer: id,
                        channel: if channel_id == UNRELIABLE {
                            Channel::Unreliable
                        } else {
                            Channel::Reliable
                        },
                        bytes: bytes.to_vec(),
                    });
                    return;
                }
                if !pending.contains_key(&peer) {
                    return;
                }
                if channel_id != CONTROL {
                    reject(enet, pending, peer, Rejection::Handshake);
                    return;
                }
                let admission = match parse_hello(bytes) {
                    Err(why) => Err(why),
                    Ok(None) => {
                        let active = slots.values().filter(|s| s.enet.is_some()).count();
                        if active >= limits.max_joiners || slots.len() >= u32::MAX as usize - 2 {
                            Err(Rejection::Full)
                        } else {
                            match new_token() {
                                Ok(token) => {
                                    let id = PeerId(*next);
                                    *next += 1;
                                    slots.insert(
                                        id,
                                        Slot {
                                            token,
                                            enet: None,
                                            retired: false,
                                            bucket: Bucket::full(&limits, now),
                                        },
                                    );
                                    Ok((id, false))
                                }
                                Err(_) => Err(Rejection::Closed),
                            }
                        }
                    }
                    Ok(Some(ticket)) => match slots.get(&ticket.peer) {
                        Some(slot)
                            if !slot.retired
                                && slot.enet.is_none()
                                && slot.token == ticket.token =>
                        {
                            Ok((ticket.peer, true))
                        }
                        _ => Err(Rejection::Token),
                    },
                };
                match admission {
                    Err(why) => reject(enet, pending, peer, why),
                    Ok((id, reconnect)) => {
                        pending.remove(&peer);
                        let slot = slots.get_mut(&id).expect("admitted slot");
                        slot.enet = Some(peer);
                        slot.bucket = Bucket::full(&limits, now);
                        by_enet.insert(peer, id);
                        let message = welcome(id, &slot.token, reconnect);
                        if let Some(p) = enet.get_peer_mut(peer) {
                            let _ = p.send(CONTROL, &enet::Packet::reliable(message.as_slice()));
                        }
                        events.push_back(PeerEvent::Connected {
                            peer: id,
                            reconnect,
                        });
                    }
                }
            }
        }
    }
    fn joiner_event(&mut self, event: enet::EventNoRef) {
        let Self {
            enet,
            role,
            events,
            early,
            closed,
            ..
        } = self;
        let Role::Joiner {
            host,
            ticket,
            requested,
            admitted,
            ..
        } = role
        else {
            return;
        };
        match event {
            enet::EventNoRef::Connect { peer, .. } => {
                if Some(peer) == *host {
                    let message = hello(requested.as_ref());
                    if let Some(p) = enet.get_peer_mut(peer) {
                        let _ = p.send(CONTROL, &enet::Packet::reliable(message.as_slice()));
                    }
                }
            }
            enet::EventNoRef::Disconnect { peer, data } => {
                if Some(peer) != *host {
                    return;
                }
                *host = None;
                let reason = match (Rejection::from_code(data), data) {
                    (Some(why), _) => DisconnectReason::Refused(why.text().into()),
                    (None, HOST_CLOSED) => DisconnectReason::Closed,
                    (None, KICKED) => {
                        DisconnectReason::Refused("the host removed you from the session".into())
                    }
                    _ if !*admitted => DisconnectReason::Refused("the host did not answer".into()),
                    _ => DisconnectReason::TimedOut,
                };
                *admitted = false;
                *closed = true;
                events.push_back(PeerEvent::Disconnected {
                    peer: HOST_PEER,
                    reason,
                });
            }
            enet::EventNoRef::Receive {
                peer,
                channel_id,
                packet,
            } => {
                if Some(peer) != *host {
                    return;
                }
                let bytes = packet.data();
                if channel_id == CONTROL {
                    if !*admitted && let Some((issued, reconnect)) = parse_welcome(bytes) {
                        *ticket = Some(issued);
                        *admitted = true;
                        events.push_back(PeerEvent::Connected {
                            peer: HOST_PEER,
                            reconnect,
                        });
                        events.extend(early.drain(..));
                    }
                    return;
                }
                if bytes.len() > MAX_FRAME_BYTES {
                    return;
                }
                let message = PeerEvent::Message {
                    peer: HOST_PEER,
                    channel: if channel_id == UNRELIABLE {
                        Channel::Unreliable
                    } else {
                        Channel::Reliable
                    },
                    bytes: bytes.to_vec(),
                };
                if *admitted {
                    events.push_back(message);
                } else if early.len() < MAX_EARLY_MESSAGES {
                    early.push_back(message);
                }
            }
        }
    }
    fn expire(&mut self, now: Instant) {
        let Self {
            enet,
            limits,
            role,
            events,
            closed,
            ..
        } = self;
        let handshake = limits.handshake;
        let connect = limits.connect;
        match role {
            Role::Host { pending, .. } => {
                let expired: Vec<_> = pending
                    .iter()
                    .filter(|(_, since)| now.saturating_duration_since(**since) > handshake)
                    .map(|(peer, _)| *peer)
                    .collect();
                for peer in expired {
                    reject(enet, pending, peer, Rejection::Handshake);
                }
            }
            Role::Joiner {
                host,
                admitted,
                started,
                ..
            } => {
                if !*admitted
                    && !*closed
                    && now.saturating_duration_since(*started) > connect
                    && let Some(peer) = host.take()
                {
                    if let Some(p) = enet.get_peer_mut(peer) {
                        p.reset();
                    }
                    *closed = true;
                    events.push_back(PeerEvent::Disconnected {
                        peer: HOST_PEER,
                        reason: DisconnectReason::Refused(format!(
                            "no answer from the host within {} seconds",
                            connect.as_secs()
                        )),
                    });
                }
            }
        }
    }
}
fn reject(
    enet: &mut enet::Host<MeteredSocket>,
    pending: &mut HashMap<enet::PeerID, Instant>,
    peer: enet::PeerID,
    why: Rejection,
) {
    if let Some(p) = enet.get_peer_mut(peer) {
        p.disconnect_later(REJECT + why as u32);
    }
    pending.remove(&peer);
}
/// Where to join: `enet://IP:PORT`, or `noray://SERVER[:PORT]/OID[?relay]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinAddress {
    Direct(SocketAddr),
    Noray {
        config: super::noray::NorayConfig,
        oid: String,
        relay: bool,
    },
}
impl JoinAddress {
    pub fn parse(address: &str) -> Result<Self, TransportError> {
        let invalid = || {
            TransportError::Failed(format!(
                "\"{address}\" is not a join address; use enet://IP:PORT or noray://SERVER/ID"
            ))
        };
        if let Some(rest) = address.strip_prefix("enet://") {
            return rest.parse().map(Self::Direct).map_err(|_| invalid());
        }
        let rest = address.strip_prefix("noray://").ok_or_else(invalid)?;
        let (rest, relay) = match rest.strip_suffix("?relay") {
            Some(rest) => (rest, true),
            None => (rest, false),
        };
        let (server, oid) = rest.rsplit_once('/').ok_or_else(invalid)?;
        let (server, port) = match server.rsplit_once(':') {
            Some((name, port)) if !name.contains(':') => {
                (name, port.parse::<u16>().map_err(|_| invalid())?)
            }
            _ => (server, super::noray::DEFAULT_TCP_PORT),
        };
        if server.is_empty() || oid.is_empty() {
            return Err(invalid());
        }
        let mut config = super::noray::NorayConfig::new(server);
        config.tcp_port = port;
        Ok(Self::Noray {
            config,
            oid: oid.to_owned(),
            relay,
        })
    }
}
fn joiner_limits(deadline: Duration) -> Limits {
    Limits {
        connect: deadline,
        ..Limits::default()
    }
}
/// Host a session of up to `max_peers` players (host included) on `bind`.
pub fn host(bind: SocketAddr, max_peers: usize) -> Result<EnetTransport, TransportError> {
    EnetTransport::host(
        bind,
        Limits {
            max_joiners: max_peers.saturating_sub(1),
            ..Limits::default()
        },
    )
}
/// Join by address string. Returns at once for a direct address; admission is
/// reported by `poll`. A Noray address waits (within `deadline`) for the
/// service introduction, and falls back from punch-through to the relay.
pub fn connect(address: &str, deadline: Duration) -> Result<EnetTransport, TransportError> {
    match JoinAddress::parse(address)? {
        JoinAddress::Direct(host) => EnetTransport::connect(host, joiner_limits(deadline)),
        JoinAddress::Noray { config, oid, relay } => {
            super::noray::connect(config, &oid, relay, None, deadline)
        }
    }
}
fn unspecified(host: SocketAddr) -> SocketAddr {
    match host {
        SocketAddr::V4(_) => SocketAddr::from(([0, 0, 0, 0], 0)),
        SocketAddr::V6(_) => SocketAddr::from(([0u16; 8], 0)),
    }
}
fn check_size(bytes: &[u8]) -> Result<(), TransportError> {
    if bytes.len() > MAX_FRAME_BYTES {
        return Err(TransportError::MessageTooLarge { bytes: bytes.len() });
    }
    Ok(())
}

impl SessionTransport for EnetTransport {
    fn round_trip_time(&self, peer: PeerId) -> Option<Duration> {
        if self.closed {
            return None;
        }
        let id = match &self.role {
            Role::Host { slots, .. } => slots.get(&peer)?.enet?,
            Role::Joiner {
                host,
                admitted: true,
                ..
            } if peer == HOST_PEER => (*host)?,
            _ => return None,
        };
        self.enet.get_peer(id).map(|peer| peer.round_trip_time())
    }
    fn local_peer(&self) -> Option<PeerId> {
        match &self.role {
            Role::Host { .. } => Some(HOST_PEER),
            Role::Joiner {
                ticket,
                admitted: true,
                ..
            } => ticket.as_ref().map(|t| t.peer),
            Role::Joiner { .. } => None,
        }
    }
    fn send(
        &mut self,
        to: Option<PeerId>,
        channel: Channel,
        bytes: &[u8],
    ) -> Result<(), TransportError> {
        check_size(bytes)?;
        if self.closed {
            return Err(TransportError::Closed);
        }
        let (channel_id, packet) = match channel {
            Channel::Reliable => (RELIABLE, enet::Packet::reliable(bytes)),
            Channel::Unreliable => (UNRELIABLE, enet::Packet::unreliable(bytes)),
        };
        let targets: Vec<enet::PeerID> = match &self.role {
            Role::Host { slots, .. } => match to {
                None => slots.values().filter_map(|s| s.enet).collect(),
                Some(peer) => vec![
                    slots
                        .get(&peer)
                        .and_then(|s| s.enet)
                        .ok_or(TransportError::UnknownPeer(peer))?,
                ],
            },
            Role::Joiner { host, admitted, .. } => {
                if to.is_some_and(|peer| peer != HOST_PEER) {
                    return Err(TransportError::UnknownPeer(to.unwrap_or(HOST_PEER)));
                }
                match (host, admitted) {
                    (Some(host), true) => vec![*host],
                    _ => return Err(TransportError::NotConnected),
                }
            }
        };
        for target in targets {
            self.enet
                .peer_mut(target)
                .send(channel_id, &packet)
                .map_err(|e| failed("cannot queue a network message", format!("{e:?}")))?;
        }
        self.enet.flush();
        Ok(())
    }
    fn poll(&mut self, out: &mut Vec<PeerEvent>) -> Result<(), TransportError> {
        for _ in 0..MAX_EVENTS_PER_POLL {
            let event = match self.enet.service() {
                Ok(Some(event)) => event.no_ref(),
                Ok(None) => break,
                // Datagram errors (for example ICMP unreachable) are transient
                // for UDP; ENet's own timeout reports a lost peer.
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => continue,
                Err(error) => return Err(failed("network receive failed", error)),
            };
            let now = Instant::now();
            if matches!(self.role, Role::Host { .. }) {
                self.host_event(event, now);
            } else {
                self.joiner_event(event);
            }
        }
        self.expire(Instant::now());
        self.enet.flush();
        out.extend(self.events.drain(..));
        Ok(())
    }
    fn disconnect(&mut self, peer: Option<PeerId>) {
        match &mut self.role {
            Role::Host {
                slots,
                by_enet,
                accepting,
                ..
            } => {
                let all = peer.is_none();
                if all {
                    *accepting = false;
                    self.closed = true;
                }
                for (id, slot) in slots.iter_mut() {
                    if !(all || peer == Some(*id)) {
                        continue;
                    }
                    slot.retired = true;
                    if let Some(enet_peer) = slot.enet.take() {
                        by_enet.remove(&enet_peer);
                        self.enet.peer_mut(enet_peer).disconnect_later(if all {
                            HOST_CLOSED
                        } else {
                            KICKED
                        });
                        if !all {
                            self.events.push_back(PeerEvent::Disconnected {
                                peer: *id,
                                reason: DisconnectReason::Local,
                            });
                        }
                    }
                }
            }
            Role::Joiner { host, admitted, .. } => {
                if peer.is_some_and(|p| p != HOST_PEER) {
                    return;
                }
                if let Some(enet_peer) = host.take() {
                    // A deliberate leave retires the identity at the host.
                    self.enet.peer_mut(enet_peer).disconnect_later(LEAVE);
                }
                *admitted = false;
                self.closed = true;
            }
        }
        self.enet.flush();
    }
}

#[cfg(test)]
mod tests;
