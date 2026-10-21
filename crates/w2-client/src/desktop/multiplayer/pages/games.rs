//! 198: Games Available, Join A Game, chat, In Lobby, Create a Game.

use super::*;

impl DesktopShell {
    /// 198: Games Available, Join A Game, chat, In Lobby, Create a Game.
    pub(super) fn games_page(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let layout = Layout::new(&self.menu_panel, 198, origin);
        layout.apply_font(ui);
        let internet = self.multiplayer.page == MenuPage::Internet;
        let in_room = internet && self.in_room();
        controls::group(
            ui,
            layout.control(1249, [5, 3, 110, 156]),
            "Games Available",
        );
        let rows: Vec<_> = if in_room {
            self.room_rows()
        } else if internet {
            self.multiplayer
                .listings
                .iter()
                .enumerate()
                .map(|(index, listing)| {
                    let compatible =
                        listing.compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION);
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
                    let kind = if listing.room { "Room: " } else { "" };
                    GameRow {
                        label: format!("{kind}{}{players}{state}", listing.name),
                        name: format!("{kind}{}", listing.name),
                        players: listing.players,
                        light: GameRow::light(!listing.locked && compatible, listing.protected),
                        selected: self.multiplayer.selected_listing == Some(index),
                        enabled: compatible,
                    }
                })
                .collect()
        } else {
            self.lan_rows()
        };
        if let Some(index) = layout.capture(ui, 1186, |ui| {
            games_list(
                ui,
                &self.menu_panel,
                layout.control(1186, [10, 12, 99, 142]),
                "multiplayer-games",
                &rows,
                &mut self.multiplayer.game_sort,
            )
        }) {
            if internet {
                self.multiplayer.selected_listing = Some(index);
            } else {
                self.multiplayer.lan.selected = Some(index);
            }
        }
        let selected = self
            .multiplayer
            .selected_listing
            .filter(|_| !in_room)
            .and_then(|index| self.multiplayer.listings.get(index))
            .filter(|listing| {
                listing.compatible(w2_net::PROTOCOL_VERSION, NORMAL_NETWORK_RULES_VERSION)
            })
            .map(|listing| (listing.id.clone(), listing.room));
        let room_game = in_room.then(|| self.selected_room_game()).flatten();
        let lan_game = (!internet).then(|| self.lan_selected_address()).flatten();
        let joinable = if in_room {
            room_game.is_some()
        } else if internet {
            selected.is_some()
        } else {
            lan_game.is_some() || !self.multiplayer.address.trim().is_empty()
        };
        let join = controls::button(
            ui,
            layout.control(1190, [10, 163, 99, 14]),
            "multiplayer-join",
            "Join A Game",
            joinable,
            false,
        );
        layout.track(1190, &join);
        if join.clicked() {
            if let Some(address) = room_game {
                if let Err(error) = self.join_game(&address) {
                    self.multiplayer.message = error;
                }
            } else if let Some((lobby, room)) = selected.filter(|_| internet) {
                self.join_listing(lobby, room);
            } else {
                // A selected local-network game, else the typed address.
                let address = lan_game.unwrap_or_else(|| self.multiplayer.address.clone());
                if let Err(error) = self.join_game(&address) {
                    self.multiplayer.message = error;
                }
            }
        }
        // The original service-wide chat and player list belong to rooms
        // here: inside a room they show its chat and members.
        controls::group(ui, layout.control(1248, [307, 3, 110, 156]), "In Lobby");
        if in_room {
            self.room_chat_and_members(ui, &layout);
            let response = edit(
                ui,
                layout.control(1194, [125, 172, 172, 13]),
                "multiplayer-lobby-chat-edit",
                "Room chat",
                &mut self.multiplayer.chat,
                true,
            );
            layout.track(1194, &response);
            if response.lost_focus() && ui.input(|input| input.key_pressed(ui::Key::Enter)) {
                let text = self.multiplayer.chat.clone();
                match self.say_in_room(&text) {
                    Ok(()) => self.multiplayer.chat.clear(),
                    Err(error) => self.multiplayer.message = error,
                }
            }
        } else {
            let chat_tab = controls::selection_button(
                ui,
                tab_rect(&layout, 1206, [119, 12, 184, 179], 0, 50, 12),
                "multiplayer-lobby-chat-tab",
                "Chat",
                true,
                true,
            );
            layout.track(1206, &chat_tab);
            // On the Lan page the board logs players arriving and leaving
            // and In Lobby lists those heard (0x44e73e).
            let notice = |text: &str| vec![(text.to_owned(), false, false)];
            let (chat, members) = if internet {
                (
                    notice("Enter or create a room to chat with its members."),
                    notice("A room's members appear here."),
                )
            } else {
                let lan = &self.multiplayer.lan;
                let log: Vec<_> = lan
                    .presence_lines
                    .iter()
                    .map(|line| (line.clone(), false, true))
                    .collect();
                let members = match lan.present() {
                    Ok(names) if !names.is_empty() => {
                        names.into_iter().map(|name| (name, false, true)).collect()
                    }
                    Ok(_) => notice("Other players on the local network appear here."),
                    Err(error) => notice(&error),
                };
                let chat = if log.is_empty() {
                    notice("Chat opens in a game's lobby on a local network.")
                } else {
                    log
                };
                (chat, members)
            };
            layout.capture(ui, 1185, |ui| {
                list_box(
                    ui,
                    layout.control(1185, [125, 31, 172, 138]),
                    "multiplayer-lobby-chat",
                    &chat,
                )
            });
            let mut unused = String::new();
            edit(
                ui,
                layout.control(1194, [125, 172, 172, 13]),
                "multiplayer-lobby-chat-edit",
                "Lobby chat",
                &mut unused,
                false,
            );
            layout.capture(ui, 1187, |ui| {
                list_box(
                    ui,
                    layout.control(1187, [312, 12, 99, 142]),
                    "multiplayer-in-lobby",
                    &members,
                )
            });
        }
        let create = controls::button(
            ui,
            layout.control(1192, [312, 163, 99, 14]),
            "multiplayer-create",
            "Create a Game",
            true,
            false,
        );
        layout.track(1192, &create);
        if create.clicked()
            && let Err(error) = self.host_game(false)
        {
            self.multiplayer.message = error;
        }
        self.create_password_box(ui, &layout);
        layout.finish(ui);
    }
}
