//! Multiplayer lobby: roster, team slots, readiness, chat and the host's
//! Setup, then the hand-off to the lockstep [`crate::network_session`] match.
//!
//! The host is authoritative. Joiners introduce themselves, are seated in the
//! first open team (or watch when none is open), receive the roster and the
//! Setup payload, may switch team slots and confirm readiness for one roster
//! revision. Any roster or Setup change clears every readiness. When
//! the host starts, every peer — host included — prepares the same start from
//! the same payload and the lockstep offer/ready/start barrier follows.
mod entered;
mod guest;
mod host;
mod rooms;
mod series;
mod session;
mod setup;
mod terrain;

pub use series::NetworkSeries;
pub use session::{NetworkSessionDriver, Reprepare, SessionEvent, describe_end};
pub use setup::NetworkSetup;
pub use terrain::USER_TERRAIN_PATH;

use crate::network_session::{NetworkError, OfferParameters, PreparedNetworkMatch};
use crate::network_transport::{Channel, HOST_PEER, PeerEvent, SessionTransport, TransportError};
use w2_net::lobby::{
    LobbyMessage, MAX_CHAT_BYTES, MAX_CHUNK_BYTES, MAX_NAME_BYTES, MAX_TEAMS_PER_PLAYER, Member,
    Refusal, RoomPolicy, Roster, Slot, SlotOwner, password_proof,
};
use w2_net::{Controller, MAX_PEERS, PeerId, SessionId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LobbyEvent {
    Joined(PeerId),
    Left(PeerId),
    Chat {
        from: PeerId,
        text: String,
    },
    RosterChanged,
    /// The joiner holds the host's complete, verified Setup.
    SetupReceived,
    Refused(Refusal),
    /// The host froze the roster; prepare the match.
    Starting,
    /// The game is password protected: supply one with `set_password`.
    PasswordNeeded,
    /// A joiner changed the teams it enters; the host re-enters them.
    TeamsOffered(PeerId),
    /// The games hosted in this room changed.
    RoomGamesChanged,
    Disconnected(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LobbyError {
    Transport(TransportError),
    /// A user action that is not available now, with a readable reason.
    Unavailable(String),
    Protocol(String),
}

impl std::fmt::Display for LobbyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(error) => error.fmt(f),
            Self::Unavailable(reason) => f.write_str(reason),
            Self::Protocol(detail) => write!(f, "network protocol error: {detail}"),
        }
    }
}

impl From<TransportError> for LobbyError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}

impl From<w2_net::Error> for LobbyError {
    fn from(error: w2_net::Error) -> Self {
        Self::Protocol(error.to_string())
    }
}

fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    let name = name.trim();
    let mut bounded = String::new();
    for character in name.chars() {
        if bounded.len() + character.len_utf8() > MAX_NAME_BYTES {
            break;
        }
        bounded.push(character);
    }
    (!bounded.is_empty()).then_some(bounded)
}

fn clean_chat(text: &str) -> Option<String> {
    let mut bounded = String::new();
    for character in text.chars().filter(|character| !character.is_control()) {
        if bounded.len() + character.len_utf8() > MAX_CHAT_BYTES {
            break;
        }
        bounded.push(character);
    }
    (!bounded.trim().is_empty()).then_some(bounded)
}

