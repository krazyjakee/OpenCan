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
use crate::network_transport::{Channel, HOST_PEER, PeerEvent, SessionTransport, TransportError};
use w2_net::{
    EndReason, Message, PeerId, RecoveryAssembler, SessionConfig, SessionControl, TickIndex,
};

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

/// A joiner starts with its frames this many ticks beyond one measured round
/// trip ahead of the first open tick, covering both ends' poll and step
/// cadence, until the host's pacing reports size its lead (#85).
const LEAD_MARGIN: u64 = 3;
/// The lead (ticks) while the transport has no round-trip estimate.
const UNKNOWN_RTT_LEAD: u64 = 8;
/// The fewest ticks a joiner's frames should reach the host ahead of the
/// tick it orders: one absorbs a step's jitter at either end.
const TARGET_SLACK: i8 = 1;

/// How far past the first open tick a joiner sends frames. Without a lead
/// every tick would wait a full round trip for the joiner's next frame, so
/// the match ran at a fraction of real time. The host paces the match; its
/// own frames need no lead. The lead is one measured round trip plus a
/// margin, offset by `adjust`, which the host's pacing reports move (see
/// [`paced`]): ENet's round trip includes each end's service interval, so a
/// fixed margin kept LAN frames ticks earlier than needed. `adjust` is kept
/// to what the lead can use: at least one tick, within the window.
fn lead_ticks(rtt: Option<std::time::Duration>, adjust: &mut i64, input_delay: u8) -> u64 {
    let base = rtt
        .map_or(UNKNOWN_RTT_LEAD, |rtt| {
            let step = crate::fixed_step::STEP_INTERVAL.as_millis();
            u64::try_from(rtt.as_millis().div_ceil(step))
                .unwrap_or(u64::MAX)
                .saturating_add(LEAD_MARGIN)
        })
        .min(w2_net::FUTURE_TICKS) as i64;
    let most = (w2_net::FUTURE_TICKS - 1 - u64::from(input_delay)) as i64;
    *adjust = (*adjust).clamp(1 - base, most - base);
    (base + *adjust) as u64
}

/// A joiner's lead adjustment after the host's pacing report of `slack`:
/// it grows quickly when the host waited (two ticks) or had no slack (one),
/// and shrinks one tick per report, at most one per hash window, while its
/// frames arrive earlier than needed.
fn paced(adjust: i64, slack: i8) -> i64 {
    let step = match slack {
        i8::MIN..=-1 => 2,
        0 => 1,
        TARGET_SLACK => 0,
        _ => -1,
    };
    let bound = w2_net::FUTURE_TICKS as i64;
    (adjust + step).clamp(-bound, bound)
}

