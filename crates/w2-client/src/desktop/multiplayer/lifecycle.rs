//! Multiplayer settings, hosting, joining, discovery requests and leaving.
use super::*;

impl DesktopShell {
    /// 0x40da3a/0x45344e read `Logon` and `Connection` once; a missing record
    /// keeps an empty name and the Lan preselection.
    pub(in crate::desktop) fn configure_multiplayer(
        &mut self,
        store: Result<Option<MultiplayerStore>, String>,
    ) {
        self.configure_multiplayer_settings(store);
    }

    fn configure_multiplayer_settings(&mut self, store: Result<Option<MultiplayerStore>, String>) {
        // A new player has no nation (Unknown) until they choose one.
        self.multiplayer.nation = 0;
        self.multiplayer.settings_store = None;
        let loaded = store.and_then(|store| {
            let Some(store) = store else {
                return Ok(None);
            };
            self.user_storage_allowed(store.directory())?;
            self.configure_servers(store.directory().to_path_buf());
            let saved = store.load();
            self.multiplayer.settings_store = Some(store);
            saved
        });
        match loaded {
            Ok(Some(saved)) => {
                self.multiplayer.name = saved.name;
                self.multiplayer.connection = saved.connection;
                if saved.connection == settings::Connection::Lan {
                    self.multiplayer.page = MenuPage::Lan;
                }
                self.multiplayer.nation = settings::effective_nation(u32::from(saved.nation));
                if self.multiplayer.nation != saved.nation {
                    self.save_multiplayer_settings();
                }
            }
            Ok(None) => self.save_multiplayer_settings(),
            Err(error) => {
                self.multiplayer.message = format!("Multiplayer settings not loaded: {error}.");
            }
        }
    }

    pub(in crate::desktop) fn set_player_identity(&mut self, name: &str, nation: u8) {
        let name = settings::player_name(name);
        let nation = crate::network_lobby::valid_nation(nation);
        if name == self.multiplayer.name && nation == self.multiplayer.nation {
            return;
        }
        self.multiplayer.name = name;
        self.multiplayer.nation = nation;
        self.save_multiplayer_settings();
    }

    /// 0x40db23/0x453a70 store the edited name and the chosen connection.
    pub(super) fn save_multiplayer_settings(&mut self) {
        let Some(store) = &self.multiplayer.settings_store else {
            return;
        };
        let saved = settings::MultiplayerSettings {
            name: self.multiplayer.name.clone(),
            connection: self.multiplayer.connection,
            nation: self.multiplayer.nation,
        };
        if let Err(error) = store.save(&saved) {
            self.multiplayer.message = format!("Multiplayer settings not saved: {error}");
        }
    }

    pub(super) fn host_setup(&mut self) -> Result<(NetworkSetup, Vec<Option<u8>>), String> {
        self.prepare_setup_for_hosting()?;
        let source = self
            .source
            .clone()
            .ok_or("Choose the game data folder before hosting.")?;
        let draft = self.shell.app().draft().clone();
        let proposal = self.prepare_roster_seed(&draft, false)?;
        let seed = proposal.as_ref().map_or(0, |proposal| proposal.seed);
        let setup = NetworkSetup::from_host_with_terrain(
            &self.shell,
            self.setup_import.as_ref().map(|import| import.raw_bytes()),
            self.hotseat_options,
            &crate::hotseat_match::MatchResourceSelection {
                landscape_path: self.scene_landscape_path.clone(),
                sprite_archive_path: self.scene_sprite_archive_path.clone(),
            },
            source.as_ref(),
            seed,
            self.applied_terrain(),
        )
        .map_err(|error| format!("Set up teams and schemes in local Setup first: {error}"))?;
        let start = setup.prepare_start(source.as_ref())?;
        let skills = PreparedNetworkMatch::prepare(start)
            .string_err()?
            .identity()
            .cpu_skills
            .clone();
        if let Some(proposal) = proposal {
            self.commit_roster_seed(proposal)?;
        }
        Ok((setup, skills))
    }

    /// Host on the Internet page through the relay and lobby service (unless
    /// `private`, which lists by join code only and opens the door at once),
    /// or directly on the port from the Lan page.
    pub(super) fn host_game(&mut self, private: bool) -> Result<(), String> {
        self.host_game_named(private, None)
    }

    pub(super) fn host_game_named(
        &mut self,
        private: bool,
        name: Option<String>,
    ) -> Result<(), String> {
        let port: u16 = self
            .multiplayer
            .port
            .trim()
            .parse()
            .map_err(|_| "Enter a port number between 1 and 65535.")?;
        if self
            .multiplayer
            .create_password
            .as_ref()
            .is_some_and(|password| password.trim().is_empty())
        {
            return Err("Type a password for your game, or clear Password.".into());
        }
        let (setup, skills) = self.host_setup()?;
        let internet = self.multiplayer.page != MenuPage::Lan;
        let game = PendingGame {
            private,
            port,
            internet,
            setup,
            skills,
            password: self.multiplayer.create_password.clone(),
            name,
        };
        let relay = self.multiplayer.servers.relay.clone();
        if internet && !relay.is_empty() {
            self.register_relay(relay, AfterRelay::Game(Box::new(game)));
            return Ok(());
        }
        self.open_game(game, None)
    }

