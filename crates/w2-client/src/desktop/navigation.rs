use super::*;

impl DesktopShell {
    pub(super) fn back(&mut self) {
        if self.cancel_hotseat_preparation() {
            return;
        }
        if self.mission_back() {
            return;
        }
        if self.terrain_setup_regeneration_active() {
            self.cancel_setup_terrain_regeneration();
            return;
        }
        if !self.scheme_editor_back() {
            return;
        }
        if !self.bank_editor_back() {
            return;
        }
        if !self.team_editor_back() {
            return;
        }
        if !self.terrain_editor_back() {
            return;
        }
        self.weapon_back = None;
        self.weapon_restore_focus = None;
        self.worker.cancel();
        let previous = self.shell.view();
        if previous == View::Setup {
            self.quick_start.requested_teams = None;
        }
        if matches!(previous, View::Match | View::Results) {
            self.stop_hotseat();
        }
        if matches!(
            previous,
            View::Editor(EditorKind::SoundBanks) | View::LibraryFeature(EditorKind::SoundBanks)
        ) {
            self.stop_speech_preview();
        }
        if previous == View::Settings {
            self.audio_draft = self.audio.settings();
            self.walk_keys.draft = self.walk_keys.applied;
            self.walk_keys.capture = None;
            self.walk_keys.message.clear();
        }
        if matches!(
            previous,
            View::Editor(EditorKind::Weapons) | View::LibraryFeature(EditorKind::Weapons)
        ) && let Some(editor) = &mut self.weapon_editor
        {
            editor.cancel();
            self.weapon_editor_focus = None;
        }
        if self.shell.back().is_ok() {
            match self.shell.view() {
                View::Home => self.focus_home = Some(self.shell.return_focus()),
                View::Play => self.focus_hotseat = true,
                View::Setup => {
                    self.focus_scene = previous == View::ScenePreview;
                    if let View::Editor(kind) = previous {
                        self.focus_editor = Some(kind);
                    }
                }
                View::Library => {
                    self.focus_viewer = previous == View::ResourceViewer;
                    if let View::LibraryFeature(kind) = previous {
                        self.focus_editor = Some(kind);
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn request_back(&mut self) {
        if self.scheme_back_choice_open() || self.request_option_back() {
            return;
        }
        if self.weapon_back.is_some() {
            return;
        }
        if matches!(
            self.shell.view(),
            View::Editor(EditorKind::Weapons) | View::LibraryFeature(EditorKind::Weapons)
        ) && self
            .weapon_editor
            .as_ref()
            .is_some_and(|editor| editor.dirty())
        {
            self.weapon_back = Some(WeaponBackPrompt {
                focus: self.weapon_editor_focus,
                focus_choice: true,
            });
        } else {
            self.back();
        }
    }

    pub(super) fn home_button(&mut self, ui: &mut ui::Ui, destination: Destination, width: f32) {
        ui.push_id(destination, |ui| {
            // Keep the existing widget scope while allowing the current Heading
            // font and wrapping to determine the control's height.
            let label = ui::WidgetText::from(ui::RichText::new(destination.label()).heading());
            let padding = ui.spacing().button_padding;
            let galley = label.clone().into_galley(
                ui,
                Some(ui::TextWrapMode::Wrap),
                (width - 2.0 * padding.x).max(1.0),
                ui::TextStyle::Button,
            );
            let height = galley.size().y + 2.0 * padding.y + ui.spacing().interact_size.y;
            let response = ui.add_sized([width, height], ui::Button::new(label).wrap());
            let restore_focus = self.focus_home == Some(destination);
            if restore_focus {
                response.request_focus();
                self.focus_home = None;
            }
            if restore_focus
                || response.gained_focus()
                || (response.has_focus() && !response.interact_rect.contains_rect(response.rect))
            {
                response.scroll_to_me_animation(
                    Some(ui::Align::Center),
                    ui::style::ScrollAnimation::none(),
                );
            }
            self.note_fallback_home_focus(destination, &response);
            if response.clicked() {
                let _ = self.shell.enter(destination);
                self.focus_hotseat = destination == Destination::Play;
            }
            ui.add(ui::Label::new(destination.description()).wrap());
            ui.add_space(ui.spacing().item_spacing.y * 3.0);
        });
    }

    pub(super) fn home_data_setup(&mut self, ui: &mut ui::Ui) {
        ui.heading("Set up game data");
        ui.add(
            ui::Label::new(
                "OpenCan plays using your original Worms 2 data. Locate the game's .exe file to begin.",
            )
            .wrap(),
        );
        ui.add_space(ui.spacing().item_spacing.y * 4.0);
        self.locate_game_button(ui, Some([240.0, 44.0]));
        self.data_status(ui);
        ui.collapsing("Type the folder path instead", |ui| {
            self.data_path_entry(ui)
        });
        ui.add_space(ui.spacing().item_spacing.y * 4.0);
    }

    pub(super) fn home(&mut self, ui: &mut ui::Ui) {
        ui.heading("Home");
        ui.add(
            ui::Label::new(
                "Play local games with human and computer teams using your original game data.",
            )
            .wrap(),
        );
        ui.add_space(ui.spacing().item_spacing.y * 4.0);
        // Reflow from actual current text metrics instead of a pixel breakpoint.
        // Descriptions can wrap further in the single-column layout.
        let heading = ui::TextStyle::Heading.resolve(ui.style());
        let body = ui::TextStyle::Body.resolve(ui.style());
        let color = ui.visuals().text_color();
        let padding = 2.0 * ui.spacing().button_padding.x;
        let column_width = ui.fonts_mut(|fonts| {
            HOME_DESTINATIONS
                .iter()
                .fold(0.0_f32, |width, destination| {
                    let label = fonts.layout_no_wrap(
                        destination.label().to_owned(),
                        heading.clone(),
                        color,
                    );
                    let description = fonts.layout_no_wrap(
                        destination.description().to_owned(),
                        body.clone(),
                        color,
                    );
                    width
                        .max(label.size().x + padding)
                        .max(description.size().x)
                })
        });
        if ui.available_width() >= 2.0 * column_width + ui.spacing().item_spacing.x {
            for pair in HOME_DESTINATIONS.chunks(2) {
                ui.columns(2, |columns| {
                    for (index, destination) in pair.iter().enumerate() {
                        let width = columns[index].available_width();
                        self.home_button(&mut columns[index], *destination, width);
                    }
                });
            }
        } else {
            for destination in HOME_DESTINATIONS {
                self.home_button(ui, destination, ui.available_width());
            }
        }
    }

    pub(super) fn play(&mut self, ui: &mut ui::Ui) {
        if self.missions.open {
            self.mission_menu(ui);
            return;
        }
        ui.heading("Play");
        let response = ui.add_sized([240.0, 44.0], ui::Button::new("Local hotseat setup"));
        let restore_focus = self.focus_hotseat;
        if restore_focus {
            response.request_focus();
            self.focus_hotseat = false;
        }
        if restore_focus || response.gained_focus() {
            response.scroll_to_me(Some(ui::Align::Center));
        }
        if response.clicked() {
            let _ = self.shell.hotseat();
        }
        ui.label("Choose human or computer teams, rules and terrain.");
        if ui.button("Quick 1 Player").clicked() {
            self.open_quick_game(team_editor::ai_games::QuickTeams::HumanComputer);
        }
        ui.label("Play against the computer. Edit its team to choose Easy, Good, Hard or a skill from 1 to 100.");
        if ui.button("Computer vs computer").clicked() {
            self.open_quick_game(team_editor::ai_games::QuickTeams::Computers);
        }
        ui.label("Watch computer teams play automatically, or select any mix in Setup.");
        ui.add_space(16.0);
        if ui.button("Missions").clicked() {
            self.open_missions();
        }
        ui.label("Play a mission using a saved human team and the mission's original rules.");
    }

    pub(super) fn editor_buttons(&mut self, ui: &mut ui::Ui) {
        for kind in [
            EditorKind::Teams,
            EditorKind::Options,
            EditorKind::Weapons,
            EditorKind::Terrain,
            EditorKind::SoundBanks,
        ] {
            let response = ui.button(editor_label(kind));
            let restore_focus = self.focus_editor == Some(kind);
            if restore_focus {
                response.request_focus();
                self.focus_editor = None;
            }
            if restore_focus || response.gained_focus() {
                response.scroll_to_me(Some(ui::Align::Center));
            }
            if response.clicked() {
                self.open_frontend_editor(kind);
            }
        }
    }

    pub(super) fn weapons(&mut self, ui: &mut ui::Ui) {
        self.schemes(ui, crate::scheme_library::SchemeKind::Weapons);
    }
}
