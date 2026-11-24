//! Service-independent LAN game browsing.
//!
//! The original's Local lobby listed the games on the local network with no
//! Internet service. Here a host answers small UDP queries on [`LAN_PORT`];
//! a browser sends one query to the broadcast address, or to an address the
//! player types, and lists the answers. An answer names the host's ENet
//! port, and the browser joins the address the answer came from. Answers
//! carry the same public metadata as a nohub advert: never passwords,
//! credentials or assets.
//!
//! Datagram layout (fixed, independent of the session protocol):
//! `W2LN`, layout byte 1, kind byte, little-endian `u16` session
//! `PROTOCOL_VERSION`, `u64` nonce, then for an Answer (kind 1): 16-byte game
//! id, `u16` ENet port, `u32` rules version, players, capacity, flags (1 open,
//! 2 password), name length and at most [`MAX_NAME_BYTES`] of UTF-8. A Query
//! (kind 0) ends after the nonce. A game on another protocol version is
//! still listed, as "other version".
//!
//! Every call is non-blocking; a host answers at most
//! [`MAX_QUERIES_PER_POLL`] queries per poll, and a browser keeps at most
//! [`MAX_LISTINGS`] games, each dropped [`STALE_AFTER`] after its last answer.
use std::fmt;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

/// UDP port hosts answer LAN queries on (next to ENet's 27215).
pub const LAN_PORT: u16 = 27216;
pub const MAX_NAME_BYTES: usize = 48;
pub const MAX_DATAGRAM: usize = 96;
pub const MAX_LISTINGS: usize = 64;
pub const MAX_QUERIES_PER_POLL: usize = 32;
/// Answers read per browser poll.
pub const MAX_ANSWERS_PER_POLL: usize = 128;
/// A game not heard from within this window is removed.
pub const STALE_AFTER: Duration = Duration::from_secs(6);
/// How often an open Lan page asks again.
pub const REFRESH_EVERY: Duration = Duration::from_secs(2);

const MAGIC: &[u8; 4] = b"W2LN";
const LAYOUT: u8 = 1;
const QUERY: u8 = 0;
const ANSWER: u8 = 1;
const HEADER: usize = 4 + 1 + 1 + 2 + 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanError {
    /// The socket could not be opened (address in use, no such interface).
    Unavailable(String),
}

impl fmt::Display for LanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(detail) => write!(f, "LAN browsing is unavailable: {detail}"),
        }
    }
}

/// What a host answers: the public facts of its game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanAdvert {
    pub name: String,
    /// The ENet port joiners connect to.
    pub port: u16,
    pub rules: u32,
    pub players: u8,
    pub capacity: u8,
    pub open: bool,
    pub protected: bool,
}

/// One game found on the local network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanListing {
    pub game: [u8; 16],
    /// The answering host's address and ENet port.
    pub address: SocketAddr,
    pub protocol: u16,
    pub advert: LanAdvert,
    pub seen: Instant,
}

impl LanListing {
    /// The address [`crate::network_transport::enet::connect`] accepts.
    pub fn join_address(&self) -> String {
        format!("enet://{}", self.address)
    }

    pub fn compatible(&self, protocol: u16, rules: u32) -> bool {
        self.advert.open && self.protocol == protocol && self.advert.rules == rules
    }
}

/// Fresh random bytes from the standard library's randomly keyed hasher;
/// they only tell games, queries, and per-connection salts apart.
pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    use std::hash::{BuildHasher, Hasher};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut bytes = [0; N];
    for (index, chunk) in bytes.chunks_mut(8).enumerate() {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(nanos);
        hasher.write_usize(index);
        let value = hasher.finish().to_le_bytes();
        chunk.copy_from_slice(&value[..chunk.len()]);
    }
    bytes
}

