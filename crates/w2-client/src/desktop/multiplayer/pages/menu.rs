//! The tabs before joining or hosting: Internet (Quick Join, public and
//! private games, join codes), Rooms, Local network and Options. Each keeps
//! the player's name and Nation in the top-left group.

use super::screen::{at, heading_group};
use super::*;

/// One listed game or room as a Games Available row.
fn listing_row(listing: &LobbyListing, selected: bool) -> GameRow {
    let compatible = listing.compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION);
    let players = match (listing.players, listing.capacity) {
        (Some(players), Some(capacity)) => format!(" ({players}/{capacity})"),
        _ => String::new(),
    };
    // The original's red light, or its green light with XXX.
    let state = if listing.locked {
        " — closed"
    } else if !compatible {
        " — other version"
    } else if listing.protected {
        " — XXX password"
    } else {
        ""
    };
    GameRow {
        label: format!("{}{players}{state}", listing.name),
        name: listing.name.clone(),
        players: listing.players,
        light: GameRow::light(!listing.locked && compatible, listing.protected),
        selected,
        enabled: compatible,
    }
}

impl DesktopShell {
    /// The speech bubble's line when nothing has happened on this tab.
    pub(super) fn menu_tab_help(&self) -> String {
        match self.multiplayer.page {
            MenuPage::Internet => {
                let relay = match self.multiplayer.servers.relay.as_str() {
                    "" => "none, games are hosted directly",
                    relay => relay,
                };
                format!(
                    "Quick Join finds you a game, or create one and invite friends with its code.\nLobby service {}, relay {relay}.",
                    self.multiplayer.servers.lobby
                )
            }
            MenuPage::Rooms => {
                "Enter a room to chat with its members and join their games, or create your own room.".into()
            }
            MenuPage::Lan => {
                "Create a game on this computer, or join one found on your local network.".into()
            }
            MenuPage::Options => {
                "Choose the Internet servers and local-network search, or check a shared replay.".into()
            }
        }
    }

    /// Name, Nation and this computer's address, shared by every tab.
    fn player_group(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        heading_group(ui, at(origin, 10.0, 36.0, 240.0, 72.0), "Player");
        caption(
            ui,
            at(origin, 20.0, 48.0, 150.0, 14.0),
            if self.multiplayer.name.is_empty() {
                "Player name (needed to play)"
            } else {
                "Player name"
            },
        );
        // 0x40da70/0x40db23: sixteen characters, spaces become dots, and each
        // change is stored as the profile's Logon name.
        let name = limited_edit(
            ui,
            at(origin, 20.0, 64.0, 148.0, 22.0),
            "multiplayer-name",
            "Player name",
            &mut self.multiplayer.name,
            true,
            settings::NAME_CHARS,
        );
        controls::resource_hint(ui, &name, self.menu_panel.original_string(206));
        if std::mem::take(&mut self.multiplayer.restore_name) {
            name.request_focus();
        }
        if name.changed() {
            self.multiplayer.name = settings::player_name(&self.multiplayer.name);
            self.save_multiplayer_settings();
        }
        let mut nation = self.multiplayer.nation;
        nation_selector(
            ui,
            &self.menu_panel,
            &mut nation,
            at(origin, 176.0, 48.0, 64.0, 40.0),
        );
        if nation != self.multiplayer.nation {
            self.multiplayer.nation = nation;
            self.save_multiplayer_settings();
        }
        let address = self
            .multiplayer
            .local_address
            .get_or_insert_with(local_address)
            .clone();
        caption(
            ui,
            at(origin, 20.0, 90.0, 220.0, 14.0),
            &format!("Your IP address: {address}"),
        );
    }

    /// The optional password for the next game or room this player creates.
    fn create_password_field(&mut self, ui: &mut ui::Ui, origin: ui::Pos2, x: f32, y: f32) {
        caption(ui, at(origin, x, y, 216.0, 14.0), "Password (optional)");
        let mut text = self.multiplayer.create_password.clone().unwrap_or_default();
        if limited_edit(
            ui,
            at(origin, x, y + 16.0, 216.0, 22.0),
            "multiplayer-create-password",
            "Password for the game you create (optional)",
            &mut text,
            true,
            w2_net::lobby::MAX_NAME_BYTES,
        )
        .changed()
        {
            self.multiplayer.create_password = Some(text).filter(|text| !text.trim().is_empty());
        }
    }

