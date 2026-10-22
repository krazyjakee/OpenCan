//! Pre-match lobby messages (#90): roster, team slots, readiness, chat and the
//! host's setup payload. Separate from the lockstep [`crate::Message`] codec;
//! both ride the same embedding transport. Every field is bounded on decode.
use crate::codec::Reader;
use crate::{
    DEFAULT_VICTORIES, Error, MAX_FRAME_BYTES, MAX_PEERS, MAX_TEAMS, MAX_VICTORIES, MIN_VICTORIES,
    PROTOCOL_VERSION, PeerId, SessionId,
};
use alloc::{string::String, vec::Vec};
use sha2::{Digest, Sha256};

pub const LOBBY_MAGIC: [u8; 4] = *b"W2LB";
/// Player names are short, single-line display text.
pub const MAX_NAME_BYTES: usize = 64;
pub const MAX_CHAT_BYTES: usize = 240;
/// Setup payload chunk size, leaving room for the header in one frame.
pub const MAX_CHUNK_BYTES: usize = 12 * 1024;
/// The whole setup payload (team pool, schemes, GAME and references).
pub const MAX_SETUP_BYTES: usize = 1024 * 1024;
pub const MAX_SETUP_CHUNKS: usize = MAX_SETUP_BYTES.div_ceil(MAX_CHUNK_BYTES);
/// The original allows up to five teams per player (manual p.32).
pub const MAX_TEAMS_PER_PLAYER: u8 = 5;
/// One ST1 team record (`w2_formats::team::TEAM_RECORD_BYTES`); a joiner's
/// own teams travel as these user-authored records, never assets.
pub const TEAM_RECORD_BYTES: usize = 0x19c;

/// Proof that a joiner knows the game's password, bound to the host's
/// per-connection salt. Only this digest travels; never the password, and
/// nothing about it appears in listings.
pub fn password_proof(salt: &[u8; 16], password: &str) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(b"worms2-room-password");
    digest.update(salt);
    digest.update(password.as_bytes());
    digest.finalize().into()
}

/// A join address is short printable text (`enet://…` or `noray://…`).
pub const MAX_ADDRESS_BYTES: usize = 200;

/// A game hosted inside a room (#155): what members see to join it. The
/// room host fills in `host` from the announcing connection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoomGame {
    pub host: PeerId,
    pub name: String,
    pub address: String,
    pub players: u8,
    pub capacity: u8,
    pub protected: bool,
    pub open: bool,
}

/// The host's admission policy for its game (manual pp.32-33).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoomPolicy {
    /// Open Door: listed and joinable. A new game starts closed.
    pub open: bool,
    /// Password protected; the password itself never leaves the host.
    pub protected: bool,
    /// Teams each player may play, 1 to [`MAX_TEAMS_PER_PLAYER`].
    pub teams_per_player: u8,
    /// Victories Required (#33): round wins that take the series,
    /// [`MIN_VICTORIES`] to [`MAX_VICTORIES`]. The host owns it; the offer
    /// repeats it and it stays fixed while a series is in progress.
    pub victories: u8,
}

