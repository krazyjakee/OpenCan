//! Per-frame multiplayer polling: discovery, lobby events and start barrier.
use super::*;

impl DesktopShell {
    pub(in crate::desktop) fn multiplayer_logic(&mut self) {
        self.lan_logic();
        self.room_logic();
        if let Some(code) = self
            .multiplayer
            .code_updates
            .as_ref()
            .and_then(|updates| updates.try_recv().ok())
        {
            self.multiplayer.message =
                format!("Your join code is {code}. Friends enter it under Join with a code.");
            self.multiplayer.hosted_code = Some(code);
            self.multiplayer.code_updates = None;
        }
        if let Some(discovery) = &self.multiplayer.discovery {
            match discovery {
                Discovery::Listing(receiver) => match receiver.try_recv() {
                    Ok(Ok(listings)) => {
                        self.multiplayer.message.clear();
                        self.multiplayer.listings = listings;
                        self.multiplayer.discovery = None;
                        self.multiplayer.lobby_reach = Some(Ok(()));
                    }
                    Ok(Err(error)) => {
                        self.multiplayer.lobby_reach = Some(Err(error.clone()));
                        self.multiplayer.message = error;
                        self.multiplayer.discovery = None;
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => self.multiplayer.discovery = None,
                },
                Discovery::Resolving(receiver, room) => {
                    let room = *room;
                    match receiver.try_recv() {
                        Ok(result) => {
                            self.multiplayer.discovery = None;
                            let joined = result.and_then(|address| {
                                if room {
                                    self.join_room(&address)
                                } else {
                                    self.join_game(&address)
                                }
                            });
                            if let Err(error) = joined {
                                self.multiplayer.message = error;
                            }
                        }
                        Err(TryRecvError::Empty) => {}
                        Err(TryRecvError::Disconnected) => self.multiplayer.discovery = None,
                    }
                }
                Discovery::Registering(receiver, _) => match receiver.try_recv() {
                    Ok(result) => {
                        let Some(Discovery::Registering(_, then)) =
                            self.multiplayer.discovery.take()
                        else {
                            unreachable!()
                        };
                        let opened = result.and_then(|relay| match then {
                            AfterRelay::Game(game) => self.open_game(*game, Some(relay)),
                            AfterRelay::Room(room) => self.open_room(room, Some(relay)),
                        });
                        if let Err(error) = opened {
                            self.multiplayer.message = error;
                        }
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => self.multiplayer.discovery = None,
                },
            }
        }
        // An interrupted session (host lost, player unavailable) shows no
        // Results: its players return to multiplayer setup with their own
        // draft restored and the reason shown.
        let interrupted = match &self.multiplayer.phase {
            Phase::Match { lobby, ended, .. } => ended
                .lock()
                .ok()
                .and_then(|ended| *ended)
                .map(|reason| (reason, matches!(lobby, Lobby::Guest(_)))),
            _ => None,
        }
        .filter(|(reason, _)| crate::network_lobby::describe_end(*reason).1);
        if let Some((reason, is_guest)) = interrupted {
            if is_guest && reason == w2_net::EndReason::HostConnectionLost {
                self.leave_and_offer_reconnect();
            } else {
                self.leave_multiplayer();
            }
            self.multiplayer.message = crate::network_lobby::describe_end(reason).0.into();
            return;
        }
        // 0x467488: the join progress counts until the host admits this player.
        if let Some(since) = self.multiplayer.joining_since {
            match &self.multiplayer.phase {
                Phase::Lobby(Lobby::Guest(guest))
                    if guest.roster().is_none()
                        && self.multiplayer.message.starts_with(CONNECTING) =>
                {
                    self.multiplayer.message = connecting_message(since.elapsed());
                }
                _ => self.multiplayer.joining_since = None,
            }
        }
        let events = match &mut self.multiplayer.phase {
            Phase::Menu => return,
            Phase::Lobby(lobby) | Phase::Starting { lobby, .. } | Phase::Match { lobby, .. } => {
                lobby.poll()
            }
        };
        let events = match events {
            Ok(events) => events,
            Err(error) => {
                self.multiplayer.message = error;
                Vec::new()
            }
        };
        let mut start = false;
        let mut lost = None;
        let mut refused_name = false;
        for event in events {
            match event {
                LobbyEvent::Starting => start = true,
                LobbyEvent::Refused(reason) => {
                    self.multiplayer.message = format!("Could not join: {reason}.");
                    refused_name |= reason == w2_net::lobby::Refusal::Name;
                }
                LobbyEvent::Disconnected(reason) => lost = Some(reason),
                LobbyEvent::SetupReceived => {
                    self.multiplayer.message = "Received the host's Setup.".into();
                }
                LobbyEvent::PasswordNeeded => {
                    self.multiplayer.message = "This game needs a password.".into();
                }
                LobbyEvent::RosterChanged => self.refresh_advert(),
                LobbyEvent::Joined(peer) => {
                    self.refresh_advert();
                    // A member joining after Go! spectates.
                    match &mut self.multiplayer.phase {
                        Phase::Match {
                            lobby: Lobby::Host(_),
                            spectators,
                            ..
                        } => {
                            if let Ok(mut queue) = spectators.lock() {
                                queue.push(peer);
                            }
                        }
                        Phase::Starting {
                            lobby: Lobby::Host(_),
                            driver,
                            ..
                        } => {
                            if let Err(error) = driver.admit_spectator(peer) {
                                self.multiplayer.message = error.to_string();
                            }
                        }
                        _ => {}
                    }
                }
                LobbyEvent::Left(_) | LobbyEvent::TeamsOffered(_) => {
                    self.refresh_advert();
                    if let Err(error) = self.enter_offered_teams() {
                        self.multiplayer.message = error;
                    }
                }
                LobbyEvent::Chat { .. } | LobbyEvent::RoomGamesChanged => {}
            }
        }
        self.observe_entered_own_teams();
        if refused_name {
            let address = self.multiplayer.address.clone();
            self.leave_multiplayer();
            self.multiplayer.name_prompt = Some((self.multiplayer.name.clone(), Some(address)));
            self.multiplayer.message = "Choose a different player name before retrying.".to_owned();
            return;
        }
        if let Some(reason) = lost {
            // In a match, the session driver reports host loss itself.
            if !self.multiplayer.in_match() {
                let is_guest = matches!(
                    self.multiplayer.phase,
                    Phase::Lobby(Lobby::Guest(_))
                        | Phase::Starting {
                            lobby: Lobby::Guest(_),
                            ..
                        }
                );
                let transient =
                    reason == crate::network_transport::DisconnectReason::TimedOut.to_string();
                if is_guest && transient {
                    self.leave_and_offer_reconnect();
                } else {
                    self.leave_multiplayer();
                }
            }
            self.multiplayer.message = reason;
            return;
        }
        if start
            && matches!(self.multiplayer.phase, Phase::Lobby(Lobby::Guest(_)))
            && let Err(error) = self.start_network_match()
        {
            self.multiplayer.message = error;
        }
        if let Phase::Starting { lobby, driver, .. } = &mut self.multiplayer.phase {
            if let Err(error) = driver.poll() {
                self.multiplayer.message = error.to_string();
            }
            // 0x438697/0x440956: every machine lists the players who have
            // not yet confirmed; the host sends the list whenever it changes.
            let waiting = match lobby {
                Lobby::Host(host) => {
                    let waiting = driver.unconfirmed();
                    if self.multiplayer.announced_waiting.as_ref() != Some(&waiting) {
                        if let Err(error) = host.announce_waiting(waiting.clone()) {
                            self.multiplayer.message = error.to_string();
                        }
                        self.multiplayer.announced_waiting = Some(waiting.clone());
                    }
                    waiting
                }
                Lobby::Guest(guest) => guest.waiting().to_vec(),
            };
            let names: Vec<String> = waiting
                .iter()
                .filter_map(|peer| {
                    let members = match lobby {
                        Lobby::Host(host) => host.members(),
                        Lobby::Guest(guest) => {
                            guest.roster().map_or(&[][..], |roster| &roster.members)
                        }
                    };
                    members
                        .iter()
                        .find(|member| member.peer == *peer)
                        .map(|member| member.name.clone())
                })
                .collect();
            if self.multiplayer.message.starts_with(STARTING) {
                self.multiplayer.message = waiting_message(&names);
            }
            self.multiplayer.waiting_names = names;
            let ended = driver
                .take_events()
                .into_iter()
                .find_map(|event| match event {
                    SessionEvent::Ended(reason) => Some(reason),
                    _ => None,
                });
            if let Some(reason) = ended {
                let is_guest = matches!(
                    self.multiplayer.phase,
                    Phase::Starting {
                        lobby: Lobby::Guest(_),
                        ..
                    }
                );
                if is_guest && reason == w2_net::EndReason::HostConnectionLost {
                    self.leave_and_offer_reconnect();
                } else {
                    self.leave_multiplayer();
                }
                self.multiplayer.message = crate::network_lobby::describe_end(reason).0.into();
                return;
            }
            if driver.running()
                && let Err(error) = self.install_network_match()
            {
                self.multiplayer.message = error;
            }
        }
    }
}