fn header(kind: u8, protocol: u16, nonce: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(MAX_DATAGRAM);
    out.extend_from_slice(MAGIC);
    out.push(LAYOUT);
    out.push(kind);
    out.extend_from_slice(&protocol.to_le_bytes());
    out.extend_from_slice(&nonce.to_le_bytes());
    out
}

/// A parsed datagram: kind, protocol, nonce and the rest.
fn parse_header(bytes: &[u8]) -> Option<(u8, u16, u64, &[u8])> {
    if bytes.len() < HEADER || &bytes[..4] != MAGIC || bytes[4] != LAYOUT {
        return None;
    }
    let protocol = u16::from_le_bytes([bytes[6], bytes[7]]);
    let nonce = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    Some((bytes[5], protocol, nonce, &bytes[HEADER..]))
}

/// Encode a query; exposed for tests that act as a raw peer.
pub fn encode_query(protocol: u16, nonce: u64) -> Vec<u8> {
    header(QUERY, protocol, nonce)
}

/// Encode an answer; the name is cut at a character boundary.
pub fn encode_answer(protocol: u16, nonce: u64, game: [u8; 16], advert: &LanAdvert) -> Vec<u8> {
    let mut out = header(ANSWER, protocol, nonce);
    out.extend_from_slice(&game);
    out.extend_from_slice(&advert.port.to_le_bytes());
    out.extend_from_slice(&advert.rules.to_le_bytes());
    out.push(advert.players);
    out.push(advert.capacity);
    out.push(u8::from(advert.open) | (u8::from(advert.protected) << 1));
    let mut name: String = advert
        .name
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    while name.len() > MAX_NAME_BYTES {
        name.pop();
    }
    out.push(name.len() as u8);
    out.extend_from_slice(name.as_bytes());
    out
}

/// Decode an answer body: game id, protocol, nonce and advert.
fn decode_answer(bytes: &[u8]) -> Option<([u8; 16], u16, u64, LanAdvert)> {
    let (kind, protocol, nonce, body) = parse_header(bytes)?;
    if kind != ANSWER || body.len() < 16 + 2 + 4 + 4 {
        return None;
    }
    let game: [u8; 16] = body[..16].try_into().ok()?;
    let port = u16::from_le_bytes([body[16], body[17]]);
    let rules = u32::from_le_bytes(body[18..22].try_into().ok()?);
    let (players, capacity, flags, length) = (body[22], body[23], body[24], body[25]);
    let name = body.get(26..)?;
    if flags > 3 || usize::from(length) != name.len() || name.len() > MAX_NAME_BYTES || port == 0 {
        return None;
    }
    let name = std::str::from_utf8(name).ok()?;
    let name = if name.trim().is_empty() {
        "Worms 2 game".to_owned()
    } else {
        name.to_owned()
    };
    Some((
        game,
        protocol,
        nonce,
        LanAdvert {
            name,
            port,
            rules,
            players,
            capacity,
            open: flags & 1 != 0,
            protected: flags & 2 != 0,
        },
    ))
}

fn unavailable(address: impl fmt::Display, error: std::io::Error) -> LanError {
    LanError::Unavailable(format!("{address}: {error}"))
}

/// A host's answering socket.
pub struct LanBeacon {
    socket: UdpSocket,
    game: [u8; 16],
}

impl LanBeacon {
    /// Listen on `address` (normally `0.0.0.0:LAN_PORT`).
    pub fn bind(address: SocketAddr) -> Result<Self, LanError> {
        let socket = UdpSocket::bind(address).map_err(|error| unavailable(address, error))?;
        socket
            .set_nonblocking(true)
            .map_err(|error| unavailable(address, error))?;
        Ok(Self {
            socket,
            game: random_bytes(),
        })
    }