impl Default for RoomPolicy {
    fn default() -> Self {
        Self {
            open: false,
            protected: false,
            teams_per_player: 1,
            victories: DEFAULT_VICTORIES,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlotOwner {
    /// Available for a human player to claim.
    Open,
    /// Controlled by the deterministic CPU on every peer.
    Cpu,
    Peer(PeerId),
}

/// One selected team position of the host's Setup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Slot {
    pub owner: SlotOwner,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Member {
    pub peer: PeerId,
    pub name: String,
    /// The player's Nation choice (frontend.exe `Worms2`/`Nation`, 1 to 49;
    /// 0 when none was chosen), shown as a flag beside the name (#182).
    pub nation: u8,
    /// Confirmed the current roster revision and setup; spectators may be ready.
    pub ready: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Roster {
    /// Any change to members, slots or setup increments the revision and
    /// clears every readiness.
    pub revision: u32,
    pub members: Vec<Member>,
    pub slots: Vec<Slot>,
    /// SHA-256 of the complete setup payload the host is transferring.
    pub setup: [u8; 32],
    pub setup_bytes: u32,
    pub policy: RoomPolicy,
    /// The match is running; a member joining now watches it (#143).
    pub started: bool,
    /// The next round continues the host's series in progress (#33): some
    /// team has a round win and none has reached the target. Wins are never
    /// sent; every peer credits its own completed rounds, and a peer that
    /// missed part of the series knows it cannot show the tally.
    pub continues_series: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// Different protocol or gameplay rules version.
    Incompatible,
    Full,
    /// The match has already started.
    Started,
    /// The host closed the game's door.
    Locked,
    /// The name is empty or not printable.
    Name,
    /// The host removed this player from the game.
    Dismissed,
    /// The game is password protected and no password was given.
    PasswordRequired,
    /// The given password does not match.
    WrongPassword,
}

impl core::fmt::Display for Refusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Incompatible => "the host runs a different game version",
            Self::Full => "the game is full",
            Self::Started => "the match has already started",
            Self::Locked => "the game's door is closed",
            Self::Name => "choose a different player name",
            Self::Dismissed => "the host removed you from the game",
            Self::PasswordRequired => "this game needs a password",
            Self::WrongPassword => "the password is not correct",
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LobbyMessage {
    /// Joiner introduction, answering the host's [`LobbyMessage::Challenge`];
    /// the header carries the protocol version.
    Hello {
        rules: u32,
        name: String,
        /// The joiner's Nation byte (0x439a5e sends it with the name).
        nation: u8,
        /// [`password_proof`] when the host asked for a password.
        proof: Option<[u8; 32]>,
    },
    Refuse(Refusal),
    Roster(Roster),
    SetupChunk {
        setup: [u8; 32],
        index: u16,
        total: u16,
        bytes: Vec<u8>,
    },
    Claim {
        slot: u8,
    },
    Release {
        slot: u8,
    },
    Ready {
        revision: u32,
        setup: [u8; 32],
        ready: bool,
    },
    /// Joiners send their own id; the host checks it and relays to everyone.
    Chat {
        from: PeerId,
        text: String,
    },
    /// The host froze this roster; the lockstep offer follows.
    Starting {
        session: SessionId,
        revision: u32,
    },
    Leave,
    /// Host to a new connection: its salt and whether a password is needed.
    Challenge {
        salt: [u8; 16],
        password: bool,
    },
    /// A joiner's own teams to enter, from its local library (#142); an
    /// empty list withdraws them.
    OfferTeams {
        records: Vec<Vec<u8>>,
    },
    /// A room member announces (or, with `None`, withdraws) the game it
    /// hosts in this room (#155).
    AnnounceGame(Option<RoomGame>),
    /// The room host's list of games hosted in the room.
    RoomGames(Vec<RoomGame>),
    /// Host, while starting: the players who have not yet confirmed the
    /// start (frontend.exe 0x438697's waiting-for-players list, #182).
    Waiting(Vec<PeerId>),
}

fn room_game(w: &mut Vec<u8>, game: &RoomGame) -> Result<(), Error> {
    peer(w, game.host)?;
    text(w, &game.name, MAX_NAME_BYTES)?;
    text(w, &game.address, MAX_ADDRESS_BYTES)?;
    w.push(game.players);
    w.push(game.capacity);
    w.push(u8::from(game.protected));
    w.push(u8::from(game.open));
    Ok(())
}

impl LobbyMessage {
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut w = Vec::with_capacity(64);
        w.extend_from_slice(&LOBBY_MAGIC);
        w.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
        match self {
            Self::Hello {
                rules,
                name,
                nation,
                proof,
            } => {
                w.push(1);
                w.extend_from_slice(&rules.to_le_bytes());
                text(&mut w, name, MAX_NAME_BYTES)?;
                w.push(*nation);
                match proof {
                    None => w.push(0),
                    Some(proof) => {
                        w.push(1);
                        w.extend_from_slice(proof);
                    }
                }
            }
            Self::Refuse(reason) => {
                w.push(2);
                w.push(refusal_code(*reason));
            }
            Self::Roster(roster) => {
                w.push(3);
                if roster.members.len() > MAX_PEERS
                    || roster.slots.len() > MAX_TEAMS
                    || roster.setup_bytes as usize > MAX_SETUP_BYTES
                {
                    return Err(Error::Bounds);
                }
                w.extend_from_slice(&roster.revision.to_le_bytes());
                w.push(roster.members.len() as u8);
                for member in &roster.members {
                    peer(&mut w, member.peer)?;
                    text(&mut w, &member.name, MAX_NAME_BYTES)?;
                    w.push(member.nation);
                    w.push(u8::from(member.ready));
                }
                w.push(roster.slots.len() as u8);
                for slot in &roster.slots {
                    match slot.owner {
                        SlotOwner::Open => w.push(0),
                        SlotOwner::Cpu => w.push(1),
                        SlotOwner::Peer(id) => {
                            w.push(2);
                            peer(&mut w, id)?;
                        }
                    }
                }
                w.extend_from_slice(&roster.setup);
                w.extend_from_slice(&roster.setup_bytes.to_le_bytes());
                let policy = roster.policy;
                if !(1..=MAX_TEAMS_PER_PLAYER).contains(&policy.teams_per_player)
                    || !(MIN_VICTORIES..=MAX_VICTORIES).contains(&policy.victories)
                {
                    return Err(Error::Bounds);
                }
                w.push(u8::from(policy.open));
                w.push(u8::from(policy.protected));
                w.push(policy.teams_per_player);
                w.push(policy.victories);
                w.push(u8::from(roster.started));
                w.push(u8::from(roster.continues_series));
            }
            Self::SetupChunk {
                setup,
                index,
                total,
                bytes,
            } => {
                w.push(4);
                if *total == 0
                    || usize::from(*total) > MAX_SETUP_CHUNKS
                    || index >= total
                    || bytes.len() > MAX_CHUNK_BYTES
                {
                    return Err(Error::Bounds);
                }
                w.extend_from_slice(setup);
                w.extend_from_slice(&index.to_le_bytes());
                w.extend_from_slice(&total.to_le_bytes());
                w.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
                w.extend_from_slice(bytes);
            }
            Self::Claim { slot } | Self::Release { slot } => {
                w.push(if matches!(self, Self::Claim { .. }) {
                    5
                } else {
                    6
                });
                if usize::from(*slot) >= MAX_TEAMS {
                    return Err(Error::Bounds);
                }
                w.push(*slot);
            }
            Self::Ready {
                revision,
                setup,
                ready,
            } => {
                w.push(7);
                w.extend_from_slice(&revision.to_le_bytes());
                w.extend_from_slice(setup);
                w.push(u8::from(*ready));
            }
            Self::Chat { from, text: body } => {
                w.push(8);
                peer(&mut w, *from)?;
                text(&mut w, body, MAX_CHAT_BYTES)?;
            }
            Self::Starting { session, revision } => {
                w.push(9);
                w.extend_from_slice(&session.0);
                w.extend_from_slice(&revision.to_le_bytes());
            }
            Self::Leave => w.push(10),
            Self::Challenge { salt, password } => {
                w.push(11);
                w.extend_from_slice(salt);
                w.push(u8::from(*password));
            }
            Self::OfferTeams { records } => {
                w.push(12);
                if records.len() > usize::from(MAX_TEAMS_PER_PLAYER)
                    || records
                        .iter()
                        .any(|record| record.len() != TEAM_RECORD_BYTES)
                {
                    return Err(Error::Bounds);
                }
                w.push(records.len() as u8);
                for record in records {
                    w.extend_from_slice(record);
                }
            }
            Self::AnnounceGame(game) => {
                w.push(13);
                match game {
                    None => w.push(0),
                    Some(game) => {
                        w.push(1);
                        room_game(&mut w, game)?;
                    }
                }
            }
            Self::RoomGames(games) => {
                w.push(14);
                if games.len() > MAX_PEERS {
                    return Err(Error::Bounds);
                }
                w.push(games.len() as u8);
                for game in games {
                    room_game(&mut w, game)?;
                }
            }
            Self::Waiting(peers) => {
                w.push(15);
                if peers.len() > MAX_PEERS {
                    return Err(Error::Bounds);
                }
                w.push(peers.len() as u8);
                for id in peers {
                    peer(&mut w, *id)?;
                }
            }
        }
        if w.len() > MAX_FRAME_BYTES {
            return Err(Error::Bounds);
        }
        Ok(w)
    }

    /// Whether `bytes` carry a lobby message (of any version).
    pub fn is_lobby(bytes: &[u8]) -> bool {
        bytes.starts_with(&LOBBY_MAGIC)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_FRAME_BYTES {
            return Err(Error::Bounds);
        }
        let mut r = Reader::new(bytes);
        if r.take(4)? != LOBBY_MAGIC {
            return Err(Error::Version);
        }
        if r.short()? != PROTOCOL_VERSION {
            return Err(Error::Version);
        }
        let message = match r.byte()? {
            1 => Self::Hello {
                rules: r.word()?,
                name: r.text(MAX_NAME_BYTES)?,
                nation: r.byte()?,
                proof: if r.boolean()? { Some(r.array()?) } else { None },
            },
            2 => Self::Refuse(match r.byte()? {
                0 => Refusal::Incompatible,
                1 => Refusal::Full,
                2 => Refusal::Started,
                3 => Refusal::Locked,
                4 => Refusal::Name,
                5 => Refusal::Dismissed,
                6 => Refusal::PasswordRequired,
                7 => Refusal::WrongPassword,
                _ => return Err(Error::Bounds),
            }),
            3 => {
                let revision = r.word()?;
                let count = r.count(MAX_PEERS)?;
                let mut members = Vec::with_capacity(count);
                for _ in 0..count {
                    members.push(Member {
                        peer: r.peer()?,
                        name: r.text(MAX_NAME_BYTES)?,
                        nation: r.byte()?,
                        ready: r.boolean()?,
                    });
                }
                let count = r.count(MAX_TEAMS)?;
                let mut slots = Vec::with_capacity(count);
                for _ in 0..count {
                    let owner = match r.byte()? {
                        0 => SlotOwner::Open,
                        1 => SlotOwner::Cpu,
                        2 => SlotOwner::Peer(r.peer()?),
                        _ => return Err(Error::Bounds),
                    };
                    slots.push(Slot { owner });
                }
                let setup = r.array()?;
                let setup_bytes = r.word()?;
                if setup_bytes as usize > MAX_SETUP_BYTES {
                    return Err(Error::Bounds);
                }
                let policy = RoomPolicy {
                    open: r.boolean()?,
                    protected: r.boolean()?,
                    teams_per_player: r.byte()?,
                    victories: r.byte()?,
                };
                if !(1..=MAX_TEAMS_PER_PLAYER).contains(&policy.teams_per_player)
                    || !(MIN_VICTORIES..=MAX_VICTORIES).contains(&policy.victories)
                {
                    return Err(Error::Bounds);
                }
                Self::Roster(Roster {
                    revision,
                    members,
                    slots,
                    setup,
                    setup_bytes,
                    policy,
                    started: r.boolean()?,
                    continues_series: r.boolean()?,
                })
            }
            4 => {
                let setup = r.array()?;
                let index = r.short()?;
                let total = r.short()?;
                let length = usize::from(r.short()?);
                if total == 0
                    || usize::from(total) > MAX_SETUP_CHUNKS
                    || index >= total
                    || length > MAX_CHUNK_BYTES
                {
                    return Err(Error::Bounds);
                }
                Self::SetupChunk {
                    setup,
                    index,
                    total,
                    bytes: r.take(length)?.to_vec(),
                }
            }
            tag @ (5 | 6) => {
                let slot = r.byte()?;
                if usize::from(slot) >= MAX_TEAMS {
                    return Err(Error::Bounds);
                }
                if tag == 5 {
                    Self::Claim { slot }
                } else {
                    Self::Release { slot }
                }
            }
            7 => Self::Ready {
                revision: r.word()?,
                setup: r.array()?,
                ready: r.boolean()?,
            },
            8 => Self::Chat {
                from: r.peer()?,
                text: r.text(MAX_CHAT_BYTES)?,
            },
            9 => Self::Starting {
                session: SessionId(r.array()?),
                revision: r.word()?,
            },
            10 => Self::Leave,
            11 => Self::Challenge {
                salt: r.array()?,
                password: r.boolean()?,
            },
            12 => {
                let count = r.count(usize::from(MAX_TEAMS_PER_PLAYER))?;
                let mut records = Vec::with_capacity(count);
                for _ in 0..count {
                    records.push(r.take(TEAM_RECORD_BYTES)?.to_vec());
                }
                Self::OfferTeams { records }
            }
            13 => Self::AnnounceGame(if r.boolean()? {
                Some(r.room_game()?)
            } else {
                None
            }),
            14 => {
                let count = r.count(MAX_PEERS)?;
                let mut games = Vec::with_capacity(count);
                for _ in 0..count {
                    games.push(r.room_game()?);
                }
                Self::RoomGames(games)
            }
            15 => {
                let count = r.count(MAX_PEERS)?;
                let mut peers = Vec::with_capacity(count);
                for _ in 0..count {
                    peers.push(r.peer()?);
                }
                Self::Waiting(peers)
            }
            _ => return Err(Error::Bounds),
        };
        r.end()?;
        Ok(message)
    }
}

fn refusal_code(reason: Refusal) -> u8 {
    match reason {
        Refusal::Incompatible => 0,
        Refusal::Full => 1,
        Refusal::Started => 2,
        Refusal::Locked => 3,
        Refusal::Name => 4,
        Refusal::Dismissed => 5,
        Refusal::PasswordRequired => 6,
        Refusal::WrongPassword => 7,
    }
}

fn peer(w: &mut Vec<u8>, peer: PeerId) -> Result<(), Error> {
    if peer.0 == 0 {
        return Err(Error::Bounds);
    }
    w.extend_from_slice(&peer.0.to_le_bytes());
    Ok(())
}

/// Printable single-line text: no control characters.
fn printable(value: &str) -> bool {
    !value.chars().any(char::is_control)
}

fn text(w: &mut Vec<u8>, value: &str, maximum: usize) -> Result<(), Error> {
    if value.len() > maximum || !printable(value) {
        return Err(Error::Bounds);
    }
    w.push(value.len() as u8);
    w.extend_from_slice(value.as_bytes());
    Ok(())
}

impl Reader<'_> {
    fn room_game(&mut self) -> Result<RoomGame, Error> {
        Ok(RoomGame {
            host: self.peer()?,
            name: self.text(MAX_NAME_BYTES)?,
            address: self.text(MAX_ADDRESS_BYTES)?,
            players: self.byte()?,
            capacity: self.byte()?,
            protected: self.boolean()?,
            open: self.boolean()?,
        })
    }
    fn peer(&mut self) -> Result<PeerId, Error> {
        let id = self.word()?;
        if id == 0 {
            return Err(Error::Bounds);
        }
        Ok(PeerId(id))
    }
    fn text(&mut self, maximum: usize) -> Result<String, Error> {
        let length = usize::from(self.byte()?);
        if length > maximum {
            return Err(Error::Bounds);
        }
        let value = core::str::from_utf8(self.take(length)?).map_err(|_| Error::Bounds)?;
        if !printable(value) {
            return Err(Error::Bounds);
        }
        Ok(value.into())
    }
}

#[cfg(test)]
mod tests;
