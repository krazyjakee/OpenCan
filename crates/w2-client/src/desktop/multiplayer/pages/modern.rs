//! The modern menu's window onto multiplayer: snapshots of what the Online
//! screen shows and the actions its controls take. Everything here calls the
//! same state machine, lobby, rooms and transports as the original pages; it
//! opens no connections and keeps no state of its own.

use super::*;
use crate::network_chat::ChatLine;
use w2_net::lobby::{RoomPolicy, SlotOwner};

pub(in crate::desktop) use w2_net::lobby::Member;

/// The multiplayer phase as the menu sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum MpPhase {
    /// Choosing a game: the tabs before joining or hosting.
    Menu,
    /// In a game's lobby, hosting or joined.
    Lobby,
    /// Go! was pressed: the start barrier is in progress.
    Starting,
    /// The match (or its Results) owns the view.
    Match,
}

/// Whether the Internet lobby service answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum Reach {
    /// This computer has no network route.
    Offline,
    /// The last request for games failed with this error.
    Unreachable(String),
    /// Games were listed, or nobody has asked yet.
    Reachable,
}

/// Where Join goes for a listed game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum JoinTarget {
    /// A lobby-service listing, resolved to its address by the service.
    Listing(String),
    /// A game announced in a room or found on the local network.
    Address(String),
}

/// One game in the browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct MpGame {
    pub name: String,
    /// Players in the game and how many it admits, when listed.
    pub players: Option<(u8, u8)>,
    pub protected: bool,
    /// Why it cannot be joined: closed door or another game version.
    pub blocked: Option<&'static str>,
    pub target: JoinTarget,
    /// The hosting player and how many members watch, when known.
    pub host: Option<String>,
    pub watchers: Option<u8>,
}

/// One room listed by the lobby service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct MpRoomListing {
    pub id: String,
    pub name: String,
    pub protected: bool,
    pub compatible: bool,
}

/// The room this player is in.
pub(in crate::desktop) struct MpRoom {
    pub name: String,
    pub password_needed: bool,
    pub members: Vec<Member>,
    pub local: Option<PeerId>,
    pub chat: Vec<ChatLine>,
}

/// The host's room settings as shown (staged edits, else applied).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct MpSettings {
    pub teams_allowed: u8,
    pub teams_per_player: u8,
    /// Victories Required (#33), 1 to 9.
    pub victories: u8,
    /// A series is in progress, so the target stays fixed until it ends.
    pub series_fixed: bool,
    pub password: Option<String>,
    /// The game's listed name; `None` for the default.
    pub name: Option<String>,
}

/// One team position of the shared Setup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct MpSlot {
    pub team: String,
    pub owner: SlotOwner,
}

/// Everything the game lobby shows.
pub(in crate::desktop) struct MpLobby {
    pub host: bool,
    /// The applied game name (the host's choice or the default).
    pub game_name: String,
    pub local: PeerId,
    pub members: Vec<Member>,
    pub slots: Vec<MpSlot>,
    pub chat: Vec<ChatLine>,
    pub ready: bool,
    /// The local Setup check passed (always for the host).
    pub can_ready: bool,
    pub setup: Option<NetworkSetup>,
    pub starting: bool,
    pub policy: Option<RoomPolicy>,
    /// The host's start blocker, or the joiner's Setup check.
    pub note: Option<String>,
    pub blocker: Option<String>,
    /// Settings or local Setup edits not applied yet (host).
    pub pending: bool,
    /// Settings edited since the last Apply (host).
    pub staged: bool,
    pub settings: Option<MpSettings>,
    /// The hosted game's invite code and join address.
    pub code: Option<String>,
    pub address: Option<String>,
    pub private: bool,
    pub lan: bool,
    pub relay: bool,
    /// Joined but not admitted yet.
    pub connecting: Option<std::time::Duration>,
    pub password_needed: bool,
    pub waiting: Vec<String>,
    pub replay: bool,
    /// The joiner's library, the teams it offered and those now in game.
    pub library: Vec<String>,
    pub offered: Vec<usize>,
    pub confirmed: Vec<usize>,
}

/// The text fields the menu edits in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum MpField {
    LobbyChat,
    Port,
    LanInterface,
    LanScan,
    LobbyService,
    Relay,
    ReplayPath,
    GamePassword,
    RoomPassword,
}

