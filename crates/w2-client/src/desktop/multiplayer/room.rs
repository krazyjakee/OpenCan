//! Original host-room controls on template 203: the door (the second
//! owner-drawn Go, 1066), the Settings tab of the lower tab control 1200
//! (the hidden report list 1201, the Data frame 1211 with its caption 1209,
//! trackbar 1127 and Apply 1221), 198's Password box and the joiner's prompt.
//!
//! Manual pp.32–33: hosting starts with the door closed; Open Door lists the
//! game; options changed after players join are not applied until Apply;
//! Close Door, then Go!. Joiners are asked for the password and have none of
//! the host's commands. Setup edits made while hosting (Back to Setup, then
//! Multiplayer) also wait for Apply, so only applied settings reach a match.
use super::pages::du;
use super::*;
use crate::StringErr;
use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};
use w2_net::lobby::MAX_TEAMS_PER_PLAYER;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HostTab {
    #[default]
    Teams,
    Settings,
}

/// The host's room settings; edits stay local until Apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RoomSettings {
    pub(super) teams_allowed: u8,
    pub(super) teams_per_player: u8,
    pub(super) password: Option<String>,
}

/// Presentation-only original245/246 team wins. The key is the exact checked
/// selected ST1 record, so roster reordering cannot credit another team.
#[derive(Clone, Debug)]
pub(super) struct BetweenRoundTeam {
    pub record: Vec<u8>,
    pub name: String,
    pub cpu: i32,
    pub wins: Option<u8>,
}

#[derive(Default)]
pub(super) struct BetweenRoundState {
    pub private_board: bool,
    pub recipients: Vec<PeerId>,
    pub seen_chat: u64,
    pub teams: Vec<BetweenRoundTeam>,
    pub selected_team: Option<usize>,
    pub sort_wins: bool,
}

