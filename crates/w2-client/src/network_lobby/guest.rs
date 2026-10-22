//! A joining player's lobby: greeting, password challenge, roster, Setup
//! chunks and its requests to the host.

use super::*;

impl<T: SessionTransport> LobbyGuest<T> {
    pub fn new(transport: T, name: &str, rules: u32) -> Result<Self, LobbyError> {
        let name = clean_name(name)
            .ok_or_else(|| LobbyError::Unavailable("Choose a player name first.".into()))?;
        Ok(Self {
            transport,
            name,
            rules,
            greeted: false,
            challenge: None,
            late: None,
            room_games: Vec::new(),
            nation: 0,
            waiting: Vec::new(),
            password: None,
            roster: None,
            chunks: Vec::new(),
            setup: None,
            starting: None,
            refused: None,
            chat_box: crate::network_chat::ChatBox::default(),
            events: Vec::new(),
        })
    }
    /// Every chat line, formatted with its original colour role.
    pub fn chat_lines(&self) -> impl Iterator<Item = &crate::network_chat::ChatLine> {
        self.chat_box.lines()
    }
    pub fn chat_revision(&self) -> u64 {
        self.chat_box.revision()
    }
    /// This player's Nation, sent with its name when the host greets it.
    pub fn set_nation(&mut self, nation: u8) {
        self.nation = valid_nation(nation);
    }
    /// The players the host still waits for while starting.
    pub fn waiting(&self) -> &[PeerId] {
        &self.waiting
    }
    pub fn chat_box_mut(&mut self) -> &mut crate::network_chat::ChatBox {
        &mut self.chat_box
    }
    pub(super) fn sync_chat_names(&mut self) {
        if let Some(local) = self.transport.local_peer() {
            self.chat_box.set_local(local);
        }
        if let Some(roster) = &self.roster {
            self.chat_box
                .set_names(roster.members.iter().map(|m| (m.peer, m.name.clone())));
        }
    }