impl DesktopShell {
    pub(in crate::desktop) fn mp_phase(&self) -> MpPhase {
        match &self.multiplayer.phase {
            Phase::Menu => MpPhase::Menu,
            Phase::Lobby(_) => MpPhase::Lobby,
            Phase::Starting { .. } => MpPhase::Starting,
            Phase::Match { .. } => MpPhase::Match,
        }
    }

    /// The between-rounds page after a network match (the modern menu's
    /// Results screen, or the original page with Classic menus).
    pub(in crate::desktop) fn mp_between_rounds(&self) -> bool {
        self.multiplayer.between_round.is_some()
    }

    pub(in crate::desktop) fn mp_message(&self) -> &str {
        &self.multiplayer.message
    }

    /// The name a game this player hosts is listed under by default.
    pub(in crate::desktop) fn mp_default_game_name(&self) -> String {
        room::default_game_name(&self.multiplayer.name)
    }

    pub(in crate::desktop) fn mp_named(&self) -> bool {
        !self.multiplayer.name.is_empty()
    }

    /// A lobby-service or relay request (listing or resolving a game,
    /// registering to host) is running.
    pub(in crate::desktop) fn mp_busy(&self) -> bool {
        self.multiplayer.discovery.is_some()
    }

    /// Hosting a game or room is waiting for the relay server.
    pub(in crate::desktop) fn mp_registering(&self) -> bool {
        matches!(self.multiplayer.discovery, Some(Discovery::Registering(..)))
    }

    pub(in crate::desktop) fn mp_cancel_registering(&mut self) {
        self.cancel_registering();
    }

    pub(in crate::desktop) fn mp_listing(&self) -> bool {
        matches!(self.multiplayer.discovery, Some(Discovery::Listing(_)))
    }

    pub(in crate::desktop) fn mp_field(&mut self, field: MpField) -> &mut String {
        match field {
            MpField::LobbyChat => &mut self.multiplayer.chat,
            MpField::Port => &mut self.multiplayer.port,
            MpField::LanInterface => &mut self.multiplayer.lan.interface,
            MpField::LanScan => &mut self.multiplayer.lan.scan,
            MpField::LobbyService => &mut self.servers_draft().lobby,
            MpField::Relay => &mut self.servers_draft().relay,
            MpField::ReplayPath => &mut self.multiplayer.replay_path,
            MpField::GamePassword | MpField::RoomPassword => &mut self.multiplayer.join_password,
        }
    }

    /// The Local network tab is shown (else Internet).
    pub(in crate::desktop) fn mp_lan_tab(&self) -> bool {
        self.multiplayer.page == MenuPage::Lan
    }

    /// Switch between the Internet and Local network tabs, remembering the
    /// choice as the original Connection setting does.
    pub(in crate::desktop) fn mp_open_tab(&mut self, lan: bool) {
        let page = if lan {
            MenuPage::Lan
        } else {
            MenuPage::Internet
        };
        if page == self.multiplayer.page {
            return;
        }
        self.multiplayer.page = page;
        self.multiplayer.message.clear();
        self.multiplayer.selected_listing = None;
        if !lan {
            self.multiplayer.listed = false;
        }
        let connection = if lan {
            settings::Connection::Lan
        } else {
            settings::Connection::Internet
        };
        if self.multiplayer.connection != connection {
            self.multiplayer.connection = connection;
            self.save_multiplayer_settings();
        }
    }

    /// Every frame of the menu phase: the Internet tab lists games as soon
    /// as it is shown, as the original tabs do. The Options page has no tab
    /// of its own here, so it falls back to Internet.
    pub(in crate::desktop) fn mp_menu_tick(&mut self) {
        if matches!(self.multiplayer.page, MenuPage::Rooms | MenuPage::Options) {
            self.multiplayer.page = MenuPage::Internet;
        }
        if self.multiplayer.page == MenuPage::Internet
            && !self.multiplayer.listed
            && self.multiplayer.discovery.is_none()
            && !self.in_room()
        {
            self.multiplayer.listed = true;
            self.find_games();
        }
    }

