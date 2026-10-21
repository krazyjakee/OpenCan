//! Periodic state hashes, first-divergence capture and recovery snapshots.
//!
//! Every participant hashes the same delivered session state after each tick.
//! Reports carry only digests; captures carry digests, agreed commands, RNG
//! words and version provenance. Neither ever carries a canonical payload
//! (which contains decoded terrain), resource bytes or transport credentials.
//! Recovery re-simulates the agreed command history from the participant's
//! own locally prepared start, so no state image or original asset is sent.
use crate::*;
use alloc::{
    collections::{BTreeMap, BTreeSet},
    vec::Vec,
};
use sha2::{Digest, Sha256};

/// Ticks covered by one hash report (0.32 s at 50 Hz).
pub const HASH_INTERVAL: u64 = 16;
/// Local per-tick digests retained for comparison with a slower peer.
pub const HASH_RETENTION: u64 = 512;
/// Remote reports buffered while this participant has not reached them.
pub const MAX_PENDING_REPORTS: usize = 8;
/// Delivered ticks of agreed commands kept in a desync capture.
pub const CAPTURE_TICKS: u64 = HASH_INTERVAL;
/// Two hours at 50 Hz; a longer session has no recovery snapshot.
pub const MAX_RECOVERY_TICKS: u64 = 50 * 60 * 120;
/// Nonempty agreed frames retained for re-simulation.
pub const MAX_RECOVERY_FRAMES: usize = 65_536;
/// Encoded snapshot limit, checked before allocation on decode.
pub const MAX_RECOVERY_BYTES: usize = 4 * 1024 * 1024;
/// Canonical digests are retained every this many delivered ticks.
pub const RECOVERY_CHECKPOINT_INTERVAL: u64 = 250;
/// Snapshot bytes carried by one recovery chunk message.
pub const RECOVERY_CHUNK_BYTES: usize = 15 * 1024;
pub const MAX_RECOVERY_CHUNKS: u32 = MAX_RECOVERY_BYTES.div_ceil(RECOVERY_CHUNK_BYTES) as u32;
const MAX_CHECKPOINTS: usize = (MAX_RECOVERY_TICKS / RECOVERY_CHECKPOINT_INTERVAL) as usize;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HashReport {
    pub session: SessionId,
    pub revision: u64,
    pub peer: PeerId,
    /// First covered tick; a multiple of HASH_INTERVAL.
    pub first_tick: TickIndex,
    /// Session digests after delivering first_tick, first_tick+1, ...
    pub digests: Vec<[u8; 32]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Divergence {
    pub peer: PeerId,
    /// First compared tick whose session digests differ.
    pub tick: TickIndex,
    pub local: [u8; 32],
    pub remote: [u8; 32],
}

/// Retains this participant's digests and compares every authenticated report.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HashLedger {
    session: SessionId,
    revision: u64,
    local: PeerId,
    peers: Vec<PeerId>,
    /// Ticks before this were not recorded here (a recovered participant).
    start: TickIndex,
    next: TickIndex,
    digests: BTreeMap<u64, [u8; 32]>,
    pending: BTreeMap<PeerId, Vec<HashReport>>,
    verified: BTreeMap<PeerId, TickIndex>,
    divergences: BTreeMap<PeerId, Divergence>,
    /// Per-peer first comparable tick after that peer's verified recovery.
    floors: BTreeMap<PeerId, TickIndex>,
}
impl HashLedger {
    pub fn new(config: &SessionConfig, local: PeerId) -> Result<Self, Error> {
        Self::starting_at(config, local, TickIndex(0))
    }
    pub fn starting_at(
        config: &SessionConfig,
        local: PeerId,
        start: TickIndex,
    ) -> Result<Self, Error> {
        if !config.peers.contains(&local) {
            return Err(Error::UnauthenticatedPeer);
        }
        Self::observing(config, local, start)
    }
    /// A spectator's ledger (#143): it records its own digests but is not a
    /// session peer, so it never reports and nobody compares against it.
    pub fn observing(
        config: &SessionConfig,
        local: PeerId,
        start: TickIndex,
    ) -> Result<Self, Error> {
        config.validate()?;
        if local.0 == 0 {
            return Err(Error::UnauthenticatedPeer);
        }
        Ok(Self {
            session: config.session,
            revision: config.revision,
            local,
            peers: config.peers.clone(),
            start,
            next: start,
            digests: BTreeMap::new(),
            pending: BTreeMap::new(),
            verified: BTreeMap::new(),
            divergences: BTreeMap::new(),
            floors: BTreeMap::new(),
        })
    }
    /// Record the session digest after delivering `tick`. Returns this
    /// participant's report when a HASH_INTERVAL window completes.
    pub fn record(
        &mut self,
        tick: TickIndex,
        digest: [u8; 32],
    ) -> Result<Option<HashReport>, Error> {
        if tick != self.next {
            return Err(Error::Sequence);
        }
        self.next = tick.checked_next().ok_or(Error::Exhausted)?;
        self.digests.insert(tick.0, digest);
        let oldest = self.next.0.saturating_sub(HASH_RETENTION);
        self.digests.retain(|t, _| *t >= oldest);
        let pending = core::mem::take(&mut self.pending);
        for (_, reports) in pending {
            for report in reports {
                self.compare(report)?;
            }
        }
        if !self.next.0.is_multiple_of(HASH_INTERVAL) || !self.peers.contains(&self.local) {
            return Ok(None);
        }
        let first = self.next.0 - HASH_INTERVAL;
        let digests: Vec<_> = (first.max(self.start.0)..self.next.0)
            .filter_map(|t| self.digests.get(&t).copied())
            .collect();
        Ok(Some(HashReport {
            session: self.session,
            revision: self.revision,
            peer: self.local,
            first_tick: TickIndex(self.next.0 - digests.len() as u64),
            digests,
        }))
    }
    pub fn accept_report(
        &mut self,
        authenticated: PeerId,
        report: HashReport,
    ) -> Result<(), Error> {
        if report.session != self.session {
            return Err(Error::SessionMismatch);
        }
        if report.revision != self.revision {
            return Err(Error::RevisionMismatch);
        }
        if authenticated != report.peer
            || authenticated == self.local
            || !self.peers.contains(&authenticated)
        {
            return Err(Error::UnauthenticatedPeer);
        }
        report_shape(&report)?;
        let last = report.first_tick.0 + report.digests.len() as u64 - 1;
        if last < self.start.0 {
            return Ok(());
        }
        if last >= self.next.0 {
            let queue = self.pending.entry(authenticated).or_default();
            if queue.len() >= MAX_PENDING_REPORTS {
                return Err(Error::Bounds);
            }
            queue.push(report);
            return Ok(());
        }
        self.compare(report)
    }
    fn compare(&mut self, report: HashReport) -> Result<(), Error> {
        let last = report.first_tick.0 + report.digests.len() as u64 - 1;
        if last >= self.next.0 {
            self.pending.entry(report.peer).or_default().push(report);
            return Ok(());
        }
        let floor = self
            .floors
            .get(&report.peer)
            .map_or(self.start.0, |t| t.0.max(self.start.0));
        for (offset, remote) in report.digests.iter().enumerate() {
            let tick = report.first_tick.0 + offset as u64;
            if tick < floor {
                continue;
            }
            let local = *self.digests.get(&tick).ok_or(Error::OutOfWindow)?;
            if local != *remote {
                self.divergences.entry(report.peer).or_insert(Divergence {
                    peer: report.peer,
                    tick: TickIndex(tick),
                    local,
                    remote: *remote,
                });
                return Ok(());
            }
            if !self.divergences.contains_key(&report.peer) {
                self.verified.insert(report.peer, TickIndex(tick));
            }
        }
        Ok(())
    }
    /// After a verified recovery confirmation, compare that peer again only
    /// from its recovered tick; its earlier diverged digests are obsolete.
    pub fn recovered(&mut self, peer: PeerId, from: TickIndex) {
        self.divergences.remove(&peer);
        self.pending.remove(&peer);
        self.verified.remove(&peer);
        self.floors.insert(peer, from);
    }
    pub fn divergence(&self, peer: PeerId) -> Option<Divergence> {
        self.divergences.get(&peer).copied()
    }
    /// Last tick whose digest matched the peer, if any.
    pub fn verified(&self, peer: PeerId) -> Option<TickIndex> {
        self.verified.get(&peer).copied()
    }
    pub fn digest(&self, tick: TickIndex) -> Option<[u8; 32]> {
        self.digests.get(&tick.0).copied()
    }
}
fn report_shape(report: &HashReport) -> Result<(), Error> {
    let n = report.digests.len() as u64;
    if n == 0
        || n > HASH_INTERVAL
        || report.peer.0 == 0
        || !(report.first_tick.0 + n).is_multiple_of(HASH_INTERVAL)
    {
        return Err(Error::Bounds);
    }
    Ok(())
}