    fn hinted_button(
        ui: &mut ui::Ui,
        rect: ui::Rect,
        text: &str,
        enabled: bool,
        hint: &str,
    ) -> bool {
        let response =
            controls::button(ui, rect, ("multiplayer-action", text), text, enabled, false);
        super::screen::action_hint(ui, &response, hint);
        response.clicked()
    }

    fn listing_notice(&self, empty: &str) -> GameRow {
        GameRow::notice(
            if matches!(self.multiplayer.discovery, Some(Discovery::Listing(_))) {
                "Looking for games…"
            } else {
                empty
            },
        )
    }

    pub(super) fn internet_tab(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        self.player_group(ui, origin);
        let idle = self.multiplayer.discovery.is_none();
        let ready = idle && !self.multiplayer.name.is_empty();
        heading_group(ui, at(origin, 10.0, 118.0, 240.0, 160.0), "Play online");
        let quick = Self::hinted_button(
            ui,
            at(origin, 22.0, 134.0, 216.0, 24.0),
            "Quick Join",
            ready,
            "Join the fullest open game that has a free seat.",
        );
        let create = Self::hinted_button(
            ui,
            at(origin, 22.0, 162.0, 216.0, 24.0),
            "Create a Game",
            ready,
            "Create a game that everyone sees under Games Available.",
        );
        let private = Self::hinted_button(
            ui,
            at(origin, 22.0, 190.0, 216.0, 24.0),
            "Host Private Game",
            ready,
            "Create an unlisted game. Friends join it with its code.",
        );
        self.create_password_field(ui, origin, 22.0, 220.0);
        heading_group(ui, at(origin, 10.0, 288.0, 240.0, 68.0), "Join with a code");
        let field = limited_edit(
            ui,
            at(origin, 22.0, 310.0, 130.0, 22.0),
            "multiplayer-join-code",
            "Join code",
            &mut self.multiplayer.join_code,
            true,
            32,
        );
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(ui::Key::Enter));
        let by_code = Self::hinted_button(
            ui,
            at(origin, 158.0, 309.0, 80.0, 24.0),
            "Join",
            ready,
            "Join the game whose code a friend gave you.",
        ) || (ready && entered);