    /// Ask again: the lobby service for its games, or the local network.
    pub(in crate::desktop) fn mp_refresh(&mut self) {
        if self.multiplayer.page == MenuPage::Lan {
            self.lan_refresh();
        } else if self.multiplayer.discovery.is_none() {
            self.multiplayer.listed = true;
            self.find_games();
        }
    }

    /// Whether this computer has a network route (no packet is sent).
    pub(in crate::desktop) fn mp_offline_check(&mut self) -> bool {
        let address = local_address();
        let offline = address == "Unavailable";
        self.multiplayer.local_address = Some(address);
        offline
    }

    pub(in crate::desktop) fn mp_reach(&self, offline: bool) -> Reach {
        reach(
            offline,
            self.mp_listing(),
            self.multiplayer.lobby_reach.as_ref(),
        )
    }

    /// The games the browser lists: the room's games inside a room, the
    /// lobby service's public games, or the local network's.
    pub(in crate::desktop) fn mp_games(&self) -> Vec<MpGame> {
        if self.multiplayer.page == MenuPage::Lan {
            let Some(browser) = &self.multiplayer.lan.browser else {
                return Vec::new();
            };
            return browser
                .listings()
                .iter()
                .map(|listing| {
                    let compatible =
                        listing.compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION);
                    let advert = &listing.advert;
                    MpGame {
                        name: advert.name.clone(),
                        players: Some((advert.players, advert.capacity)),
                        protected: advert.protected,
                        blocked: blocked(!advert.open, compatible),
                        target: JoinTarget::Address(listing.join_address()),
                        host: None,
                        watchers: None,
                    }
                })
                .collect();
        }
        if let Some(room) = &self.multiplayer.room {
            let members = room.members();
            return room
                .games()
                .iter()
                .map(|game| MpGame {
                    name: game.name.clone(),
                    players: Some((game.players, game.capacity)),
                    protected: game.protected,
                    blocked: blocked(!game.open, true),
                    target: JoinTarget::Address(game.address.clone()),
                    // A room game is announced by the member hosting it.
                    host: members
                        .iter()
                        .find(|member| member.peer == game.host)
                        .map(|member| member.name.clone()),
                    watchers: None,
                })
                .collect();
        }
        self.multiplayer
            .listings
            .iter()
            .filter(|listing| !listing.room && !listing.hidden)
            .map(|listing| MpGame {
                name: listing.name.clone(),
                players: listing.players.zip(listing.capacity),
                protected: listing.protected,
                blocked: blocked(
                    listing.locked,
                    listing.compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION),
                ),
                target: JoinTarget::Listing(listing.id.clone()),
                host: listing.host.clone(),
                watchers: listing.watchers,
            })
            .collect()
    }

    /// Why the local network shows no games, if it cannot search.
    pub(in crate::desktop) fn mp_lan_error(&self) -> Option<String> {
        self.multiplayer.lan.error.clone()
    }

    /// Players heard on the local network.
    pub(in crate::desktop) fn mp_lan_nearby(&self) -> Result<Vec<String>, String> {
        self.multiplayer.lan.present()
    }

    pub(in crate::desktop) fn mp_room_listings(&self) -> Vec<MpRoomListing> {
        self.multiplayer
            .listings
            .iter()
            .filter(|listing| listing.room && !listing.hidden)
            .map(|listing| MpRoomListing {
                id: listing.id.clone(),
                name: listing.name.clone(),
                protected: listing.protected,
                compatible: listing
                    .compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION),
            })
            .collect()
    }

    pub(in crate::desktop) fn mp_join(&mut self, target: &JoinTarget) {
        match target {
            JoinTarget::Listing(id) => self.join_listing(id.clone(), false),
            JoinTarget::Address(address) => {
                self.multiplayer.address = address.clone();
                if let Err(error) = self.join_game(address) {
                    self.multiplayer.message = error;
                }
            }
        }
    }

    /// Join a friend: an invite code (resolved by the lobby service) or an
    /// `enet://` / `noray://` address.
    pub(in crate::desktop) fn mp_join_entry(&mut self, entry: &JoinEntry) {
        match entry {
            JoinEntry::Code(code) => {
                self.multiplayer.join_code = code.clone();
                self.join_by_code();
            }
            JoinEntry::Address(address) => self.mp_join(&JoinTarget::Address(address.clone())),
        }
    }

    pub(in crate::desktop) fn mp_quick_join(&mut self) {
        self.quick_join();
    }

    /// Host a game: on the Internet tab through the relay and listed
    /// (unless `private`), on the Local network tab directly on the port.
    /// `name` and `password` may be empty for the default name and an open
    /// game; both can be changed in the lobby later (then Apply). Through
    /// the relay the lobby opens once it answers (`mp_registering`).
    pub(in crate::desktop) fn mp_host(&mut self, private: bool, name: &str, password: &str) {
        let saved = std::mem::replace(
            &mut self.multiplayer.create_password,
            Some(password.to_owned()).filter(|password| !password.trim().is_empty()),
        );
        let hosted = self.host_game_named(private, Some(name.to_owned()));
        self.multiplayer.create_password = saved;
        if let Err(error) = hosted {
            self.multiplayer.message = error;
        }
    }

    pub(in crate::desktop) fn mp_room(&self) -> Option<MpRoom> {
        let room = self.multiplayer.room.as_ref()?;
        let (name, password_needed) = self.room_title()?;
        let (local, chat) = match &room.conn {
            rooms::RoomConn::Host(host) => (Some(HOST_PEER), host.chat_lines().cloned().collect()),
            rooms::RoomConn::Guest(guest) => {
                (guest.local_peer(), guest.chat_lines().cloned().collect())
            }
        };
        let mut members = room.members();
        members.sort_by(|left, right| left.name.cmp(&right.name));
        Some(MpRoom {
            name,
            password_needed,
            members,
            local,
            chat,
        })
    }

    pub(in crate::desktop) fn mp_create_room(&mut self, name: &str, password: &str) {
        self.multiplayer.room_name = name.trim().to_owned();
        let saved = std::mem::replace(
            &mut self.multiplayer.create_password,
            Some(password.to_owned()).filter(|password| !password.trim().is_empty()),
        );
        if let Err(error) = self.create_room() {
            self.multiplayer.message = error;
        }
        self.multiplayer.create_password = saved;
    }

    pub(in crate::desktop) fn mp_enter_room(&mut self, id: &str) {
        self.join_listing(id.to_owned(), true);
    }

    pub(in crate::desktop) fn mp_room_password(&mut self) {
        self.enter_room_password();
    }

    pub(in crate::desktop) fn mp_leave_room(&mut self) {
        self.leave_room();
    }

    /// Say a line in the room: to everyone, or privately to `to`.
    pub(in crate::desktop) fn mp_room_say(&mut self, text: &str, to: Option<PeerId>) -> bool {
        if let Some(room) = &mut self.multiplayer.room {
            room.private_board = to.is_some();
            room.recipients = to.into_iter().collect();
        }
        match self.say_in_room(text) {
            Ok(()) => true,
            Err(error) => {
                self.multiplayer.message = error;
                false
            }
        }
    }

    /// The game lobby, keeping the joiner's view and Setup check current.
    pub(in crate::desktop) fn mp_lobby(&mut self) -> Option<MpLobby> {
        self.observe_host_setup();
        let view = self.lobby_view()?;
        let note = if view.host {
            view.blocker.clone()
        } else {
            self.joiner_setup_status(view.setup.as_ref())
                .or_else(|| self.joiner_seat_note())
        };
        let can_ready = view.host
            || self
                .multiplayer
                .verified
                .as_ref()
                .is_some_and(|(_, result)| result.is_ok());
        let (policy, connecting, password_needed) = match &self.multiplayer.phase {
            Phase::Lobby(Lobby::Host(host))
            | Phase::Starting {
                lobby: Lobby::Host(host),
                ..
            } => (Some(host.policy()), None, false),
            Phase::Lobby(Lobby::Guest(guest))
            | Phase::Starting {
                lobby: Lobby::Guest(guest),
                ..
            } => (
                guest.roster().map(|roster| roster.policy),
                self.multiplayer
                    .joining_since
                    .filter(|_| guest.roster().is_none() && !guest.password_needed())
                    .map(|since| since.elapsed()),
                guest.password_needed(),
            ),
            _ => (None, None, false),
        };
        let settings = self.hosting().map(|host| {
            let shown = self
                .multiplayer
                .staged
                .clone()
                .unwrap_or_else(|| room::committed(host, self.multiplayer.teams_allowed));
            MpSettings {
                teams_allowed: shown.teams_allowed,
                teams_per_player: shown.teams_per_player,
                victories: shown.victories,
                series_fixed: host.continues_series(),
                password: shown.password,
                name: shown.name,
            }
        });
        let game_name = match self.hosting() {
            Some(host) => room::game_name(host, &self.multiplayer.name),
            None => room::default_game_name(
                view.members
                    .iter()
                    .find(|member| member.peer == HOST_PEER)
                    .map_or("Host", |member| member.name.as_str()),
            ),
        };
        let slots = view
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| MpSlot {
                team: view.team_name(index),
                owner: slot.owner,
            })
            .collect();
        Some(MpLobby {
            host: view.host,
            game_name,
            local: view.local,
            members: view.members,
            slots,
            chat: view.chat,
            ready: view.ready,
            can_ready,
            setup: view.setup,
            starting: view.starting,
            policy,
            note,
            blocker: view.blocker,
            pending: view.host && self.room_pending(),
            staged: self.multiplayer.staged.is_some(),
            settings,
            code: self.multiplayer.hosted_code.clone().filter(|_| view.host),
            address: self
                .multiplayer
                .hosted_address
                .clone()
                .filter(|_| view.host),
            private: self.multiplayer.hosted_private,
            lan: self.multiplayer.page == MenuPage::Lan,
            relay: !self.multiplayer.servers.relay.is_empty(),
            connecting,
            password_needed,
            waiting: self.multiplayer.waiting_names.clone(),
            replay: self.multiplayer.last_replay.is_some(),
            library: if view.host {
                Vec::new()
            } else {
                self.library_team_names()
            },
            offered: self.multiplayer.offered.clone(),
            confirmed: self.multiplayer.confirmed_offered.clone(),
        })
    }

    /// The joiner's own team library, by name in pool order.
    fn library_team_names(&self) -> Vec<String> {
        let Some(teams) = self.shell.imported_teams() else {
            return Vec::new();
        };
        let pool = teams.pool();
        (0..pool.len())
            .map(|index| {
                pool.record(index)
                    .ok()
                    .and_then(|record| record.team_name().ok())
                    .map(|name| name.iter().map(|byte| char::from(*byte)).collect())
                    .unwrap_or_else(|| format!("Team {}", index + 1))
            })
            .collect()
    }

    fn mp_input(&mut self, input: LobbyInput) {
        self.apply_lobby_input(input);
    }

    pub(in crate::desktop) fn mp_claim(&mut self, slot: usize) {
        self.mp_input(LobbyInput {
            claim: Some(slot),
            ..LobbyInput::default()
        });
    }

    pub(in crate::desktop) fn mp_release(&mut self, slot: usize) {
        self.mp_input(LobbyInput {
            release: Some(slot),
            ..LobbyInput::default()
        });
    }

    pub(in crate::desktop) fn mp_set_ready(&mut self, ready: bool) {
        self.mp_input(LobbyInput {
            ready: Some(ready),
            ..LobbyInput::default()
        });
    }

    /// Send the lobby chat line (the `LobbyChat` field).
    pub(in crate::desktop) fn mp_say(&mut self) {
        if self.multiplayer.chat.trim().is_empty() {
            return;
        }
        self.mp_input(LobbyInput {
            say: true,
            ..LobbyInput::default()
        });
    }

    pub(in crate::desktop) fn mp_go(&mut self) {
        self.mp_input(LobbyInput {
            start: true,
            ..LobbyInput::default()
        });
    }

    /// Leave the game (or cancel joining or the start) through the lobby's
    /// own leave path.
    pub(in crate::desktop) fn mp_leave(&mut self) {
        let message = match self.mp_phase() {
            MpPhase::Starting => Some("Start cancelled. Your local Setup is retained."),
            _ if self.mp_lobby_connecting() => {
                Some("Connection cancelled. Your local Setup is retained.")
            }
            _ => None,
        };
        self.mp_input(LobbyInput {
            leave: true,
            ..LobbyInput::default()
        });
        if let Some(message) = message {
            self.multiplayer.message = message.to_owned();
        }
    }

    fn mp_lobby_connecting(&self) -> bool {
        self.multiplayer.joining_since.is_some()
            && matches!(&self.multiplayer.phase,
                Phase::Lobby(Lobby::Guest(guest)) if guest.roster().is_none())
    }

    pub(in crate::desktop) fn mp_dismiss(&mut self, peer: PeerId) {
        self.mp_input(LobbyInput {
            dismiss: Some(peer),
            ..LobbyInput::default()
        });
    }

    pub(in crate::desktop) fn mp_door(&mut self, open: bool) {
        if let Err(error) = self.set_door_open(open) {
            self.multiplayer.message = error;
        }
    }

    pub(in crate::desktop) fn mp_apply(&mut self) {
        if let Err(error) = self.apply_room() {
            self.multiplayer.message = error;
        }
    }

    pub(in crate::desktop) fn mp_cancel_changes(&mut self) {
        self.cancel_room();
        self.multiplayer.message = "Unapplied settings cancelled.".to_owned();
    }

    /// Stage the host's edited settings until Apply.
    pub(in crate::desktop) fn mp_stage(&mut self, settings: MpSettings) {
        let Some(host) = self.hosting() else {
            return;
        };
        let staged = room::RoomSettings {
            teams_allowed: settings.teams_allowed.clamp(2, 6),
            teams_per_player: settings
                .teams_per_player
                .clamp(1, w2_net::lobby::MAX_TEAMS_PER_PLAYER),
            victories: if host.continues_series() {
                host.policy().victories
            } else {
                settings
                    .victories
                    .clamp(w2_net::MIN_VICTORIES, w2_net::MAX_VICTORIES)
            },
            password: settings
                .password
                .filter(|password| !password.trim().is_empty()),
            name: settings
                .name
                .and_then(|name| room::chosen_game_name(&name, &self.multiplayer.name)),
        };
        let committed = room::committed(host, self.multiplayer.teams_allowed);
        self.multiplayer.staged = (staged != committed).then_some(staged);
    }

    /// Offer the chosen library teams to the host.
    pub(in crate::desktop) fn mp_offer(&mut self, chosen: Vec<usize>) {
        if let Err(error) = self.offer_own_teams(chosen) {
            self.multiplayer.message = error;
        }
    }

    /// Spectate: give up every team and watch from Having a Look.
    pub(in crate::desktop) fn mp_watch(&mut self) {
        if let Err(error) = self.watch_instead() {
            self.multiplayer.message = error;
        }
    }

    pub(in crate::desktop) fn mp_save_replay(&mut self) {
        self.save_shared_replay();
    }

    /// Answer the joined game's password prompt (the `GamePassword` field).
    pub(in crate::desktop) fn mp_send_password(&mut self) {
        let password = self.multiplayer.join_password.clone();
        if let Phase::Lobby(Lobby::Guest(guest)) = &mut self.multiplayer.phase
            && let Err(error) = guest.set_password(&password)
        {
            self.multiplayer.message = error.to_string();
        }
    }

    /// The landscape preview the joiner's Setup check built.
    pub(in crate::desktop) fn mp_guest_preview(&self) -> Option<([u8; 32], Arc<ui::ColorImage>)> {
        self.multiplayer.joiner_view.preview.clone()
    }

    /// Build the shared Setup's landscape off the UI thread (host preview).
    pub(in crate::desktop) fn mp_preview_job(
        &self,
        setup: &NetworkSetup,
    ) -> Option<Receiver<Result<Arc<ui::ColorImage>, String>>> {
        let source = self.source.clone()?;
        let setup = setup.clone();
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let _ = sender.send(setup.prepare_start(source.as_ref()).map(|prepared| {
                let image = prepared.resources.scene.terrain_image();
                Arc::new(ui::ColorImage::from_rgba_unmultiplied(
                    [usize::from(image.width), usize::from(image.height)],
                    &image.rgba,
                ))
            }));
        });
        Some(receiver)
    }

    /// The name the host refused, while a new one is asked for.
    pub(in crate::desktop) fn mp_name_prompt(&self) -> Option<String> {
        self.multiplayer
            .name_prompt
            .as_ref()
            .map(|(draft, _)| draft.clone())
    }

    /// Answer the refused-name prompt: a new name retries the join.
    pub(in crate::desktop) fn mp_answer_name(&mut self, name: Option<&str>) {
        let Some((_, retry)) = self.multiplayer.name_prompt.take() else {
            return;
        };
        let Some(name) = name
            .map(settings::player_name)
            .filter(|name| !name.is_empty())
        else {
            return;
        };
        self.multiplayer.name = name;
        self.save_multiplayer_settings();
        if let Some(address) = retry
            && let Err(error) = self.join_game(&address)
        {
            self.multiplayer.message = error;
        }
    }

    /// Validate, use and store the edited servers.
    pub(in crate::desktop) fn mp_save_servers(&mut self) {
        self.save_servers();
    }

    pub(in crate::desktop) fn mp_default_servers(&mut self) {
        *self.servers_draft() =
            super::super::servers::ServersDraft::of(&super::super::servers::Servers::default());
    }

    pub(in crate::desktop) fn mp_verify_replay(&mut self) {
        self.verify_shared_replay();
    }

    /// The lobby service and relay in use.
    pub(in crate::desktop) fn mp_servers(&self) -> (String, String) {
        (
            self.multiplayer.servers.lobby.clone(),
            self.multiplayer.servers.relay.clone(),
        )
    }
}

