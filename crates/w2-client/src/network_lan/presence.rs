//! frontend.exe 0x44e73e's LAN page presence. Every player on the Lan
//! page announces its name; each page lists the players it hears under In
//! Lobby and logs who arrived or left.
//!
//! `W2LP`, layout byte 1, a 16-byte random presence id, a name length byte
//! and the UTF-8 name. Presence is a local-network courtesy: a player whose
//! port is busy (another client on the same machine) simply is not listed.
use super::*;
use std::net::Ipv4Addr;

/// One above the room port (game port 27215 + 2) and the beacon (27216).
pub const PRESENCE_PORT: u16 = LAN_PORT + 3;
pub const MAX_PRESENT: usize = 64;
const PRESENCE_MAGIC: &[u8; 4] = b"W2LP";
const PRESENCE_LAYOUT: u8 = 1;

/// A player heard arriving on, or gone from, the Lan page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresenceChange {
    Joined(String),
    Left(String),
}

/// The announcement of `name` by presence `id`; `None` for a name that is
/// empty, too long or holds control characters.
pub fn encode_presence(id: [u8; 16], name: &str) -> Option<Vec<u8>> {
    let name = name.trim();
    if name.is_empty() || name.len() > MAX_NAME_BYTES || name.chars().any(char::is_control) {
        return None;
    }
    let mut bytes = Vec::with_capacity(4 + 1 + 16 + 1 + name.len());
    bytes.extend_from_slice(PRESENCE_MAGIC);
    bytes.push(PRESENCE_LAYOUT);
    bytes.extend_from_slice(&id);
    bytes.push(name.len() as u8);
    bytes.extend_from_slice(name.as_bytes());
    Some(bytes)
}

fn decode_presence(bytes: &[u8]) -> Option<([u8; 16], String)> {
    let rest = bytes.strip_prefix(PRESENCE_MAGIC)?;
    let (&layout, rest) = rest.split_first()?;
    if layout != PRESENCE_LAYOUT || rest.len() < 17 {
        return None;
    }
    let id: [u8; 16] = rest[..16].try_into().ok()?;
    let length = usize::from(rest[16]);
    let name = std::str::from_utf8(rest.get(17..)?).ok()?;
    if name.len() != length {
        return None;
    }
    encode_presence(id, name)
        .is_some()
        .then(|| (id, name.to_owned()))
}

pub struct LanPresence {
    socket: UdpSocket,
    id: [u8; 16],
    present: Vec<([u8; 16], String, Instant)>,
    announced: Option<Instant>,
}

impl LanPresence {
    /// Listen for announcements at `address` (normally every interface on
    /// [`PRESENCE_PORT`]).
    pub fn bind(address: SocketAddr) -> Result<Self, LanError> {
        let socket = UdpSocket::bind(address).map_err(|error| unavailable(address, error))?;
        socket
            .set_nonblocking(true)
            .and_then(|()| socket.set_broadcast(true))
            .map_err(|error| unavailable(address, error))?;
        Ok(Self {
            socket,
            id: random_bytes(),
            present: Vec::new(),
            announced: None,
        })
    }

    #[cfg(test)]
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.socket.local_addr().ok()
    }

    /// The limited broadcast address on [`PRESENCE_PORT`].
    pub fn broadcast() -> SocketAddr {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), PRESENCE_PORT)
    }

    /// Whether an announcement is due.
    pub fn due(&self, now: Instant) -> bool {
        self.announced
            .is_none_or(|announced| now.duration_since(announced) >= REFRESH_EVERY)
    }

    /// Announce `name` to every target; an unnamed player stays silent.
    pub fn announce(
        &mut self,
        name: &str,
        targets: &[SocketAddr],
        now: Instant,
    ) -> Result<(), LanError> {
        self.announced = Some(now);
        let Some(bytes) = encode_presence(self.id, name) else {
            return Ok(());
        };
        let mut failure = None;
        for target in targets {
            if let Err(error) = self.socket.send_to(&bytes, target) {
                failure = Some(unavailable(target, error));
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// Read announcements and drop players not heard for [`STALE_AFTER`].
    /// A player who renames is updated, not announced again.
    pub fn poll(&mut self, now: Instant) -> Vec<PresenceChange> {
        let mut changes = Vec::new();
        let mut buffer = [0; MAX_DATAGRAM];
        for _ in 0..MAX_ANSWERS_PER_POLL {
            let length = match self.socket.recv_from(&mut buffer) {
                Ok((length, _)) => length,
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(_) => continue,
            };
            let Some((id, name)) = decode_presence(&buffer[..length]) else {
                continue;
            };
            if id == self.id {
                continue;
            }
            match self.present.iter().position(|(known, ..)| *known == id) {
                Some(index) => {
                    self.present[index].1 = name;
                    self.present[index].2 = now;
                }
                None if self.present.len() < MAX_PRESENT => {
                    changes.push(PresenceChange::Joined(name.clone()));
                    self.present.push((id, name, now));
                }
                None => {}
            }
        }
        self.present.retain(|(_, name, seen)| {
            let fresh = now.duration_since(*seen) < STALE_AFTER;
            if !fresh {
                changes.push(PresenceChange::Left(name.clone()));
            }
            fresh
        });
        changes
    }

    /// The players heard, in arrival order.
    pub fn present(&self) -> impl Iterator<Item = &str> {
        self.present.iter().map(|(_, name, _)| name.as_str())
    }
}