/// Bounded diagnostic of one first divergence. Contains no canonical payload,
/// resource bytes or credentials, only identities, digests, commands and RNG.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesyncCapture {
    pub session: SessionId,
    pub revision: u64,
    pub config_fingerprint: [u8; 32],
    pub rules: RulesIdentity,
    pub local: PeerId,
    pub divergence: Divergence,
    /// Last tick this participant verified against the same peer.
    pub last_agreed: Option<TickIndex>,
    /// Local session digest and canonical digest after each captured tick.
    pub ticks: Vec<CapturedTick>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapturedTick {
    pub tick: TickIndex,
    pub session_digest: [u8; 32],
    pub canonical_digest: [u8; 32],
    /// The three original RNG words (1138, 113c, 30c8) after the tick.
    pub rng: [u32; 3],
    /// Every agreed frame delivered at this tick, in peer order.
    pub commands: Vec<PeerFrame>,
}
impl DesyncCapture {
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.ticks.len() > CAPTURE_TICKS as usize {
            return Err(Error::Bounds);
        }
        let mut w = codec::Writer::default();
        w.bytes(b"W2DC");
        w.short(PROTOCOL_VERSION);
        w.identity(self.session, self.revision);
        w.bytes(&self.config_fingerprint);
        w.rules(&self.rules);
        w.word(self.local.0);
        w.word(self.divergence.peer.0);
        w.wide(self.divergence.tick.0);
        w.bytes(&self.divergence.local);
        w.bytes(&self.divergence.remote);
        w.byte(u8::from(self.last_agreed.is_some()));
        w.wide(self.last_agreed.map_or(0, |t| t.0));
        w.byte(self.ticks.len() as u8);
        for tick in &self.ticks {
            if tick.commands.len() > MAX_PEERS {
                return Err(Error::Bounds);
            }
            w.wide(tick.tick.0);
            w.bytes(&tick.session_digest);
            w.bytes(&tick.canonical_digest);
            for word in tick.rng {
                w.word(word);
            }
            w.byte(tick.commands.len() as u8);
            for frame in &tick.commands {
                codec::wire_frame(frame)?;
                w.frame(frame);
            }
        }
        Ok(w.finish())
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_FRAME_BYTES * 4 {
            return Err(Error::Bounds);
        }
        let mut r = codec::Reader::new(bytes);
        if r.take(4)? != b"W2DC" || r.short()? != PROTOCOL_VERSION {
            return Err(Error::Version);
        }
        let (session, revision) = r.identity()?;
        let config_fingerprint = r.array()?;
        let rules = r.rules()?;
        let local = PeerId(r.word()?);
        let divergence = Divergence {
            peer: PeerId(r.word()?),
            tick: TickIndex(r.wide()?),
            local: r.array()?,
            remote: r.array()?,
        };
        let agreed = r.boolean()?;
        let agreed_tick = TickIndex(r.wide()?);
        let n = r.count(CAPTURE_TICKS as usize)?;
        let mut ticks = Vec::with_capacity(n);
        for _ in 0..n {
            let tick = TickIndex(r.wide()?);
            let session_digest = r.array()?;
            let canonical_digest = r.array()?;
            let rng = [r.word()?, r.word()?, r.word()?];
            let count = r.count(MAX_PEERS)?;
            let mut commands = Vec::with_capacity(count);
            for _ in 0..count {
                commands.push(r.frame()?);
            }
            ticks.push(CapturedTick {
                tick,
                session_digest,
                canonical_digest,
                rng,
                commands,
            });
        }
        r.end()?;
        Ok(Self {
            session,
            revision,
            config_fingerprint,
            rules,
            local,
            divergence,
            last_agreed: agreed.then_some(agreed_tick),
            ticks,
        })
    }
}
impl core::fmt::Display for DesyncCapture {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "desync: peer {} diverged from local peer {} at tick {} (last agreed {:?}); protocol {} rules {} snapshot {} codec {}",
            self.divergence.peer.0,
            self.local.0,
            self.divergence.tick.0,
            self.last_agreed.map(|t| t.0),
            self.rules.protocol,
            self.rules.rules,
            self.rules.snapshot,
            self.rules.command_codec,
        )
    }
}