/// What Join a friend was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum JoinEntry {
    Code(String),
    Address(String),
}

/// Read the Join a friend box: an `enet://` or `noray://` address, or an
/// invite code (the lobby id: letters, digits, `-` and `_`).
pub(in crate::desktop) fn parse_join_entry(text: &str) -> Result<JoinEntry, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type the invite code or address the host gave you");
    }
    if text.contains("://") {
        let rest = text
            .strip_prefix("enet://")
            .or_else(|| text.strip_prefix("noray://"));
        return match rest {
            Some(rest) if !rest.trim().is_empty() => Ok(JoinEntry::Address(text.to_owned())),
            _ => Err("Enter an enet:// or noray:// address"),
        };
    }
    if text.len() > 32
        || !text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
    {
        return Err("That is not an invite code");
    }
    Ok(JoinEntry::Code(text.to_owned()))
}

fn blocked(closed: bool, compatible: bool) -> Option<&'static str> {
    if closed {
        Some("Closed")
    } else if !compatible {
        Some("Other version")
    } else {
        None
    }
}

/// The lobby service's state: offline beats everything; a failed listing
/// stands until a new one is under way.
fn reach(offline: bool, listing: bool, last: Option<&Result<(), String>>) -> Reach {
    match last {
        _ if offline => Reach::Offline,
        Some(Err(error)) if !listing => Reach::Unreachable(error.clone()),
        _ => Reach::Reachable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_entries_are_codes_or_addresses() {
        assert_eq!(
            parse_join_entry(" ab-12_C "),
            Ok(JoinEntry::Code("ab-12_C".into()))
        );
        assert_eq!(
            parse_join_entry("enet://10.0.0.2:27215"),
            Ok(JoinEntry::Address("enet://10.0.0.2:27215".into()))
        );
        assert_eq!(
            parse_join_entry("noray://relay.example/abc?relay"),
            Ok(JoinEntry::Address("noray://relay.example/abc?relay".into()))
        );
        assert!(parse_join_entry("").is_err());
        assert!(parse_join_entry("http://example.com").is_err());
        assert!(parse_join_entry("enet://").is_err());
        assert!(parse_join_entry("not a code").is_err());
        assert!(parse_join_entry(&"x".repeat(33)).is_err());
    }

    #[test]
    fn reach_reports_offline_then_lobby_errors() {
        let failed = Err("refused".to_owned());
        assert_eq!(reach(true, false, Some(&Ok(()))), Reach::Offline);
        assert_eq!(
            reach(false, false, Some(&failed)),
            Reach::Unreachable("refused".into())
        );
        // A fresh request hides the old failure until it answers.
        assert_eq!(reach(false, true, Some(&failed)), Reach::Reachable);
        assert_eq!(reach(false, false, None), Reach::Reachable);
    }

    #[test]
    fn blocked_games_say_why() {
        assert_eq!(blocked(true, false), Some("Closed"));
        assert_eq!(blocked(false, false), Some("Other version"));
        assert_eq!(blocked(false, true), None);
    }
}