    #[cfg(test)]
    pub fn into_transport(self) -> T {
        self.transport
    }
    pub fn local_peer(&self) -> Option<PeerId> {
        self.transport.local_peer()
    }
    pub fn roster(&self) -> Option<&Roster> {
        self.roster.as_ref()
    }
    pub fn setup(&self) -> Option<&NetworkSetup> {
        self.setup.as_ref()
    }
    #[cfg(test)]
    pub fn refused(&self) -> Option<Refusal> {
        self.refused
    }
    /// Setup parts received of the total while the host's Setup arrives.
    pub fn setup_progress(&self) -> Option<(usize, usize)> {
        (self.setup.is_none() && !self.chunks.is_empty()).then(|| {
            (
                self.chunks.iter().filter(|chunk| chunk.is_some()).count(),
                self.chunks.len(),
            )
        })
    }
    pub fn take_events(&mut self) -> Vec<LobbyEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn poll(&mut self) -> Result<(), LobbyError> {
        let mut events = Vec::new();
        self.transport.poll(&mut events)?;
        for event in events {
            match event {
                // The host speaks first with its challenge.
                PeerEvent::Connected { peer, .. } if peer == HOST_PEER => {}
                PeerEvent::Disconnected { reason, .. } => {
                    let text = match self.refused {
                        Some(refusal) => refusal.to_string(),
                        None => reason.to_string(),
                    };
                    self.events.push(LobbyEvent::Disconnected(text));
                }
                PeerEvent::Message { peer, bytes, .. }
                    if peer == HOST_PEER && !LobbyMessage::is_lobby(&bytes) =>
                {
                    if let Ok(w2_net::Message::Chat(delivery)) = w2_net::Message::decode(&bytes) {
                        self.sync_chat_names();
                        self.chat_box.receive(&delivery);
                        self.events.push(LobbyEvent::Chat {
                            from: delivery.from.unwrap_or(PeerId(0)),
                            text: delivery.text,
                        });
                    }
                }
                PeerEvent::Message { peer, bytes, .. }
                    if peer == HOST_PEER && LobbyMessage::is_lobby(&bytes) =>
                {
                    match LobbyMessage::decode(&bytes) {
                        Ok(message) => self.accept(message),
                        Err(w2_net::Error::Version) => {
                            self.refused = Some(Refusal::Incompatible);
                            self.events.push(LobbyEvent::Refused(Refusal::Incompatible));
                        }
                        Err(error) => return Err(error.into()),
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn greet(&mut self) -> Result<(), LobbyError> {
        let Some((salt, required)) = self.challenge else {
            return Ok(());
        };
        if self.greeted {
            return Ok(());
        }
        if required && self.password.is_none() {
            self.events.push(LobbyEvent::PasswordNeeded);
            return Ok(());
        }
        self.greeted = true;
        let proof = required
            .then(|| {
                self.password
                    .as_deref()
                    .map(|password| password_proof(&salt, password))
            })
            .flatten();
        send(
            &mut self.transport,
            None,
            &LobbyMessage::Hello {
                rules: self.rules,
                name: self.name.clone(),
                nation: self.nation,
                proof,
            },
        )
    }

    /// Supply the game's password (before or after the host asks for it).
    pub fn set_password(&mut self, password: &str) -> Result<(), LobbyError> {
        let password = password.trim();
        if password.is_empty() {
            return Err(LobbyError::Unavailable("Type the game's password.".into()));
        }
        self.password = Some(password.to_owned());
        self.greet()
    }

    /// This player joined a match already running, so it watches by
    /// rebuilding from the host's agreed history.
    pub fn joined_late(&self) -> bool {
        self.late == Some(true)
    }

    /// Whether the host asked for a password this player has not given.
    pub fn password_needed(&self) -> bool {
        !self.greeted && self.challenge.is_some_and(|(_, required)| required)
    }

    pub(super) fn accept(&mut self, message: LobbyMessage) {
        match message {
            LobbyMessage::Challenge { salt, password } => {
                if self.challenge.is_none() {
                    self.challenge = Some((salt, password));
                    if let Err(error) = self.greet() {
                        self.events
                            .push(LobbyEvent::Disconnected(error.to_string()));
                    }
                }
            }
            LobbyMessage::Refuse(reason) => {
                self.refused = Some(reason);
                self.events.push(LobbyEvent::Refused(reason));
            }
            LobbyMessage::Roster(roster) => {
                let setup_changed = self
                    .roster
                    .as_ref()
                    .is_none_or(|previous| previous.setup != roster.setup);
                if setup_changed {
                    self.setup = None;
                    let total = (roster.setup_bytes as usize).div_ceil(MAX_CHUNK_BYTES);
                    self.chunks = vec![None; total];
                }
                // A newer revision means the host reopened the lobby.
                if self
                    .starting
                    .is_some_and(|(_, revision)| revision != roster.revision)
                {
                    self.starting = None;
                }
                self.late.get_or_insert(roster.started);
                self.roster = Some(roster);
                self.events.push(LobbyEvent::RosterChanged);
            }
            LobbyMessage::SetupChunk {
                setup,
                index,
                total,
                bytes,
            } => {
                let Some(roster) = &self.roster else {
                    return;
                };
                if setup != roster.setup || usize::from(total) != self.chunks.len() {
                    return;
                }
                if let Some(chunk) = self.chunks.get_mut(usize::from(index)) {
                    *chunk = Some(bytes);
                }
                if self.chunks.iter().all(Option::is_some) && self.setup.is_none() {
                    let bytes: Vec<u8> = self.chunks.iter().flatten().flatten().copied().collect();
                    if let Ok(decoded) = NetworkSetup::decode(&bytes)
                        && decoded.digest().ok() == Some(setup)
                    {
                        self.setup = Some(decoded);
                        self.events.push(LobbyEvent::SetupReceived);
                    }
                }
            }
            LobbyMessage::Chat { from, text } => {
                self.events.push(LobbyEvent::Chat { from, text });
            }
            LobbyMessage::Starting { session, revision } => {
                if self
                    .roster
                    .as_ref()
                    .is_some_and(|roster| roster.revision == revision)
                {
                    self.starting = Some((session, revision));
                    self.events.push(LobbyEvent::Starting);
                }
            }
            LobbyMessage::Leave => {
                self.events
                    .push(LobbyEvent::Disconnected("The host closed the game.".into()));
            }
            LobbyMessage::RoomGames(games) => {
                self.room_games = games;
                self.events.push(LobbyEvent::RoomGamesChanged);
            }
            LobbyMessage::Waiting(peers) => self.waiting = peers,
            _ => {}
        }
    }

    pub(super) fn request(&mut self, message: LobbyMessage) -> Result<(), LobbyError> {
        if self.roster.is_none() {
            return Err(LobbyError::Unavailable("Still joining the game.".into()));
        }
        send(&mut self.transport, None, &message)
    }

    pub fn claim(&mut self, slot: u8) -> Result<(), LobbyError> {
        self.request(LobbyMessage::Claim { slot })
    }
    pub fn release(&mut self, slot: u8) -> Result<(), LobbyError> {
        self.request(LobbyMessage::Release { slot })
    }

    /// Confirm the current roster and Setup. The caller verifies local data
    /// (see [`NetworkSetup::prepare_start`]) before declaring ready.
    pub fn set_ready(&mut self, ready: bool) -> Result<(), LobbyError> {
        let Some(roster) = &self.roster else {
            return Err(LobbyError::Unavailable("Still joining the game.".into()));
        };
        if ready && self.setup.is_none() {
            return Err(LobbyError::Unavailable(
                "Still receiving the host's Setup.".into(),
            ));
        }
        let message = LobbyMessage::Ready {
            revision: roster.revision,
            setup: roster.setup,
            ready,
        };
        self.request(message)
    }

    pub fn say(&mut self, text: &str) -> Result<(), LobbyError> {
        let text = clean_chat(text)
            .ok_or_else(|| LobbyError::Unavailable("Type a message first.".into()))?;
        self.local_peer().ok_or(TransportError::NotConnected)?;
        self.sync_chat_names();
        match self
            .chat_box
            .compose(&text)
            .map_err(|error| LobbyError::Unavailable(error.to_string()))?
        {
            crate::network_chat::Outgoing::Local => Ok(()),
            crate::network_chat::Outgoing::Request(request) => {
                let bytes = w2_net::Message::ChatRequest(request).encode()?;
                self.transport
                    .send(Some(HOST_PEER), Channel::Reliable, &bytes)?;
                Ok(())
            }
        }
    }

    pub fn leave(&mut self) {
        let _ = send(&mut self.transport, None, &LobbyMessage::Leave);
        self.transport.disconnect(None);
    }

    /// The frozen start once the host has begun, with the verified Setup.
    pub fn start(&self) -> Option<LobbyStart> {
        let (session, revision) = self.starting?;
        let roster = self.roster.as_ref()?;
        let (peers, spectators) = split_members(&roster.members, &roster.slots);
        Some(LobbyStart {
            session,
            revision,
            setup: self.setup.clone()?,
            peers,
            spectators,
            slots: roster.slots.clone(),
            names: roster
                .members
                .iter()
                .map(|member| (member.peer, member.name.clone()))
                .collect(),
            victories: roster.policy.victories,
            continues_series: roster.continues_series,
        })
    }
}
