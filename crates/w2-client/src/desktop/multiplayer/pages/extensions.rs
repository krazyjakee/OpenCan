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
                if ui.button("Change player name…").clicked() {
                    self.multiplayer.name_prompt = Some((self.multiplayer.name.clone(), None));
                }
                self.verify_replay_row(ui);
            }
            (Phase::Menu, page) => {
                ui.horizontal(|ui| {
                    if page == MenuPage::Internet {
                        let label = ui.label("Lobby service (host:port)");
                        ui.add(
                            ui::TextEdit::singleline(&mut self.multiplayer.service).char_limit(200),
                        )
                        .labelled_by(label.id);
                        if ui
                            .add_enabled(
                                self.multiplayer.discovery.is_none(),
                                ui::Button::new("Find games"),
                            )
                            .clicked()
                        {
                            self.find_games();
                        }
                    } else {
                        let label = ui.label("Host address (enet://IP:PORT or noray://SERVER/ID)");
                        ui.add(
                            ui::TextEdit::singleline(&mut self.multiplayer.address).char_limit(200),
                        )
                        .labelled_by(label.id);
                    }
                });
                if page == MenuPage::Lan {
                    self.lan_extension(ui);
                } else {
                    self.room_extension(ui);
                }
                ui.horizontal(|ui| {
                    let label = ui.label("Port");
                    ui.add(ui::TextEdit::singleline(&mut self.multiplayer.port).char_limit(5))
                        .labelled_by(label.id);
                    let label = ui.label("Noray server (optional, for hosting behind a router)");
                    ui.add(ui::TextEdit::singleline(&mut self.multiplayer.noray).char_limit(200))
                        .labelled_by(label.id);
                });
                if ui.button("Change connection").clicked() {
                    self.multiplayer.page = MenuPage::Connection;
                }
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
                ui.horizontal(|ui| {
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
                if let Some(reason) = blocker {
                    ui.label(reason);
                }
                self.apply_lobby_input(input);
            }
            (Phase::Match { .. }, _) => {}
        }
    }
}