    pub(super) fn register_relay(&mut self, relay: String, then: AfterRelay) {
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let result = network_transport::noray::register_host(&relay).map_err(|error| {
                let detail = match error {
                    TransportError::ServiceUnavailable { detail, .. } => detail,
                    error => error.to_string(),
                };
                format!(
                    "The relay server {relay} is not answering ({detail}). Try again later, \
                     or choose another relay under Servers."
                )
            });
            let _ = sender.send(result);
        });
        self.multiplayer.discovery = Some(Discovery::Registering(receiver, then));
        self.multiplayer.message = "Contacting the relay server…".into();
    }

    pub(super) fn cancel_registering(&mut self) {
        if matches!(self.multiplayer.discovery, Some(Discovery::Registering(..))) {
            self.multiplayer.discovery = None;
            self.multiplayer.message.clear();
        }
    }

    pub(super) fn open_game(
        &mut self,
        game: PendingGame,
        relay: Option<NorayRegistration>,
    ) -> Result<(), String> {
        let PendingGame {
            private,
            port,
            internet,
            setup,
            skills,
            password,
            name,
        } = game;
        let (transport, public) = host_transport(port, relay).string_err()?;
        let shared = SharedTransport::new(transport);
        let mut host = LobbyHost::new(
            shared.clone(),
            &self.multiplayer.name,
            NORMAL_NETWORK_RULES_VERSION,
        )
        .string_err()?;
        host.set_nation(self.multiplayer.nation);
        host.set_setup(setup.clone(), &skills).string_err()?;
        let (filter, censor) = self.chat_filter();
        host.chat_box_mut().set_filter(filter, censor);
        self.multiplayer.base = Some((setup, skills));
        if let Some(password) = &password {
            host.set_password(Some(password)).string_err()?;
        }
        if let Some(name) = name {
            host.set_game_name(room::chosen_game_name(&name, &self.multiplayer.name));
        }
        // A game created inside a room is listed in that room only, unless
        // it is private.
        if internet && (private || self.multiplayer.room.is_none()) {
            let (advert, code) = spawn_advert(
                self.multiplayer.servers.lobby.clone(),
                public
                    .clone()
                    .unwrap_or_else(|| format!("enet://0.0.0.0:{port}")),
                private,
            );
            self.multiplayer.advert = Some(advert);
            self.multiplayer.code_updates = Some(code);
        }
        self.multiplayer.hosted_private = private;
        self.multiplayer.hosted_code = None;
        self.multiplayer.hosted_address = Some(
            public
                .clone()
                .unwrap_or_else(|| format!("enet://{}:{port}", pages::local_address())),
        );
        self.multiplayer.shared = Some(shared);
        self.multiplayer.last_join = None;
        self.multiplayer.reconnect_target = None;
        self.multiplayer.between_round = None;
        self.multiplayer.series = Default::default();
        self.multiplayer.phase = Phase::Lobby(Lobby::Host(host));
        self.multiplayer.shared_mark = Some(self.setup_mark());
        self.multiplayer.staged = None;
        self.multiplayer.host_tab = room::HostTab::Teams;
        self.refresh_advert();
        // The original closes the door while the host configures the game.
        self.multiplayer.message = match &public {
            Some(address) => format!(
                "Hosting with the door closed. Click Open Door to let others join with {address}"
            ),
            None => format!(
                "Hosting on port {port} with the door closed. Click Open Door to let others \
                 join with enet://{}:{port}",
                pages::local_address()
            ),
        };
        if !internet && let Some(note) = self.start_lan_beacon(port) {
            self.multiplayer.message = format!("{} {note}", self.multiplayer.message);
        }
        if private {
            self.set_door_open(true)?;
            self.multiplayer.message =
                "Private game created. Its join code appears here in a moment.".into();
        }
        Ok(())
    }

    pub(super) fn chat_filter(&self) -> (Option<w2_net::chat::LanguageFilter>, bool) {
        let filter = self
            .source
            .as_ref()
            .and_then(|source| crate::network_chat::load_filter(source.as_ref()));
        (filter, self.censor_chat())
    }

    pub(super) fn join_game(&mut self, address: &str) -> Result<(), String> {
        let address = address.trim().to_owned();
        let transport = connect_transport(&address).string_err()?;
        let shared = SharedTransport::new(transport);
        let mut guest = LobbyGuest::new(
            shared.clone(),
            &self.multiplayer.name,
            NORMAL_NETWORK_RULES_VERSION,
        )
        .string_err()?;
        guest.set_nation(self.multiplayer.nation);
        let (filter, censor) = self.chat_filter();
        guest.chat_box_mut().set_filter(filter, censor);
        self.multiplayer.shared = Some(shared);
        self.multiplayer.last_join = Some(address);
        self.multiplayer.reconnect_target = None;
        self.multiplayer.verified = None;
        self.multiplayer.join_password.clear();
        self.multiplayer.offered.clear();
        self.multiplayer.confirmed_offered.clear();
        self.multiplayer.offer_baseline.clear();
        self.multiplayer.between_round = None;
        self.multiplayer.series = Default::default();
        self.multiplayer.phase = Phase::Lobby(Lobby::Guest(guest));
        self.multiplayer.joining_since = Some(std::time::Instant::now());
        self.multiplayer.message = connecting_message(std::time::Duration::ZERO);
        Ok(())
    }

    pub(super) fn find_games(&mut self) {
        let service = self.multiplayer.servers.lobby.clone();
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let result = NohubClient::connect(&service)
                .and_then(|mut client| client.list())
                .string_err();
            let _ = sender.send(result);
        });
        self.multiplayer.discovery = Some(Discovery::Listing(receiver));
        self.multiplayer.message.clear();
    }

    pub(super) fn join_listing(&mut self, lobby: String, room: bool) {
        let service = self.multiplayer.servers.lobby.clone();
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let result = NohubClient::connect(&service)
                .and_then(|mut client| client.join(&lobby))
                .string_err();
            let _ = sender.send(result);
        });
        self.multiplayer.discovery = Some(Discovery::Resolving(receiver, room));
        self.multiplayer.message = "Contacting the game…".into();
    }

    pub(super) fn quick_join(&mut self) {
        let service = self.multiplayer.servers.lobby.clone();
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let result = NohubClient::connect(&service)
                .and_then(|mut client| {
                    let listings = client.list()?;
                    match servers::quick_pick(&listings) {
                        Some(listing) => client.join(&listing.id).map(Some),
                        None => Ok(None),
                    }
                })
                .string_err()
                .and_then(|address| {
                    address.ok_or_else(|| {
                        "No open games right now. Create one, or try again in a moment.".to_owned()
                    })
                });
            let _ = sender.send(result);
        });
        self.multiplayer.discovery = Some(Discovery::Resolving(receiver, false));
        self.multiplayer.message = "Looking for an open game…".into();
    }

    pub(super) fn join_by_code(&mut self) {
        let code = self.multiplayer.join_code.trim().to_owned();
        if code.is_empty() {
            self.multiplayer.message = "Type the join code the host gave you.".into();
            return;
        }
        if !code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
        {
            self.multiplayer.message = format!("\"{code}\" is not a join code.");
            return;
        }
        self.join_listing(code, false);
    }

    pub(super) fn reconnect_last_game(&mut self) -> Result<(), String> {
        let Some(address) = self.multiplayer.reconnect_target.clone() else {
            return Err("No interrupted game to reconnect to.".into());
        };
        if let Err(error) = self.join_game(&address) {
            self.multiplayer.reconnect_target = Some(address);
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn leave_and_offer_reconnect(&mut self) {
        let target = self.multiplayer.last_join.clone();
        self.leave_multiplayer();
        self.multiplayer.reconnect_target = target;
    }

    pub(super) fn leave_multiplayer(&mut self) {
        self.multiplayer.last_join = None;
        self.multiplayer.reconnect_target = None;
        self.multiplayer.between_round = None;
        self.multiplayer.series = Default::default();
        self.multiplayer.joiner_view.reset();
        self.multiplayer.name_prompt = None;
        self.multiplayer.joining_since = None;
        self.multiplayer.waiting_names.clear();
        let phase = std::mem::replace(&mut self.multiplayer.phase, Phase::Menu);
        match phase {
            Phase::Menu => {}
            Phase::Lobby(mut lobby) => lobby.leave(),
            Phase::Starting {
                mut lobby,
                mut driver,
                ..
            } => {
                driver.leave();
                lobby.leave();
            }
            Phase::Match {
                mut lobby, saved, ..
            } => {
                self.stop_hotseat();
                self.shell = *saved;
                lobby.leave();
            }
        }
        self.multiplayer.shared = None;
        self.multiplayer.checking = None;
        self.multiplayer.hosted_address = None;
        self.multiplayer.advert = None;
        self.multiplayer.advert_sent = None;
        self.multiplayer.hosted_code = None;
        self.multiplayer.code_updates = None;
        self.multiplayer.hosted_private = false;
        self.multiplayer.lan.stop_hosting();
        self.multiplayer.verified = None;
        self.multiplayer.staged = None;
        self.multiplayer.shared_mark = None;
        self.multiplayer.join_password.clear();
        self.multiplayer.base = None;
        self.multiplayer.offered.clear();
        self.multiplayer.confirmed_offered.clear();
        self.multiplayer.offer_baseline.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_drop_offers_reconnect_and_deliberate_leave_clears_it() {
        let mut desktop = DesktopShell::with_preferences(None, Ok(None));
        desktop.multiplayer.last_join = Some("enet://127.0.0.1:17011".to_owned());
        assert!(!desktop.mp_can_reconnect());

        desktop.leave_and_offer_reconnect();
        assert!(desktop.mp_can_reconnect());
        assert_eq!(
            desktop.multiplayer.reconnect_target.as_deref(),
            Some("enet://127.0.0.1:17011")
        );

        desktop.leave_multiplayer();
        assert!(!desktop.mp_can_reconnect());
    }
}
