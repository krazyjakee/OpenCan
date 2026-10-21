//! 402: player name, this computer's address, Internet or Lan, IPX or TCP.

use super::*;

impl DesktopShell {
    /// 402: player name, this computer's address, Internet or Lan, IPX or TCP.
    pub(super) fn connection_page(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let layout = Layout::new(&self.menu_panel, 402, origin);
        layout.apply_font(ui);
        if let Some(backdrop) = self.menu_panel.original_texture(441) {
            ui.painter().image(
                backdrop.id(),
                ui::Rect::from_min_size(origin, backdrop.size_vec2()),
                ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        }
        caption(ui, du(origin, [92, 13, 170, 8]), "Player name");
        // 0x40da70/0x40db23: sixteen characters, spaces become dots, and each
        // change is stored as the profile's Logon name.
        let name = limited_edit(
            ui,
            layout.control(1109, [92, 23, 170, 22]),
            "multiplayer-name",
            "Player name",
            &mut self.multiplayer.name,
            true,
            crate::desktop::multiplayer::settings::NAME_CHARS,
        );
        layout.track(1109, &name);
        controls::resource_hint(ui, &name, self.menu_panel.original_string(206));
        if self.multiplayer.restore_name {
            name.request_focus();
            self.multiplayer.restore_name = false;
        }
        if name.changed() {
            self.multiplayer.name =
                crate::desktop::multiplayer::settings::player_name(&self.multiplayer.name);
            self.save_multiplayer_settings();
        }
        // 0x40efce: Nations 1 to 49 in the narrow combo beside the name
        // (control 1302), stored as the profile's Nation and sent with it.
        let mut nation = self.multiplayer.nation;
        layout.capture(ui, 1302, |ui| {
            nation_selector(
                ui,
                &self.menu_panel,
                &mut nation,
                layout.closed_control(1302, [266, 22, 43, 198], 25),
            )
        });
        if nation != self.multiplayer.nation {
            self.multiplayer.nation = nation;
            self.save_multiplayer_settings();
        }
        // 0x4545b4: the connections are enabled only once a name is present.
        let named = !self.multiplayer.name.is_empty();
        let internet = self.multiplayer.connection.internet_preselected();
        controls::group(ui, layout.control(1296, [313, 18, 100, 30]), "");
        caption(
            ui,
            layout.control(1298, [317, 26, 91, 8]),
            "Your IP Address:",
        );
        let address = self
            .multiplayer
            .local_address
            .get_or_insert_with(local_address)
            .clone();
        caption(ui, layout.control(1297, [317, 37, 91, 8]), &address);
        // 0x45344e presses the remembered choice: Internet for 1, else Lan.
        // 0x45344e: with the original art installed, page 402 draws its
        // backdrop (441) and four owner-drawn buttons. Each button's faces
        // are (normal, pressed, hot, disabled); the remembered choice shows
        // its pressed face. Without the art the shared classic face is used.
        let panel = &self.menu_panel;
        let art = panel.original_texture(441).is_some();
        let choice = |ui: &mut ui::Ui, rect, id, text, enabled, pressed, faces: [u16; 4]| {
            if art {
                let normal = if pressed { faces[1] } else { faces[0] };
                controls::bitmap_button(
                    ui,
                    panel,
                    rect,
                    [normal, faces[2], faces[3]],
                    text,
                    enabled,
                    false,
                )
            } else if pressed {
                controls::checked_button(ui, rect, id, text, enabled, false)
            } else {
                controls::button(ui, rect, id, text, enabled, false)
            }
        };
        let internet_response = choice(
            ui,
            layout.control(4000, [261, 55, 138, 123]),
            "multiplayer-internet",
            "Internet",
            named,
            internet,
            [439, 438, 446, 438],
        );
        let lan_response = choice(
            ui,
            layout.control(4001, [25, 74, 213, 92]),
            "multiplayer-lan",
            "Lan",
            named,
            !internet,
            [442, 440, 242, 440],
        );
        // IPX has no modern transport; play uses UDP.
        choice(
            ui,
            layout.control(4003, [67, 167, 64, 33]),
            "multiplayer-ipx",
            "ipx",
            false,
            false,
            [445, 444, 449, 444],
        );
        let tcp_response = choice(
            ui,
            layout.control(4004, [134, 167, 60, 33]),
            "multiplayer-tcp",
            "tcp",
            true,
            true,
            [443, 448, 447, 448],
        );
        layout.track(4004, &tcp_response);
        let tcp_clicked = tcp_response.clicked();
        layout.track(4000, &internet_response);
        layout.track(4001, &lan_response);
        let cue = controls::control_press_cue(ui, &internet_response, 4000)
            .or_else(|| controls::control_press_cue(ui, &lan_response, 4001));
        let internet_clicked = internet_response.clicked();
        let lan_clicked = lan_response.clicked();
        if let Some(event) = cue {
            self.request_frontend_control_waveform(event);
        }
        if tcp_clicked {
            self.multiplayer_protocol_click();
        }
        if internet_clicked {
            self.multiplayer.page = MenuPage::Internet;
            self.multiplayer.selected_listing = None;
            self.multiplayer.connection =
                crate::desktop::multiplayer::settings::Connection::Internet;
            self.save_multiplayer_settings();
            // List the games at once, as the original's service did.
            if self.multiplayer.discovery.is_none() && !self.in_room() {
                self.find_games();
            }
        }
        if lan_clicked {
            self.multiplayer.page = MenuPage::Lan;
            self.multiplayer.connection = crate::desktop::multiplayer::settings::Connection::Lan;
            self.save_multiplayer_settings();
        }
        layout.finish(ui);
    }
}
