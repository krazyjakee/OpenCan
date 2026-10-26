use super::*;
use crate::hotseat_match::NormalHotseatRuntime;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use w2_net::{
    CapturedTick, Coordinator, DesyncCapture, Divergence, EndReason, HashLedger, HashReport, Owner,
    PeerFrame, PeerId, Phase, RecoveryConfirm, RecoverySnapshot, SessionControl, TickBatch,
};
mod presentation;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CommandDecision {
    Accepted,
    StaleOwner,
    Rejected(String),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NetworkTickReport {
    pub tick: w2_sim::TickIndex,
    pub decisions: Vec<(PeerId, usize, CommandDecision)>,
    pub canonical_digest: [u8; 32],
    pub session_digest: [u8; 32],
    pub finished: bool,
    /// This participant's completed hash window; the transport sends it to
    /// the host (or the host to every peer) on the reliable channel.
    pub hash_report: Option<HashReport>,
}
pub struct NetworkMatch {
    runtime: NormalHotseatRuntime,
    identity: LocalMatchIdentity,
    coordinator: Coordinator,
    integrity: Integrity,
}
/// Bounded local evidence: recent tick provenance for desync capture and the
/// complete agreed command history for recovery snapshots.
struct Integrity {
    ledger: HashLedger,
    recent: VecDeque<CapturedTick>,
    history: Vec<PeerFrame>,
    checkpoints: Vec<(w2_sim::TickIndex, [u8; 32])>,
    recovery_exhausted: bool,
    desynchronized: Option<Divergence>,
}
impl Integrity {
    fn new(coordinator: &Coordinator) -> Result<Self, NetworkError> {
        Ok(Self {
            ledger: if coordinator.is_observer() {
                HashLedger::observing(
                    coordinator.config(),
                    coordinator.local_peer(),
                    w2_net::TickIndex(0),
                )?
            } else {
                HashLedger::new(coordinator.config(), coordinator.local_peer())?
            },
            recent: VecDeque::new(),
            history: Vec::new(),
            checkpoints: Vec::new(),
            recovery_exhausted: false,
            desynchronized: None,
        })
    }
}
impl NetworkMatch {
    pub(super) fn from_prepared(
        runtime: NormalHotseatRuntime,
        identity: LocalMatchIdentity,
        coordinator: Coordinator,
    ) -> Result<Self, NetworkError> {
        Ok(Self {
            integrity: Integrity::new(&coordinator)?,
            runtime,
            identity,
            coordinator,
        })
    }
    /// Read-only observations; callers cannot bypass lockstep via logic(),
    /// direct action(), focus-loss Cancel or a display-time scheduler.
    pub fn runtime(&self) -> &NormalHotseatRuntime {
        &self.runtime
    }
    /// Divergence injection for integrity tests; never a production route.
    #[cfg(test)]
    pub(crate) fn runtime_mut_for_test(&mut self) -> &mut NormalHotseatRuntime {
        &mut self.runtime
    }
    pub fn coordinator(&self) -> &Coordinator {
        &self.coordinator
    }
    pub fn identity(&self) -> &LocalMatchIdentity {
        &self.identity
    }
    /// Display elapsed controls only the independent camera/palette clock.
    /// It cannot create BASE events, gameplay input or lockstep work.
    pub fn draw(
        &mut self,
        ui: &mut w2_ui::Ui,
        display_elapsed: std::time::Duration,
    ) -> Result<(), NetworkError> {
        self.bind_stock_visibility();
        self.runtime
            .network_draw_readonly(ui, display_elapsed)
            .map_err(NetworkError::Presentation)
    }
    pub fn owner(&self) -> Option<Owner> {
        let turn = &self.runtime.core().turn;
        turn.active.map(|(team, worm)| Owner {
            team,
            worm,
            turn_revision: turn.revision,
        })
    }
    /// Whether this participant's player controls the team whose turn it is.
    pub fn holds_turn(&self) -> bool {
        let coordinator = &self.coordinator;
        self.owner().is_some_and(|owner| {
            coordinator
                .config()
                .controls(coordinator.local_peer(), owner.team)
        })
    }
    pub fn ready(&self) -> Result<w2_net::Ready, NetworkError> {
        Ok(self.coordinator.ready_message(
            self.identity.rules,
            &self.identity.assets,
            self.identity.initial_state,
        )?)
    }
    pub fn accept_ready(
        &mut self,
        authenticated: PeerId,
        ready: w2_net::Ready,
    ) -> Result<(), NetworkError> {
        Ok(self.coordinator.accept_ready(authenticated, ready)?)
    }
    pub fn start_barrier(&self) -> Result<w2_net::StartBarrier, NetworkError> {
        Ok(self.coordinator.start_barrier()?)
    }
    pub fn accept_start(
        &mut self,
        authenticated: PeerId,
        start: w2_net::StartBarrier,
    ) -> Result<(), NetworkError> {
        Ok(self.coordinator.accept_start(authenticated, start)?)
    }
    pub fn make_frame(&self, actions: &[w2_replay::Action]) -> Result<PeerFrame, NetworkError> {
        self.make_frame_at(self.coordinator.first_open_tick()?, actions)
    }
    /// This player's frame for a later open `tick` (see
    /// [`Coordinator::make_frame_at`]).
    pub fn make_frame_at(
        &self,
        tick: w2_net::TickIndex,
        actions: &[w2_replay::Action],
    ) -> Result<PeerFrame, NetworkError> {
        if actions.len() > w2_net::MAX_ACTIONS {
            return Err(w2_net::Error::Bounds.into());
        }
        let mut bytes = Vec::with_capacity(actions.len());
        for action in actions {
            let packet = action
                .encode_packet()
                .map_err(|e| NetworkError::Command(e.to_string()))?;
            checked_action(&packet)?;
            bytes.push(packet);
        }
        Ok(self.coordinator.make_frame_at(
            tick,
            if actions.is_empty() {
                None
            } else {
                self.owner()
            },
            bytes,
        )?)
    }
    /// Host: a forfeited player's frame for the next tick (#142): its
    /// surrender when one of its teams holds the turn, otherwise empty.
    pub fn forfeit_frame(&self, peer: PeerId) -> Result<PeerFrame, NetworkError> {
        let owner = self.owner();
        let turn = owner.is_some_and(|owner| self.coordinator.config().controls(peer, owner.team));
        let actions = if turn {
            let packet = w2_replay::Action::Surrender
                .encode_packet()
                .map_err(|e| NetworkError::Command(e.to_string()))?;
            checked_action(&packet)?;
            vec![packet]
        } else {
            Vec::new()
        };
        Ok(self
            .coordinator
            .forfeit_frame(peer, if turn { owner } else { None }, actions)?)
    }
    pub fn queue_frame(
        &mut self,
        authenticated: PeerId,
        frame: PeerFrame,
    ) -> Result<(), NetworkError> {
        if frame.actions.len() > w2_net::MAX_ACTIONS {
            return Err(w2_net::Error::Bounds.into());
        }
        for action in &frame.actions {
            checked_action(action)?;
        }
        Ok(self.coordinator.queue_frame(authenticated, frame)?)
    }
    /// Host: place a joiner's input in the earliest unordered tick (see
    /// [`Coordinator::place_input`]).
    pub fn place_input(
        &mut self,
        authenticated: PeerId,
        frame: PeerFrame,
    ) -> Result<w2_net::TickIndex, NetworkError> {
        for action in &frame.actions {
            checked_action(action)?;
        }
        Ok(self.coordinator.place_input(authenticated, frame)?)
    }
    pub fn prepare_tick(&self) -> Result<TickBatch, NetworkError> {
        Ok(self.coordinator.prepare_tick()?)
    }
    pub fn control_message(
        &self,
        action: SessionControl,
    ) -> Result<w2_net::ControlMessage, NetworkError> {
        Ok(self.coordinator.control_message(action)?)
    }
    pub fn accept_control(
        &mut self,
        authenticated: PeerId,
        message: w2_net::ControlMessage,
    ) -> Result<(), NetworkError> {
        Ok(self.coordinator.accept_control(authenticated, message)?)
    }
    /// Confirmation belongs to the authenticated transport's lifecycle, not
    /// elapsed draw time or an untrusted peer claiming that the host vanished.
    pub fn confirmed_host_loss(&mut self) {
        self.coordinator.stop_local(EndReason::HostConnectionLost);
    }
    pub fn canonical_digest(&self) -> Result<[u8; 32], NetworkError> {
        Ok(Sha256::digest(
            self.runtime
                .canonical_payload()
                .map_err(NetworkError::Simulation)?,
        )
        .into())
    }
    pub fn session_digest(&self) -> Result<[u8; 32], NetworkError> {
        self.session_digest_from_canonical(self.canonical_digest()?)
    }
    fn session_digest_from_canonical(&self, canonical: [u8; 32]) -> Result<[u8; 32], NetworkError> {
        let mut digest = Sha256::new();
        digest.update(self.coordinator.checkpoint_digest()?);
        digest.update(canonical);
        Ok(digest.finalize().into())
    }
    pub fn accept_tick(
        &mut self,
        authenticated: PeerId,
        batch: &TickBatch,
    ) -> Result<NetworkTickReport, NetworkError> {
        if self.integrity.desynchronized.is_some() {
            return Err(w2_net::Error::Desynchronized.into());
        }
        let restored = self.coordinator.restore_work(batch);
        let batch = restored.as_ref().unwrap_or(batch);
        self.coordinator.validate_tick(authenticated, batch)?;
        if self.runtime.input_context().tick != batch.work.tick {
            self.coordinator.stop_local(EndReason::SimulationFault);
            return Err(NetworkError::Simulation(
                "Normal match and lockstep tick disagree.".into(),
            ));
        }
        // Validate the WHOLE bounded packet before any accepted input changes
        // the runtime. Malformed and privileged payloads cannot partly apply.
        for frame in &batch.future {
            for bytes in &frame.actions {
                checked_action(bytes)?;
            }
        }
        let decoded: Vec<Vec<w2_replay::Action>> = batch
            .work
            .command
            .iter()
            .map(|frame| {
                frame
                    .actions
                    .iter()
                    .map(|bytes| checked_action(bytes))
                    .collect()
            })
            .collect::<Result<_, _>>()?;
        let mut decisions = Vec::new();
        for (frame, actions) in batch.work.command.iter().zip(decoded) {
            for (index, action) in actions.into_iter().enumerate() {
                // A turn can change during configured input delay. Such input
                // is explicitly rejected rather than redirected to a new worm.
                let decision = if frame.owner != self.owner() {
                    CommandDecision::StaleOwner
                } else {
                    let before = self
                        .runtime
                        .canonical_payload()
                        .map_err(NetworkError::Simulation)?;
                    match self.runtime.network_action(action) {
                        Ok(()) => CommandDecision::Accepted,
                        Err(error) => {
                            if self
                                .runtime
                                .canonical_payload()
                                .map_err(NetworkError::Simulation)?
                                != before
                            {
                                self.coordinator.stop_local(EndReason::SimulationFault);
                                return Err(NetworkError::Simulation("Rejected normal command changed authoritative state; session stopped.".into()));
                            }
                            CommandDecision::Rejected(error)
                        }
                    }
                };
                decisions.push((frame.peer, index, decision));
            }
        }
        match self.runtime.advance_ticks(1) {
            Ok(1) => {}
            Ok(_) => {
                self.coordinator.stop_local(EndReason::SimulationFault);
                return Err(NetworkError::Simulation(
                    "Normal runtime did not commit the ordered network tick.".into(),
                ));
            }
            Err(error) => {
                self.coordinator.stop_local(EndReason::SimulationFault);
                return Err(NetworkError::Simulation(error));
            }
        }
        self.coordinator.acknowledge_tick(authenticated, batch)?;
        let finished = self.runtime.core().turn.outcome.is_some();
        if finished {
            self.coordinator.stop_local(EndReason::MatchComplete);
        }
        let canonical_digest = self.canonical_digest()?;
        let session_digest = self.session_digest_from_canonical(canonical_digest)?;
        let hash_report = self.record_integrity(batch, canonical_digest, session_digest)?;
        Ok(NetworkTickReport {
            tick: batch.work.tick,
            decisions,
            canonical_digest,
            session_digest,
            finished,
            hash_report,
        })
    }
    fn record_integrity(
        &mut self,
        batch: &TickBatch,
        canonical_digest: [u8; 32],
        session_digest: [u8; 32],
    ) -> Result<Option<HashReport>, NetworkError> {
        let tick = batch.work.tick;
        let random = self.runtime.core().movement().random();
        let integrity = &mut self.integrity;
        integrity.recent.push_back(CapturedTick {
            tick,
            session_digest,
            canonical_digest,
            rng: [random.state_1138, random.state_113c, random.state_30c8],
            commands: batch.work.command.clone(),
        });
        while integrity.recent.len() as u64 > w2_net::HASH_RETENTION {
            integrity.recent.pop_front();
        }
        let nonempty = batch.work.command.iter().filter(|f| !f.actions.is_empty());
        if tick.0 >= w2_net::MAX_RECOVERY_TICKS
            || integrity.history.len() + nonempty.clone().count() > w2_net::MAX_RECOVERY_FRAMES
        {
            // The match continues; only a recovery snapshot becomes unavailable.
            integrity.recovery_exhausted = true;
            integrity.history.clear();
            integrity.checkpoints.clear();
        }
        if !integrity.recovery_exhausted {
            integrity.history.extend(nonempty.cloned());
            if (tick.0 + 1).is_multiple_of(w2_net::RECOVERY_CHECKPOINT_INTERVAL) {
                integrity.checkpoints.push((tick, canonical_digest));
            }
        }
        let report = integrity.ledger.record(tick, session_digest)?;
        self.latch_host_divergence();
        Ok(report)
    }
    /// A replica whose state differs from the host stops advancing at once.
    fn latch_host_divergence(&mut self) {
        let host = self.coordinator.config().host;
        if !self.coordinator.is_host()
            && self.integrity.desynchronized.is_none()
            && let Some(divergence) = self.integrity.ledger.divergence(host)
        {
            self.integrity.desynchronized = Some(divergence);
        }
    }
    /// Compare an authenticated peer's hash window. Returns that peer's first
    /// divergence once known. The host then issues PeerDesynchronized.
    pub fn accept_hash(
        &mut self,
        authenticated: PeerId,
        report: HashReport,
    ) -> Result<Option<Divergence>, NetworkError> {
        self.integrity.ledger.accept_report(authenticated, report)?;
        self.latch_host_divergence();
        Ok(self.integrity.ledger.divergence(authenticated))
    }
    pub fn desynchronized(&self) -> Option<Divergence> {
        self.integrity.desynchronized
    }
    /// Bounded first-divergence diagnostic: digests, agreed commands, RNG and
    /// version provenance only. No canonical payload, resource or credential.
    pub fn desync_capture(&self, divergence: Divergence) -> Result<DesyncCapture, NetworkError> {
        let config = self.coordinator.config();
        let first = divergence.tick.0.saturating_sub(w2_net::CAPTURE_TICKS - 1);
        Ok(DesyncCapture {
            session: config.session,
            revision: config.revision,
            config_fingerprint: config.fingerprint()?,
            rules: config.rules,
            local: self.coordinator.local_peer(),
            divergence,
            last_agreed: self.integrity.ledger.verified(divergence.peer),
            ticks: self
                .integrity
                .recent
                .iter()
                .filter(|t| (first..=divergence.tick.0).contains(&t.tick.0))
                .cloned()
                .collect(),
        })
    }
    /// The complete agreed history needed to rebuild a participant from its
    /// own locally prepared start. No state image or asset is included.
    pub fn recovery_snapshot(&self) -> Result<RecoverySnapshot, NetworkError> {
        if self.integrity.recovery_exhausted {
            return Err(w2_net::Error::Exhausted.into());
        }
        let config = self.coordinator.config();
        let snapshot = RecoverySnapshot {
            session: config.session,
            revision: config.revision,
            config_fingerprint: config.fingerprint()?,
            tick: self.coordinator.next_tick(),
            control_serial: self.coordinator.control_serial(),
            paused: self.coordinator.paused(),
            disconnected: self.coordinator.disconnected().collect(),
            history: self.integrity.history.clone(),
            pending: self.coordinator.agreed_pending(),
            checkpoints: self.integrity.checkpoints.clone(),
            canonical: self.canonical_digest()?,
            session_digest: self.session_digest()?,
        };
        snapshot.validate(config)?;
        Ok(snapshot)
    }
    pub fn recovery_confirm(&self) -> Result<RecoveryConfirm, NetworkError> {
        let config = self.coordinator.config();
        Ok(RecoveryConfirm {
            session: config.session,
            revision: config.revision,
            peer: self.coordinator.local_peer(),
            tick: self.coordinator.next_tick(),
            session_digest: self.session_digest()?,
        })
    }
    /// Host check before issuing PeerReconnected: the recovered peer must
    /// report exactly the host's current session state at the paused barrier.
    pub fn accept_recovery_confirm(
        &mut self,
        authenticated: PeerId,
        confirm: RecoveryConfirm,
    ) -> Result<(), NetworkError> {
        let config = self.coordinator.config();
        if !self.coordinator.is_host() {
            return Err(w2_net::Error::HostOnly.into());
        }
        if confirm.session != config.session {
            return Err(w2_net::Error::SessionMismatch.into());
        }
        if confirm.revision != config.revision {
            return Err(w2_net::Error::RevisionMismatch.into());
        }
        if authenticated != confirm.peer
            || !self.coordinator.disconnected().any(|p| p == authenticated)
        {
            return Err(w2_net::Error::UnauthenticatedPeer.into());
        }
        if confirm.tick != self.coordinator.next_tick() {
            return Err(w2_net::Error::Sequence.into());
        }
        if confirm.session_digest != self.session_digest()? {
            return Err(w2_net::Error::Desynchronized.into());
        }
        self.integrity.ledger.recovered(authenticated, confirm.tick);
        Ok(())
    }
    /// Rebuild from a host snapshot by re-simulating every agreed tick through
    /// the same ordinary tick path, verifying each retained checkpoint.
    pub(super) fn recover(
        runtime: NormalHotseatRuntime,
        identity: LocalMatchIdentity,
        config: w2_net::SessionConfig,
        local: PeerId,
        snapshot: &RecoverySnapshot,
    ) -> Result<Self, NetworkError> {
        snapshot.validate(&config)?;
        let host = config.host;
        let coordinator = Coordinator::for_recovery(config.clone(), local)?;
        let mut recovered = Self::from_prepared(runtime, identity, coordinator)?;
        let mut checkpoints = snapshot.checkpoints.iter().peekable();
        for tick in 0..snapshot.tick.0 {
            let batch = snapshot.batch(&config, w2_sim::TickIndex(tick))?;
            let report = recovered.accept_tick(host, &batch)?;
            if let Some((at, digest)) = checkpoints.peek()
                && at.0 == tick
            {
                if *digest != report.canonical_digest {
                    return Err(NetworkError::Simulation(format!(
                        "Recovery diverged from the host checkpoint at tick {tick}."
                    )));
                }
                checkpoints.next();
            }
        }
        recovered.coordinator.finish_recovery(snapshot)?;
        if recovered.canonical_digest()? != snapshot.canonical
            || recovered.session_digest()? != snapshot.session_digest
        {
            return Err(NetworkError::Simulation(
                "Recovered state does not reproduce the host snapshot digest.".into(),
            ));
        }
        recovered.integrity.ledger = if config.peers.contains(&local) {
            HashLedger::starting_at(&config, local, snapshot.tick)?
        } else {
            HashLedger::observing(&config, local, snapshot.tick)?
        };
        Ok(recovered)
    }
    pub fn ended(&self) -> Option<EndReason> {
        match self.coordinator.phase() {
            Phase::Ended(reason) => Some(reason),
            _ => None,
        }
    }
}
