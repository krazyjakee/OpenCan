//! The extension row below the original canvas: connection settings or
//! readiness, status and leaving.

use super::*;

impl DesktopShell {
    /// The extension row: connection settings or readiness, status, leave.
    pub(super) fn multiplayer_extensions(&mut self, ui: &mut ui::Ui) {
        let font = controls::font_roles::current(ui);
        let height = ui
            .painter()
            .layout(
                self.multiplayer.message.clone(),
                font.clone(),
                ui::Color32::BLACK,
                ui.available_width(),
            )
            .size()
            .y
            .max(18.0);
        let (status, _) =
            ui.allocate_exact_size(ui::vec2(ui.available_width(), height), ui::Sense::hover());
        controls::hint_status_at(
            ui,
            status,
            "multiplayer-status-help",
            &self.multiplayer.message,
            font,
        );
        match (&self.multiplayer.phase, self.multiplayer.page) {
            (Phase::Menu, MenuPage::Connection) => {
                ui.label("Modern play uses UDP (ENet). IPX is not available.");
                ui.horizontal(|ui| {
                    if ui.button("Change player name…").clicked() {
                        self.multiplayer.name_prompt = Some((self.multiplayer.name.clone(), None));
                    }
                    if ui.button("Servers…").clicked() {
                        self.open_servers_dialog();
                    }
                });
                self.verify_replay_row(ui);
            }
            (Phase::Menu, MenuPage::Internet) => self.internet_extension(ui),
            (Phase::Menu, MenuPage::Lan) => {
                ui.horizontal(|ui| {
                    let label = ui.label("Host address (enet://IP:PORT or noray://SERVER/ID)");
                    ui.add(ui::TextEdit::singleline(&mut self.multiplayer.address).char_limit(200))
                        .labelled_by(label.id);
                });
                self.lan_extension(ui);
                ui.horizontal(|ui| {
                    let label = ui.label("Port");
                    ui.add(ui::TextEdit::singleline(&mut self.multiplayer.port).char_limit(5))
                        .labelled_by(label.id);
                    if ui.button("Change connection").clicked() {
                        self.multiplayer.page = MenuPage::Connection;
                    }
                });
            }
            (Phase::Lobby(_) | Phase::Starting { .. }, _) => {
                let Some(LobbySummary {
                    host,
                    ready,
                    blocker,
                    setup,
                    starting,
                }) = self.multiplayer.lobby_state.clone()
                else {
                    return;
                };
                if host {
                    self.host_extension(ui, ready, starting);
                    if self.multiplayer.between_round.is_some() {
                        ui.label("Change the next landscape in local Setup, then Apply Setup here; every peer confirms the new revision.");
                        if self.room_pending()
                            && ui
                                .add_enabled(!starting, ui::Button::new("Apply Setup"))
                                .clicked()
                            && let Err(error) = self.apply_room()
                        {
                            self.multiplayer.message = error;
                        }
                    }
                }
                if !host {
                    self.joiner_setup_status(ui, setup.as_ref());
                }
                let local_ok = host
                    || self
                        .multiplayer
                        .verified
                        .as_ref()
                        .is_some_and(|(_, result)| result.is_ok());
                let mut input = LobbyInput::default();
                let can_save_replay = self.multiplayer.last_replay.is_some();
                let mut save_replay = false;
                let code = self.multiplayer.hosted_code.clone().filter(|_| host);
                let mut copied = false;
                ui.horizontal(|ui| {
                    if let Some(code) = code {
                        ui.label(format!("Join code: {code}"));
                        if ui.button("Copy code").clicked() {
                            ui.ctx().copy_text(code);
                            copied = true;
                        }
                    }
                    if !host {
                        let mut checked = ready;
                        if ui
                            .add_enabled(
                                !starting && local_ok,
                                ui::Checkbox::new(&mut checked, "Ready"),
                            )
                            .changed()
                        {
                            input.ready = Some(checked);
                        }
                    }
                    if ui.button("Send").clicked() {
                        input.say = true;
                    }
                    if ui.button("Leave game").clicked() {
                        input.leave = true;
                    }
                    if can_save_replay && ui.button("Save shared replay").clicked() {
                        save_replay = true;
                    }
                });
                if save_replay {
                    self.save_shared_replay();
                }
                if copied {
                    self.multiplayer.message = "Join code copied. Send it to your friends.".into();
                }
                if let Some(reason) = blocker {
                    ui.label(reason);
                }
                self.apply_lobby_input(input);
            }
            (Phase::Match { .. }, _) => {}
        }
    }

    /// Quick Join, a private game and Join by Code, beside the original
    /// Join A Game and Create a Game, which list publicly.
    fn internet_extension(&mut self, ui: &mut ui::Ui) {
        let idle = self.multiplayer.discovery.is_none();
        let (mut quick, mut private, mut by_code, mut refresh, mut servers, mut change) =
            (false, false, false, false, false, false);
        ui.horizontal(|ui| {
            quick = ui
                .add_enabled(idle, ui::Button::new("Quick Join"))
                .on_hover_text("Join the fullest open game that has a free seat.")
                .clicked();
            private = ui
                .add_enabled(idle, ui::Button::new("Host Private Game"))
                .on_hover_text("Create an unlisted game that friends join with its code.")
                .clicked();
            ui.separator();
            let label = ui.label("Join code");
            let field = ui
                .add(
                    ui::TextEdit::singleline(&mut self.multiplayer.join_code)
                        .char_limit(32)
                        .desired_width(90.0),
                )
                .labelled_by(label.id);
            let enter = field.lost_focus() && ui.input(|input| input.key_pressed(ui::Key::Enter));
            by_code = ui
                .add_enabled(idle, ui::Button::new("Join by Code"))
                .clicked()
                || (idle && enter);
        });
        self.room_extension(ui);
        let lobby = &self.multiplayer.servers.lobby;
        let relay = match self.multiplayer.servers.relay.as_str() {
            "" => "none, games are hosted directly",
            relay => relay,
        };
        ui.horizontal(|ui| {
            refresh = ui
                .add_enabled(idle && !self.in_room(), ui::Button::new("Refresh games"))
                .clicked();
            servers = ui
                .button("Servers…")
                .on_hover_text(format!("Lobby service: {lobby}\nRelay: {relay}"))
                .clicked();
            change = ui.button("Change connection").clicked();
        });
        if quick {
            self.quick_join();
        } else if private {
            if let Err(error) = self.host_game(true) {
                self.multiplayer.message = error;
            }
        } else if by_code {
            self.join_by_code();
        } else if refresh {
            self.find_games();
        }
        if servers {
            self.open_servers_dialog();
        }
        if change {
            self.multiplayer.page = MenuPage::Connection;
        }
    }
}