impl BetweenRoundState {
    pub(super) fn observe(
        &mut self,
        setup: &NetworkSetup,
        completed: Option<(
            w2_app::round_series::RoundOutcome,
            Vec<w2_app::TeamSelection>,
        )>,
    ) {
        let Some(selected) = setup
            .teams
            .as_deref()
            .and_then(|bytes| crate::team_import::TeamImport::from_bytes(bytes).ok())
            .and_then(|teams| {
                teams.selected(setup.selectors).ok().map(|selected| {
                    selected
                        .into_iter()
                        .map(|team| {
                            (
                                team.record.raw_bytes().to_vec(),
                                team.record.cpu_raw(),
                                team.record
                                    .team_name()
                                    .map(|name| {
                                        name.iter()
                                            .map(|byte| char::from(*byte))
                                            .collect::<String>()
                                    })
                                    .unwrap_or_default(),
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
        else {
            self.teams.clear();
            return;
        };
        let winner = completed.and_then(|(outcome, frozen)| {
            if frozen.len() != selected.len() {
                return None;
            }
            match outcome {
                w2_app::round_series::RoundOutcome::Winner(team) => {
                    frozen.iter().position(|selection| selection.team == team)
                }
                w2_app::round_series::RoundOutcome::Draw
                | w2_app::round_series::RoundOutcome::Unavailable => None,
            }
        });
        self.teams = selected
            .into_iter()
            .enumerate()
            .map(|(index, (record, cpu, name))| {
                let mut wins = self
                    .teams
                    .iter()
                    .find(|prior| prior.record == record)
                    .map_or(Some(0), |prior| prior.wins);
                if winner == Some(index) {
                    //Admitted network round tallies have no wrapping profile. A
                    //future counter beyond255 is unavailable rather than guessed.
                    wins = wins.and_then(|count| count.checked_add(1));
                }
                BetweenRoundTeam {
                    record,
                    name,
                    cpu,
                    wins,
                }
            })
            .collect();
        self.selected_team = self.selected_team.filter(|index| *index < self.teams.len());
    }
}

/// The local Setup inputs the shared payload was built from.
#[derive(Clone, PartialEq)]
pub(crate) struct SetupMark {
    draft: w2_app::MatchDraft,
    options: crate::hotseat_match::SupportedMatchOptions,
    resources: (String, String),
    scheme: Option<Vec<u8>>,
    /// The applied editor terrain's LND identity.
    terrain: Option<[u8; 32]>,
}

/// Rows of the Settings list, in the manual's order.
const SETTINGS: [&str; 5] = [
    "Teams Allowed",
    "Teams Per Player",
    "Worms Per Team",
    "Victories Required",
    "Password",
];
const TEAMS_ALLOWED_ROW: usize = 0;
const TEAMS_PER_PLAYER_ROW: usize = 1;
const PASSWORD_ROW: usize = 4;

///4382f8/440956 populate1277,1279,1278,1280…1289 in this order.
/// The two templates contain thirteen names, laid out across seven rows.
pub(super) fn waiting_cell(index: usize) -> Option<[i32; 4]> {
    (index < 13).then_some([
        if index.is_multiple_of(2) { 7 } else { 121 },
        27 + 16 * (index / 2) as i32,
        108,
        11,
    ])
}

/// The source construction fills alternating columns, independent of resource order.
fn waiting_control(index: usize) -> Option<u32> {
    [
        1277, 1279, 1278, 1280, 1281, 1282, 1283, 1284, 1285, 1286, 1287, 1288, 1289,
    ]
    .get(index)
    .copied()
}

fn committed(host: &LobbyHost<SharedTransport>, teams_allowed: u8) -> RoomSettings {
    RoomSettings {
        teams_allowed,
        teams_per_player: host.policy().teams_per_player,
        password: host.password().map(str::to_owned),
    }
}

/// Dialog 206's two uses (0x45b82c's mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PasswordMode {
    /// Mode 1: a joined game asks for its password.
    Join,
    /// Choosing a password for the game being created.
    Create,
}

impl DesktopShell {
    fn connection_pending(&self) -> bool {
        self.multiplayer.joining_since.is_some()
            && matches!(&self.multiplayer.phase,
                Phase::Lobby(Lobby::Guest(guest)) if guest.roster().is_none())
            && self.password_dialog_mode().is_none()
    }

    /// Consume the nested dialog's Escape before the root Back transaction.
    pub(in crate::desktop) fn multiplayer_dialog_escape(&mut self, ctx: &ui::Context) -> bool {
        if self.shell.view() != View::Multiplayer
            || !ctx.input(|input| input.key_pressed(ui::Key::Escape))
        {
            return false;
        }
        if self.multiplayer.name_prompt.take().is_some() {
            self.multiplayer.restore_name = true;
        } else if self.connection_pending()
            || matches!(self.multiplayer.phase, Phase::Starting { .. })
        {
            self.leave_multiplayer();
            self.multiplayer.message =
                "Connection cancelled. Your local Setup is retained.".to_owned();
        } else {
            return false;
        }
        ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
        true
    }

    /// Retained221,243 and297/4938 surfaces over the ordinary lobby owner.
    /// Popup dismissal never bypasses the typed leave/retry operations.
    pub(super) fn connection_dialogs(&mut self, ctx: &ui::Context) {
        if self.multiplayer.name_prompt.is_some() {
            self.player_name_dialog(ctx);
        } else if self.password_dialog_mode().is_some() {
            //206 owns the password challenge, before the connecting surface.
        } else if matches!(self.multiplayer.phase, Phase::Starting { .. }) {
            self.waiting_dialog(ctx);
        } else if self.connection_pending() {
            self.connecting_dialog(ctx);
        }
    }

    fn player_name_dialog(&mut self, ctx: &ui::Context) {
        let Some((mut draft, retry)) = self.multiplayer.name_prompt.clone() else {
            return;
        };
        let can_apply = !super::settings::player_name(&draft).is_empty();
        let response = ui::Modal::new(ui::Id::new("multiplayer-name-221")).show(ctx, |ui| {
            let declaration = Layout::new(&self.menu_panel, 221, ui::Pos2::ZERO);
            ui.label("Enter New Name");
            let (area, _) = ui.allocate_exact_size(declaration.size([253, 71]), ui::Sense::hover());
            let layout = Layout::new(&self.menu_panel, 221, area.min);
            layout.apply_font(ui);
            controls::label(
                ui,
                layout.control(1219, [9, 6, 138, 26]),
                if retry.is_some() {
                    "The host refused this player name.\nPlease enter a new player name."
                } else {
                    "Please enter a new player name."
                },
            );
            let edit = pages::limited_edit(
                ui,
                layout.control(1109, [9, 37, 236, 27]),
                "multiplayer-name-draft",
                "New player name",
                &mut draft,
                true,
                super::settings::NAME_CHARS,
            );
            layout.track(1109, &edit);
            if edit.changed() {
                draft = super::settings::player_name(&draft);
            }
            controls::resource_hint(ui, &edit, self.menu_panel.original_string(206));
            controls::default_focus(ui, &edit);
            let enter = layout.default_button().unwrap_or(1) == 1
                && edit.has_focus()
                && ui.input(|input| input.key_pressed(ui::Key::Enter));
            let ok = controls::button(
                ui,
                layout.control(1, [156, 4, 89, 14]),
                "multiplayer-name-ok",
                "OK",
                can_apply,
                false,
            );
            let cancel = controls::button(
                ui,
                layout.control(2, [156, 20, 89, 14]),
                "multiplayer-name-cancel",
                "Cancel",
                true,
                false,
            );
            layout.track(1, &ok);
            layout.track(2, &cancel);
            layout.finish(ui);
            if controls::button_press(ui, &ok) || (can_apply && enter) {
                self.request_frontend_control_waveform(0);
            }
            (can_apply && (ok.clicked() || enter), cancel.clicked())
        });
        if response.inner.0 {
            self.multiplayer.name_prompt = None;
            self.multiplayer.name = super::settings::player_name(&draft);
            self.save_multiplayer_settings();
            self.multiplayer.restore_name = true;
            if let Some(address) = retry
                && let Err(error) = self.join_game(&address)
            {
                self.multiplayer.message = error;
            }
        } else if response.inner.1 {
            self.multiplayer.name_prompt = None;
            self.multiplayer.restore_name = true;
        } else {
            self.multiplayer.name_prompt = Some((draft, retry));
        }
    }

    fn connecting_dialog(&mut self, ctx: &ui::Context) {
        let elapsed = self
            .multiplayer
            .joining_since
            .map_or(std::time::Duration::ZERO, |since| since.elapsed());
        let response = ui::Modal::new(ui::Id::new("multiplayer-connect-243")).show(ctx, |ui| {
            let declaration = Layout::new(&self.menu_panel, 243, ui::Pos2::ZERO);
            let (area, _) = ui.allocate_exact_size(declaration.size([173, 71]), ui::Sense::hover());
            let layout = Layout::new(&self.menu_panel, 243, area.min);
            layout.apply_font(ui);
            controls::label(ui, layout.control(1244, [8, 3, 158, 23]), CONNECTING);
            controls::label(
                ui,
                layout.control(1246, [8, 33, 158, 11]),
                &self.multiplayer.address,
            );
            let clock = controls::label(
                ui,
                layout.control(1245, [8, 53, 83, 11]),
                connection_clock(elapsed),
            );
            ui.ctx()
                .accesskit_node_builder(clock.id, |node| node.set_label("Connection elapsed time"));
            let cancel = controls::button(
                ui,
                layout.control(2, [96, 51, 70, 14]),
                "multiplayer-connect-cancel",
                "Cancel connection",
                true,
                false,
            );
            controls::default_focus(ui, &cancel);
            layout.track(2, &cancel);
            layout.finish(ui);
            cancel.clicked()
        });
        if response.inner {
            self.leave_multiplayer();
            self.multiplayer.message =
                "Connection cancelled. Your local Setup is retained.".to_owned();
        }
    }

    fn waiting_dialog(&mut self, ctx: &ui::Context) {
        let names = self.multiplayer.waiting_names.clone();
        let heading = self
            .menu_panel
            .original_string(386)
            .unwrap_or("Waiting for players…")
            .to_owned();
        let response =
            ui::Modal::new(ui::Id::new("multiplayer-waiting-297-4938")).show(ctx, |ui| {
                // Host and guest share the source declarations but keep their own resource.
                let template = if matches!(
                    self.multiplayer.phase,
                    Phase::Starting {
                        lobby: Lobby::Host(_),
                        ..
                    }
                ) {
                    297
                } else {
                    4938
                };
                let declaration = Layout::new(&self.menu_panel, template, ui::Pos2::ZERO);
                let (area, _) =
                    ui.allocate_exact_size(declaration.size([236, 142]), ui::Sense::hover());
                let layout = Layout::new(&self.menu_panel, template, area.min);
                layout.apply_font(ui);
                let header = controls::label(ui, layout.control(1276, [7, 7, 222, 15]), &heading);
                ui.ctx().accesskit_node_builder(header.id, |node| {
                    node.set_label("Pending player confirmations");
                    node.set_value(names.join(", "));
                    node.set_live(ui::accesskit::Live::Polite);
                    node.set_live_atomic();
                });
                for (index, name) in names.iter().take(13).enumerate() {
                    let response = controls::label(
                        ui,
                        layout.control(
                            waiting_control(index).unwrap(),
                            waiting_cell(index).unwrap(),
                        ),
                        name,
                    );
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_label(format!("Waiting player {}", index + 1))
                    });
                }
                if names.len() > 13 {
                    ui.add(
                        ui::Label::new(format!(
                            "Additional waiting players: {}",
                            names[13..].join(", ")
                        ))
                        .wrap(),
                    );
                }
                let cancel = ui.button("Cancel start");
                controls::focus(ui, &cancel);
                controls::default_focus(ui, &cancel);
                layout.finish(ui);
                cancel.clicked()
            });
        if response.inner {
            self.leave_multiplayer();
            self.multiplayer.message = "Start cancelled. Your local Setup is retained.".to_owned();
        }
    }

    fn hosting(&self) -> Option<&LobbyHost<SharedTransport>> {
        match &self.multiplayer.phase {
            Phase::Lobby(Lobby::Host(host))
            | Phase::Starting {
                lobby: Lobby::Host(host),
                ..
            }
            | Phase::Match {
                lobby: Lobby::Host(host),
                ..
            } => Some(host),
            _ => None,
        }
    }

    pub(super) fn setup_mark(&self) -> SetupMark {
        SetupMark {
            draft: self.shell.app().draft().clone(),
            options: self.hotseat_options,
            resources: (
                self.scene_landscape_path.clone(),
                self.scene_sprite_archive_path.clone(),
            ),
            scheme: self
                .setup_import
                .as_ref()
                .map(|import| import.raw_bytes().to_vec()),
            terrain: self
                .applied_terrain()
                .map(crate::terrain_editor::TerrainDocument::identity),
        }
    }

    fn shown_settings(&self) -> Option<RoomSettings> {
        let host = self.hosting()?;
        Some(
            self.multiplayer
                .staged
                .clone()
                .unwrap_or_else(|| committed(host, self.multiplayer.teams_allowed)),
        )
    }

    /// Settings or local Setup edits the host has not applied yet.
    pub(super) fn room_pending(&self) -> bool {
        let Phase::Lobby(Lobby::Host(host)) = &self.multiplayer.phase else {
            return false;
        };
        self.multiplayer
            .staged
            .as_ref()
            .is_some_and(|staged| *staged != committed(host, self.multiplayer.teams_allowed))
            || self.multiplayer.shared_mark.as_ref() != Some(&self.setup_mark())
    }

    /// Apply: share the current local Setup and the edited Settings as one
    /// new roster revision; every player confirms it again.
    pub(super) fn apply_room(&mut self) -> Result<(), String> {
        if !matches!(self.multiplayer.phase, Phase::Lobby(Lobby::Host(_))) {
            return Err("Only the host can apply settings.".into());
        }
        let refreshed = if self.multiplayer.shared_mark.as_ref() != Some(&self.setup_mark()) {
            Some(self.host_setup()?)
        } else {
            None
        };
        let mark = self.setup_mark();
        let staged = self.multiplayer.staged.clone();
        let Phase::Lobby(Lobby::Host(host)) = &mut self.multiplayer.phase else {
            unreachable!("checked above");
        };
        if let Some((setup, skills)) = refreshed {
            host.set_setup(setup.clone(), &skills).string_err()?;
            self.multiplayer.base = Some((setup, skills));
        }
        if let Some(staged) = &staged {
            host.set_teams_per_player(staged.teams_per_player)
                .string_err()?;
            host.set_password(staged.password.as_deref()).string_err()?;
            self.multiplayer.teams_allowed = staged.teams_allowed;
        }
        self.multiplayer.shared_mark = Some(mark);
        self.multiplayer.staged = None;
        // Players' own teams follow the new Setup and Teams Allowed.
        self.enter_offered_teams()?;
        self.refresh_advert();
        self.multiplayer.message = "Settings applied. Every player confirms them again.".into();
        Ok(())
    }

    /// Cancel: discard Settings edits. Local Setup edits stay local; they
    /// still wait for Apply.
    pub(super) fn cancel_room(&mut self) {
        self.multiplayer.staged = None;
    }

    pub(super) fn set_door_open(&mut self, open: bool) -> Result<(), String> {
        let Phase::Lobby(Lobby::Host(host)) = &mut self.multiplayer.phase else {
            return Err("Only the host can open or close the door.".into());
        };
        host.set_door(open).string_err()?;
        self.multiplayer.message = if open {
            "The door is open: players can join."
        } else {
            "The door is closed: nobody else can join."
        }
        .into();
        self.refresh_advert();
        Ok(())
    }

    /// Send the listing's public metadata and door to the advert worker
    /// when it changed. The password itself is never listed.
    pub(super) fn refresh_advert(&mut self) {
        let Some(host) = self.hosting() else {
            return;
        };
        let advert = Advert {
            listing: LobbyAdvert {
                name: format!("{}'s game", self.multiplayer.name.trim()),
                protocol: w2_net::PROTOCOL_VERSION,
                rules: NORMAL_NETWORK_RULES_VERSION,
                players: host.members().len() as u8,
                capacity: w2_net::MAX_PEERS as u8,
                protected: host.policy().protected,
                room: false,
            },
            open: host.policy().open && !host.started(),
        };
        if self.multiplayer.advert_sent.as_ref() == Some(&advert) {
            return;
        }
        if let Some(sender) = &self.multiplayer.advert {
            let _ = sender.send(advert.clone());
        }
        self.multiplayer.advert_sent = Some(advert);
    }

    /// 203's lower tab buttons (1200, TCS_BUTTONS): Teams, then Settings.
    pub(super) fn host_tabs(&mut self, ui: &mut ui::Ui, layout: &Layout) {
        for (tab, x, text) in [
            (HostTab::Teams, 7, "Teams"),
            (HostTab::Settings, 69, "Settings"),
        ] {
            let response = controls::selection_button(
                ui,
                pages::tab_rect(layout, 1200, [7, 133, 407, 74], x - 7, 60, 12),
                ("multiplayer-host-tab", text),
                text,
                true,
                self.multiplayer.host_tab == tab,
            );
            layout.track(1200, &response);
            controls::resource_hint(
                ui,
                &response,
                self.menu_panel
                    .original_string(if tab == HostTab::Teams { 275 } else { 276 }),
            );
            if response.clicked() {
                self.multiplayer.host_tab = tab;
            }
        }
    }

    /// The Settings tab: the list (1201), the selected row's Data frame
    /// (1211/1209), its trackbar or password entry (1127) and Apply (1221).
    pub(super) fn settings_tab(&mut self, ui: &mut ui::Ui, layout: &Layout, enabled: bool) {
        let Some(mut shown) = self.shown_settings() else {
            return;
        };
        let Some(host) = self.hosting() else {
            return;
        };
        let teams = host.slots().len();
        let worms = host.setup().map_or_else(
            || "—".to_owned(),
            |setup| {
                let counts = &setup.choices[..teams.min(6)];
                match counts.first() {
                    Some(first) if counts.iter().all(|count| count == first) => first.to_string(),
                    Some(_) => "Mixed".to_owned(),
                    None => "—".to_owned(),
                }
            },
        );
        let values = [
            shown.teams_allowed.to_string(),
            shown.teams_per_player.to_string(),
            worms,
            "Unavailable".to_owned(),
            if shown.password.is_some() {
                "On"
            } else {
                "Off"
            }
            .to_owned(),
        ];
        let row = self.multiplayer.setting_row.min(SETTINGS.len() - 1);
        let rows: Vec<_> = SETTINGS
            .iter()
            .zip(&values)
            .enumerate()
            .map(|(index, (name, value))| (format!("{name}: {value}"), index == row, true))
            .collect();
        let (chosen, cue) = layout.capture(ui, 1201, |ui| {
            pages::interactive_list(
                ui,
                layout.control(1201, [11, 149, 232, 55]),
                "multiplayer-settings",
                &rows,
                Some((&self.menu_panel, &[])),
                pages::ListKind::Report,
            )
        });
        if let Some(event) = cue {
            self.request_frontend_waveform(event);
        }
        if let Some(index) = chosen {
            self.multiplayer.setting_row = index;
        }
        let frame = layout.control(1211, [245, 150, 115, 55]);
        ui.painter().rect_stroke(
            frame,
            0.0,
            ui::Stroke::new(1.0, ui::Color32::BLACK),
            ui::StrokeKind::Inside,
        );
        controls::label(ui, layout.control(1209, [258, 153, 26, 18]), &values[row]);
        let control = layout.control(1127, [258, 179, 100, 22]);
        let before = shown.clone();
        layout.capture(ui, 1127, |ui| match row {
            TEAMS_ALLOWED_ROW => {
                let mut allowed = shown.teams_allowed;
                controls::at(ui, control, "multiplayer-teams-allowed", |ui| {
                    ui.add_enabled(
                        enabled,
                        ui::Slider::new(&mut allowed, 2..=6)
                            .show_value(false)
                            .text("Teams Allowed"),
                    )
                });
                shown.teams_allowed = allowed;
            }
            TEAMS_PER_PLAYER_ROW => {
                let mut teams = shown.teams_per_player;
                controls::at(ui, control, "multiplayer-teams-per-player", |ui| {
                    ui.add_enabled(
                        enabled,
                        ui::Slider::new(&mut teams, 1..=MAX_TEAMS_PER_PLAYER)
                            .show_value(false)
                            .text("Teams Per Player"),
                    )
                });
                shown.teams_per_player = teams;
            }
            PASSWORD_ROW => {
                let mut password = shown.password.clone().unwrap_or_default();
                controls::at(ui, control, "multiplayer-room-password", |ui| {
                    let response = ui.add_enabled(
                        enabled,
                        ui::TextEdit::singleline(&mut password)
                            .char_limit(w2_net::lobby::MAX_NAME_BYTES)
                            .desired_width(control.width()),
                    );
                    let id = response.id;
                    ui.ctx().accesskit_node_builder(id, |node| {
                        node.set_label("Game password (empty for none)".to_owned())
                    });
                });
                shown.password = Some(password).filter(|password| !password.trim().is_empty());
            }
            3 => {
                controls::label(ui, control, "Not available yet");
            }
            _ => {
                controls::label(ui, control, "Change this in Setup");
            }
        });
        if shown != before {
            self.multiplayer.staged = Some(shown);
        }
        let pending = self.room_pending();
        let apply = controls::button(
            ui,
            layout.control(1221, [290, 153, 68, 18]),
            "multiplayer-apply",
            "Apply",
            enabled && pending,
            false,
        );
        layout.track(1221, &apply);
        if apply.clicked()
            && let Err(error) = self.apply_room()
        {
            self.multiplayer.message = error;
        }
    }

    /// The host's Open Door / Close Door (203's second owner-drawn Go).
    pub(super) fn door_button(&mut self, ui: &mut ui::Ui, layout: &Layout, enabled: bool) {
        let Some(open) = self.hosting().map(|host| host.policy().open) else {
            return;
        };
        let door = controls::button(
            ui,
            layout.control(1066, [362, 150, 47, 55]),
            "multiplayer-door",
            if open { "Close Door" } else { "Open Door" },
            enabled,
            false,
        );
        layout.track(1066, &door);
        if let Some(event) = controls::control_press_cue(ui, &door, 1066) {
            self.request_frontend_control_waveform(event);
        }
        if door.clicked()
            && let Err(error) = self.set_door_open(!open)
        {
            self.multiplayer.message = error;
        }
    }

    /// Which of dialog 206's two uses is open: entering a joined game's
    /// password (mode 1) or choosing one for the game being created.
    pub(super) fn password_dialog_mode(&self) -> Option<PasswordMode> {
        if matches!(
            &self.multiplayer.phase,
            Phase::Lobby(Lobby::Guest(guest)) if guest.password_needed()
        ) {
            Some(PasswordMode::Join)
        } else if matches!(self.multiplayer.phase, Phase::Menu)
            && self.multiplayer.choosing_password
        {
            Some(PasswordMode::Create)
        } else {
            None
        }
    }

    /// frontend.exe 0x45b82c/0x45b793: dialog 206 over the page, its
    /// background (260) behind the mode's prompt (strings 121/122) and title
    /// (123/124), a sixteen-character edit (1109) and OK (string 743).
    pub(super) fn password_dialog(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let Some(mode) = self.password_dialog_mode() else {
            return;
        };
        let (prompt, title) = match mode {
            PasswordMode::Join => (
                (121, "Please type the password..."),
                (123, "Password required"),
            ),
            PasswordMode::Create => (
                (
                    122,
                    "Enter a password of your choice\nor press enter for none.",
                ),
                (124, "Password ?"),
            ),
        };
        let text = |(id, fallback): (u16, &str)| {
            self.menu_panel
                .original_string(id)
                .unwrap_or(fallback)
                .to_owned()
        };
        let (prompt, title, ok) = (text(prompt), text(title), text((743, "OK")));
        // 175×41 dialog units, centred on the 420×285 DU page canvas.
        let declaration = Layout::new(&self.menu_panel, 206, ui::Pos2::ZERO);
        let dialog = ui::Rect::from_min_size(
            du(origin, [122, 122, 0, 0]).min,
            declaration.size([175, 41]),
        );
        let layout = Layout::new(&self.menu_panel, 206, dialog.min);
        layout.apply_font(ui);
        let band = ui::Rect::from_min_max(dialog.min - ui::vec2(0.0, 16.0), dialog.max);
        let painter = ui.painter();
        controls::bevel(
            painter,
            band.expand(2.0),
            false,
            Some(ui::Color32::from_rgb(192, 192, 192)),
        );
        if let Some(background) = self.menu_panel.original_texture(260) {
            let size = background.size_vec2();
            painter.image(
                background.id(),
                dialog,
                ui::Rect::from_min_max(
                    ui::Pos2::ZERO,
                    ui::pos2(
                        (dialog.width() / size.x).min(1.0),
                        (dialog.height() / size.y).min(1.0),
                    ),
                ),
                ui::Color32::WHITE,
            );
        }
        painter.text(
            band.min + ui::vec2(4.0, 2.0),
            ui::Align2::LEFT_TOP,
            &title,
            controls::font_roles::current(ui),
            ui::Color32::BLACK,
        );
        painter.text(
            layout.control(1212, [0, 3, 172, 18]).min,
            ui::Align2::LEFT_TOP,
            &prompt,
            controls::font_roles::current(ui),
            ui::Color32::BLACK,
        );
        let field = match mode {
            PasswordMode::Join => &mut self.multiplayer.join_password,
            PasswordMode::Create => self
                .multiplayer
                .create_password
                .get_or_insert_with(String::new),
        };
        let old_ink = ui.visuals().override_text_color;
        let ink = controls::coloured_edit_ink(
            ui,
            ui.id().with("password-ink"),
            ui::Color32::RED,
            ui::Color32::RED,
            false,
        );
        ui.visuals_mut().override_text_color = Some(ink);
        let response = super::pages::limited_edit(
            ui,
            layout.control(1109, [2, 23, 89, 14]),
            "multiplayer-password-dialog",
            "Game password",
            field,
            true,
            16,
        );
        ui.visuals_mut().override_text_color = old_ink;
        layout.track(1109, &response);
        let entered = layout.default_button().unwrap_or(1) == 1
            && response.lost_focus()
            && ui.input(|input| input.key_pressed(ui::Key::Enter));
        let confirm = controls::button(
            ui,
            layout.control(1, [101, 23, 73, 14]),
            "multiplayer-password-ok",
            &ok,
            true,
            false,
        );
        layout.track(1, &confirm);
        layout.finish(ui);
        if controls::button_press(ui, &confirm) || entered {
            self.request_frontend_control_waveform(0);
        }
        if !(confirm.clicked() || entered) {
            return;
        }
        match mode {
            PasswordMode::Join => {
                let password = self.multiplayer.join_password.clone();
                if let Phase::Lobby(Lobby::Guest(guest)) = &mut self.multiplayer.phase
                    && let Err(error) = guest.set_password(&password)
                {
                    self.multiplayer.message = error.to_string();
                }
            }
            PasswordMode::Create => {
                // "or press enter for none": an empty password clears it.
                if self
                    .multiplayer
                    .create_password
                    .as_deref()
                    .is_none_or(|password| password.trim().is_empty())
                {
                    self.multiplayer.create_password = None;
                }
                self.multiplayer.choosing_password = false;
            }
        }
    }

    /// 198's Password box (1109) below Create a Game.
    pub(super) fn create_password_box(&mut self, ui: &mut ui::Ui, layout: &Layout) {
        let mut checked = self.multiplayer.create_password.is_some();
        let changed = layout.at(ui, 1109, [312, 181, 95, 10], |ui| {
            ui.checkbox(&mut checked, "Password").changed()
        });
        if changed {
            // Ticking Password opens dialog 206 to choose one.
            self.multiplayer.create_password = checked.then(String::new);
            self.multiplayer.choosing_password = checked;
        }
    }

    /// Host-only extension controls: readiness and Cancel of edited Settings.
    pub(super) fn host_extension(&mut self, ui: &mut ui::Ui, ready: bool, starting: bool) {
        let mut set_ready = None;
        let mut cancel = false;
        ui.horizontal(|ui| {
            let mut checked = ready;
            if ui
                .add_enabled(!starting, ui::Checkbox::new(&mut checked, "Ready"))
                .changed()
            {
                set_ready = Some(checked);
            }
            if self.room_pending() {
                ui.label("Changed settings wait for Apply.");
                cancel = ui
                    .add_enabled(
                        self.multiplayer.staged.is_some(),
                        ui::Button::new("Cancel changes"),
                    )
                    .clicked();
            }
        });
        if cancel {
            self.cancel_room();
        }
        if let Some(ready) = set_ready
            && let Phase::Lobby(Lobby::Host(host)) = &mut self.multiplayer.phase
            && let Err(error) = host.set_ready(ready)
        {
            self.multiplayer.message = error.to_string();
        }
    }
}