    #[cfg(test)]
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.socket.local_addr().ok()
    }

    /// Answer waiting queries with `advert`; returns how many were answered.
    /// Malformed datagrams and failed replies are dropped.
    pub fn poll(&mut self, protocol: u16, advert: &LanAdvert) -> usize {
        let mut answered = 0;
        let mut buffer = [0; MAX_DATAGRAM];
        for _ in 0..MAX_QUERIES_PER_POLL {
            let (length, from) = match self.socket.recv_from(&mut buffer) {
                Ok(received) => received,
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                // e.g. an ICMP port-unreachable from an earlier reply.
                Err(_) => continue,
            };
            if let Some((QUERY, _, nonce, _)) = parse_header(&buffer[..length]) {
                let answer = encode_answer(protocol, nonce, self.game, advert);
                if self.socket.send_to(&answer, from).is_ok() {
                    answered += 1;
                }
            }
        }
        answered
    }
}

/// A browser's query socket and the games it has heard from.
pub struct LanBrowser {
    socket: UdpSocket,
    protocol: u16,
    nonce: u64,
    listings: Vec<LanListing>,
    queried: Option<Instant>,
}

impl LanBrowser {
    /// Open a query socket on `interface` (`0.0.0.0` for every interface).
    pub fn bind(interface: IpAddr, protocol: u16) -> Result<Self, LanError> {
        let address = SocketAddr::new(interface, 0);
        let socket = UdpSocket::bind(address).map_err(|error| unavailable(interface, error))?;
        socket
            .set_nonblocking(true)
            .and_then(|()| socket.set_broadcast(true))
            .map_err(|error| unavailable(interface, error))?;
        Ok(Self {
            socket,
            protocol,
            nonce: u64::from_le_bytes(random_bytes()),
            listings: Vec::new(),
            queried: None,
        })
    }

    /// Ask every `target` again; answers to older queries are ignored. A
    /// target that cannot be reached is reported, the others still asked.
    pub fn refresh(&mut self, targets: &[SocketAddr], now: Instant) -> Result<(), LanError> {
        self.nonce = u64::from_le_bytes(random_bytes());
        self.queried = Some(now);
        let query = encode_query(self.protocol, self.nonce);
        let mut failure = None;
        for target in targets {
            if let Err(error) = self.socket.send_to(&query, target) {
                failure = Some(unavailable(target, error));
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// Whether a refresh is due.
    pub fn due(&self, now: Instant) -> bool {
        self.queried
            .is_none_or(|queried| now.duration_since(queried) >= REFRESH_EVERY)
    }

    /// Read answers and drop stale games; returns whether the list changed.
    pub fn poll(&mut self, now: Instant) -> bool {
        let mut changed = false;
        let mut buffer = [0; MAX_DATAGRAM];
        for _ in 0..MAX_ANSWERS_PER_POLL {
            let (length, from) = match self.socket.recv_from(&mut buffer) {
                Ok(received) => received,
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(_) => continue,
            };
            let Some((game, protocol, nonce, advert)) = decode_answer(&buffer[..length]) else {
                continue;
            };
            if nonce != self.nonce {
                continue;
            }
            let address = SocketAddr::new(from.ip(), advert.port);
            let listing = LanListing {
                game,
                address,
                protocol,
                advert,
                seen: now,
            };
            // One entry per game, however many copies or interfaces answer.
            match self.listings.iter().position(|known| known.game == game) {
                Some(index) => {
                    let known = &mut self.listings[index];
                    changed |= known.advert != listing.advert
                        || known.address != listing.address
                        || known.protocol != listing.protocol;
                    *known = listing;
                }
                None if self.listings.len() < MAX_LISTINGS => {
                    self.listings.push(listing);
                    changed = true;
                }
                None => {}
            }
        }
        let before = self.listings.len();
        self.listings
            .retain(|listing| now.duration_since(listing.seen) < STALE_AFTER);
        changed || self.listings.len() != before
    }

    pub fn listings(&self) -> &[LanListing] {
        &self.listings
    }
}

mod presence;
pub use presence::{LanPresence, PRESENCE_PORT, PresenceChange};

impl std::error::Error for LanError {}
