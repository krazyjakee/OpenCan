//! Session lifecycle transitions: start barrier, recovery, forfeit, spectators and leave.
use super::*;
use w2_net::SessionControl;

impl<T: SessionTransport> NetworkSessionDriver<T> {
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

    pub(super) fn end(&mut self, reason: EndReason) {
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
                // the presentation liveness bound still applies.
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
    pub(super) fn control(&mut self, action: SessionControl) -> Result<(), DriverError> {
        let Phase::Running(session) = &mut self.phase else {
            return Ok(());
        };
        let control = session.control_message(action)?;
        session.accept_control(HOST_PEER, control)?;
        self.send(None, &Message::Control(control))
    }

    /// Host: send the offer and the agreed history to a returning peer.
    pub(super) fn recover_peer(&mut self, peer: PeerId) -> Result<(), DriverError> {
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

    /// Host: tell a late or stale connection the match already started.
    pub(super) fn refuse(&mut self, peer: PeerId) {
        if let Ok(bytes) =
            w2_net::lobby::LobbyMessage::Refuse(w2_net::lobby::Refusal::Started).encode()
        {
            let _ = self.transport.send(Some(peer), Channel::Reliable, &bytes);
        }
        self.transport.disconnect(Some(peer));
    }

    /// Host: a lost player who misses the reconnect window forfeits;
    /// the match goes on without them.
    pub(super) fn expire_lost(&mut self) -> Result<(), DriverError> {
        if !self.is_host() || !self.running() {
            return Ok(());
        }
        let expired: Vec<PeerId> = self
            .lost
            .iter()
            .filter(|(_, since)| since.elapsed() >= RECONNECT_WINDOW)
            .map(|(peer, _)| *peer)
            .collect();
        for peer in expired {
            self.forfeit(peer)?;
        }
        Ok(())
    }

    pub(super) fn has_forfeited(&self, peer: PeerId) -> bool {
        self.session()
            .is_some_and(|session| session.coordinator().forfeited().any(|p| p == peer))
    }

    /// Host: every team of `peer`'s machine surrenders on its turn, as in
    /// the original when a player quits. The session resumes once no other
    /// player is awaited.
    pub(super) fn forfeit(&mut self, peer: PeerId) -> Result<(), DriverError> {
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
    pub(super) fn frame_forfeited(&mut self) -> Result<(), DriverError> {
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

    pub(super) fn begin(&mut self) {
        let phase = std::mem::replace(&mut self.phase, Phase::Offered(None));
        self.phase = match phase {
            Phase::Barrier(session) => Phase::Running(session),
            other => other,
        };
        self.events.push(SessionEvent::Started);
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