/// Host: how early one joiner's frames reached it over the current hash
/// window (#85).
struct Slack {
    peer: PeerId,
    /// The fewest ticks its frames ran past a tick the host ordered.
    least: u64,
    /// The host waited for its frames and has told it so.
    waited: bool,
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

/// Original448170/4481e0/442ef0 presentation phases. No canonical tick,
/// command, RNG, wall clock or transport handle belongs to this projection.
#[derive(Default)]
struct FinishPresentation {
    phase: u8,
    finished: Vec<PeerId>,
    departed: Vec<PeerId>,
    waiting: Vec<(PeerId, u16)>,
    hold: u16,
    fade: u32,
}
impl FinishPresentation {
    fn finished(&mut self, peer: PeerId) -> bool {
        if self.finished.contains(&peer) {
            return false;
        }
        self.finished.push(peer);
        true
    }
    fn departed(&mut self, peer: PeerId) {
        if !self.departed.contains(&peer) {
            self.departed.push(peer);
        }
    }
    fn begin(&mut self, players: impl Iterator<Item = PeerId>, local: PeerId) {
        self.finished(local);
        self.waiting = players
            .filter(|peer| *peer != local)
            .map(|peer| (peer, 1000))
            .collect();
        self.phase = 2;
        self.hold = 250;
        self.fade = 0;
    }
    fn visit(&mut self) -> Vec<PeerId> {
        let mut expired = Vec::new();
        match self.phase {
            2 => {
                for (peer, remaining) in &mut self.waiting {
                    if self.finished.contains(peer) || self.departed.contains(peer) {
                        continue;
                    }
                    *remaining = remaining.saturating_sub(1);
                    if *remaining == 0 {
                        expired.push(*peer);
                    }
                }
                for peer in &expired {
                    self.departed(*peer);
                }
                if self
                    .waiting
                    .iter()
                    .all(|(peer, _)| self.finished.contains(peer) || self.departed.contains(peer))
                {
                    self.phase = 4;
                }
            }
            4 if self.hold > 0 => self.hold -= 1,
            4 if self.fade < 65536 => self.fade += 0x51e,
            4 => self.phase = 5,
            _ => {}
        }
        expired
    }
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
    reconnect_window: std::time::Duration,
    /// Session chat: presentation only, never lockstep input.
    chat: crate::network_chat::ChatBox,
    /// Messages dropped because they could not be decoded.
    malformed: u64,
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
        let mut chat = crate::network_chat::ChatBox::new(HOST_PEER);
        chat.set_names(start.names.iter().cloned());
        Ok(Self {
            transport,
            local: HOST_PEER,
            peers: start.peers.clone(),
            readied: vec![HOST_PEER],
            phase: Phase::Barrier(session),
            events: Vec::new(),
            framed: None,
            forfeit_framed: Vec::new(),
            observer: false,
            lobby_admits: false,
            buffered: Vec::new(),
            config: Some(config),
            victories: start.victories,
            reprepare: None,
            assembler: None,
            recovering: Vec::new(),
            captures: Vec::new(),
            lost: Vec::new(),
            reconnect_window: RECONNECT_WINDOW,
            chat,
            malformed: 0,
            finish: FinishPresentation::default(),
            lead_adjust: 0,
            input_at: None,
            pacing: Vec::new(),
            stalled: None,
            stalls: 0,
        })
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

    /// Host: hand a spectator who joined after the start the running match
    /// (its offer and agreed history), without pausing anyone.
    pub fn admit_spectator(&mut self, peer: PeerId) -> Result<(), DriverError> {
        if !self.is_host() || self.peers.contains(&peer) {
            return Ok(());
        }
        let Some(config) = self.config.clone() else {
            return Ok(());
        };
        self.send(Some(peer), &Message::Offer(config))?;
        if let Phase::Running(session) = &self.phase {
            let chunks = session.recovery_snapshot()?.chunks()?;
            for chunk in chunks {
                self.send(Some(peer), &Message::RecoveryChunk(chunk))?;
            }
        }
        Ok(())
    }

    fn joiner(
        transport: T,
        start: &LobbyStart,
        phase: Phase,
        reprepare: Option<Reprepare>,
    ) -> Result<Self, DriverError> {
        let local = transport.local_peer().ok_or(TransportError::NotConnected)?;
        let mut chat = crate::network_chat::ChatBox::new(local);
        chat.set_names(start.names.iter().cloned());
        Ok(Self {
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
            reprepare,
            assembler: None,
            recovering: Vec::new(),
            captures: Vec::new(),
            lost: Vec::new(),
            reconnect_window: RECONNECT_WINDOW,
            chat,
            malformed: 0,
            finish: FinishPresentation::default(),
            lead_adjust: 0,
            input_at: None,
            pacing: Vec::new(),
            stalled: None,
            stalls: 0,
        })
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
    /// Host: deliver one authenticated sender's chat to exactly its recipients.
    fn route_chat(&mut self, sender: PeerId, request: &w2_net::chat::ChatRequest) {
        let mut participants = self.peers.clone();
        if !participants.contains(&HOST_PEER) {
            participants.push(HOST_PEER);
        }
        participants.sort();
        let Ok(deliveries) = w2_net::chat::route(sender, request, &participants) else {
            return;
        };
        for (to, delivery) in deliveries {
            if to == HOST_PEER {
                let line = self.chat.receive(&delivery);
                self.events.push(SessionEvent::Chat(line));
            } else if let Ok(bytes) = Message::Chat(delivery).encode() {
                // A disconnected recipient simply misses the line.
                let _ = self.transport.send(Some(to), Channel::Reliable, &bytes);
            }
        }
    }

    /// Host: shorten or lengthen the bounded reconnect window.
    #[cfg(test)]
    pub fn set_reconnect_window(&mut self, window: std::time::Duration) {
        self.reconnect_window = window;
    }
    /// Host: players currently awaited after a disconnection.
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
    pub fn awaiting(&self) -> impl Iterator<Item = PeerId> + '_ {
        self.lost.iter().map(|(peer, _)| *peer)
    }

