use crate::*;
use alloc::vec::Vec;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Message {
    Offer(SessionConfig),
    Ready(Ready),
    Start(StartBarrier),
    Frame(PeerFrame),
    Tick(TickBatch),
    Control(ControlMessage),
    Hash(HashReport),
    RecoveryChunk(RecoveryChunk),
    RecoveryConfirm(RecoveryConfirm),
    /// A participant's chat line for the host to route (#93).
    ChatRequest(crate::chat::ChatRequest),
    /// One routed chat delivery from the host.
    Chat(crate::chat::ChatDelivery),
    /// Presentation-only terminal acknowledgement, authenticated separately.
    Finished {
        session: SessionId,
        revision: u64,
        peer: PeerId,
        /// Next tick after the last committed tick; no additional work follows.
        tick: TickIndex,
    },
    /// Host to one player (#85): the fewest ticks by which that player's
    /// frames ran ahead of the ticks the host ordered over its last hash
    /// window, or -1 as soon as the host had to wait for them. The player
    /// sizes its lead from it. Pacing advice only: it never enters lockstep
    /// state and is sent only when the lead should change.
    Pace {
        session: SessionId,
        revision: u64,
        slack: i8,
    },
}
#[derive(Default)]
pub(crate) struct Writer(Vec<u8>);
impl Writer {
    pub(crate) fn finish(self) -> Vec<u8> {
        self.0
    }
    pub(crate) fn rules(&mut self, r: &RulesIdentity) {
        self.short(r.protocol);
        self.word(r.rules);
        self.word(r.snapshot);
        self.short(r.command_codec);
        self.bytes(&r.ai);
    }
    pub(crate) fn byte(&mut self, x: u8) {
        self.0.push(x);
    }
    pub(crate) fn bytes(&mut self, x: &[u8]) {
        self.0.extend_from_slice(x);
    }
    pub(crate) fn short(&mut self, x: u16) {
        self.bytes(&x.to_le_bytes());
    }
    pub(crate) fn word(&mut self, x: u32) {
        self.bytes(&x.to_le_bytes());
    }
    pub(crate) fn wide(&mut self, x: u64) {
        self.bytes(&x.to_le_bytes());
    }
    pub(crate) fn identity(&mut self, session: SessionId, revision: u64) {
        self.bytes(&session.0);
        self.wide(revision);
    }
    pub(crate) fn frame(&mut self, f: &PeerFrame) {
        self.identity(f.session, f.revision);
        self.word(f.peer.0);
        self.wide(f.observed_tick.0);
        self.wide(f.tick.0);
        self.wide(f.sequence);
        self.frame_input(f);
    }
    /// A lockstep frame inside a message that already names its session:
    /// the sequence is always tick + 1 and the observed tick is the tick less
    /// the input delay, so only the delay byte is sent (#80).
    fn compact_frame(&mut self, f: &PeerFrame, delay: u8) {
        self.word(f.peer.0);
        self.wide(f.tick.0);
        self.byte(delay);
        self.frame_input(f);
    }
    /// What the player put into a frame: the turn it saw and its actions.
    fn frame_input(&mut self, f: &PeerFrame) {
        self.byte(u8::from(f.owner.is_some()));
        if let Some(o) = f.owner {
            self.byte(o.team);
            self.byte(o.worm);
            self.wide(o.turn_revision);
        }
        self.byte(f.actions.len() as u8);
        for action in &f.actions {
            self.byte(action.len() as u8);
            self.bytes(action);
        }
    }
}
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}
impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }
    pub(crate) fn end(&self) -> Result<(), Error> {
        if self.position != self.bytes.len() {
            return Err(Error::TrailingData);
        }
        Ok(())
    }
    pub(crate) fn rules(&mut self) -> Result<RulesIdentity, Error> {
        Ok(RulesIdentity {
            protocol: self.short()?,
            rules: self.word()?,
            snapshot: self.word()?,
            command_codec: self.short()?,
            ai: self.array()?,
        })
    }
    pub(crate) fn take(&mut self, size: usize) -> Result<&'a [u8], Error> {
        let end = self.position.checked_add(size).ok_or(Error::Bounds)?;
        let slice = self.bytes.get(self.position..end).ok_or(Error::Truncated)?;
        self.position = end;
        Ok(slice)
    }
    pub(crate) fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.take(N)?.try_into().map_err(|_| Error::Truncated)
    }
    pub(crate) fn byte(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0])
    }
    pub(crate) fn boolean(&mut self) -> Result<bool, Error> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Bounds),
        }
    }
    pub(crate) fn short(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    pub(crate) fn word(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    pub(crate) fn wide(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    pub(crate) fn count(&mut self, maximum: usize) -> Result<usize, Error> {
        let n = usize::from(self.byte()?);
        if n > maximum {
            Err(Error::Bounds)
        } else {
            Ok(n)
        }
    }
    pub(crate) fn identity(&mut self) -> Result<(SessionId, u64), Error> {
        Ok((SessionId(self.array()?), self.wide()?))
    }
    pub(crate) fn frame(&mut self) -> Result<PeerFrame, Error> {
        let (session, revision) = self.identity()?;
        let peer = PeerId(self.word()?);
        let observed_tick = TickIndex(self.wide()?);
        let tick = TickIndex(self.wide()?);
        let sequence = self.wide()?;
        let (owner, actions) = self.frame_input()?;
        let f = PeerFrame {
            session,
            revision,
            peer,
            observed_tick,
            tick,
            sequence,
            owner,
            actions,
        };
        wire_frame(&f)?;
        Ok(f)
    }
    fn compact_frame(&mut self, session: SessionId, revision: u64) -> Result<PeerFrame, Error> {
        let peer = PeerId(self.word()?);
        let tick = self.wide()?;
        let delay = self.byte()?;
        let (owner, actions) = self.frame_input()?;
        rebuilt_frame(session, revision, peer, tick, delay, owner, actions)
    }
    fn frame_input(&mut self) -> Result<(Option<Owner>, Vec<Vec<u8>>), Error> {
        let owner = if self.boolean()? {
            Some(Owner {
                team: self.byte()?,
                worm: self.byte()?,
                turn_revision: self.wide()?,
            })
        } else {
            None
        };
        let count = self.count(MAX_ACTIONS)?;
        let mut actions = Vec::with_capacity(count);
        for _ in 0..count {
            let n = self.count(MAX_ACTION_BYTES)?;
            if n == 0 {
                return Err(Error::Bounds);
            }
            actions.push(self.take(n)?.to_vec());
        }
        Ok((owner, actions))
    }
}
/// A compactly sent frame with its implied fields restored.
fn rebuilt_frame(
    session: SessionId,
    revision: u64,
    peer: PeerId,
    tick: u64,
    delay: u8,
    owner: Option<Owner>,
    actions: Vec<Vec<u8>>,
) -> Result<PeerFrame, Error> {
    if delay > MAX_INPUT_DELAY {
        return Err(Error::Bounds);
    }
    let f = PeerFrame {
        session,
        revision,
        peer,
        observed_tick: TickIndex(tick.checked_sub(u64::from(delay)).ok_or(Error::Bounds)?),
        tick: TickIndex(tick),
        sequence: tick.checked_add(1).ok_or(Error::Bounds)?,
        owner,
        actions,
    };
    wire_frame(&f)?;
    Ok(f)
}
/// The input delay a frame was made with, if the compact form can carry it.
fn frame_delay(f: &PeerFrame) -> Result<u8, Error> {
    f.tick
        .0
        .checked_sub(f.observed_tick.0)
        .and_then(|delay| u8::try_from(delay).ok())
        .filter(|delay| *delay <= MAX_INPUT_DELAY && f.tick.0.checked_add(1) == Some(f.sequence))
        .ok_or(Error::Sequence)
}
/// A tick batch sends only its newly agreed future frames, all observed at
/// the batch's tick: the frames it delivers were sent in an earlier batch (or,
/// without input delay, are these same frames), and every receiver already
/// holds them (see [`Coordinator::restore_work`]). Returns the common delay.
fn batch_delay(t: &TickBatch) -> Result<u8, Error> {
    let Some(first) = t.future.first() else {
        return Ok(0);
    };
    let delay = frame_delay(first)?;
    for f in &t.future {
        if f.session != t.session
            || f.revision != t.revision
            || f.observed_tick != t.work.tick
            || frame_delay(f)? != delay
        {
            return Err(Error::Sequence);
        }
    }
    Ok(delay)
}
fn config_into(w: &mut Writer, c: &SessionConfig) {
    w.identity(c.session, c.revision);
    w.word(c.host.0);
    w.word(c.seed);
    w.short(c.tick_rate);
    w.byte(c.input_delay);
    w.byte(0);
    w.byte(c.victories);
    w.rules(&c.rules);
    w.bytes(&c.initial_state);
    w.byte(c.peers.len() as u8);
    for peer in &c.peers {
        w.word(peer.0);
    }
    w.byte(c.teams.len() as u8);
    for team in &c.teams {
        match team {
            Controller::Human(peer) => {
                w.byte(0);
                w.word(peer.0);
            }
            Controller::Cpu { skill } => {
                w.byte(1);
                w.byte(*skill);
            }
        }
    }
    w.byte(c.assets.len() as u8);
    for a in &c.assets {
        w.short(a.role);
        w.wide(a.bytes);
        w.bytes(&a.digest);
    }
}
pub(crate) fn encode_config(c: &SessionConfig) -> Vec<u8> {
    let mut w = Writer(Vec::new());
    config_into(&mut w, c);
    w.0
}
fn read_config(r: &mut Reader<'_>) -> Result<SessionConfig, Error> {
    let (session, revision) = r.identity()?;
    let host = PeerId(r.word()?);
    let seed = r.word()?;
    let tick_rate = r.short()?;
    let input_delay = r.byte()?;
    if r.byte()? != 0 {
        return Err(Error::Bounds);
    }
    let victories = r.byte()?;
    if !(MIN_VICTORIES..=MAX_VICTORIES).contains(&victories) {
        return Err(Error::Bounds);
    }
    let rules = r.rules()?;
    let initial_state = r.array()?;
    let count = r.count(MAX_PEERS)?;
    let mut peers = Vec::with_capacity(count);
    for _ in 0..count {
        peers.push(PeerId(r.word()?));
    }
    let count = r.count(MAX_TEAMS)?;
    let mut teams = Vec::with_capacity(count);
    for _ in 0..count {
        teams.push(match r.byte()? {
            0 => Controller::Human(PeerId(r.word()?)),
            1 => Controller::Cpu { skill: r.byte()? },
            _ => return Err(Error::Bounds),
        });
    }
    let count = r.count(MAX_ASSETS)?;
    let mut assets = Vec::with_capacity(count);
    for _ in 0..count {
        assets.push(AssetIdentity {
            role: r.short()?,
            bytes: r.wide()?,
            digest: r.array()?,
        });
    }
    let c = SessionConfig {
        session,
        host,
        revision,
        seed,
        tick_rate,
        input_delay,
        camera: CameraPolicy::Unrestricted,
        victories,
        rules,
        initial_state,
        peers,
        teams,
        assets,
    };
    c.validate()?;
    Ok(c)
}
pub(crate) fn wire_frame(f: &PeerFrame) -> Result<(), Error> {
    if f.session.0 == [0; 16]
        || f.revision == 0
        || f.peer.0 == 0
        || f.actions.len() > MAX_ACTIONS
        || f.actions
            .iter()
            .any(|a| a.is_empty() || a.len() > MAX_ACTION_BYTES)
        || f.owner
            .is_some_and(|o| !(1..=6).contains(&o.team) || o.worm >= 8)
        || f.owner.is_some() == f.actions.is_empty()
    {
        return Err(Error::Bounds);
    }
    Ok(())
}
pub(crate) fn end_code(reason: EndReason) -> u8 {
    match reason {
        EndReason::HostLeft => 0,
        EndReason::HostConnectionLost => 1,
        EndReason::SimulationFault => 2,
        EndReason::MatchComplete => 3,
        EndReason::Capacity => 4,
        EndReason::PlayerUnavailable => 5,
    }
}
fn read_end(code: u8) -> Result<EndReason, Error> {
    match code {
        0 => Ok(EndReason::HostLeft),
        1 => Ok(EndReason::HostConnectionLost),
        2 => Ok(EndReason::SimulationFault),
        3 => Ok(EndReason::MatchComplete),
        4 => Ok(EndReason::Capacity),
        5 => Ok(EndReason::PlayerUnavailable),
        _ => Err(Error::Bounds),
    }
}
impl Message {
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        match self {
            Self::Offer(c) => c.validate()?,
            Self::Frame(f) => wire_frame(f)?,
            Self::Tick(t) => {
                if t.work.command.len() > MAX_PEERS || t.future.len() > MAX_PEERS {
                    return Err(Error::Bounds);
                }
                for f in t.work.command.iter().chain(&t.future) {
                    wire_frame(f)?;
                }
            }
            Self::Hash(h) if h.digests.is_empty() || h.digests.len() > HASH_INTERVAL as usize => {
                return Err(Error::Bounds);
            }
            Self::RecoveryChunk(c) if c.bytes.len() > RECOVERY_CHUNK_BYTES => {
                return Err(Error::Bounds);
            }
            Self::ChatRequest(c) => c.validate()?,
            Self::Chat(c) => c.validate()?,
            Self::Finished {
                session,
                revision,
                peer,
                ..
            } if session.0 == [0; 16] || *revision == 0 || peer.0 == 0 => {
                return Err(Error::Bounds);
            }
            Self::Pace {
                session, revision, ..
            } if session.0 == [0; 16] || *revision == 0 => {
                return Err(Error::Bounds);
            }
            _ => {}
        }
        let delay = match self {
            Self::Frame(f) => frame_delay(f)?,
            Self::Tick(t) => batch_delay(t)?,
            _ => 0,
        };
        let mut w = Writer(Vec::new());
        w.bytes(b"W2NS");
        w.short(PROTOCOL_VERSION);
        match self {
            Self::Offer(c) => {
                w.byte(0);
                config_into(&mut w, c);
            }
            Self::Ready(r) => {
                w.byte(1);
                w.identity(r.session, r.revision);
                w.bytes(&r.fingerprint);
                w.word(r.peer.0);
            }
            Self::Start(s) => {
                w.byte(2);
                w.identity(s.session, s.revision);
                w.bytes(&s.fingerprint);
            }
            Self::Frame(f) => {
                w.byte(3);
                w.identity(f.session, f.revision);
                w.compact_frame(f, delay);
            }
            Self::Tick(t) => {
                w.byte(4);
                w.identity(t.session, t.revision);
                w.wide(t.work.tick.0);
                w.byte(delay);
                w.byte(t.future.len() as u8);
                for f in &t.future {
                    w.word(f.peer.0);
                    w.frame_input(f);
                }
            }
            Self::Control(c) => {
                w.byte(5);
                w.identity(c.session, c.revision);
                w.wide(c.serial);
                w.wide(c.tick.0);
                match c.action {
                    SessionControl::Pause(value) => {
                        w.byte(0);
                        w.byte(u8::from(value));
                    }
                    SessionControl::PeerDisconnected { peer, timeout } => {
                        w.byte(1);
                        w.word(peer.0);
                        w.byte(u8::from(timeout));
                    }
                    SessionControl::PeerReconnected(peer) => {
                        w.byte(2);
                        w.word(peer.0);
                    }
                    SessionControl::End(reason) => {
                        w.byte(3);
                        w.byte(end_code(reason));
                    }
                    SessionControl::PeerDesynchronized { peer, tick } => {
                        w.byte(4);
                        w.word(peer.0);
                        w.wide(tick.0);
                    }
                    SessionControl::Forfeit(peer) => {
                        w.byte(5);
                        w.word(peer.0);
                    }
                }
            }
            Self::Hash(h) => {
                w.byte(6);
                w.identity(h.session, h.revision);
                w.word(h.peer.0);
                w.wide(h.first_tick.0);
                w.byte(h.digests.len() as u8);
                for digest in &h.digests {
                    w.bytes(digest);
                }
            }
            Self::RecoveryChunk(c) => {
                w.byte(7);
                w.identity(c.session, c.revision);
                w.wide(c.tick.0);
                w.word(c.index);
                w.word(c.count);
                w.word(c.total);
                w.bytes(&c.digest);
                w.short(c.bytes.len() as u16);
                w.bytes(&c.bytes);
            }
            Self::ChatRequest(c) => {
                w.byte(9);
                crate::chat::write_request(&mut w, c);
            }
            Self::Chat(c) => {
                w.byte(10);
                crate::chat::write_delivery(&mut w, c);
            }
            Self::Finished {
                session,
                revision,
                peer,
                tick,
            } => {
                w.byte(11);
                w.identity(*session, *revision);
                w.word(peer.0);
                w.wide(tick.0);
            }
            Self::Pace {
                session,
                revision,
                slack,
            } => {
                w.byte(12);
                w.identity(*session, *revision);
                w.bytes(&slack.to_le_bytes());
            }
            Self::RecoveryConfirm(c) => {
                w.byte(8);
                w.identity(c.session, c.revision);
                w.word(c.peer.0);
                w.wide(c.tick.0);
                w.bytes(&c.session_digest);
            }
        }
        if w.0.len() > MAX_FRAME_BYTES {
            return Err(Error::Bounds);
        }
        Ok(w.0)
    }
    /// Whether framed bytes are session chat (`ChatRequest`/`Chat`): a cheap
    /// header peek so a shared connection can hand lobby-phase chat to the
    /// lobby. Decoding still validates everything.
    pub fn is_chat(bytes: &[u8]) -> bool {
        bytes.len() > 6 && bytes.starts_with(b"W2NS") && matches!(bytes[6], 9 | 10)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_FRAME_BYTES {
            return Err(Error::Bounds);
        }
        let mut r = Reader { bytes, position: 0 };
        if r.take(4)? != b"W2NS" || r.short()? != PROTOCOL_VERSION {
            return Err(Error::Version);
        }
        let message = match r.byte()? {
            0 => Self::Offer(read_config(&mut r)?),
            1 => {
                let (session, revision) = r.identity()?;
                Self::Ready(Ready {
                    session,
                    revision,
                    fingerprint: r.array()?,
                    peer: PeerId(r.word()?),
                })
            }
            2 => {
                let (session, revision) = r.identity()?;
                Self::Start(StartBarrier {
                    session,
                    revision,
                    fingerprint: r.array()?,
                })
            }
            3 => {
                let (session, revision) = r.identity()?;
                Self::Frame(r.compact_frame(session, revision)?)
            }
            4 => {
                let (session, revision) = r.identity()?;
                let tick = TickIndex(r.wide()?);
                let delay = r.byte()?;
                if delay > MAX_INPUT_DELAY {
                    return Err(Error::Bounds);
                }
                let future_tick = tick.0.checked_add(u64::from(delay)).ok_or(Error::Bounds)?;
                let n = r.count(MAX_PEERS)?;
                let mut future = Vec::with_capacity(n);
                for _ in 0..n {
                    let peer = PeerId(r.word()?);
                    let (owner, actions) = r.frame_input()?;
                    future.push(rebuilt_frame(
                        session,
                        revision,
                        peer,
                        future_tick,
                        delay,
                        owner,
                        actions,
                    )?);
                }
                // The delivered frames are restored by the receiver.
                Self::Tick(TickBatch {
                    session,
                    revision,
                    work: TickCommand {
                        tick,
                        command: Vec::new(),
                    },
                    future,
                })
            }
            5 => {
                let (session, revision) = r.identity()?;
                let serial = r.wide()?;
                let tick = TickIndex(r.wide()?);
                let action = match r.byte()? {
                    0 => SessionControl::Pause(r.boolean()?),
                    1 => SessionControl::PeerDisconnected {
                        peer: PeerId(r.word()?),
                        timeout: r.boolean()?,
                    },
                    2 => SessionControl::PeerReconnected(PeerId(r.word()?)),
                    3 => SessionControl::End(read_end(r.byte()?)?),
                    4 => SessionControl::PeerDesynchronized {
                        peer: PeerId(r.word()?),
                        tick: TickIndex(r.wide()?),
                    },
                    5 => SessionControl::Forfeit(PeerId(r.word()?)),
                    _ => return Err(Error::Bounds),
                };
                Self::Control(ControlMessage {
                    session,
                    revision,
                    serial,
                    tick,
                    action,
                })
            }
            6 => {
                let (session, revision) = r.identity()?;
                let peer = PeerId(r.word()?);
                let first_tick = TickIndex(r.wide()?);
                let n = r.count(HASH_INTERVAL as usize)?;
                if n == 0 {
                    return Err(Error::Bounds);
                }
                let mut digests = Vec::with_capacity(n);
                for _ in 0..n {
                    digests.push(r.array()?);
                }
                Self::Hash(HashReport {
                    session,
                    revision,
                    peer,
                    first_tick,
                    digests,
                })
            }
            7 => {
                let (session, revision) = r.identity()?;
                let tick = TickIndex(r.wide()?);
                let index = r.word()?;
                let count = r.word()?;
                let total = r.word()?;
                let digest = r.array()?;
                let n = usize::from(r.short()?);
                if n > RECOVERY_CHUNK_BYTES {
                    return Err(Error::Bounds);
                }
                Self::RecoveryChunk(RecoveryChunk {
                    session,
                    revision,
                    tick,
                    index,
                    count,
                    total,
                    digest,
                    bytes: r.take(n)?.to_vec(),
                })
            }
            8 => {
                let (session, revision) = r.identity()?;
                Self::RecoveryConfirm(RecoveryConfirm {
                    session,
                    revision,
                    peer: PeerId(r.word()?),
                    tick: TickIndex(r.wide()?),
                    session_digest: r.array()?,
                })
            }
            9 => Self::ChatRequest(crate::chat::read_request(&mut r)?),
            10 => Self::Chat(crate::chat::read_delivery(&mut r)?),
            11 => {
                let (session, revision) = r.identity()?;
                let peer = PeerId(r.word()?);
                let tick = TickIndex(r.wide()?);
                if session.0 == [0; 16] || revision == 0 || peer.0 == 0 {
                    return Err(Error::Bounds);
                }
                Self::Finished {
                    session,
                    revision,
                    peer,
                    tick,
                }
            }
            12 => {
                let (session, revision) = r.identity()?;
                let slack = i8::from_le_bytes(r.array()?);
                if session.0 == [0; 16] || revision == 0 {
                    return Err(Error::Bounds);
                }
                Self::Pace {
                    session,
                    revision,
                    slack,
                }
            }
            _ => return Err(Error::Bounds),
        };
        if r.position != bytes.len() {
            return Err(Error::TrailingData);
        }
        Ok(message)
    }
}
