//! Incoming transport event polling and lockstep protocol message handling.
use super::pacing::paced;
use super::*;
use crate::network_transport::PeerEvent;
use w2_net::SessionControl;

impl<T: SessionTransport> NetworkSessionDriver<T> {
    /// Host: deliver one authenticated sender's chat to exactly its recipients.
    pub(super) fn route_chat(&mut self, sender: PeerId, request: &w2_net::chat::ChatRequest) {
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
                    // A malformed message from any peer is dropped whole; it
                    // never aborts the rest of this poll.
                    let Ok(message) = Message::decode(&bytes) else {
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
}