    pub fn is_host(&self) -> bool {
        self.local == HOST_PEER
    }
    pub fn transport(&mut self) -> &mut T {
        &mut self.transport
    }
    pub fn take_events(&mut self) -> Vec<SessionEvent> {
        std::mem::take(&mut self.events)
    }
    /// Host: encoded first-divergence diagnostics, newest last.
    #[cfg(test)]
    pub fn captures(&self) -> &[(PeerId, Vec<u8>)] {
        &self.captures
    }

    /// Normal terminal presentation advances at the existing50Hz view visits,
    /// after authority froze. Each peer may wait at most1000visits for another.
    pub fn presentation_visit(&mut self) {
        for peer in self.finish.visit() {
            if self.is_host() {
                self.transport.disconnect(Some(peer));
            }
        }
    }
    pub fn terminal_ready(&self) -> bool {
        self.finish.phase == 5
    }
    pub fn terminal_fade(&self) -> u32 {
        self.finish.fade.min(65536)
    }
    pub fn peer_finished(&self, peer: PeerId) -> bool {
        self.finish.finished.contains(&peer)
    }
    pub fn peer_departed(&self, peer: PeerId) -> bool {
        self.finish.departed.contains(&peer) || self.has_forfeited(peer)
    }
    /// Host: steps that ended waiting for a joiner's frame (#85).
    pub fn host_stalls(&self) -> u64 {
        self.stalls
    }
    /// Presentation diagnostics replace the old DirectPlay block/queue console;
    /// these counts are actual protocol observations, never simulated queue IDs.
    pub fn diagnostics(&self) -> String {
        let tick = self
            .session()
            .map_or(0, |session| session.coordinator().next_tick().0);
        format!(
            "Network diagnostics · Tick {tick} · Awaiting {} · Dropped malformed {}",
            self.lost.len(),
            self.malformed
        )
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

    fn end(&mut self, reason: EndReason) {
        if self.ended() == Some(reason) {
            return;
        }
        let phase = std::mem::replace(&mut self.phase, Phase::Offered(None));
        let mut session = match phase {
            Phase::Barrier(session) | Phase::Running(session) => Some(session),
            Phase::Ended(session, _) => session,
            Phase::Offered(_) => None,
        };
        if reason == EndReason::HostConnectionLost
            && let Some(session) = &mut session
        {
            session.confirmed_host_loss();
        }
        self.phase = Phase::Ended(session, reason);
        self.events.push(SessionEvent::Ended(reason));
        if reason == EndReason::MatchComplete
            && let Some(config) = self.config.clone()
        {
            for peer in config.players() {
                if self.has_forfeited(peer) {
                    self.finish.departed(peer);
                }
            }
            self.finish.begin(config.players(), self.local);
            if let Some(session) = self.session() {
                let notice = Message::Finished {
                    session: config.session,
                    revision: config.revision,
                    peer: self.local,
                    tick: session.coordinator().next_tick(),
                };
                // A disconnected peer cannot block Results indefinitely:
                // the presentation liveness bound above still applies.
                let _ = self.send(
                    if self.is_host() {
                        None
                    } else {
                        Some(HOST_PEER)
                    },
                    &notice,
                );
            }
        }
    }

    /// Host: apply a control locally and send it to every joiner.
    fn control(&mut self, action: SessionControl) -> Result<(), DriverError> {
        let Phase::Running(session) = &mut self.phase else {
            return Ok(());
        };
        let control = session.control_message(action)?;
        session.accept_control(HOST_PEER, control)?;
        self.send(None, &Message::Control(control))
    }

    /// Host: send the offer and the agreed history to a returning peer.
    fn recover_peer(&mut self, peer: PeerId) -> Result<(), DriverError> {
        let Some(config) = self.config.clone() else {
            return Ok(());
        };
        let Phase::Running(session) = &self.phase else {
            return Ok(());
        };
        let chunks = session.recovery_snapshot()?.chunks()?;
        if !self.recovering.contains(&peer) {
            self.recovering.push(peer);
        }
        self.send(Some(peer), &Message::Offer(config))?;
        for chunk in chunks {
            self.send(Some(peer), &Message::RecoveryChunk(chunk))?;
        }
        Ok(())
    }

    /// Drain the transport and apply every lockstep message received.
    pub fn poll(&mut self) -> Result<(), DriverError> {
        let mut events = Vec::new();
        self.transport.poll(&mut events)?;
        for event in events {
            match event {
                PeerEvent::Message { peer, bytes, .. } => {
                    if w2_net::lobby::LobbyMessage::is_lobby(&bytes) {
                        // A new identity's lobby hello after the start: the
                        // match has begun (the desktop lobby view refuses it
                        // the same way when it owns the lobby codec).
                        if self.is_host()
                            && !self.peers.contains(&peer)
                            && matches!(
                                w2_net::lobby::LobbyMessage::decode(&bytes),
                                Ok(w2_net::lobby::LobbyMessage::Hello { .. })
                            )
                        {
                            self.refuse(peer);
                            continue;
                        }
                        // A player leaving deliberately forfeits at once.
                        if self.is_host()
                            && self.peers.contains(&peer)
                            && self.running()
                            && w2_net::lobby::LobbyMessage::decode(&bytes)
                                == Ok(w2_net::lobby::LobbyMessage::Leave)
                        {
                            self.forfeit(peer)?;
                            continue;
                        }
                        if !self.is_host() && peer == HOST_PEER {
                            match w2_net::lobby::LobbyMessage::decode(&bytes) {
                                Ok(w2_net::lobby::LobbyMessage::Leave) => {
                                    if self.ended().is_none() {
                                        self.end(EndReason::HostLeft);
                                    }
                                }
                                Ok(w2_net::lobby::LobbyMessage::Refuse(reason)) => {
                                    self.events.push(SessionEvent::Refused(reason));
                                }
                                _ => {}
                            }
                        }
                        continue;
                    }
                    // A malformed message from any peer is dropped whole and
                    // counted; it never aborts the rest of this poll.
                    let Ok(message) = Message::decode(&bytes) else {
                        self.malformed = self.malformed.saturating_add(1);
                        continue;
                    };
                    self.accept(peer, message)?;
                }
                PeerEvent::Disconnected { peer, reason } => {
                    // Only the frozen roster owns terminal status. Rejected
                    // connection identities must not grow this retained list.
                    if self.peers.contains(&peer) {
                        self.finish.departed(peer);
                    }
                    if peer == HOST_PEER && !self.is_host() {
                        if self.ended().is_none() {
                            self.end(EndReason::HostConnectionLost);
                        }
                    } else if self.is_host() && self.peers.contains(&peer) {
                        if self.ended().is_some() || self.has_forfeited(peer) {
                            continue;
                        }
                        self.events.push(SessionEvent::PeerLost(peer));
                        self.recovering.retain(|recovering| *recovering != peer);
                        if self.running() && !self.lost.iter().any(|(p, _)| *p == peer) {
                            self.lost.push((peer, std::time::Instant::now()));
                        }
                        self.control(SessionControl::PeerDisconnected {
                            peer,
                            timeout: reason == crate::network_transport::DisconnectReason::TimedOut,
                        })?;
                    }
                }
                PeerEvent::Connected { peer, reconnect } => {
                    if self.running() {
                        self.finish.departed.retain(|p| *p != peer);
                    }
                    if !self.is_host() {
                        continue;
                    }
                    let awaited = self.lost.iter().any(|(p, _)| *p == peer);
                    if reconnect && awaited && self.running() {
                        self.recover_peer(peer)?;
                    } else if !reconnect && !self.peers.contains(&peer) && !self.lobby_admits {
                        // A new identity mid-match with no lobby to admit it.
                        self.refuse(peer);
                    } else if reconnect {
                        // A reconnection that is not awaited, or any after the
                        // end: refuse readably. An ended session is never
                        // revived. New identities are refused at their hello.
                        self.refuse(peer);
                    }
                }
            }
        }
        self.expire_lost()?;
        Ok(())
    }

    /// Host: tell a late or stale connection the match already started.
    fn refuse(&mut self, peer: PeerId) {
        if let Ok(bytes) =
            w2_net::lobby::LobbyMessage::Refuse(w2_net::lobby::Refusal::Started).encode()
        {
            let _ = self.transport.send(Some(peer), Channel::Reliable, &bytes);
        }
        self.transport.disconnect(Some(peer));
    }

    /// Host: a lost player who misses the reconnect window forfeits;
    /// the match goes on without them.
    fn expire_lost(&mut self) -> Result<(), DriverError> {
        if !self.is_host() || !self.running() {
            return Ok(());
        }
        let window = self.reconnect_window;
        let expired: Vec<PeerId> = self
            .lost
            .iter()
            .filter(|(_, since)| since.elapsed() >= window)
            .map(|(peer, _)| *peer)
            .collect();
        for peer in expired {
            self.forfeit(peer)?;
        }
        Ok(())
    }

    fn has_forfeited(&self, peer: PeerId) -> bool {
        self.session()
            .is_some_and(|session| session.coordinator().forfeited().any(|p| p == peer))
    }

    /// Host: every team of `peer`'s machine surrenders on its turn, as in
    /// the original when a player quits. The session resumes once no other
    /// player is awaited.
    fn forfeit(&mut self, peer: PeerId) -> Result<(), DriverError> {
        if self.has_forfeited(peer) {
            return Ok(());
        }
        self.lost.retain(|(lost, _)| *lost != peer);
        self.recovering.retain(|recovering| *recovering != peer);
        self.control(SessionControl::Forfeit(peer))?;
        self.events.push(SessionEvent::Forfeited(peer));
        if self.lost.is_empty() && self.recovering.is_empty() {
            self.control(SessionControl::Pause(false))?;
        }
        Ok(())
    }

    /// Host: queue each forfeited player's frame for the next tick.
    fn frame_forfeited(&mut self) -> Result<(), DriverError> {
        let Phase::Running(session) = &mut self.phase else {
            return Ok(());
        };
        let tick = session.coordinator().next_tick();
        let forfeited: Vec<PeerId> = session.coordinator().forfeited().collect();
        for peer in forfeited {
            if self
                .forfeit_framed
                .iter()
                .any(|(framed, at)| *framed == peer && *at == tick)
            {
                continue;
            }
            let frame = match session.forfeit_frame(peer) {
                Ok(frame) => frame,
                Err(error) if waiting(&error) => continue,
                Err(error) => return Err(error.into()),
            };
            match session.queue_frame(peer, frame) {
                Ok(()) => {
                    self.forfeit_framed.retain(|(framed, _)| *framed != peer);
                    self.forfeit_framed.push((peer, tick));
                }
                Err(error) if waiting(&error) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    fn accept(&mut self, peer: PeerId, message: Message) -> Result<(), DriverError> {
        let host = self.is_host();
        // Spectators have no say in the match: anything they send, and any
        // malformed or slow traffic of theirs, never reaches the session.
        if host && !self.peers.contains(&peer) {
            return Ok(());
        }
        if let Message::Finished {
            session,
            revision,
            peer: claimed,
            tick,
        } = &message
        {
            let valid = self.ended() == Some(EndReason::MatchComplete)
                && self.config.as_ref().is_some_and(|config| {
                    config.session == *session
                        && config.revision == *revision
                        && config.peers.contains(claimed)
                })
                && self
                    .session()
                    .is_some_and(|session| session.coordinator().next_tick() == *tick)
                && if host {
                    peer == *claimed
                } else {
                    peer == HOST_PEER
                };
            if valid && self.finish.finished(*claimed) && host {
                self.send(None, &message)?;
            }
            return Ok(());
        }
        // Chat is accepted in every phase and never touches the match.
        if let Message::ChatRequest(request) = &message {
            if host && self.peers.contains(&peer) {
                self.route_chat(peer, request);
            }
            return Ok(());
        }
        if let Message::Chat(delivery) = &message {
            if !host && peer == HOST_PEER {
                let line = self.chat.receive(delivery);
                self.events.push(SessionEvent::Chat(line));
            }
            return Ok(());
        }
        if let Message::Offer(config) = &message
            && !host
            && peer == HOST_PEER
            && config.victories != self.victories
        {
            return Err(NetworkError::Configuration(
                "The host's offer does not match the lobby's Victories Required.".into(),
            )
            .into());
        }
        match (&mut self.phase, message) {
            // A first offer; a rejoining joiner (no preparation yet) takes
            // the recovery arm below instead.
            (Phase::Offered(prepared), Message::Offer(config))
                if !host && peer == HOST_PEER && prepared.is_some() =>
            {
                let Some(prepared) = prepared.take() else {
                    return Ok(());
                };
                if self.observer {
                    // A spectator follows from tick zero; it never readies.
                    let session = prepared.observe(config.clone(), self.local)?;
                    self.config = Some(config);
                    self.phase = Phase::Running(session);
                    self.events.push(SessionEvent::Started);
                    return Ok(());
                }
                let mut session = prepared.join(config.clone(), self.local)?;
                let ready = session.ready()?;
                session.accept_ready(self.local, ready)?;
                self.config = Some(config);
                self.phase = Phase::Barrier(session);
                self.send(None, &Message::Ready(ready))?;
            }
            // A re-offer during play (or after rejoining) starts recovery.
            (Phase::Running(_) | Phase::Offered(None), Message::Offer(config))
                if !host && peer == HOST_PEER =>
            {
                self.config = Some(config);
                if self.assembler.is_none() {
                    self.assembler = Some(RecoveryAssembler::default());
                    self.events.push(SessionEvent::Recovering);
                }
            }
            (_, Message::RecoveryChunk(chunk)) if !host && peer == HOST_PEER => {
                let (Some(assembler), Some(config)) = (&mut self.assembler, &self.config) else {
                    return Ok(());
                };
                let Some(snapshot) = assembler.accept(config, HOST_PEER, chunk)? else {
                    return Ok(());
                };
                let config = config.clone();
                self.assembler = None;
                let reprepare = self.reprepare.as_mut().ok_or_else(|| {
                    NetworkError::Configuration("This peer cannot rebuild its match.".into())
                })?;
                let prepared = reprepare().map_err(NetworkError::Configuration)?;
                let recovered = prepared.recover(config, self.local, &snapshot)?;
                let confirm = recovered.recovery_confirm()?;
                self.phase = Phase::Running(recovered);
                self.framed = None;
                self.input_at = None;
                // The host awaits a player's confirmation, not a spectator's.
                if !self.observer {
                    self.send(Some(HOST_PEER), &Message::RecoveryConfirm(confirm))?;
                }
                self.events.push(SessionEvent::Recovered(self.local));
                for batch in std::mem::take(&mut self.buffered) {
                    let Phase::Running(session) = &mut self.phase else {
                        break;
                    };
                    if batch.work.tick < session.coordinator().next_tick() {
                        continue;
                    }
                    let report = session.accept_tick(HOST_PEER, &batch)?;
                    let finished = report.finished;
                    self.events.push(SessionEvent::Tick(report));
                    if finished {
                        self.end(EndReason::MatchComplete);
                        break;
                    }
                }
            }
            (Phase::Running(session), Message::RecoveryConfirm(confirm)) if host => {
                if !self.recovering.contains(&peer) {
                    return Ok(());
                }
                session.accept_recovery_confirm(peer, confirm)?;
                self.recovering.retain(|recovering| *recovering != peer);
                self.lost.retain(|(lost, _)| *lost != peer);
                self.control(SessionControl::PeerReconnected(peer))?;
                self.control(SessionControl::Pause(false))?;
                self.events.push(SessionEvent::Recovered(peer));
            }
            (Phase::Running(session), Message::Hash(report)) => {
                // Spectators take no part in integrity reports.
                if !host && (peer != HOST_PEER || self.observer) {
                    return Ok(());
                }
                let divergence = session.accept_hash(peer, report)?;
                if host
                    && let Some(divergence) = divergence
                    && !self.recovering.contains(&peer)
                {
                    let capture = session.desync_capture(divergence)?.encode()?;
                    if self.captures.len() == MAX_CAPTURES {
                        self.captures.remove(0);
                    }
                    self.captures.push((peer, capture));
                    self.events.push(SessionEvent::Desynchronized {
                        peer,
                        tick: divergence.tick,
                    });
                    self.control(SessionControl::PeerDesynchronized {
                        peer,
                        tick: divergence.tick,
                    })?;
                    self.recover_peer(peer)?;
                }
                // A joiner that diverged from the host is latched by
                // accept_hash and refuses ticks until the host's recovery.
            }
            (Phase::Barrier(session), Message::Ready(ready)) if host => {
                session.accept_ready(peer, ready)?;
                if !self.readied.contains(&peer) {
                    self.readied.push(peer);
                }
                if self.peers.iter().all(|peer| self.readied.contains(peer)) {
                    let barrier = session.start_barrier()?;
                    session.accept_start(HOST_PEER, barrier)?;
                    self.send(None, &Message::Start(barrier))?;
                    self.begin();
                }
            }
            (Phase::Barrier(session), Message::Start(barrier)) if !host && peer == HOST_PEER => {
                session.accept_start(HOST_PEER, barrier)?;
                self.begin();
            }
            (Phase::Running(session), Message::Frame(frame)) if host => {
                // A forfeited machine no longer plays; the host frames for it.
                if session.coordinator().forfeited().any(|p| p == peer) {
                    return Ok(());
                }
                // A joiner's frames ahead are empty; its input comes on its
                // own and takes the earliest tick not yet ordered (#85).
                let queued = if frame.actions.is_empty() {
                    session.queue_frame(peer, frame)
                } else {
                    session.place_input(peer, frame).map(drop)
                };
                match queued {
                    Ok(()) => {}
                    // A recovering or paused peer's stale frame is not fatal.
                    Err(error) if waiting(&error) || self.recovering.contains(&peer) => {}
                    Err(error) => return Err(error.into()),
                }
                self.order_ticks()?;
            }
            (_, Message::Tick(batch))
                if !host && peer == HOST_PEER && self.observer && self.assembler.is_some() =>
            {
                if self.buffered.len() < MAX_BUFFERED_TICKS {
                    self.buffered.push(batch);
                }
            }
            (Phase::Running(session), Message::Tick(batch)) if !host && peer == HOST_PEER => {
                if self.assembler.is_some() {
                    return Ok(());
                }
                let report = match session.accept_tick(HOST_PEER, &batch) {
                    Ok(report) => report,
                    // Diverged: refuse ticks until the host's recovery.
                    Err(NetworkError::Protocol(w2_net::Error::Desynchronized)) => return Ok(()),
                    Err(error) => return Err(error.into()),
                };
                if let Some(hash) = report.hash_report.clone()
                    && !self.observer
                {
                    self.send(Some(HOST_PEER), &Message::Hash(hash))?;
                }
                let finished = report.finished;
                self.events.push(SessionEvent::Tick(report));
                if finished {
                    self.end(EndReason::MatchComplete);
                }
            }
            (
                Phase::Running(_),
                Message::Pace {
                    session,
                    revision,
                    slack,
                },
            ) if !host && peer == HOST_PEER => {
                if self
                    .config
                    .as_ref()
                    .is_some_and(|config| config.session == session && config.revision == revision)
                {
                    self.lead_adjust = paced(self.lead_adjust, slack);
                }
            }
            (Phase::Running(session) | Phase::Barrier(session), Message::Control(control)) => {
                if host {
                    return Ok(());
                }
                session.accept_control(peer, control)?;
                if let Some(reason) = session.ended() {
                    self.end(reason);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn begin(&mut self) {
        let phase = std::mem::replace(&mut self.phase, Phase::Offered(None));
        self.phase = match phase {
            Phase::Barrier(session) => Phase::Running(session),
            other => other,
        };
        self.events.push(SessionEvent::Started);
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

    /// Host: it ended a step waiting for `peer`'s frame. The joiner hears
    /// at once, once per wait, so its lead grows within a round trip.
    fn waited_for(&mut self, peer: PeerId) {
        self.stalls += 1;
        if self.stalled == Some(peer) {
            return;
        }
        self.stalled = Some(peer);
        match self.pacing.iter_mut().find(|slack| slack.peer == peer) {
            Some(slack) => slack.waited = true,
            None => self.pacing.push(Slack {
                peer,
                least: 0,
                waited: true,
            }),
        }
        self.pace(peer, -1);
    }

    /// Host, at each hash window: tell each joiner whose frames ran other
    /// than [`TARGET_SLACK`] ticks early at the least, unless it already
    /// heard that the host waited. A joiner on target hears nothing.
    fn report_pace(&mut self) {
        for slack in std::mem::take(&mut self.pacing) {
            let least = i8::try_from(slack.least).unwrap_or(i8::MAX);
            if !slack.waited && least != TARGET_SLACK {
                self.pace(slack.peer, least);
            }
        }
    }

    fn pace(&mut self, peer: PeerId, slack: i8) {
        let Some(config) = &self.config else {
            return;
        };
        let message = Message::Pace {
            session: config.session,
            revision: config.revision,
            slack,
        };
        // Advice only: a joiner that just left simply misses it.
        if let Ok(bytes) = message.encode() {
            let _ = self.transport.send(Some(peer), Channel::Reliable, &bytes);
        }
    }

    /// Leave deliberately; a host ends the session for everyone.
    pub fn leave(&mut self) {
        if self.is_host() {
            if let Some(session) = self.session()
                && let Ok(control) =
                    session.control_message(SessionControl::End(EndReason::HostLeft))
            {
                let _ = self.send(None, &Message::Control(control));
            }
            self.end(EndReason::HostLeft);
        } else if let Ok(bytes) = w2_net::lobby::LobbyMessage::Leave.encode() {
            // Tell the host first, so this machine's teams forfeit at once.
            let _ = self
                .transport
                .send(Some(HOST_PEER), Channel::Reliable, &bytes);
        }
        self.transport.disconnect(None);
    }
}

impl std::error::Error for DriverError {}

#[cfg(test)]
mod tests;
