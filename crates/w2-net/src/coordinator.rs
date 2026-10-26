use crate::*;
use alloc::{
    collections::{BTreeMap, BTreeSet},
    vec::Vec,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Owner {
    pub team: u8,
    pub worm: u8,
    pub turn_revision: u64,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PeerFrame {
    pub session: SessionId,
    pub revision: u64,
    pub peer: PeerId,
    pub observed_tick: TickIndex,
    pub tick: TickIndex,
    /// Exactly tick+1: reordering can be buffered without arrival-order IDs.
    pub sequence: u64,
    pub owner: Option<Owner>,
    /// Existing bounded application command codec, never executable/asset data.
    pub actions: Vec<Vec<u8>>,
}
impl PeerFrame {
    pub(crate) fn shape(&self, config: &SessionConfig) -> Result<(), Error> {
        if self.session != config.session {
            return Err(Error::SessionMismatch);
        }
        if self.revision != config.revision {
            return Err(Error::RevisionMismatch);
        }
        if !config.players().any(|peer| peer == self.peer) {
            return Err(Error::UnauthenticatedPeer);
        }
        if self
            .observed_tick
            .0
            .checked_add(u64::from(config.input_delay))
            != Some(self.tick.0)
            || self.tick.0.checked_add(1) != Some(self.sequence)
        {
            return Err(Error::Sequence);
        }
        if self.actions.len() > MAX_ACTIONS
            || self
                .actions
                .iter()
                .any(|a| a.is_empty() || a.len() > MAX_ACTION_BYTES)
        {
            return Err(Error::Bounds);
        }
        match self.owner {
            Some(owner)
                if !self.actions.is_empty()
                    && config.controls(self.peer, owner.team)
                    && owner.worm < 8 => {}
            None if self.actions.is_empty() => {}
            _ => return Err(Error::OutOfTurn),
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ready {
    pub session: SessionId,
    pub revision: u64,
    pub fingerprint: [u8; 32],
    pub peer: PeerId,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StartBarrier {
    pub session: SessionId,
    pub revision: u64,
    pub fingerprint: [u8; 32],
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TickBatch {
    pub session: SessionId,
    pub revision: u64,
    pub work: TickCommand<Vec<PeerFrame>>,
    /// Newly agreed inputs for current_tick + the frozen input delay.
    /// Every peer retains these; delivery may not rewrite their contents.
    pub future: Vec<PeerFrame>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EndReason {
    HostLeft,
    HostConnectionLost,
    SimulationFault,
    MatchComplete,
    Capacity,
    /// A disconnected player did not return within the host's bounded
    /// reconnect window; the host ended the session (no victory, no AI).
    PlayerUnavailable,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionControl {
    Pause(bool),
    PeerDisconnected {
        peer: PeerId,
        timeout: bool,
    },
    PeerReconnected(PeerId),
    End(EndReason),
    /// Host verdict after a hash report diverged at `tick`. The peer is
    /// treated as disconnected until a verified recovery confirmation.
    PeerDesynchronized {
        peer: PeerId,
        tick: TickIndex,
    },
    /// A non-host player left or missed the reconnect window (#142): the
    /// match continues and every team of that machine surrenders on its
    /// turn, from frames the host orders on the player's behalf.
    Forfeit(PeerId),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControlMessage {
    pub session: SessionId,
    pub revision: u64,
    pub serial: u64,
    /// Control barrier is at the next undelivered simulation tick.
    pub tick: TickIndex,
    pub action: SessionControl,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Lobby,
    Running,
    Ended(EndReason),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Coordinator {
    config: SessionConfig,
    local: PeerId,
    phase: Phase,
    ready: BTreeSet<PeerId>,
    next_tick: TickIndex,
    paused: bool,
    disconnected: BTreeSet<PeerId>,
    /// Players whose machine forfeited; the host frames for them.
    forfeited: BTreeSet<PeerId>,
    control_serial: u64,
    frames: BTreeMap<(TickIndex, PeerId), PeerFrame>,
}
impl Coordinator {
    pub fn new(config: SessionConfig, local: PeerId) -> Result<Self, Error> {
        config.validate()?;
        if !config.peers.contains(&local) {
            return Err(Error::UnauthenticatedPeer);
        }
        Ok(Self {
            config,
            local,
            phase: Phase::Lobby,
            ready: BTreeSet::new(),
            next_tick: TickIndex(0),
            paused: false,
            disconnected: BTreeSet::new(),
            forfeited: BTreeSet::new(),
            control_serial: 0,
            frames: BTreeMap::new(),
        })
    }
    pub fn config(&self) -> &SessionConfig {
        &self.config
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn next_tick(&self) -> TickIndex {
        self.next_tick
    }
    pub fn paused(&self) -> bool {
        self.paused
    }
    pub fn is_host(&self) -> bool {
        self.local == self.config.host
    }
    pub fn local_peer(&self) -> PeerId {
        self.local
    }
    pub fn control_serial(&self) -> u64 {
        self.control_serial
    }
    pub fn disconnected(&self) -> impl Iterator<Item = PeerId> + '_ {
        self.disconnected.iter().copied()
    }
    /// Frames agreed by earlier batches but not yet delivered, in tick/peer
    /// order. The host's merely queued future frames are excluded.
    pub fn agreed_pending(&self) -> Vec<PeerFrame> {
        let window = integrity::agreed_window(&self.config, self.next_tick);
        self.frames
            .iter()
            .filter(|((tick, _), _)| window.contains(&tick.0))
            .map(|(_, frame)| frame.clone())
            .collect()
    }
    /// A spectator (#143): not one of the session's peers, so it never
    /// readies, sends frames or holds a turn, and nobody waits for it. It
    /// runs from tick zero and only the host's batches and controls advance
    /// it; a spectator joining a running match recovers through
    /// [`Self::for_recovery`] instead.
    pub fn observe(config: SessionConfig, local: PeerId) -> Result<Self, Error> {
        config.validate()?;
        if local.0 == 0 || config.peers.contains(&local) {
            return Err(Error::UnauthenticatedPeer);
        }
        Ok(Self {
            ready: config.peers.iter().copied().collect(),
            config,
            local,
            phase: Phase::Running,
            next_tick: TickIndex(0),
            paused: false,
            disconnected: BTreeSet::new(),
            forfeited: BTreeSet::new(),
            control_serial: 0,
            frames: BTreeMap::new(),
        })
    }
    /// Whether this coordinator only watches (see [`Self::observe`]).
    pub fn is_observer(&self) -> bool {
        !self.config.peers.contains(&self.local)
    }
    /// A replica rebuilding from a recovery snapshot: running from tick zero
    /// with the same frozen configuration, so only host batches advance it.
    /// A spectator that is not a peer recovers as an observer.
    pub fn for_recovery(config: SessionConfig, local: PeerId) -> Result<Self, Error> {
        if !config.peers.contains(&local) {
            return Self::observe(config, local);
        }
        let mut coordinator = Self::new(config, local)?;
        if coordinator.is_host() {
            return Err(Error::HostOnly);
        }
        coordinator.ready = coordinator.config.peers.iter().copied().collect();
        coordinator.phase = Phase::Running;
        Ok(coordinator)
    }
    /// Adopt the snapshot's control state once every agreed tick is replayed.
    pub fn finish_recovery(&mut self, snapshot: &RecoverySnapshot) -> Result<(), Error> {
        snapshot.validate(&self.config)?;
        self.running()?;
        if self.is_host() {
            return Err(Error::HostOnly);
        }
        if self.next_tick != snapshot.tick || self.agreed_pending() != snapshot.pending {
            return Err(Error::Sequence);
        }
        self.control_serial = snapshot.control_serial;
        self.paused = snapshot.paused;
        self.disconnected = snapshot.disconnected.iter().copied().collect();
        Ok(())
    }
    /// Excludes uncommitted packets, arrival order and local/spectator identity.
    /// It covers the shared delivered session state beside the sim checkpoint.
    pub fn checkpoint_digest(&self) -> Result<[u8; 32], Error> {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        hash.update(self.config.fingerprint()?);
        hash.update(self.next_tick.0.to_le_bytes());
        hash.update(self.control_serial.to_le_bytes());
        hash.update([u8::from(self.paused)]);
        hash.update(match self.phase {
            Phase::Lobby => [0, 0],
            Phase::Running => [1, 0],
            Phase::Ended(reason) => [2, crate::codec::end_code(reason)],
        });
        hash.update([u8::try_from(self.disconnected.len()).map_err(|_| Error::Bounds)?]);
        for peer in &self.disconnected {
            hash.update(peer.0.to_le_bytes());
        }
        let committed: Vec<_> = self
            .frames
            .values()
            .filter(|frame| frame.observed_tick < self.next_tick)
            .collect();
        hash.update(
            u16::try_from(committed.len())
                .map_err(|_| Error::Bounds)?
                .to_le_bytes(),
        );
        for frame in committed {
            let bytes = Message::Frame(frame.clone()).encode()?;
            hash.update(
                u16::try_from(bytes.len())
                    .map_err(|_| Error::Bounds)?
                    .to_le_bytes(),
            );
            hash.update(bytes);
        }
        Ok(hash.finalize().into())
    }
    fn host(&self, authenticated: PeerId) -> Result<(), Error> {
        if authenticated != self.config.host {
            return Err(Error::HostOnly);
        }
        Ok(())
    }
    fn running(&self) -> Result<(), Error> {
        match self.phase {
            Phase::Running => Ok(()),
            Phase::Lobby => Err(Error::NotRunning),
            Phase::Ended(_) => Err(Error::Ended),
        }
    }
    fn identity(&self, session: SessionId, revision: u64) -> Result<(), Error> {
        if session != self.config.session {
            return Err(Error::SessionMismatch);
        }
        if revision != self.config.revision {
            return Err(Error::RevisionMismatch);
        }
        Ok(())
    }
    /// Local compatibility must be checked for this exact revision.
    pub fn ready_message(
        &self,
        rules: RulesIdentity,
        assets: &[AssetIdentity],
        initial: [u8; 32],
    ) -> Result<Ready, Error> {
        if self.phase != Phase::Lobby {
            return Err(Error::AlreadyStarted);
        }
        self.config.check_local(rules, assets, initial)?;
        Ok(Ready {
            session: self.config.session,
            revision: self.config.revision,
            fingerprint: self.config.fingerprint()?,
            peer: self.local,
        })
    }
    pub fn accept_ready(&mut self, authenticated: PeerId, ready: Ready) -> Result<(), Error> {
        if self.phase != Phase::Lobby {
            return Err(Error::AlreadyStarted);
        }
        self.identity(ready.session, ready.revision)?;
        if authenticated != ready.peer || !self.config.peers.contains(&authenticated) {
            return Err(Error::UnauthenticatedPeer);
        }
        if ready.fingerprint != self.config.fingerprint()? {
            return Err(Error::InitialStateMismatch);
        }
        if !self.ready.insert(authenticated) {
            return Err(Error::Duplicate);
        }
        Ok(())
    }
    pub fn start_barrier(&self) -> Result<StartBarrier, Error> {
        if !self.is_host() {
            return Err(Error::HostOnly);
        }
        if self.phase != Phase::Lobby {
            return Err(Error::AlreadyStarted);
        }
        if self.ready.len() != self.config.peers.len() {
            return Err(Error::NotReady);
        }
        Ok(StartBarrier {
            session: self.config.session,
            revision: self.config.revision,
            fingerprint: self.config.fingerprint()?,
        })
    }
    pub fn accept_start(
        &mut self,
        authenticated: PeerId,
        barrier: StartBarrier,
    ) -> Result<(), Error> {
        self.host(authenticated)?;
        if self.phase != Phase::Lobby {
            return Err(Error::AlreadyStarted);
        }
        self.identity(barrier.session, barrier.revision)?;
        if !self.ready.contains(&self.local) {
            return Err(Error::NotReady);
        }
        if self.is_host() && self.ready.len() != self.config.peers.len() {
            return Err(Error::NotReady);
        }
        if barrier.fingerprint != self.config.fingerprint()? {
            return Err(Error::InitialStateMismatch);
        }
        self.phase = Phase::Running;
        Ok(())
    }
    /// Players whose machine forfeited (see [`SessionControl::Forfeit`]).
    pub fn forfeited(&self) -> impl Iterator<Item = PeerId> + '_ {
        self.forfeited.iter().copied()
    }
    /// Host: the frame a forfeited player would have sent for the next
    /// delayed tick, carrying `actions` (its surrender) only on its turn.
    pub fn forfeit_frame(
        &self,
        peer: PeerId,
        owner: Option<Owner>,
        actions: Vec<Vec<u8>>,
    ) -> Result<PeerFrame, Error> {
        if !self.is_host() {
            return Err(Error::HostOnly);
        }
        if !self.forfeited.contains(&peer) {
            return Err(Error::UnauthenticatedPeer);
        }
        self.frame_for(peer, self.first_open_tick()?, owner, actions)
    }
    /// Each player supplies even an empty frame. Missing frames stall; local
    /// render rate, wall time and arrival order never manufacture simulation.
    pub fn make_frame(
        &self,
        owner: Option<Owner>,
        actions: Vec<Vec<u8>>,
    ) -> Result<PeerFrame, Error> {
        self.frame_for(self.local, self.first_open_tick()?, owner, actions)
    }
    /// This player's frame for a later `tick` in the open window, sent ahead
    /// so the host never waits a round trip per tick. `observed_tick` stays
    /// `tick - input_delay`; the owner is whatever this peer last saw, and
    /// the delivered tick rejects it as stale if the turn moved on.
    pub fn make_frame_at(
        &self,
        tick: TickIndex,
        owner: Option<Owner>,
        actions: Vec<Vec<u8>>,
    ) -> Result<PeerFrame, Error> {
        if tick < self.first_open_tick()? || tick.0.saturating_sub(self.next_tick.0) >= FUTURE_TICKS
        {
            return Err(Error::OutOfWindow);
        }
        self.frame_for(self.local, tick, owner, actions)
    }
    /// The earliest tick no batch has agreed yet: next_tick + input_delay.
    pub fn first_open_tick(&self) -> Result<TickIndex, Error> {
        Ok(TickIndex(
            self.next_tick
                .0
                .checked_add(u64::from(self.config.input_delay))
                .ok_or(Error::Exhausted)?,
        ))
    }
    /// The running frame `peer` sends for `tick`.
    fn frame_for(
        &self,
        peer: PeerId,
        tick: TickIndex,
        owner: Option<Owner>,
        actions: Vec<Vec<u8>>,
    ) -> Result<PeerFrame, Error> {
        self.running()?;
        let frame = PeerFrame {
            session: self.config.session,
            revision: self.config.revision,
            peer,
            observed_tick: TickIndex(
                tick.0
                    .checked_sub(u64::from(self.config.input_delay))
                    .ok_or(Error::Sequence)?,
            ),
            tick,
            sequence: tick.0.checked_add(1).ok_or(Error::Exhausted)?,
            owner,
            actions,
        };
        frame.shape(&self.config)?;
        Ok(frame)
    }
    /// Host: accept a frame for any tick not yet agreed, up to FUTURE_TICKS
    /// ahead. Its owner is checked when its tick is delivered, not here: a
    /// frame sent ahead may name a turn that has since ended.
    pub fn queue_frame(&mut self, authenticated: PeerId, frame: PeerFrame) -> Result<(), Error> {
        if !self.is_host() {
            return Err(Error::HostOnly);
        }
        self.running()?;
        frame.shape(&self.config)?;
        if authenticated != frame.peer {
            return Err(Error::UnauthenticatedPeer);
        }
        if self.disconnected.contains(&authenticated) {
            return Err(Error::Disconnected);
        }
        if frame.tick < self.first_open_tick()?
            || frame.tick.0.saturating_sub(self.next_tick.0) >= FUTURE_TICKS
        {
            return Err(Error::OutOfWindow);
        }
        let key = (frame.tick, authenticated);
        if let Some(held) = self.frames.get(&key) {
            // The empty frame a player sends for a tick that its earlier
            // input already took (see [`Self::place_input`]) changes nothing.
            if frame.actions.is_empty() && !held.actions.is_empty() {
                return Ok(());
            }
            return Err(Error::Duplicate);
        }
        if self.frames.len() >= MAX_PEERS * FUTURE_TICKS as usize {
            return Err(Error::Bounds);
        }
        self.frames.insert(key, frame);
        Ok(())
    }
    /// Host: place a player's input (#85). A joiner's frames sent ahead are
    /// empty, so the host never waits for them; its input follows separately,
    /// made for the earliest tick it knew to be open. The input takes this
    /// player's frame for the earliest tick at or after that one which no
    /// batch has agreed or ordered and which holds none of its input yet:
    /// it replaces an empty frame sent ahead, or past the player's last frame
    /// is queued there, and the empty frame sent later for that tick is
    /// absorbed. Input that arrives after its tick was ordered therefore lands
    /// in the next unordered tick, once; agreed frames never change. Every
    /// peer learns the result only from the host's batches. Returns the tick.
    pub fn place_input(
        &mut self,
        authenticated: PeerId,
        frame: PeerFrame,
    ) -> Result<TickIndex, Error> {
        if !self.is_host() {
            return Err(Error::HostOnly);
        }
        self.running()?;
        frame.shape(&self.config)?;
        if authenticated != frame.peer {
            return Err(Error::UnauthenticatedPeer);
        }
        if self.disconnected.contains(&authenticated) {
            return Err(Error::Disconnected);
        }
        if frame.actions.is_empty() {
            return Err(Error::Sequence);
        }
        let mut tick = frame.tick.max(self.first_open_tick()?);
        loop {
            if tick.0.saturating_sub(self.next_tick.0) >= FUTURE_TICKS {
                return Err(Error::OutOfWindow);
            }
            match self.frames.get(&(tick, authenticated)) {
                Some(held) if !held.actions.is_empty() => {
                    tick = tick.checked_next().ok_or(Error::Exhausted)?;
                }
                held => {
                    if held.is_none() && self.frames.len() >= MAX_PEERS * FUTURE_TICKS as usize {
                        return Err(Error::Bounds);
                    }
                    let placed = self.frame_for(authenticated, tick, frame.owner, frame.actions)?;
                    self.frames.insert((tick, authenticated), placed);
                    return Ok(tick);
                }
            }
        }
    }
    /// Host: the latest tick holding `peer`'s frame. How far it runs past
    /// the tick being ordered is how early that player's frames arrive.
    pub fn queued_through(&self, peer: PeerId) -> Option<TickIndex> {
        self.frames
            .keys()
            .rev()
            .find(|(_, held)| *held == peer)
            .map(|(tick, _)| *tick)
    }
    pub fn prepare_tick(&self) -> Result<TickBatch, Error> {
        if !self.is_host() {
            return Err(Error::HostOnly);
        }
        self.running()?;
        if self.paused {
            return Err(Error::Paused);
        }
        let mut frames = Vec::new();
        let future_tick = self.first_open_tick()?;
        let mut future = Vec::new();
        for peer in self.config.players() {
            future.push(
                self.frames
                    .get(&(future_tick, peer))
                    .ok_or(Error::WaitingFor(peer))?
                    .clone(),
            );
        }
        if self.next_tick.0 >= u64::from(self.config.input_delay) {
            for peer in self.config.players() {
                frames.push(
                    self.frames
                        .get(&(self.next_tick, peer))
                        .ok_or(Error::WaitingFor(peer))?
                        .clone(),
                );
            }
        }
        let batch = TickBatch {
            session: self.config.session,
            revision: self.config.revision,
            work: TickCommand {
                tick: self.next_tick,
                command: frames,
            },
            future,
        };
        self.validate_tick(self.config.host, &batch)?;
        Ok(batch)
    }
    /// The wire leaves out the frames a batch delivers (#80): each was agreed
    /// by an earlier batch's future frames, or without input delay is one of
    /// this batch's own, so every peer already holds it. Returns the complete
    /// batch when frames had to be restored; validation still checks it.
    pub fn restore_work(&self, batch: &TickBatch) -> Option<TickBatch> {
        let delay = u64::from(self.config.input_delay);
        if !batch.work.command.is_empty()
            || batch.work.tick != self.next_tick
            || batch.work.tick.0 < delay
        {
            return None;
        }
        let command = self
            .config
            .players()
            .map(|peer| {
                if delay == 0 {
                    batch
                        .future
                        .iter()
                        .find(|frame| frame.peer == peer)
                        .cloned()
                } else {
                    self.frames.get(&(batch.work.tick, peer)).cloned()
                }
            })
            .collect::<Option<Vec<_>>>()?;
        if command.is_empty() {
            return None;
        }
        let mut complete = batch.clone();
        complete.work.command = command;
        Some(complete)
    }
    /// Read-only preflight; malformed packets cannot partly advance authority.
    pub fn validate_tick(&self, authenticated: PeerId, batch: &TickBatch) -> Result<(), Error> {
        self.host(authenticated)?;
        self.running()?;
        if self.paused {
            return Err(Error::Paused);
        }
        self.identity(batch.session, batch.revision)?;
        if batch.work.tick != self.next_tick {
            return Err(Error::Sequence);
        }
        self.next_tick.checked_next().ok_or(Error::Exhausted)?;
        let players: Vec<_> = self.config.players().collect();
        let future_tick = self.first_open_tick()?;
        if batch.future.len() != players.len() {
            return Err(Error::NotReady);
        }
        for (frame, peer) in batch.future.iter().zip(&players) {
            frame.shape(&self.config)?;
            if frame.peer != *peer
                || frame.observed_tick != self.next_tick
                || frame.tick != future_tick
            {
                return Err(Error::Sequence);
            }
            if self.disconnected.contains(peer) {
                return Err(Error::Disconnected);
            }
            if self.is_host() && self.frames.get(&(future_tick, *peer)) != Some(frame) {
                return Err(Error::Sequence);
            }
        }
        if self.next_tick.0 < u64::from(self.config.input_delay) {
            if !batch.work.command.is_empty() {
                return Err(Error::OutOfWindow);
            }
        } else {
            if batch.work.command.len() != players.len() {
                return Err(Error::NotReady);
            }
            for (frame, peer) in batch.work.command.iter().zip(players) {
                frame.shape(&self.config)?;
                if frame.peer != peer || frame.tick != self.next_tick {
                    return Err(Error::Sequence);
                }
                if self.disconnected.contains(&peer) {
                    return Err(Error::Disconnected);
                }
                let agreed = if self.config.input_delay == 0 {
                    batch.future.iter().find(|future| future.peer == peer)
                } else {
                    self.frames.get(&(self.next_tick, peer))
                };
                if agreed != Some(frame) {
                    return Err(Error::Sequence);
                }
            }
        }
        Ok(())
    }
    /// Call only after the normal client's sole tick transaction succeeded.
    pub fn acknowledge_tick(
        &mut self,
        authenticated: PeerId,
        batch: &TickBatch,
    ) -> Result<(), Error> {
        self.validate_tick(authenticated, batch)?;
        let delivered = self.next_tick;
        for frame in &batch.future {
            self.frames.insert((frame.tick, frame.peer), frame.clone());
        }
        self.next_tick = self.next_tick.checked_next().ok_or(Error::Exhausted)?;
        self.frames.retain(|(tick, _), _| *tick > delivered);
        Ok(())
    }
    pub fn control_message(&self, action: SessionControl) -> Result<ControlMessage, Error> {
        if !self.is_host() {
            return Err(Error::HostOnly);
        }
        self.running()?;
        Ok(ControlMessage {
            session: self.config.session,
            revision: self.config.revision,
            serial: self.control_serial.checked_add(1).ok_or(Error::Exhausted)?,
            tick: self.next_tick,
            action,
        })
    }
    pub fn accept_control(
        &mut self,
        authenticated: PeerId,
        message: ControlMessage,
    ) -> Result<(), Error> {
        self.host(authenticated)?;
        self.running()?;
        self.identity(message.session, message.revision)?;
        if self.control_serial.checked_add(1) != Some(message.serial)
            || message.tick != self.next_tick
        {
            return Err(Error::Sequence);
        }
        match message.action {
            SessionControl::Pause(false)
                if self
                    .config
                    .players()
                    .any(|p| self.disconnected.contains(&p)) =>
            {
                return Err(Error::Disconnected);
            }
            SessionControl::Pause(value) => self.paused = value,
            SessionControl::PeerDisconnected { peer, .. } => {
                if !self.config.peers.contains(&peer) {
                    return Err(Error::UnauthenticatedPeer);
                }
                if peer == self.config.host {
                    self.phase = Phase::Ended(EndReason::HostConnectionLost);
                    self.paused = true;
                } else {
                    self.disconnected.insert(peer);
                    self.paused = true;
                    self.drop_unagreed(peer)?;
                }
            }
            SessionControl::PeerDesynchronized { peer, tick } => {
                if !self.config.peers.contains(&peer) || peer == self.config.host {
                    return Err(Error::UnauthenticatedPeer);
                }
                if tick >= self.next_tick {
                    return Err(Error::Sequence);
                }
                self.disconnected.insert(peer);
                self.paused = true;
                self.drop_unagreed(peer)?;
            }
            SessionControl::PeerReconnected(peer) => {
                if peer == self.config.host || !self.disconnected.contains(&peer) {
                    return Err(Error::Disconnected);
                }
                self.disconnected.remove(&peer);
            }
            SessionControl::Forfeit(peer) => {
                if peer == self.config.host || !self.config.peers.contains(&peer) {
                    return Err(Error::UnauthenticatedPeer);
                }
                self.disconnected.remove(&peer);
                self.forfeited.insert(peer);
                self.drop_unagreed(peer)?;
            }
            SessionControl::End(reason) => {
                self.phase = Phase::Ended(reason);
                self.paused = true;
            }
        }
        self.control_serial = message.serial;
        Ok(())
    }
    /// Host: forget `peer`'s queued frames that no batch has agreed, so a
    /// recovered peer (or the host framing a forfeit) starts afresh at the
    /// first open tick. Replicas only hold agreed frames, so this is a no-op
    /// there and the shared checkpoint digest is unchanged.
    fn drop_unagreed(&mut self, peer: PeerId) -> Result<(), Error> {
        let open = self.first_open_tick()?;
        self.frames
            .retain(|(tick, frame_peer), _| *frame_peer != peer || *tick < open);
        Ok(())
    }
    /// Trusted local transport/lifecycle observation, never a peer wire vote.
    pub fn stop_local(&mut self, reason: EndReason) {
        if matches!(self.phase, Phase::Ended(_)) {
            return;
        }
        self.phase = Phase::Ended(reason);
        self.paused = true;
        self.frames.clear();
    }
}