/// Everything needed to rebuild a participant from its own prepared start:
/// the agreed command history, the agreed future window and the control state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecoverySnapshot {
    pub session: SessionId,
    pub revision: u64,
    pub config_fingerprint: [u8; 32],
    /// Next undelivered tick: every earlier tick is reproduced.
    pub tick: TickIndex,
    pub control_serial: u64,
    pub paused: bool,
    pub disconnected: Vec<PeerId>,
    /// Nonempty delivered frames, ordered by tick then peer. Empty frames are
    /// implied: every player supplies exactly one frame per delivered tick.
    pub history: Vec<PeerFrame>,
    /// Agreed, not yet delivered frames at tick..tick+input_delay, complete.
    pub pending: Vec<PeerFrame>,
    /// Canonical digest after each delivered multiple-of-interval tick.
    pub checkpoints: Vec<(TickIndex, [u8; 32])>,
    /// Canonical and session digests of the snapshot participant at `tick`.
    pub canonical: [u8; 32],
    pub session_digest: [u8; 32],
}
impl RecoverySnapshot {
    pub fn validate(&self, config: &SessionConfig) -> Result<(), Error> {
        if self.session != config.session {
            return Err(Error::SessionMismatch);
        }
        if self.revision != config.revision {
            return Err(Error::RevisionMismatch);
        }
        if self.config_fingerprint != config.fingerprint()? {
            return Err(Error::InitialStateMismatch);
        }
        if self.tick.0 > MAX_RECOVERY_TICKS
            || self.history.len() > MAX_RECOVERY_FRAMES
            || self.checkpoints.len() > MAX_CHECKPOINTS
            || self.disconnected.len() > MAX_PEERS
        {
            return Err(Error::Bounds);
        }
        if self.disconnected.windows(2).any(|p| p[0] >= p[1])
            || self
                .disconnected
                .iter()
                .any(|p| !config.peers.contains(p) || *p == config.host)
        {
            return Err(Error::InvalidConfig);
        }
        let players: Vec<_> = config.players().collect();
        let mut previous: Option<(TickIndex, PeerId)> = None;
        for frame in &self.history {
            frame.shape(config)?;
            let key = (frame.tick, frame.peer);
            if frame.actions.is_empty()
                || frame.tick >= self.tick
                || frame.tick.0 < u64::from(config.input_delay)
                || previous.is_some_and(|p| p >= key)
            {
                return Err(Error::Sequence);
            }
            previous = Some(key);
        }
        let expected = agreed_window(config, self.tick);
        let expected: BTreeSet<_> = expected
            .flat_map(|t| players.iter().map(move |p| (t, *p)))
            .collect();
        let pending: BTreeSet<_> = self.pending.iter().map(|f| (f.tick.0, f.peer)).collect();
        if pending.len() != self.pending.len() {
            return Err(Error::Duplicate);
        }
        for frame in &self.pending {
            frame.shape(config)?;
        }
        if pending != expected {
            return Err(Error::Sequence);
        }
        let mut last = 0;
        for (tick, _) in &self.checkpoints {
            if tick.0 >= self.tick.0
                || !(tick.0 + 1).is_multiple_of(RECOVERY_CHECKPOINT_INTERVAL)
                || (last != 0 && tick.0 <= last)
            {
                return Err(Error::Sequence);
            }
            last = tick.0;
        }
        Ok(())
    }
    /// The exact batch the host delivered at `tick`, rebuilt from the history.
    pub fn batch(&self, config: &SessionConfig, tick: TickIndex) -> Result<TickBatch, Error> {
        if tick >= self.tick {
            return Err(Error::OutOfWindow);
        }
        let delay = u64::from(config.input_delay);
        let frames_at = |at: u64| -> Result<Vec<PeerFrame>, Error> {
            config
                .players()
                .map(|peer| {
                    if at >= self.tick.0 {
                        return self
                            .pending
                            .iter()
                            .find(|f| f.tick.0 == at && f.peer == peer)
                            .cloned()
                            .ok_or(Error::WaitingFor(peer));
                    }
                    Ok(self
                        .history
                        .binary_search_by(|f| (f.tick.0, f.peer).cmp(&(at, peer)))
                        .map(|i| self.history[i].clone())
                        .unwrap_or_else(|_| empty_frame(config, peer, at)))
                })
                .collect()
        };
        Ok(TickBatch {
            session: config.session,
            revision: config.revision,
            work: TickCommand {
                tick,
                command: if tick.0 >= delay {
                    frames_at(tick.0)?
                } else {
                    Vec::new()
                },
            },
            future: frames_at(tick.0 + delay)?,
        })
    }
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.history.len() > MAX_RECOVERY_FRAMES
            || self.pending.len() > MAX_PEERS * 9
            || self.checkpoints.len() > MAX_CHECKPOINTS
            || self.disconnected.len() > MAX_PEERS
        {
            return Err(Error::Bounds);
        }
        let mut w = codec::Writer::default();
        w.bytes(b"W2RS");
        w.short(PROTOCOL_VERSION);
        w.identity(self.session, self.revision);
        w.bytes(&self.config_fingerprint);
        w.wide(self.tick.0);
        w.wide(self.control_serial);
        w.byte(u8::from(self.paused));
        w.byte(self.disconnected.len() as u8);
        for peer in &self.disconnected {
            w.word(peer.0);
        }
        w.word(self.history.len() as u32);
        for frame in &self.history {
            codec::wire_frame(frame)?;
            w.frame(frame);
        }
        w.byte(self.pending.len() as u8);
        for frame in &self.pending {
            codec::wire_frame(frame)?;
            w.frame(frame);
        }
        w.short(self.checkpoints.len() as u16);
        for (tick, digest) in &self.checkpoints {
            w.wide(tick.0);
            w.bytes(digest);
        }
        w.bytes(&self.canonical);
        w.bytes(&self.session_digest);
        let bytes = w.finish();
        if bytes.len() > MAX_RECOVERY_BYTES {
            return Err(Error::Exhausted);
        }
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_RECOVERY_BYTES {
            return Err(Error::Bounds);
        }
        let mut r = codec::Reader::new(bytes);
        if r.take(4)? != b"W2RS" || r.short()? != PROTOCOL_VERSION {
            return Err(Error::Version);
        }
        let (session, revision) = r.identity()?;
        let config_fingerprint = r.array()?;
        let tick = TickIndex(r.wide()?);
        let control_serial = r.wide()?;
        let paused = r.boolean()?;
        let n = r.count(MAX_PEERS)?;
        let mut disconnected = Vec::with_capacity(n);
        for _ in 0..n {
            disconnected.push(PeerId(r.word()?));
        }
        let n = r.word()? as usize;
        if n > MAX_RECOVERY_FRAMES {
            return Err(Error::Bounds);
        }
        let mut history = Vec::with_capacity(n.min(4096));
        for _ in 0..n {
            history.push(r.frame()?);
        }
        let n = r.count(MAX_PEERS * 9)?;
        let mut pending = Vec::with_capacity(n);
        for _ in 0..n {
            pending.push(r.frame()?);
        }
        let n = usize::from(r.short()?);
        if n > MAX_CHECKPOINTS {
            return Err(Error::Bounds);
        }
        let mut checkpoints = Vec::with_capacity(n);
        for _ in 0..n {
            checkpoints.push((TickIndex(r.wide()?), r.array()?));
        }
        let canonical = r.array()?;
        let session_digest = r.array()?;
        r.end()?;
        Ok(Self {
            session,
            revision,
            config_fingerprint,
            tick,
            control_serial,
            paused,
            disconnected,
            history,
            pending,
            checkpoints,
            canonical,
            session_digest,
        })
    }
    /// Split the encoded snapshot into bounded transport messages.
    pub fn chunks(&self) -> Result<Vec<RecoveryChunk>, Error> {
        let bytes = self.encode()?;
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        let count = bytes.len().div_ceil(RECOVERY_CHUNK_BYTES).max(1) as u32;
        Ok((0..count)
            .map(|index| {
                let start = index as usize * RECOVERY_CHUNK_BYTES;
                let end = (start + RECOVERY_CHUNK_BYTES).min(bytes.len());
                RecoveryChunk {
                    session: self.session,
                    revision: self.revision,
                    tick: self.tick,
                    index,
                    count,
                    total: bytes.len() as u32,
                    digest,
                    bytes: bytes[start..end].to_vec(),
                }
            })
            .collect())
    }
}
/// Ticks whose frames were agreed by an earlier batch but not yet delivered
/// when `next` is the next undelivered tick: max(next, delay)..next+delay.
pub(crate) fn agreed_window(config: &SessionConfig, next: TickIndex) -> core::ops::Range<u64> {
    let delay = u64::from(config.input_delay);
    next.0.max(delay)..next.0 + delay
}
fn empty_frame(config: &SessionConfig, peer: PeerId, tick: u64) -> PeerFrame {
    PeerFrame {
        session: config.session,
        revision: config.revision,
        peer,
        observed_tick: TickIndex(tick - u64::from(config.input_delay)),
        tick: TickIndex(tick),
        sequence: tick + 1,
        owner: None,
        actions: Vec::new(),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecoveryChunk {
    pub session: SessionId,
    pub revision: u64,
    pub tick: TickIndex,
    pub index: u32,
    pub count: u32,
    pub total: u32,
    /// SHA-256 of the complete encoded snapshot.
    pub digest: [u8; 32],
    pub bytes: Vec<u8>,
}

/// Reassembles one snapshot from authenticated host chunks, in any order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RecoveryAssembler {
    header: Option<(SessionId, u64, TickIndex, u32, u32, [u8; 32])>,
    parts: BTreeMap<u32, Vec<u8>>,
    received: usize,
}
impl RecoveryAssembler {
    /// Returns the validated snapshot once every chunk has arrived.
    pub fn accept(
        &mut self,
        config: &SessionConfig,
        authenticated: PeerId,
        chunk: RecoveryChunk,
    ) -> Result<Option<RecoverySnapshot>, Error> {
        if authenticated != config.host {
            return Err(Error::HostOnly);
        }
        if chunk.session != config.session {
            return Err(Error::SessionMismatch);
        }
        if chunk.revision != config.revision {
            return Err(Error::RevisionMismatch);
        }
        let header = (
            chunk.session,
            chunk.revision,
            chunk.tick,
            chunk.count,
            chunk.total,
            chunk.digest,
        );
        if chunk.count == 0
            || chunk.count > MAX_RECOVERY_CHUNKS
            || chunk.index >= chunk.count
            || chunk.total as usize > MAX_RECOVERY_BYTES
            || chunk.bytes.len() > RECOVERY_CHUNK_BYTES
            || chunk.total as usize > chunk.count as usize * RECOVERY_CHUNK_BYTES
        {
            return Err(Error::Bounds);
        }
        match self.header {
            // A newer snapshot from the host replaces an incomplete older one.
            Some(current) if current != header => {
                self.parts.clear();
                self.received = 0;
            }
            _ => {}
        }
        self.header = Some(header);
        if self.parts.contains_key(&chunk.index) {
            return Err(Error::Duplicate);
        }
        self.received += chunk.bytes.len();
        if self.received > chunk.total as usize {
            return Err(Error::Bounds);
        }
        self.parts.insert(chunk.index, chunk.bytes);
        if self.parts.len() != chunk.count as usize {
            return Ok(None);
        }
        let mut bytes = Vec::with_capacity(chunk.total as usize);
        for part in self.parts.values() {
            bytes.extend_from_slice(part);
        }
        *self = Self::default();
        if bytes.len() != header.4 as usize || Sha256::digest(&bytes)[..] != header.5 {
            return Err(Error::InitialStateMismatch);
        }
        let snapshot = RecoverySnapshot::decode(&bytes)?;
        if snapshot.tick != header.2 {
            return Err(Error::Sequence);
        }
        snapshot.validate(config)?;
        Ok(Some(snapshot))
    }
}

/// A recovered participant's proof that it reproduced the snapshot state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecoveryConfirm {
    pub session: SessionId,
    pub revision: u64,
    pub peer: PeerId,
    pub tick: TickIndex,
    pub session_digest: [u8; 32],
}
