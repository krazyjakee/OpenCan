//! Drives one lockstep [`NetworkMatch`] over a [`SessionTransport`] after the
//! lobby froze its roster: offer → ready → start barrier → frames and ticks.
//! The host orders every tick; joiners send their frames and apply the host's
//! batches. Losing the host ends the session in place (no host migration).
//!
//! Integrity: every peer exchanges 16-tick hash reports with the host.
//! A diverged or reconnected joiner is rebuilt from its own fresh local
//! preparation plus the host's agreed history, then confirms its digest
//! before the host resumes the paused session.
use super::LobbyStart;
use crate::network_session::{NetworkError, NetworkMatch, NetworkTickReport, PreparedNetworkMatch};
use crate::network_transport::{Channel, HOST_PEER, SessionTransport, TransportError};
use pacing::{Slack, lead_ticks};
use presentation::FinishPresentation;
use w2_net::{EndReason, Message, PeerId, RecoveryAssembler, SessionConfig, TickIndex};

mod lifecycle;
mod pacing;
mod presentation;
mod protocol;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriverError {
    Network(NetworkError),
    Transport(TransportError),
}

impl std::fmt::Display for DriverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(error) => error.fmt(f),
            Self::Transport(error) => error.fmt(f),
        }
    }
}

impl From<NetworkError> for DriverError {
    fn from(error: NetworkError) -> Self {
        Self::Network(error)
    }
}
impl From<w2_net::Error> for DriverError {
    fn from(error: w2_net::Error) -> Self {
        Self::Network(error.into())
    }
}
impl From<TransportError> for DriverError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}

