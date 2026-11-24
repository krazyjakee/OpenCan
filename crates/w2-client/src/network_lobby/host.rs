//! The authoritative host's lobby: admission, roster, slots, readiness,
//! chat and the Setup it sends.

use super::*;

impl<T: SessionTransport> LobbyHost<T> {
    pub fn new(transport: T, name: &str, rules: u32) -> Result<Self, LobbyError> {
        let name = clean_name(name)
            .ok_or_else(|| LobbyError::Unavailable("Choose a player name first.".into()))?;
        Ok(Self {
            transport,
            rules,
            members: vec![Member {
                peer: HOST_PEER,
                name,
                nation: 0,
                ready: false,
            }],
            pending: Vec::new(),
            slots: Vec::new(),
            setup: None,
            revision: 0,
            policy: RoomPolicy::default(),
            password: None,
            game_name: None,
            offers: Vec::new(),
            entered: Vec::new(),
            running: None,
            continues_series: false,
            room_games: Vec::new(),
            started: false,
            chat_box: crate::network_chat::ChatBox::new(HOST_PEER),
            events: Vec::new(),
        })
    }

    #[cfg(test)]
    pub fn into_transport(self) -> T {
        self.transport
    }
    /// Every chat line, formatted with its original colour role.
    pub fn chat_lines(&self) -> impl Iterator<Item = &crate::network_chat::ChatLine> {
        self.chat_box.lines()
    }
    pub fn chat_revision(&self) -> u64 {
        self.chat_box.revision()
    }
    pub fn chat_box_mut(&mut self) -> &mut crate::network_chat::ChatBox {
        &mut self.chat_box
    }
    pub(super) fn sync_chat_names(&mut self) {
        self.chat_box
            .set_names(self.members.iter().map(|m| (m.peer, m.name.clone())));
    }
    /// Host routing for one authenticated sender: exact recipients,
    /// hidden anonymous senders, whisper notices for private lines.
    pub(super) fn route_chat(
        &mut self,
        sender: PeerId,
        request: &w2_net::chat::ChatRequest,
    ) -> Result<(), LobbyError> {
        self.sync_chat_names();
        let peers: Vec<PeerId> = self.members.iter().map(|m| m.peer).collect();
        let deliveries = w2_net::chat::route(sender, request, &peers)
            .map_err(|error| LobbyError::Protocol(error.to_string()))?;
        for (to, delivery) in deliveries {
            if to == HOST_PEER {
                self.chat_box.receive(&delivery);
                self.events.push(LobbyEvent::Chat {
                    from: delivery.from.unwrap_or(PeerId(0)),
                    text: delivery.text,
                });
            } else {
                let bytes = w2_net::Message::Chat(delivery).encode()?;
                // A recipient that just left simply misses the line.
                let _ = self.transport.send(Some(to), Channel::Reliable, &bytes);
            }
        }
        Ok(())
    }
    pub fn members(&self) -> &[Member] {
        &self.members
    }
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }
    pub fn setup(&self) -> Option<&NetworkSetup> {
        self.setup.as_ref().map(|(setup, ..)| setup)
    }
    #[cfg(test)]
    pub fn revision(&self) -> u32 {
        self.revision
    }
    pub fn take_events(&mut self) -> Vec<LobbyEvent> {
        std::mem::take(&mut self.events)
    }

    /// Install (or replace) the shared Setup. `cpu_skills` are the prepared
    /// identity's per-team CPU skills; those teams stay CPU, the others are
    /// open for players. The host keeps the first human team it held.
    pub fn set_setup(
        &mut self,
        setup: NetworkSetup,
        cpu_skills: &[Option<u8>],
    ) -> Result<(), LobbyError> {
        self.entered = vec![None; cpu_skills.len()];
        self.install_setup(setup, cpu_skills)
    }

    pub(super) fn install_setup(
        &mut self,
        setup: NetworkSetup,
        cpu_skills: &[Option<u8>],
    ) -> Result<(), LobbyError> {
        if self.started {
            return Err(LobbyError::Unavailable(
                "The match has already started.".into(),
            ));
        }
        let encoded = setup.encode().map_err(LobbyError::Unavailable)?;
        let digest = setup.digest().map_err(LobbyError::Unavailable)?;
        let previous: Vec<_> = self.slots.iter().map(|slot| slot.owner).collect();
        self.slots = cpu_skills
            .iter()
            .enumerate()
            .map(|(index, skill)| Slot {
                owner: match (skill, previous.get(index)) {
                    (Some(_), _) => SlotOwner::Cpu,
                    // A player's own team is theirs while they stay.
                    (None, _) if self.entered.get(index).copied().flatten().is_some() => {
                        let peer = self.entered[index].expect("checked");
                        if self.members.iter().any(|member| member.peer == peer) {
                            SlotOwner::Peer(peer)
                        } else {
                            SlotOwner::Open
                        }
                    }
                    (None, Some(SlotOwner::Peer(peer)))
                        if self.members.iter().any(|member| member.peer == *peer) =>
                    {
                        SlotOwner::Peer(*peer)
                    }
                    _ => SlotOwner::Open,
                },
            })
            .collect();
        // A joiner who enters its own teams gives up the seat it was given
        // on admission once those teams reach its Teams Per Player.
        self.release_extra_claims();
        if !self
            .slots
            .iter()
            .any(|slot| slot.owner == SlotOwner::Peer(HOST_PEER))
            && let Some(slot) = self
                .slots
                .iter_mut()
                .find(|slot| slot.owner == SlotOwner::Open)
        {
            slot.owner = SlotOwner::Peer(HOST_PEER);
        }
        self.setup = Some((setup, encoded, digest));
        self.changed()?;
        let joined: Vec<_> = self.members[1..].iter().map(|member| member.peer).collect();
        for peer in joined {
            self.send_setup(peer)?;
        }
        Ok(())
    }

    pub fn policy(&self) -> RoomPolicy {
        self.policy
    }
    /// The host's own copy of the game password.
    pub fn password(&self) -> Option<&str> {
        self.password.as_deref()
    }
    /// The name the host gave the game; `None` lists the default name.
    pub fn game_name(&self) -> Option<&str> {
        self.game_name.as_deref()
    }
    pub fn set_game_name(&mut self, name: Option<String>) {
        self.game_name = name;
    }

    /// Open Door lists the game and admits players; Close Door stops new
    /// joins. A new game starts closed while the host configures it.
    pub fn set_door(&mut self, open: bool) -> Result<(), LobbyError> {
        if self.started {
            return Err(LobbyError::Unavailable(
                "The match has already started.".into(),
            ));
        }
        self.policy.open = open;
        self.events.push(LobbyEvent::RosterChanged);
        self.broadcast_roster()
    }

    /// Protect new joins with a password (players already in stay). Empty
    /// or `None` removes the protection.
    pub fn set_password(&mut self, password: Option<&str>) -> Result<(), LobbyError> {
        let password = password
            .map(str::trim)
            .filter(|password| !password.is_empty());
        if password.is_some_and(|password| password.len() > MAX_NAME_BYTES) {
            return Err(LobbyError::Unavailable("That password is too long.".into()));
        }
        self.password = password.map(str::to_owned);
        self.policy.protected = self.password.is_some();
        self.events.push(LobbyEvent::RosterChanged);
        self.broadcast_roster()
    }

    /// How many teams each player may play. Lowering it releases a player's
    /// extra teams, and every player confirms the new roster again.
    pub fn set_teams_per_player(&mut self, teams: u8) -> Result<(), LobbyError> {
        if !(1..=MAX_TEAMS_PER_PLAYER).contains(&teams) {
            return Err(LobbyError::Unavailable(format!(
                "Teams per player must be 1 to {MAX_TEAMS_PER_PLAYER}."
            )));
        }
        if self.policy.teams_per_player == teams {
            return Ok(());
        }
        self.policy.teams_per_player = teams;
        for (peer, records) in &mut self.offers {
            if records.len() > usize::from(teams) {
                records.truncate(usize::from(teams));
                self.events.push(LobbyEvent::TeamsOffered(*peer));
            }
        }
        self.release_extra_claims();
        self.changed()
    }

    /// Victories Required (#33). The host owns the target; changing it is
    /// a new roster revision every player confirms again. It stays fixed
    /// while a series is in progress, so every round of a series is scored
    /// against the same target.
    pub fn set_victories(&mut self, victories: u8) -> Result<(), LobbyError> {
        if !(w2_net::MIN_VICTORIES..=w2_net::MAX_VICTORIES).contains(&victories) {
            return Err(LobbyError::Unavailable(format!(
                "Victories required must be {} to {}.",
                w2_net::MIN_VICTORIES,
                w2_net::MAX_VICTORIES
            )));
        }
        if self.policy.victories == victories {
            return Ok(());
        }
        if self.started {
            return Err(LobbyError::Unavailable(
                "The match has already started.".into(),
            ));
        }
        if self.continues_series {
            return Err(LobbyError::Unavailable(
                "Victories required stays fixed until a team wins the series.".into(),
            ));
        }
        self.policy.victories = victories;
        self.changed()
    }

    /// Whether the next round continues a series in progress.
    pub fn continues_series(&self) -> bool {
        self.continues_series
    }

    /// Record whether the next round continues the series (#33). Called on
    /// returning from a match, before [`Self::reopen`] broadcasts it.
    pub fn set_continues_series(&mut self, continues: bool) {
        self.continues_series = continues;
    }

    pub(super) fn holds(&self, peer: PeerId) -> u8 {
        self.slots
            .iter()
            .filter(|slot| slot.owner == SlotOwner::Peer(peer))
            .count() as u8
    }

    /// Keep every player within Teams Per Player: a player's entered teams
    /// count first, and claimed teams past the limit reopen.
    fn release_extra_claims(&mut self) {
        let teams = self.policy.teams_per_player;
        let mut held: Vec<(PeerId, u8)> = Vec::new();
        for peer in self.entered.iter().flatten() {
            match held.iter_mut().find(|(holder, _)| holder == peer) {
                Some((_, count)) => *count += 1,
                None => held.push((*peer, 1)),
            }
        }
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if self.entered.get(index).copied().flatten().is_some() {
                continue;
            }
            if let SlotOwner::Peer(peer) = slot.owner {
                let count = match held.iter_mut().find(|(holder, _)| *holder == peer) {
                    Some((_, count)) => count,
                    None => {
                        held.push((peer, 0));
                        &mut held.last_mut().expect("just pushed").1
                    }
                };
                *count += 1;
                if *count > teams {
                    slot.owner = SlotOwner::Open;
                }
            }
        }
    }

    /// Seat `peer` in `slot`. At its Teams Per Player limit the player moves
    /// from a team it claimed instead, so choosing another open team
    /// switches to it. Entered teams are never claimable.
    fn claim_for(&mut self, peer: PeerId, slot: usize) -> bool {
        if self.entered_by(slot).is_some()
            || self.slots.get(slot).map(|target| target.owner) != Some(SlotOwner::Open)
        {
            return false;
        }
        if self.holds(peer) >= self.policy.teams_per_player {
            let Some(from) = (0..self.slots.len()).find(|index| {
                self.slots[*index].owner == SlotOwner::Peer(peer)
                    && self.entered_by(*index).is_none()
            }) else {
                return false;
            };
            self.slots[from].owner = SlotOwner::Open;
        }
        self.slots[slot].owner = SlotOwner::Peer(peer);
        true
    }

    /// Admission seats a new player in the first open team, so joining
    /// needs no extra choice; with none open it watches as a spectator.
    fn seat(&mut self, peer: PeerId) {
        if self.holds(peer) == 0
            && let Some(slot) = (0..self.slots.len()).find(|index| {
                self.slots[*index].owner == SlotOwner::Open && self.entered_by(*index).is_none()
            })
        {
            self.slots[slot].owner = SlotOwner::Peer(peer);
        }
    }

    pub(super) fn roster(&self) -> Roster {
        let (setup, setup_bytes) = self.setup.as_ref().map_or(([0; 32], 0), |(_, bytes, d)| {
            (*d, u32::try_from(bytes.len()).unwrap_or(u32::MAX))
        });
        Roster {
            revision: self.revision,
            members: self.members.clone(),
            slots: self.slots.clone(),
            setup,
            setup_bytes,
            policy: self.policy,
            started: self.started,
            continues_series: self.continues_series,
        }
    }

    /// Bump the revision, clear readiness and broadcast the roster.
    pub(super) fn changed(&mut self) -> Result<(), LobbyError> {
        self.revision = self.revision.wrapping_add(1);
        for member in &mut self.members {
            member.ready = false;
        }
        self.events.push(LobbyEvent::RosterChanged);
        self.broadcast_roster()
    }

    /// The host's own Nation, shown beside its name.
    pub fn set_nation(&mut self, nation: u8) {
        self.members[0].nation = valid_nation(nation);
    }

    /// 0x438697: tell every joiner which players have not yet confirmed the
    /// start, so each machine lists the same waiting names.
    pub fn announce_waiting(&mut self, waiting: Vec<PeerId>) -> Result<(), LobbyError> {
        if self.members.len() > 1 {
            send(&mut self.transport, None, &LobbyMessage::Waiting(waiting))?;
        }
        Ok(())
    }

    pub(super) fn broadcast_roster(&mut self) -> Result<(), LobbyError> {
        let roster = LobbyMessage::Roster(self.roster());
        if self.members.len() > 1 {
            send(&mut self.transport, None, &roster)?;
        }
        Ok(())
    }

    pub(super) fn send_setup(&mut self, peer: PeerId) -> Result<(), LobbyError> {
        let Some((_, bytes, digest)) = &self.setup else {
            return Ok(());
        };
        let chunks: Vec<_> = bytes.chunks(MAX_CHUNK_BYTES).map(<[u8]>::to_vec).collect();
        let total = u16::try_from(chunks.len()).map_err(|_| w2_net::Error::Bounds)?;
        let digest = *digest;
        for (index, chunk) in chunks.into_iter().enumerate() {
            send(
                &mut self.transport,
                Some(peer),
                &LobbyMessage::SetupChunk {
                    setup: digest,
                    index: index as u16,
                    total,
                    bytes: chunk,
                },
            )?;
        }
        Ok(())
    }

    pub(super) fn remove(&mut self, peer: PeerId) -> Result<(), LobbyError> {
        self.pending.retain(|(pending, _)| *pending != peer);
        self.offers.retain(|(offerer, _)| *offerer != peer);
        self.forget_room_game(peer)?;
        let before = self.members.len();
        self.members.retain(|member| member.peer != peer);
        if self.members.len() == before {
            return Ok(());
        }
        for slot in &mut self.slots {
            if slot.owner == SlotOwner::Peer(peer) {
                slot.owner = SlotOwner::Open;
            }
        }
        self.events.push(LobbyEvent::Left(peer));
        self.changed()
    }

    /// Drain transport events and apply joiner requests.
    pub fn poll(&mut self) -> Result<(), LobbyError> {
        let mut events = Vec::new();
        self.transport.poll(&mut events)?;
        for event in events {
            match event {
                PeerEvent::Connected { peer, .. } => {
                    if !self.pending.iter().any(|(pending, _)| *pending == peer) {
                        let salt = crate::network_lan::random_bytes::<16>();
                        self.pending.push((peer, salt));
                        // A closed door turns players away before any
                        // password prompt (the Hello is checked again).
                        if !self.policy.open && !self.started {
                            self.refuse(peer, Refusal::Locked)?;
                            continue;
                        }
                        send(
                            &mut self.transport,
                            Some(peer),
                            &LobbyMessage::Challenge {
                                salt,
                                password: self.password.is_some(),
                            },
                        )?;
                    }
                }
                PeerEvent::Disconnected { peer, .. } => self.remove(peer)?,
                PeerEvent::Message { peer, bytes, .. } => {
                    if !LobbyMessage::is_lobby(&bytes) {
                        if let Ok(w2_net::Message::ChatRequest(request)) =
                            w2_net::Message::decode(&bytes)
                            && self.members.iter().any(|m| m.peer == peer)
                            && peer != HOST_PEER
                        {
                            // Malformed chat is dropped whole; it never
                            // reaches the roster, Setup or the match.
                            let _ = self.route_chat(peer, &request);
                        }
                        continue;
                    }
                    match LobbyMessage::decode(&bytes) {
                        Ok(message) => self.accept(peer, message)?,
                        Err(w2_net::Error::Version) => {
                            send(
                                &mut self.transport,
                                Some(peer),
                                &LobbyMessage::Refuse(Refusal::Incompatible),
                            )?;
                            self.transport.disconnect(Some(peer));
                        }
                        Err(_) => self.transport.disconnect(Some(peer)),
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn refuse(&mut self, peer: PeerId, reason: Refusal) -> Result<(), LobbyError> {
        send(
            &mut self.transport,
            Some(peer),
            &LobbyMessage::Refuse(reason),
        )?;
        self.pending.retain(|(pending, _)| *pending != peer);
        self.transport.disconnect(Some(peer));
        Ok(())
    }

    pub(super) fn accept(&mut self, peer: PeerId, message: LobbyMessage) -> Result<(), LobbyError> {
        if let LobbyMessage::Hello {
            rules,
            name,
            nation,
            proof,
        } = message
        {
            let Some(salt) = self
                .pending
                .iter()
                .find(|(pending, _)| *pending == peer)
                .map(|(_, salt)| *salt)
            else {
                return Ok(());
            };
            let refusal = if rules != self.rules {
                Some(Refusal::Incompatible)
            } else if !self.started && !self.policy.open {
                // A running match admits spectators; the door governs
                // players joining before Go!.
                Some(Refusal::Locked)
            } else if self.members.len() >= MAX_PEERS {
                Some(Refusal::Full)
            } else if let Some(password) = &self.password {
                match proof {
                    None => Some(Refusal::PasswordRequired),
                    Some(proof) if proof != password_proof(&salt, password) => {
                        Some(Refusal::WrongPassword)
                    }
                    Some(_) => None,
                }
            } else {
                None
            };
            if let Some(reason) = refusal {
                return self.refuse(peer, reason);
            }
            let Some(name) = clean_name(&name) else {
                return self.refuse(peer, Refusal::Name);
            };
            self.pending.retain(|(pending, _)| *pending != peer);
            self.members.push(Member {
                peer,
                name,
                nation: valid_nation(nation),
                ready: false,
            });
            self.events.push(LobbyEvent::Joined(peer));
            if let Some((session, revision)) = self.running {
                // A spectator of the running match: the frozen roster keeps
                // its revision, and the Setup precedes the start it joins.
                self.broadcast_roster()?;
                self.send_setup(peer)?;
                return send(
                    &mut self.transport,
                    Some(peer),
                    &LobbyMessage::Starting { session, revision },
                );
            }
            self.seat(peer);
            self.changed()?;
            self.send_room_games(peer)?;
            return self.send_setup(peer);
        }
        if !self.members.iter().any(|member| member.peer == peer) || self.started {
            return Ok(());
        }
        match message {
            LobbyMessage::Claim { slot } => {
                if self.claim_for(peer, usize::from(slot)) {
                    self.changed()?;
                }
            }
            LobbyMessage::OfferTeams { records } => self.accept_offer(peer, records),
            LobbyMessage::AnnounceGame(game) => self.accept_announcement(peer, game)?,
            LobbyMessage::Release { slot } => {
                // Entered teams are withdrawn by offering again, not released.
                if self.entered_by(usize::from(slot)).is_none()
                    && let Some(target) = self.slots.get_mut(usize::from(slot))
                    && target.owner == SlotOwner::Peer(peer)
                {
                    target.owner = SlotOwner::Open;
                    self.changed()?;
                }
            }
            LobbyMessage::Ready {
                revision,
                setup,
                ready,
            } => {
                let current = self.roster();
                if revision == current.revision
                    && setup == current.setup
                    && let Some(member) = self.members.iter_mut().find(|member| member.peer == peer)
                    && member.ready != ready
                {
                    member.ready = ready;
                    self.events.push(LobbyEvent::RosterChanged);
                    self.broadcast_roster()?;
                }
            }
            LobbyMessage::Chat { from, text } => {
                if from == peer
                    && let Some(text) = clean_chat(&text)
                {
                    self.say_as(peer, text)?;
                }
            }
            LobbyMessage::Leave => {
                self.transport.disconnect(Some(peer));
                self.remove(peer)?;
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn say_as(&mut self, from: PeerId, text: String) -> Result<(), LobbyError> {
        send(
            &mut self.transport,
            None,
            &LobbyMessage::Chat {
                from,
                text: text.clone(),
            },
        )?;
        self.events.push(LobbyEvent::Chat { from, text });
        Ok(())
    }

    /// Type a chat line as the host: a message, `/me`, `/anon`, `/msg`,
    /// `/ex` or `/inc` (the original commands).
    pub fn say(&mut self, text: &str) -> Result<(), LobbyError> {
        self.sync_chat_names();
        match self
            .chat_box
            .compose(text)
            .map_err(|error| LobbyError::Unavailable(error.to_string()))?
        {
            crate::network_chat::Outgoing::Local => Ok(()),
            crate::network_chat::Outgoing::Request(request) => {
                if request.kind == w2_net::chat::ChatKind::Public {
                    self.events.push(LobbyEvent::Chat {
                        from: HOST_PEER,
                        text: request.text.clone(),
                    });
                }
                self.route_chat(HOST_PEER, &request)
            }
        }
    }

    /// Remove a joined player: they are told why, their teams reopen and
    /// everyone sees them leave.
    pub fn dismiss(&mut self, peer: PeerId) -> Result<(), LobbyError> {
        if peer == HOST_PEER || !self.members.iter().any(|member| member.peer == peer) {
            return Err(LobbyError::Unavailable(
                "Choose a joined player first.".into(),
            ));
        }
        self.refuse(peer, Refusal::Dismissed)?;
        self.remove(peer)
    }

    pub fn claim(&mut self, slot: usize) -> Result<(), LobbyError> {
        if self.entered_by(slot).is_some() {
            return Err(LobbyError::Unavailable(
                "That team belongs to the player who entered it.".into(),
            ));
        }
        if self.slots.get(slot).map(|target| target.owner) != Some(SlotOwner::Open) {
            return Err(LobbyError::Unavailable(
                "That team is not available.".into(),
            ));
        }
        if !self.claim_for(HOST_PEER, slot) {
            return Err(LobbyError::Unavailable(
                "You already play as many teams as the game allows.".into(),
            ));
        }
        self.changed()
    }

    pub fn release(&mut self, slot: usize) -> Result<(), LobbyError> {
        match self.slots.get_mut(slot) {
            Some(target) if target.owner == SlotOwner::Peer(HOST_PEER) => {
                target.owner = SlotOwner::Open;
                self.changed()
            }
            _ => Err(LobbyError::Unavailable(
                "You do not control that team.".into(),
            )),
        }
    }

    pub fn set_ready(&mut self, ready: bool) -> Result<(), LobbyError> {
        self.members[0].ready = ready;
        self.events.push(LobbyEvent::RosterChanged);
        self.broadcast_roster()
    }

    /// Why Start is unavailable, if it is.
    pub fn start_blocker(&self) -> Option<String> {
        if self.setup.is_none() {
            return Some("Choose the teams and schemes in Setup first.".into());
        }
        if self.members.len() < 2 {
            return Some("Waiting for another player to join.".into());
        }
        if self.slots.iter().any(|slot| slot.owner == SlotOwner::Open) {
            return Some("Every human team needs a player.".into());
        }
        let (players, _) = split_members(&self.members, &self.slots);
        // Spectators never hold up the players.
        if let Some(member) = self
            .members
            .iter()
            .find(|member| !member.ready && players.contains(&member.peer))
        {
            return Some(format!("Waiting for {} to be ready.", member.name));
        }
        // The original asks the host to Close Door before Go!.
        if self.policy.open {
            return Some("Close the door before starting.".into());
        }
        None
    }

    /// Freeze the roster and tell every joiner the match is starting.
    pub fn start(&mut self, session: SessionId) -> Result<LobbyStart, LobbyError> {
        if let Some(reason) = self.start_blocker() {
            return Err(LobbyError::Unavailable(reason));
        }
        let Some((setup, ..)) = &self.setup else {
            unreachable!("start_blocker requires a setup");
        };
        let (peers, spectators) = split_members(&self.members, &self.slots);
        let start = LobbyStart {
            session,
            revision: self.revision,
            setup: setup.clone(),
            peers,
            spectators,
            slots: self.slots.clone(),
            names: self
                .members
                .iter()
                .map(|member| (member.peer, member.name.clone()))
                .collect(),
            victories: self.policy.victories,
            continues_series: self.continues_series,
        };
        send(
            &mut self.transport,
            None,
            &LobbyMessage::Starting {
                session,
                revision: self.revision,
            },
        )?;
        self.started = true;
        self.running = Some((session, self.revision));
        self.events.push(LobbyEvent::Starting);
        Ok(start)
    }

    /// Return to the lobby after a match: a new revision clears readiness,
    /// so the next start (a rematch) needs every player to confirm again.
    pub fn reopen(&mut self) -> Result<(), LobbyError> {
        // Password and team limits are kept; the door stays closed (as it
        // was for Go!) until the host opens it again.
        self.started = false;
        self.running = None;
        self.changed()
    }

    pub fn started(&self) -> bool {
        self.started
    }

    /// Leave as host: every joiner is told the session ended.
    pub fn close(&mut self) {
        let _ = send(&mut self.transport, None, &LobbyMessage::Leave);
        self.transport.disconnect(None);
    }
}
