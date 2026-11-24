//! Hand-off between the multiplayer lobby and the lockstep match runtime.
use super::*;

impl DesktopShell {
    /// Results Back in a network game: return everyone's view to the lobby.
    /// The host reopens it with a fresh seed for the rematch.
    pub(in crate::desktop) fn return_to_lobby(&mut self) {
        if !matches!(self.multiplayer.phase, Phase::Match { .. }) {
            return;
        }
        let Phase::Match {
            lobby,
            saved,
            replay,
            ..
        } = std::mem::replace(&mut self.multiplayer.phase, Phase::Menu)
        else {
            return;
        };
        let setup = match &lobby {
            Lobby::Host(host) => host.setup(),
            Lobby::Guest(guest) => guest.setup(),
        };
        // Each peer credits only the round it simulated itself (#33).
        match setup.and_then(|setup| self.round_credit(setup)) {
            Some(credit) => self
                .multiplayer
                .series
                .credit(credit.target, credit.winner.as_deref()),
            None => self.multiplayer.series.missed_round(),
        }
        if self.multiplayer.between_round.is_none() {
            self.multiplayer.chat.clear();
        }
        let owner = self
            .multiplayer
            .between_round
            .get_or_insert_with(Default::default);
        if let Some(setup) = setup {
            owner.observe(setup, &self.multiplayer.series);
        }
        if let Some(finished) = replay.lock().ok().and_then(|mut slot| slot.take()) {
            self.multiplayer.last_replay = Some(finished);
        }
        self.stop_hotseat();
        self.shell = *saved;
        let mut lobby = lobby;
        if let Lobby::Host(host) = &mut lobby {
            host.set_continues_series(self.multiplayer.series.continues());
            let result = self.host_setup().and_then(|(setup, skills)| {
                let installed = host.set_setup(setup.clone(), &skills).string_err();
                self.multiplayer.base = Some((setup, skills));
                installed
            });
            let reopened = host.reopen().string_err();
            self.multiplayer.message = match (result, reopened) {
                (Ok(()), Ok(())) => String::new(),
                (Err(error), _) | (_, Err(error)) => error,
            };
            self.multiplayer.shared_mark = Some(self.setup_mark());
        } else {
            self.multiplayer.message = String::new();
        }
        let host = matches!(lobby, Lobby::Host(_));
        self.multiplayer.phase = Phase::Lobby(lobby);
        if self.multiplayer.message.is_empty() {
            self.multiplayer.message = self.series_message(host);
        }
        if let Err(error) = self.enter_offered_teams() {
            self.multiplayer.message = error;
        }
    }

    pub(super) fn start_network_match(&mut self) -> Result<(), String> {
        let source = self
            .source
            .clone()
            .ok_or("Choose the game data folder first.")?;
        let shared = self
            .multiplayer
            .shared
            .clone()
            .ok_or("Not connected to a game.")?;
        if matches!(self.multiplayer.phase, Phase::Lobby(Lobby::Host(_))) && self.room_pending() {
            return Err("Apply or cancel the changed settings before Go!.".into());
        }
        let Phase::Lobby(lobby) = std::mem::replace(&mut self.multiplayer.phase, Phase::Menu)
        else {
            return Err("Open the lobby first.".into());
        };
        let mut lobby = lobby;
        let start = match &mut lobby {
            Lobby::Host(host) => host.start(session_id()).string_err(),
            Lobby::Guest(guest) => guest
                .start()
                .ok_or_else(|| "The host has not started the match.".to_owned()),
        };
        let series_round = start
            .as_ref()
            .ok()
            .map(|start| (start.victories, start.continues_series));
        // A joiner without a team watches; one joining a running match
        // rebuilds from the host's history.
        let watch = match (&lobby, &start) {
            (Lobby::Guest(guest), Ok(start)) => guest
                .local_peer()
                .filter(|local| start.spectators.contains(local))
                .map(|_| guest.joined_late()),
            _ => None,
        };
        let prepared = start.and_then(|start| {
            let prepared = start
                .setup
                .prepare_start(source.as_ref())
                .and_then(|prepared| PreparedNetworkMatch::prepare(prepared).string_err())?;
            Ok((start, prepared))
        });
        let driver = prepared.and_then(|(start, prepared)| {
            let driver = if matches!(lobby, Lobby::Host(_)) {
                NetworkSessionDriver::host(shared.session(), &start, prepared, INPUT_DELAY)
            } else {
                // A desynchronized or reconnected joiner rebuilds the same
                // start from the shared Setup and its own local game data.
                let setup = start.setup.clone();
                let source = source.clone();
                let reprepare: crate::network_lobby::Reprepare = Box::new(move || {
                    PreparedNetworkMatch::prepare(setup.prepare_start(source.as_ref())?)
                        .string_err()
                });
                match watch {
                    Some(true) => {
                        NetworkSessionDriver::observe_running(shared.session(), &start, reprepare)
                    }
                    Some(false) => NetworkSessionDriver::observe(
                        shared.session(),
                        &start,
                        prepared,
                        Some(reprepare),
                    ),
                    None => NetworkSessionDriver::join(
                        shared.session(),
                        &start,
                        prepared,
                        Some(reprepare),
                    ),
                }
            }
            .string_err()?;
            Ok((driver, start.setup))
        });
        match driver {
            Ok((mut driver, setup)) => {
                if let Some((victories, continues)) = series_round {
                    self.multiplayer.series.begin_round(victories, continues);
                }
                let (filter, censor) = self.chat_filter();
                driver.chat_mut().set_filter(filter, censor);
                // The desktop lobby admits late joiners as spectators.
                driver.set_lobby_admits(true);
                self.multiplayer.phase = Phase::Starting {
                    lobby,
                    driver: Box::new(driver),
                    setup: Box::new(setup),
                };
                self.multiplayer.message = STARTING.into();
                self.multiplayer.announced_waiting = None;
                Ok(())
            }
            Err(error) => {
                self.multiplayer.phase = Phase::Lobby(lobby);
                Err(error)
            }
        }
    }

    pub(super) fn install_network_match(&mut self) -> Result<(), String> {
        let Phase::Starting {
            lobby,
            driver,
            setup,
        } = std::mem::replace(&mut self.multiplayer.phase, Phase::Menu)
        else {
            return Ok(());
        };
        let victories = w2_app::round_series::OriginalVictoryTarget::new(driver.victories())
            .unwrap_or_default();
        let installed = (|| {
            let shell = setup.prepare_shell()?;
            let acceptance = driver
                .session()
                .ok_or("The match did not start.")?
                .runtime()
                .core()
                .acceptance;
            let runtime = NetworkHotseatRuntime::new(
                *driver,
                std::sync::Arc::clone(
                    self.source
                        .as_ref()
                        .ok_or("Choose the original game-data folder before starting.")?,
                ),
            )?
            .with_replay((*setup).clone());
            let ended = runtime.end_signal();
            let spectators = runtime.spectator_queue();
            let replay = runtime.replay_slot();
            self.activate_network_match(shell, Box::new(runtime), acceptance, victories)
                .map(|saved| (saved, ended, spectators, replay))
        })();
        match installed {
            Ok((saved, ended, spectators, replay)) => {
                self.multiplayer.phase = Phase::Match {
                    lobby,
                    saved: Box::new(saved),
                    ended,
                    spectators,
                    replay,
                };
                self.multiplayer.message.clear();
                Ok(())
            }
            Err(error) => {
                self.multiplayer.phase = Phase::Lobby(lobby);
                Err(error)
            }
        }
    }
}