        heading_group(ui, at(origin, 260.0, 36.0, 366.0, 320.0), "Games Available");
        let mut rows = Vec::new();
        let mut indices = Vec::new();
        for (index, listing) in self.multiplayer.listings.iter().enumerate() {
            if !listing.room {
                rows.push(listing_row(
                    listing,
                    self.multiplayer.selected_listing == Some(index),
                ));
                indices.push(index);
            }
        }
        if rows.is_empty() {
            rows.push(self.listing_notice("No games are listed. Create one, or try again soon."));
        }
        if let Some(row) = games_list(
            ui,
            &self.menu_panel,
            at(origin, 268.0, 50.0, 350.0, 266.0),
            "multiplayer-games",
            &rows,
            &mut self.multiplayer.game_sort,
        ) {
            self.multiplayer.selected_listing = indices.get(row).copied();
        }
        let selected = self
            .multiplayer
            .selected_listing
            .and_then(|index| self.multiplayer.listings.get(index))
            .filter(|listing| {
                !listing.room
                    && listing.compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION)
            })
            .map(|listing| listing.id.clone());
        let join = Self::hinted_button(
            ui,
            at(origin, 268.0, 324.0, 170.0, 24.0),
            "Join A Game",
            ready && selected.is_some(),
            "Join the game selected in Games Available.",
        );
        let refresh = Self::hinted_button(
            ui,
            at(origin, 448.0, 324.0, 170.0, 24.0),
            "Refresh",
            idle,
            "Ask the lobby service for its games again.",
        );
        if quick {
            self.quick_join();
        } else if create || private {
            if let Err(error) = self.host_game(private) {
                self.multiplayer.message = error;
            }
        } else if by_code {
            self.join_by_code();
        } else if join && let Some(lobby) = selected {
            self.join_listing(lobby, false);
        } else if refresh {
            self.find_games();
        }
    }

    pub(super) fn rooms_tab(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        self.player_group(ui, origin);
        let idle = self.multiplayer.discovery.is_none();
        let ready = idle && !self.multiplayer.name.is_empty();
        let Some((name, password_needed)) = self.room_title() else {
            heading_group(ui, at(origin, 10.0, 118.0, 240.0, 238.0), "Create a room");
            caption(ui, at(origin, 22.0, 134.0, 216.0, 14.0), "Room name");
            limited_edit(
                ui,
                at(origin, 22.0, 150.0, 216.0, 22.0),
                "multiplayer-room-name",
                "Room name",
                &mut self.multiplayer.room_name,
                true,
                48,
            );
            self.create_password_field(ui, origin, 22.0, 178.0);
            let create = Self::hinted_button(
                ui,
                at(origin, 22.0, 236.0, 216.0, 24.0),
                "Create Room",
                ready,
                "Open a room that others can enter to chat and find games.",
            );
            for (line, text) in [
                "A room keeps a chat and the games",
                "of its members together. Games",
                "created inside a room are listed there.",
            ]
            .into_iter()
            .enumerate()
            {
                caption(
                    ui,
                    at(origin, 22.0, 270.0 + line as f32 * 16.0, 216.0, 14.0),
                    text,
                );
            }
            heading_group(ui, at(origin, 260.0, 36.0, 366.0, 320.0), "Rooms available");
            let mut rows = Vec::new();
            let mut indices = Vec::new();
            for (index, listing) in self.multiplayer.listings.iter().enumerate() {
                if listing.room {
                    rows.push(listing_row(
                        listing,
                        self.multiplayer.selected_listing == Some(index),
                    ));
                    indices.push(index);
                }
            }
            if rows.is_empty() {
                rows.push(self.listing_notice("No rooms are open. Create one."));
            }
            if let Some(row) = games_list(
                ui,
                &self.menu_panel,
                at(origin, 268.0, 50.0, 350.0, 266.0),
                "multiplayer-rooms",
                &rows,
                &mut self.multiplayer.game_sort,
            ) {
                self.multiplayer.selected_listing = indices.get(row).copied();
            }
            let selected = self
                .multiplayer
                .selected_listing
                .and_then(|index| self.multiplayer.listings.get(index))
                .filter(|listing| {
                    listing.room
                        && listing
                            .compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION)
                })
                .map(|listing| listing.id.clone());
            let enter = Self::hinted_button(
                ui,
                at(origin, 268.0, 324.0, 170.0, 24.0),
                "Enter Room",
                ready && selected.is_some(),
                "Enter the room selected in Rooms available.",
            );
            let refresh = Self::hinted_button(
                ui,
                at(origin, 448.0, 324.0, 170.0, 24.0),
                "Refresh",
                idle,
                "Ask the lobby service for its rooms again.",
            );
            if create {
                if let Err(error) = self.create_room() {
                    self.multiplayer.message = error;
                }
            } else if enter && let Some(lobby) = selected {
                self.join_listing(lobby, true);
            } else if refresh {
                self.find_games();
            }
            return;
        };
        let title = if name.is_empty() {
            "Room".to_owned()
        } else {
            format!("Room: {name}")
        };
        heading_group(ui, at(origin, 10.0, 118.0, 240.0, 238.0), &title);
        heading_group(ui, at(origin, 260.0, 36.0, 366.0, 180.0), "Room chat");
        let members = if password_needed { 126.0 } else { 184.0 };
        self.room_chat_and_members(
            ui,
            at(origin, 268.0, 48.0, 350.0, 138.0),
            at(origin, 18.0, 134.0, 224.0, members),
        );
        let entry = limited_edit(
            ui,
            at(origin, 268.0, 190.0, 350.0, 20.0),
            "multiplayer-room-chat",
            "Room chat",
            &mut self.multiplayer.chat,
            true,
            200,
        );
        if entry.lost_focus() && ui.input(|input| input.key_pressed(ui::Key::Enter)) {
            let text = self.multiplayer.chat.clone();
            match self.say_in_room(&text) {
                Ok(()) => self.multiplayer.chat.clear(),
                Err(error) => self.multiplayer.message = error,
            }
        }
        let mut enter = false;
        if password_needed {
            caption(ui, at(origin, 18.0, 266.0, 224.0, 14.0), "Room password");
            limited_edit(
                ui,
                at(origin, 18.0, 282.0, 224.0, 22.0),
                "multiplayer-room-password",
                "Room password",
                &mut self.multiplayer.join_password,
                true,
                64,
            );
            enter = controls::button(
                ui,
                at(origin, 18.0, 306.0, 224.0, 18.0),
                "multiplayer-enter-room",
                "Enter room",
                true,
                false,
            )
            .clicked();
        }
        let leave = Self::hinted_button(
            ui,
            at(origin, 18.0, 326.0, 224.0, 24.0),
            "Leave Room",
            true,
            "Leave this room. A game you are in is not affected.",
        );
        heading_group(
            ui,
            at(origin, 260.0, 224.0, 366.0, 132.0),
            "Games in this room",
        );
        let rows = self.room_rows();
        if let Some(row) = games_list(
            ui,
            &self.menu_panel,
            at(origin, 268.0, 238.0, 350.0, 80.0),
            "multiplayer-room-games",
            &rows,
            &mut self.multiplayer.game_sort,
        ) {
            self.multiplayer.selected_listing = Some(row);
        }
        let game = self.selected_room_game();
        let join = Self::hinted_button(
            ui,
            at(origin, 268.0, 324.0, 170.0, 24.0),
            "Join A Game",
            ready && game.is_some(),
            "Join the game selected in this room.",
        );
        let create = Self::hinted_button(
            ui,
            at(origin, 448.0, 324.0, 170.0, 24.0),
            "Create a Game",
            ready,
            "Create a game listed in this room only.",
        );
        if enter {
            self.enter_room_password();
        } else if leave {
            self.leave_room();
        } else if join && let Some(address) = game {
            if let Err(error) = self.join_game(&address) {
                self.multiplayer.message = error;
            }
        } else if create && let Err(error) = self.host_game(false) {
            self.multiplayer.message = error;
        }
    }

    pub(super) fn lan_tab(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        self.player_group(ui, origin);
        let named = !self.multiplayer.name.is_empty();
        heading_group(ui, at(origin, 10.0, 118.0, 240.0, 140.0), "Host a game");
        caption(ui, at(origin, 22.0, 136.0, 36.0, 14.0), "Port");
        limited_edit(
            ui,
            at(origin, 60.0, 132.0, 70.0, 22.0),
            "multiplayer-port",
            "Port",
            &mut self.multiplayer.port,
            true,
            5,
        );
        let create = Self::hinted_button(
            ui,
            at(origin, 22.0, 162.0, 216.0, 24.0),
            "Create a Game",
            named,
            "Host on this computer. Players on your network find it below.",
        );
        self.create_password_field(ui, origin, 22.0, 192.0);
        heading_group(ui, at(origin, 10.0, 268.0, 240.0, 88.0), "Join by address");
        let field = limited_edit(
            ui,
            at(origin, 22.0, 288.0, 216.0, 22.0),
            "multiplayer-address",
            "Host address (enet://IP:PORT or noray://SERVER/ID)",
            &mut self.multiplayer.address,
            true,
            200,
        );
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(ui::Key::Enter));
        let by_address = Self::hinted_button(
            ui,
            at(origin, 22.0, 320.0, 216.0, 24.0),
            "Join",
            named && !self.multiplayer.address.trim().is_empty(),
            "Join enet://IP:PORT, or noray://SERVER/ID.",
        ) || (named && entered);
        heading_group(
            ui,
            at(origin, 260.0, 36.0, 366.0, 200.0),
            "Games on your network",
        );
        let rows = self.lan_rows();
        if let Some(row) = games_list(
            ui,
            &self.menu_panel,
            at(origin, 268.0, 50.0, 350.0, 150.0),
            "multiplayer-lan-games",
            &rows,
            &mut self.multiplayer.game_sort,
        ) {
            self.multiplayer.lan.selected = Some(row);
        }
        let selected = self.lan_selected_address();
        let join = Self::hinted_button(
            ui,
            at(origin, 268.0, 206.0, 170.0, 24.0),
            "Join A Game",
            named && selected.is_some(),
            "Join the game selected above.",
        );
        let refresh = Self::hinted_button(
            ui,
            at(origin, 448.0, 206.0, 170.0, 24.0),
            "Refresh",
            true,
            "Ask the local network for games again.",
        );
        heading_group(ui, at(origin, 260.0, 246.0, 366.0, 110.0), "Players nearby");
        // 0x44e73e: those heard on the local network, then arrivals and
        // departures as they happen.
        let lan = &self.multiplayer.lan;
        let mut nearby: Vec<_> = match lan.present() {
            Ok(names) => names.into_iter().map(|name| (name, false, true)).collect(),
            Err(error) => vec![(error, false, false)],
        };
        nearby.extend(
            lan.presence_lines
                .iter()
                .rev()
                .map(|line| (line.clone(), false, false)),
        );
        if nearby.is_empty() {
            nearby.push((
                "Other players on the local network appear here.".to_owned(),
                false,
                false,
            ));
        }
        list_box(
            ui,
            at(origin, 268.0, 260.0, 350.0, 88.0),
            "multiplayer-nearby",
            &nearby,
        );
        if create {
            if let Err(error) = self.host_game(false) {
                self.multiplayer.message = error;
            }
        } else if let Some(address) = selected
            .filter(|_| join)
            .or_else(|| by_address.then(|| self.multiplayer.address.trim().to_owned()))
        {
            if let Err(error) = self.join_game(&address) {
                self.multiplayer.message = error;
            }
        } else if refresh {
            self.lan_refresh();
        }
    }

    pub(super) fn options_tab(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        self.player_group(ui, origin);
        heading_group(ui, at(origin, 10.0, 118.0, 240.0, 238.0), "Shared replays");
        for (line, text) in [
            "Check a replay a friend saved after",
            "a network game against your own",
            "game data before watching it.",
        ]
        .into_iter()
        .enumerate()
        {
            caption(
                ui,
                at(origin, 22.0, 134.0 + line as f32 * 16.0, 216.0, 14.0),
                text,
            );
        }
        caption(ui, at(origin, 22.0, 188.0, 216.0, 14.0), "Replay file");
        limited_edit(
            ui,
            at(origin, 22.0, 204.0, 216.0, 22.0),
            "multiplayer-replay-path",
            "Shared replay file",
            &mut self.multiplayer.replay_path,
            true,
            400,
        );
        let verify = Self::hinted_button(
            ui,
            at(origin, 22.0, 232.0, 216.0, 24.0),
            "Verify replay",
            true,
            "Check the replay file against this installation's game data.",
        );

        heading_group(
            ui,
            at(origin, 260.0, 36.0, 366.0, 184.0),
            "Internet servers",
        );
        caption(
            ui,
            at(origin, 272.0, 50.0, 342.0, 14.0),
            "Lobby service (nohub)",
        );
        let draft = self.servers_draft();
        limited_edit(
            ui,
            at(origin, 272.0, 66.0, 342.0, 22.0),
            "multiplayer-lobby-service",
            "Lobby service (nohub)",
            &mut draft.lobby,
            true,
            96,
        );
        caption(ui, at(origin, 272.0, 94.0, 342.0, 14.0), "Relay (Noray)");
        let draft = self.servers_draft();
        limited_edit(
            ui,
            at(origin, 272.0, 110.0, 342.0, 22.0),
            "multiplayer-relay",
            "Relay (Noray), empty to host directly",
            &mut draft.relay,
            true,
            96,
        );
        for (line, text) in [
            "Defaults: noray.cattrall.games, ports 9980 and 8890.",
            "With no relay, Internet games are hosted directly",
            "and need a forwarded port.",
        ]
        .into_iter()
        .enumerate()
        {
            caption(
                ui,
                at(origin, 272.0, 136.0 + line as f32 * 14.0, 342.0, 14.0),
                text,
            );
        }
        let save = Self::hinted_button(
            ui,
            at(origin, 272.0, 186.0, 166.0, 24.0),
            "Save",
            true,
            "Use and remember these servers.",
        );
        let defaults = Self::hinted_button(
            ui,
            at(origin, 448.0, 186.0, 166.0, 24.0),
            "Use defaults",
            true,
            "Put the hosted default servers back in the fields.",
        );

        heading_group(ui, at(origin, 260.0, 230.0, 366.0, 126.0), "Local network");
        caption(ui, at(origin, 272.0, 248.0, 160.0, 14.0), "Interface");
        limited_edit(
            ui,
            at(origin, 272.0, 264.0, 160.0, 22.0),
            "multiplayer-lan-interface",
            "LAN interface",
            &mut self.multiplayer.lan.interface,
            true,
            64,
        );
        caption(ui, at(origin, 444.0, 248.0, 170.0, 14.0), "Search address");
        limited_edit(
            ui,
            at(origin, 444.0, 264.0, 170.0, 22.0),
            "multiplayer-lan-search",
            "LAN search address",
            &mut self.multiplayer.lan.scan,
            true,
            64,
        );
        for (line, text) in [
            "0.0.0.0 listens on every interface. The search",
            "address is the broadcast address, or one host.",
        ]
        .into_iter()
        .enumerate()
        {
            caption(
                ui,
                at(origin, 272.0, 296.0 + line as f32 * 14.0, 342.0, 14.0),
                text,
            );
        }
        if verify {
            self.verify_shared_replay();
        }
        if defaults {
            *self.servers_draft() =
                super::super::servers::ServersDraft::of(&super::super::servers::Servers::default());
        }
        if save {
            self.save_servers();
        }
    }
}