/// Lockstep conditions that mean "not yet", not failure.
fn waiting(error: &NetworkError) -> bool {
    matches!(
        error,
        NetworkError::Protocol(
            w2_net::Error::WaitingFor(_)
                | w2_net::Error::Paused
                | w2_net::Error::Disconnected
                | w2_net::Error::OutOfWindow
        )
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// Every peer passed the start barrier; ticks may now advance.
    Started,
    Tick(NetworkTickReport),
    /// A player's connection dropped; the host keeps the session paused.
    PeerLost(PeerId),
    /// A player's game diverged at `tick`; the session pauses for recovery.
    Desynchronized {
        peer: PeerId,
        tick: TickIndex,
    },
    /// This joiner is rebuilding from the host's agreed history.
    Recovering,
    /// The player rejoined the shared state; the session resumes.
    Recovered(PeerId),
    /// A player left or missed the reconnect window: the match goes
    /// on and each of that machine's teams surrenders on its turn.
    Forfeited(PeerId),
    /// The host refused this joiner, for example a late join or a
    /// reconnection to a session that has ended.
    Refused(w2_net::lobby::Refusal),
    /// A chat line arrived (already formatted and, if enabled, filtered).
    Chat(crate::network_chat::ChatLine),
    Ended(EndReason),
}

/// A joiner's fresh local preparation, used to rebuild after a divergence
/// or reconnection. It reads only local game data and the shared Setup.
pub type Reprepare = Box<dyn FnMut() -> Result<PreparedNetworkMatch, String>>;

/// Ticks a late spectator keeps while it rebuilds (about 80 s of play).
pub const MAX_BUFFERED_TICKS: usize = 4096;

/// Bound on retained first-divergence diagnostics (host only).
pub const MAX_CAPTURES: usize = 8;

/// How long the host keeps a match paused for a disconnected player before
/// ending the session. Host loss itself is detected by the transport's
/// bounded peer timeout (5–10 s for ENet) and ends the session at once.
pub const RECONNECT_WINDOW: std::time::Duration = std::time::Duration::from_secs(120);

/// Readable end of a session and whether it interrupted the match, as
/// opposed to a normal finish with Results.
pub fn describe_end(reason: EndReason) -> (&'static str, bool) {
    match reason {
        EndReason::MatchComplete => ("The match is over.", false),
        EndReason::HostLeft => ("The host left the game.", true),
        EndReason::HostConnectionLost => ("The connection to the host was lost.", true),
        EndReason::PlayerUnavailable => (
            "A player could not reconnect in time, so the host ended the game.",
            true,
        ),
        EndReason::SimulationFault => (
            "The game stopped because the players' games no longer agreed.",
            true,
        ),
        EndReason::Capacity => ("The game stopped because it reached a session limit.", true),
    }
}

enum Phase {
    /// A joiner waiting for the host's offer.
    Offered(Option<PreparedNetworkMatch>),
    /// Offer accepted; waiting for the start barrier.
    Barrier(NetworkMatch),
    Running(NetworkMatch),
    Ended(Option<NetworkMatch>, EndReason),
}

pub struct NetworkSessionDriver<T: SessionTransport> {
    transport: T,
    local: PeerId,
    peers: Vec<PeerId>,
    readied: Vec<PeerId>,
    phase: Phase,
    events: Vec<SessionEvent>,
    /// The latest tick this peer has submitted a frame for: one per tick.
    framed: Option<TickIndex>,
    /// Host: the last tick framed for each forfeited player.
    forfeit_framed: Vec<(PeerId, TickIndex)>,
    /// A spectator: it follows the host's ticks and never plays.
    observer: bool,
    /// Host: a lobby view on the same connection admits new identities
    /// (as spectators); without one the driver refuses them itself.
    lobby_admits: bool,
    /// A late spectator's ticks that arrived while it rebuilt; the match
    /// does not pause for spectators, so they are replayed afterwards.
    buffered: Vec<w2_net::TickBatch>,
    /// The offered session configuration, once known.
    config: Option<SessionConfig>,
    /// The lobby's frozen Victories Required target; the host's offer must
    /// repeat it (#33).
    victories: u8,
    /// Joiner: rebuilds after divergence or reconnection.
    reprepare: Option<Reprepare>,
    /// Joiner: an in-progress recovery snapshot from the host.
    assembler: Option<RecoveryAssembler>,
    /// Host: peers currently being recovered.
    recovering: Vec<PeerId>,
    /// Host: bounded first-divergence diagnostics (no assets or credentials).
    captures: Vec<(PeerId, Vec<u8>)>,
    /// Host: disconnected session players and when they were lost.
    lost: Vec<(PeerId, std::time::Instant)>,
    /// Session chat: presentation only, never lockstep input.
    chat: crate::network_chat::ChatBox,
    finish: FinishPresentation,
    /// Joiner: the host's pacing reports' offset to its lead (#85).
    lead_adjust: i64,
    /// Joiner: its next tick when it last sent input. One input per tick
    /// it sees ordered keeps its input within the host's window.
    input_at: Option<TickIndex>,
    /// Host: each joiner's slack over the current hash window.
    pacing: Vec<Slack>,
    /// Host: the joiner it is waiting for now, already told so.
    stalled: Option<PeerId>,
    /// Host: steps that ended waiting for a joiner's frame.
    stalls: u64,
}

fn encode(message: &Message) -> Result<Vec<u8>, DriverError> {
    Ok(message.encode()?)
}

impl<T: SessionTransport> NetworkSessionDriver<T> {
    /// Host: offer the frozen roster and accept its own readiness.
    pub fn host(
        mut transport: T,
        start: &LobbyStart,
        prepared: PreparedNetworkMatch,
        input_delay: u8,
    ) -> Result<Self, DriverError> {
        let config = start.offer(&prepared, input_delay)?;
        transport.send(
            None,
            Channel::Reliable,
            &encode(&Message::Offer(config.clone()))?,
        )?;
        let mut session = prepared.join(config.clone(), HOST_PEER)?;
        let ready = session.ready()?;
        session.accept_ready(HOST_PEER, ready)?;
        let mut driver = Self::new_driver(transport, HOST_PEER, start, Phase::Barrier(session));
        driver.readied.push(HOST_PEER);
        driver.config = Some(config);
        Ok(driver)
    }

    /// Joiner: wait for the host's offer for this prepared Setup.
    /// `reprepare` rebuilds the same local start for recovery.
    pub fn join(
        transport: T,
        start: &LobbyStart,
        prepared: PreparedNetworkMatch,
        reprepare: Option<Reprepare>,
    ) -> Result<Self, DriverError> {
        Self::joiner(transport, start, Phase::Offered(Some(prepared)), reprepare)
    }

    /// Joiner returning on a rebound connection (same identity): wait for
    /// the host's re-offer and agreed history, then rebuild and confirm.
    pub fn rejoin(
        transport: T,
        start: &LobbyStart,
        reprepare: Reprepare,
    ) -> Result<Self, DriverError> {
        let mut driver = Self::joiner(transport, start, Phase::Offered(None), Some(reprepare))?;
        driver.assembler = Some(RecoveryAssembler::default());
        driver.events.push(SessionEvent::Recovering);
        Ok(driver)
    }

    /// Spectator from the start: accept the host's offer without
    /// readiness and follow its ordered ticks; nobody waits for it.
    pub fn observe(
        transport: T,
        start: &LobbyStart,
        prepared: PreparedNetworkMatch,
        reprepare: Option<Reprepare>,
    ) -> Result<Self, DriverError> {
        let mut driver = Self::joiner(transport, start, Phase::Offered(Some(prepared)), reprepare)?;
        driver.observer = true;
        Ok(driver)
    }

    /// Spectator joining a running match: rebuild from the host's
    /// offer and agreed history, then follow its ticks.
    pub fn observe_running(
        transport: T,
        start: &LobbyStart,
        reprepare: Reprepare,
    ) -> Result<Self, DriverError> {
        let mut driver = Self::rejoin(transport, start, reprepare)?;
        driver.observer = true;
        Ok(driver)
    }

    /// Host: let the lobby on this shared connection admit new identities
    /// during the match (the desktop admits them as spectators).
    pub fn set_lobby_admits(&mut self, admits: bool) {
        self.lobby_admits = admits;
    }

    fn joiner(
        transport: T,
        start: &LobbyStart,
        phase: Phase,
        reprepare: Option<Reprepare>,
    ) -> Result<Self, DriverError> {
        let local = transport.local_peer().ok_or(TransportError::NotConnected)?;
        let mut driver = Self::new_driver(transport, local, start, phase);
        driver.reprepare = reprepare;
        Ok(driver)
    }

    fn new_driver(transport: T, local: PeerId, start: &LobbyStart, phase: Phase) -> Self {
        let mut chat = crate::network_chat::ChatBox::new(local);
        chat.set_names(start.names.iter().cloned());
        Self {
            transport,
            local,
            peers: start.peers.clone(),
            readied: Vec::new(),
            phase,
            events: Vec::new(),
            framed: None,
            forfeit_framed: Vec::new(),
            observer: false,
            lobby_admits: false,
            buffered: Vec::new(),
            config: None,
            victories: start.victories,
            reprepare: None,
            assembler: None,
            recovering: Vec::new(),
            captures: Vec::new(),
            lost: Vec::new(),
            chat,
            finish: FinishPresentation::default(),
            lead_adjust: 0,
            input_at: None,
            pacing: Vec::new(),
            stalled: None,
            stalls: 0,
        }
    }

    /// The lobby's frozen Victories Required target, which the offer
    /// repeats; the round's own series is scored against it (#33).
    pub fn victories(&self) -> u8 {
        self.victories
    }

    /// The session's chat box: names, F-key shortcuts, exclusions, lines.
    pub fn chat(&self) -> &crate::network_chat::ChatBox {
        &self.chat
    }
    pub fn chat_mut(&mut self) -> &mut crate::network_chat::ChatBox {
        &mut self.chat
    }
    /// Type one chat line: a message, `/me`, `/anon`, `/msg`, `/ex` or `/inc`.
    /// Chat travels beside the lockstep; it never becomes a gameplay frame.
    pub fn say(&mut self, line: &str) -> Result<(), w2_net::chat::ChatError> {
        match self.chat.compose(line)? {
            crate::network_chat::Outgoing::Local => Ok(()),
            crate::network_chat::Outgoing::Request(request) => {
                if self.is_host() {
                    self.route_chat(HOST_PEER, &request);
                } else if let Ok(bytes) = Message::ChatRequest(request).encode() {
                    let _ = self
                        .transport
                        .send(Some(HOST_PEER), Channel::Reliable, &bytes);
                }
                Ok(())
            }
        }
    }

    /// Host, at the start barrier: the players yet to confirm.
    pub fn unconfirmed(&self) -> Vec<PeerId> {
        match self.phase {
            Phase::Barrier(_) => self
                .peers
                .iter()
                .copied()
                .filter(|peer| !self.readied.contains(peer))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn is_host(&self) -> bool {
        self.local == HOST_PEER
    }
    pub fn transport(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Measured round-trip latency: to the host for joiners, or the highest
    /// measured peer latency for the host.
    pub fn connection_rtt(&self) -> Option<std::time::Duration> {
        if self.is_host() {
            self.peers
                .iter()
                .copied()
                .filter(|peer| *peer != HOST_PEER)
                .filter_map(|peer| self.transport.round_trip_time(peer))
                .max()
        } else {
            self.transport.round_trip_time(HOST_PEER)
        }
    }
    pub fn take_events(&mut self) -> Vec<SessionEvent> {
        std::mem::take(&mut self.events)
    }
    /// Host: encoded first-divergence diagnostics, newest last.
    #[cfg(test)]
    pub fn captures(&self) -> &[(PeerId, Vec<u8>)] {
        &self.captures
    }

    /// Host: steps that ended waiting for a joiner's frame (#85).
    pub fn host_stalls(&self) -> u64 {
        self.stalls
    }

    /// The live match, once the offer was accepted.
    pub fn session(&self) -> Option<&NetworkMatch> {
        match &self.phase {
            Phase::Barrier(session) | Phase::Running(session) => Some(session),
            Phase::Ended(session, _) => session.as_ref(),
            Phase::Offered(_) => None,
        }
    }
    pub fn session_mut(&mut self) -> Option<&mut NetworkMatch> {
        match &mut self.phase {
            Phase::Barrier(session) | Phase::Running(session) => Some(session),
            Phase::Ended(session, _) => session.as_mut(),
            Phase::Offered(_) => None,
        }
    }
    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running(_))
    }
    pub fn ended(&self) -> Option<EndReason> {
        match &self.phase {
            Phase::Ended(_, reason) => Some(*reason),
            _ => None,
        }
    }

    fn send(&mut self, to: Option<PeerId>, message: &Message) -> Result<(), DriverError> {
        Ok(self
            .transport
            .send(to, Channel::Reliable, &encode(message)?)?)
    }

    /// One local fixed step: submit this peer's frames for every open tick
    /// it has not framed yet, up to its lead (see [`lead_ticks`]), and, on
    /// the host, order every tick whose frames are complete. The host's
    /// actions ride its first new frame. A joiner's frames ahead stay empty
    /// so the host never waits for them; its actions follow in a frame of
    /// their own, which the host places in the earliest tick it has not
    /// ordered (#85), so they reach the match about a round trip later
    /// whatever the lead. Returns whether the input was consumed: a frame
    /// carried it, or it was stale (see below); `false` means keep the same
    /// input for the next step.
    pub fn step(&mut self, actions: &[w2_replay::Action]) -> Result<bool, DriverError> {
        let local = self.local;
        if self.assembler.is_some() {
            return Ok(false);
        }
        let rtt = self.transport.round_trip_time(HOST_PEER);
        let Phase::Running(session) = &mut self.phase else {
            return Ok(false);
        };
        if session.desynchronized().is_some() && local != HOST_PEER {
            return Ok(false);
        }
        // Input queued while this player held the turn can reach the step
        // after the tick that ended it: the turn timer running out, retreat
        // time expiring or the turn moving on (#83). It names no turn this
        // player owns, so no frame could carry it; framing it anyway failed
        // the step every time and the match stalled on every peer, waiting
        // for this player's frames. It is dropped, like a delivered frame
        // whose turn ended, and this player keeps framing ticks.
        let stale = !actions.is_empty() && !session.holds_turn();
        let actions: &[w2_replay::Action] = if stale { &[] } else { actions };
        let coordinator = session.coordinator();
        let player = coordinator.config().players().any(|p| p == local);
        let host = local == HOST_PEER;
        let lead = match host {
            true => 0,
            false => lead_ticks(rtt, &mut self.lead_adjust, coordinator.config().input_delay),
        };
        let first = coordinator.first_open_tick().map_err(NetworkError::from)?.0;
        let seen = coordinator.next_tick();
        let mut frames = Vec::new();
        let mut input = None;
        if player {
            let next = self
                .framed
                .map_or(first, |framed| (framed.0 + 1).max(first));
            for tick in next..=first + lead {
                let carried = if host && frames.is_empty() {
                    actions
                } else {
                    &[]
                };
                match session.make_frame_at(TickIndex(tick), carried) {
                    Ok(frame) => frames.push(frame),
                    Err(error) if waiting(&error) => break,
                    Err(error) => return Err(error.into()),
                }
            }
            if !host && !actions.is_empty() && self.input_at.is_none_or(|at| at < seen) {
                match session.make_frame_at(TickIndex(first), actions) {
                    Ok(frame) => input = Some(frame),
                    Err(error) if waiting(&error) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        let mut submitted = false;
        if host {
            for frame in frames {
                let tick = frame.tick;
                match session.queue_frame(HOST_PEER, frame) {
                    Ok(()) => {}
                    Err(error) if waiting(&error) => break,
                    Err(error) => return Err(error.into()),
                }
                self.framed = Some(tick);
                submitted = true;
            }
            self.frame_forfeited()?;
            // A host that plays paces the match: ending a step without the
            // tick it framed means waiting for a joiner (#85).
            if let Some(peer) = self.order_ticks()?
                && player
                && peer != HOST_PEER
            {
                self.waited_for(peer);
            }
        } else {
            for frame in frames {
                let tick = frame.tick;
                self.send(Some(HOST_PEER), &Message::Frame(frame))?;
                self.framed = Some(tick);
            }
            if let Some(frame) = input {
                self.send(Some(HOST_PEER), &Message::Frame(frame))?;
                self.input_at = Some(seen);
                submitted = true;
            }
        }
        Ok(submitted || stale)
    }

    /// Host: order and broadcast every tick whose frames are complete, then
    /// the host's own hash report for each completed window. Returns the
    /// player whose frame the next tick still waits for, if any.
    fn order_ticks(&mut self) -> Result<Option<PeerId>, DriverError> {
        loop {
            let Phase::Running(session) = &mut self.phase else {
                return Ok(None);
            };
            let batch = match session.prepare_tick() {
                Ok(batch) => batch,
                Err(NetworkError::Protocol(w2_net::Error::WaitingFor(peer))) => {
                    return Ok(Some(peer));
                }
                Err(error) if waiting(&error) => return Ok(None),
                Err(error) => return Err(error.into()),
            };
            // How far each joiner's frames run past the tick ordered now.
            // Only a playing host paces the match, so only then is it slack.
            let coordinator = session.coordinator();
            let paces = coordinator.config().players().any(|p| p == HOST_PEER);
            let slack: Vec<(PeerId, u64)> = batch
                .future
                .iter()
                .filter(|frame| {
                    paces
                        && frame.peer != HOST_PEER
                        && !coordinator.forfeited().any(|p| p == frame.peer)
                })
                .filter_map(|frame| {
                    let through = coordinator.queued_through(frame.peer)?;
                    Some((frame.peer, through.0.saturating_sub(frame.tick.0)))
                })
                .collect();
            let report = session.accept_tick(HOST_PEER, &batch)?;
            self.send(None, &Message::Tick(batch))?;
            self.stalled = None;
            for (peer, ticks) in slack {
                match self.pacing.iter_mut().find(|slack| slack.peer == peer) {
                    Some(slack) => slack.least = slack.least.min(ticks),
                    None => self.pacing.push(Slack {
                        peer,
                        least: ticks,
                        waited: false,
                    }),
                }
            }
            if let Some(hash) = report.hash_report.clone() {
                self.send(None, &Message::Hash(hash))?;
                self.report_pace();
            }
            let finished = report.finished;
            self.events.push(SessionEvent::Tick(report));
            if finished {
                self.end(EndReason::MatchComplete);
                return Ok(None);
            }
        }
    }
}

impl std::error::Error for DriverError {}

#[cfg(test)]
mod tests;