/// A fresh per-connection salt from the standard library's randomly keyed
/// hasher; it only binds a password proof to one connection.
fn fresh_salt() -> [u8; 16] {
    use std::hash::{BuildHasher, Hasher};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut salt = [0; 16];
    for (index, chunk) in salt.chunks_mut(8).enumerate() {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(nanos);
        hasher.write_usize(index);
        chunk.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    salt
}

fn send(
    transport: &mut dyn SessionTransport,
    to: Option<PeerId>,
    message: &LobbyMessage,
) -> Result<(), LobbyError> {
    transport.send(to, Channel::Reliable, &message.encode()?)?;
    Ok(())
}

/// What a frozen lobby hands to the match: identical on every peer.
#[derive(Clone, Debug)]
pub struct LobbyStart {
    pub session: SessionId,
    pub revision: u32,
    pub setup: NetworkSetup,
    /// The lockstep peers: the host and every member playing a team.
    pub peers: Vec<PeerId>,
    pub slots: Vec<Slot>,
    /// Lobby display names, so in-match `/msg` and F-keys name machines.
    pub names: Vec<(PeerId, String)>,
    /// Members without a team, who watch the match.
    pub spectators: Vec<PeerId>,
    /// The frozen Victories Required target; the offer repeats it (#33).
    pub victories: u8,
    /// This round continues the host's series in progress.
    pub continues_series: bool,
}

/// Split members into lockstep peers (the host and team players) and
/// spectators, in member order.
fn split_members(members: &[Member], slots: &[Slot]) -> (Vec<PeerId>, Vec<PeerId>) {
    members.iter().map(|member| member.peer).partition(|peer| {
        *peer == HOST_PEER
            || slots
                .iter()
                .any(|slot| slot.owner == SlotOwner::Peer(*peer))
    })
}

impl LobbyStart {
    /// The lockstep offer for this roster from the host's prepared match.
    pub fn offer(
        &self,
        prepared: &PreparedNetworkMatch,
        input_delay: u8,
    ) -> Result<w2_net::SessionConfig, NetworkError> {
        let skills = &prepared.identity().cpu_skills;
        if skills.len() != self.slots.len() {
            return Err(NetworkError::Configuration(
                "The lobby's team slots differ from the prepared Setup.".into(),
            ));
        }
        let teams = self
            .slots
            .iter()
            .zip(skills)
            .map(|(slot, skill)| match (slot.owner, skill) {
                (SlotOwner::Peer(peer), None) => Ok(Controller::Human(peer)),
                (SlotOwner::Cpu, Some(skill)) => Ok(Controller::Cpu { skill: *skill }),
                _ => Err(NetworkError::Configuration(
                    "Every human team needs a player before the match can start.".into(),
                )),
            })
            .collect::<Result<Vec<_>, _>>()?;
        prepared.offer(OfferParameters {
            session: self.session,
            host: HOST_PEER,
            revision: u64::from(self.revision),
            peers: self.peers.clone(),
            teams,
            input_delay,
            victories: self.victories,
        })
    }
}

/// The hosting player's lobby.
pub struct LobbyHost<T: SessionTransport> {
    transport: T,
    rules: u32,
    members: Vec<Member>,
    /// Joiners connected but not yet introduced, with their salt.
    pending: Vec<(PeerId, [u8; 16])>,
    slots: Vec<Slot>,
    setup: Option<(NetworkSetup, Vec<u8>, [u8; 32])>,
    revision: u32,
    policy: RoomPolicy,
    /// The game's password; it never leaves the host.
    password: Option<String>,
    /// The name the host gave the game, if any. Only the lobby service's
    /// listing carries it; the session protocol does not.
    game_name: Option<String>,
    /// Joiners' own offered team records.
    offers: Vec<(PeerId, Vec<Vec<u8>>)>,
    /// Per slot, the player who entered that team from their library.
    entered: Vec<Option<PeerId>>,
    /// The running match's session and frozen revision, for spectators.
    running: Option<(SessionId, u32)>,
    /// The next round continues a series in progress (#33).
    continues_series: bool,
    /// A room's games, one per announcing member.
    room_games: Vec<w2_net::lobby::RoomGame>,
    started: bool,
    /// Every chat kind, formatted for display.
    chat_box: crate::network_chat::ChatBox,
    events: Vec<LobbyEvent>,
}

/// frontend.exe 0x40efce offers Nations 1 to 49; anything else is none.
pub fn valid_nation(nation: u8) -> u8 {
    if (1..=49).contains(&nation) {
        nation
    } else {
        0
    }
}

/// A joining player's view of the host's lobby.
pub struct LobbyGuest<T: SessionTransport> {
    transport: T,
    name: String,
    rules: u32,
    greeted: bool,
    /// The host's salt and whether it asked for a password.
    challenge: Option<([u8; 16], bool)>,
    /// Whether the first roster this player saw was already running.
    late: Option<bool>,
    /// The room's games, as the room host last listed them.
    room_games: Vec<w2_net::lobby::RoomGame>,
    /// This player's Nation, sent with its name.
    nation: u8,
    /// While starting: the players the host still waits for.
    waiting: Vec<PeerId>,
    password: Option<String>,
    roster: Option<Roster>,
    chunks: Vec<Option<Vec<u8>>>,
    setup: Option<NetworkSetup>,
    starting: Option<(SessionId, u32)>,
    refused: Option<Refusal>,
    chat_box: crate::network_chat::ChatBox,
    events: Vec<LobbyEvent>,
}

#[cfg(test)]
mod tests;

impl std::error::Error for LobbyError {}
