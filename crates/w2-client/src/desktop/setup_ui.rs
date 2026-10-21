use super::*;

impl DesktopShell {
    pub(super) fn setup(&mut self, ui: &mut ui::Ui) {
        ui.heading("Local hotseat setup");
        self.initial_team_setup(ui);
        if self.quick_start.enabled {
            self.quick_start_setup(ui);
            self.hotseat_start_button(ui);
            ui::CollapsingHeader::new("Customize match").show(ui, |ui| self.setup_details(ui));
        } else {
            self.setup_details(ui);
        }
    }

    pub(super) fn setup_details(&mut self, ui: &mut ui::Ui) {
        if ui
            .add_enabled(!self.worker.busy(), ui::Button::new("Missions"))
            .clicked()
        {
            if let Err(error) = self.open_missions_from_setup() {
                self.data_message = error;
            }
            return;
        }
        crate::round_series::stockpiling::draw_supplies(ui, &self.shell);
        ui.label("Your draft stays in memory when you leave this screen or cancel an editor.");
        ui.label("Import the verified seed and terrain reference from a supplied GAME record.");
        let filename_label = ui.label("Setup record filename");
        let response = ui
            .add_enabled(
                !self.worker.busy(),
                ui::TextEdit::singleline(&mut self.setup_file).char_limit(MAX_PATH_CHARS),
            )
            .labelled_by(filename_label.id);
        if response.gained_focus() {
            response.scroll_to_me(Some(ui::Align::Center));
        }
        let import = ui
            .push_id("setup-record-import", |ui| {
                ui.add_enabled(
                    self.source.is_some() && !self.worker.busy(),
                    ui::Button::new("Import setup record"),
                )
            })
            .inner;
        if import.clicked() {
            self.setup_worker_focus = Some(import.id);
            self.load_setup();
        }
        if self.worker.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                if ui.button("Cancel loading").clicked() {
                    self.worker.cancel();
                }
            });
        }
        ui.label(&self.data_message);
        if self.setup_import.is_some() {
            ui.label(&self.setup_summary);
        }
        ui.separator();
        let seed_label = ui.label("Seed (optional decimal 32-bit value)");
        let mut seed = self.shell.seed_text().to_owned();
        let response = ui
            .add(
                ui::TextEdit::singleline(&mut seed)
                    .id_salt("setup-seed")
                    .char_limit(32),
            )
            .labelled_by(seed_label.id);
        if response.gained_focus() {
            response.scroll_to_me(Some(ui::Align::Center));
        }
        if response.changed() && self.shell.edit_seed(&seed).is_err() {
            response.request_focus();
        }
        ui.label("Leave the seed blank for a new random match, or enter a seed to repeat one.");
        if let Some(error) = self.shell.error() {
            ui.label(error);
        }
        let notes_label = ui.label("Setup notes (kept for this run)");
        let mut notes = self.shell.notes().to_owned();
        let response = ui
            .add(
                ui::TextEdit::multiline(&mut notes)
                    .id_salt("setup-notes")
                    .char_limit(MAX_NOTE_CHARS)
                    .desired_rows(3),
            )
            .labelled_by(notes_label.id);
        if response.gained_focus() {
            response.scroll_to_me(Some(ui::Align::Center));
        }
        if response.changed() {
            self.shell.edit_notes(&notes);
        }
        ui.separator();
        ui.label("Resource editors");
        self.editor_buttons(ui);
        ui.separator();
        let preview = ui.button("Preview terrain and worm");
        if preview.gained_focus() {
            preview.scroll_to_me(Some(ui::Align::Center));
        }
        if self.focus_scene {
            preview.request_focus();
            preview.scroll_to_me(Some(ui::Align::Center));
            self.focus_scene = false;
        }
        if preview.clicked()
            && self.shell.open_scene_preview().is_ok()
            && self.scene.is_none()
            && !self.worker.busy()
        {
            self.load_scene();
        }
        ui.label("View supplied terrain and a worm at an editable preview position.");
        ui.separator();
        self.strike_setup_availability(ui);
        if !self.quick_start.enabled {
            self.hotseat_start_button(ui);
        }
        self.profile_storage_ui(ui);
        let content =
            ui::CollapsingHeader::new("Teams and schemes").show(ui, |ui| self.setup_content(ui));
        let header = &content.header_response;
        if header.gained_focus()
            || (header.has_focus() && !header.interact_rect.contains_rect(header.rect))
        {
            header.scroll_to_me(Some(ui::Align::Center));
        }
    }

    pub(super) fn setup_content(&mut self, ui: &mut ui::Ui) {
        use super::hotseat::scroll_focused;
        ui.separator();
        let label = ui.label("Team pool filename");
        let response = ui
            .add_enabled(
                !self.worker.busy(),
                ui::TextEdit::singleline(&mut self.teams_path).char_limit(MAX_PATH_CHARS),
            )
            .labelled_by(label.id);
        scroll_focused(&response);
        let import = ui
            .push_id("setup-import-teams", |ui| {
                ui.add_enabled(
                    self.source.is_some() && !self.worker.busy(),
                    ui::Button::new("Import team pool"),
                )
            })
            .inner;
        if import.gained_focus() {
            import.scroll_to_me(Some(ui::Align::Center));
        }
        if import.clicked()
            && let Some(source) = self.source.as_ref()
        {
            import.request_focus();
            self.setup_worker_focus = Some(import.id);
            self.data_message = match self
                .worker
                .teams(Arc::clone(source), self.teams_path.clone())
            {
                Ok(()) => "Importing team pool…".to_owned(),
                Err(error) => error,
            };
        }
        ui.label(&self.teams_summary);
        if let Some(import) = self.shell.imported_teams() {
            let choices = import
                .pool()
                .records()
                .enumerate()
                .map(|(index, record)| {
                    let label = match record.team_name() {
                        Ok(bytes) if !bytes.is_empty() => {
                            crate::team_library::display_narrow(bytes)
                        }
                        Ok(_) => format!("Team {} (empty name)", index + 1),
                        Err(_) => format!("Team {} (invalid name)", index + 1),
                    };
                    (index as i32, label)
                })
                .collect::<Vec<_>>();
            for slot in 0..6 {
                let current = choices
                    .iter()
                    .find(|(index, _)| *index == self.team_choices[slot])
                    .map(|(_, label)| label.as_str())
                    .unwrap_or("No team");
                ui.horizontal(|ui| {
                    let label = ui.label(format!("Team slot {}", slot + 1));
                    let response = ui::ComboBox::from_id_salt(("setup-team", slot))
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.team_choices[slot], -1, "No team");
                            for (index, label) in &choices {
                                ui.selectable_value(&mut self.team_choices[slot], *index, label);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    scroll_focused(&response);
                });
            }
            let apply =
                ui.add_enabled(!self.worker.busy(), ui::Button::new("Apply selected teams"));
            scroll_focused(&apply);
            if apply.clicked() {
                self.data_message = match self.shell.select_imported_teams(self.team_choices) {
                    Ok(()) => format!(
                        "Selected {} teams in slot order.",
                        self.shell.app().draft().teams.len()
                    ),
                    Err(error) => error,
                };
            }
        }
        let label = ui.label("Option scheme filename");
        let response = ui
            .add_enabled(
                !self.worker.busy(),
                ui::TextEdit::singleline(&mut self.options_path).char_limit(MAX_PATH_CHARS),
            )
            .labelled_by(label.id);
        scroll_focused(&response);
        let import = ui
            .push_id("setup-import-options", |ui| {
                ui.add_enabled(
                    self.source.is_some() && !self.worker.busy(),
                    ui::Button::new("Import option scheme"),
                )
            })
            .inner;
        if import.gained_focus() {
            import.scroll_to_me(Some(ui::Align::Center));
        }
        if import.clicked()
            && let Some(source) = self.source.as_ref()
        {
            import.request_focus();
            self.setup_worker_focus = Some(import.id);
            self.data_message = match self
                .worker
                .options(Arc::clone(source), self.options_path.clone())
            {
                Ok(()) => "Importing option scheme…".to_owned(),
                Err(error) => error,
            };
        }
        ui.label(&self.options_summary);
        if let Some(retained) = self.shell.option_projection() {
            let rules = retained.projection();
            ui.label(format!(
                "Round time: {} seconds · Turn time: {} seconds · Wind strength: {}",
                rules.round_seconds(),
                rules.turn_seconds(),
                rules.wind_strength()
            ));
            ui.label(format!(
                "Default shots: {} · Water rise: {} pixels · Initial hazards: {:?}",
                rules.default_shot_budget(),
                rules.water_rise_pixels(),
                rules.initial_hazards()
            ));
            if let Ok(Some(plan)) = self.shell.setup_effects(false) {
                ui.label(format!(
                    "Starting health: {}",
                    plan.effects.health_words()[0][0]
                ));
            }
        }
        let label = ui.label("Weapon scheme filename");
        let response = ui
            .add_enabled(
                !self.worker.busy(),
                ui::TextEdit::singleline(&mut self.weapon_path).char_limit(MAX_PATH_CHARS),
            )
            .labelled_by(label.id);
        scroll_focused(&response);
        let dirty = self
            .weapon_editor
            .as_ref()
            .is_some_and(|editor| editor.dirty());
        let import = ui
            .push_id("setup-import-weapons", |ui| {
                ui.add_enabled(
                    self.source.is_some() && !self.worker.busy() && !dirty,
                    ui::Button::new("Import weapon scheme for setup"),
                )
            })
            .inner;
        if import.gained_focus() {
            import.scroll_to_me(Some(ui::Align::Center));
        }
        if import.clicked()
            && let Some(source) = self.source.as_ref()
        {
            import.request_focus();
            self.setup_worker_focus = Some(import.id);
            self.data_message = match self
                .worker
                .weapons(Arc::clone(source), self.weapon_path.clone())
            {
                Ok(()) => "Importing weapon scheme…".to_owned(),
                Err(error) => error,
            };
        }
        if let Some(weapons) = self.shell.imported_weapons() {
            ui.label(&self.weapon_summary);
            let label = ui.label("Weapon choice");
            let response = ui::ComboBox::from_id_salt("setup-weapon-choice")
                .selected_text(
                    w2_formats::game_weapon_dispatch::GameWeaponId::from_wep_row(
                        WeaponRowId::new(self.weapon_row).expect("bounded row"),
                    )
                    .metadata()
                    .long_label
                    .unwrap_or("Unidentified weapon"),
                )
                .show_ui(ui, |ui| {
                    for row in WeaponRowId::iter() {
                        let id = w2_formats::game_weapon_dispatch::GameWeaponId::from_wep_row(row);
                        ui.selectable_value(
                            &mut self.weapon_row,
                            row.index(),
                            id.metadata().long_label.unwrap_or("Unidentified weapon"),
                        );
                    }
                })
                .response
                .labelled_by(label.id);
            scroll_focused(&response);
            let row = WeaponRowId::new(self.weapon_row).expect("bounded row");
            let stock = weapons
                .as_borrowed()
                .row(row)
                .word_at(0)
                .expect("stock word");
            ui.label(format!(
                "Initial stock: {}",
                if stock == 10 {
                    "Unlimited".to_owned()
                } else {
                    (stock as u8).to_string()
                }
            ));
            if let Some(configuration) = self.shell.weapon_configuration() {
                match configuration.settings() {
                    Ok(settings) => {
                        let id = w2_formats::game_weapon_dispatch::GameWeaponId::from_wep_row(row)
                            .value() as u8;
                        use w2_formats::game_weapon_settings::WeaponSettingTarget;
                        ui.label(format!(
                            "Weapon delay: {} · Crate weight: {}",
                            settings
                                .value(WeaponSettingTarget::Delay { selector: id })
                                .expect("mapped control"),
                            settings
                                .value(WeaponSettingTarget::CrateWeight { selector: id })
                                .expect("mapped control")
                        ));
                    }
                    Err(error) => {
                        ui.label(error.to_string());
                    }
                }
            }
        }
        ui::CollapsingHeader::new("Legacy files").show(ui, |ui| self.legacy_files(ui));
    }

    pub(super) fn legacy_files(&mut self, ui: &mut ui::Ui) {
        ui.label("Session filename");
        ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.legacy_session_path).char_limit(MAX_PATH_CHARS),
        );
        if ui
            .add_enabled(
                self.source.is_some() && !self.worker.busy(),
                ui::Button::new("Inspect session file"),
            )
            .clicked()
            && let Some(source) = self.source.as_ref()
        {
            self.data_message = match self.worker.legacy(
                Arc::clone(source),
                self.legacy_session_path.clone(),
                LegacyFileKind::Session,
            ) {
                Ok(()) => "Inspecting session file…".to_owned(),
                Err(error) => error,
            };
        }
        ui.label("Result filename");
        ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.legacy_stats_path).char_limit(MAX_PATH_CHARS),
        );
        if ui
            .add_enabled(
                self.source.is_some() && !self.worker.busy(),
                ui::Button::new("Inspect result file"),
            )
            .clicked()
            && let Some(source) = self.source.as_ref()
        {
            self.data_message = match self.worker.legacy(
                Arc::clone(source),
                self.legacy_stats_path.clone(),
                LegacyFileKind::Statistics,
            ) {
                Ok(()) => "Inspecting result file…".to_owned(),
                Err(error) => error,
            };
        }
        ui.label("Server directory filename");
        ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.legacy_internet_path).char_limit(MAX_PATH_CHARS),
        );
        if ui
            .add_enabled(
                self.source.is_some() && !self.worker.busy(),
                ui::Button::new("Inspect server directory"),
            )
            .clicked()
            && let Some(source) = self.source.as_ref()
        {
            self.data_message = match self.worker.legacy(
                Arc::clone(source),
                self.legacy_internet_path.clone(),
                LegacyFileKind::InternetDirectory,
            ) {
                Ok(()) => "Inspecting server directory…".to_owned(),
                Err(error) => error,
            };
        }
        if self.worker.busy() && ui.button("Cancel legacy inspection").clicked() {
            self.worker.cancel();
        }
        ui.label(&self.legacy_summary);
        if let Some(inspection) = self.legacy_inspection.as_ref()
            && matches!(
                inspection.metadata(),
                LegacyMetadata::InternetDirectory { .. }
            )
            && let Ok(directory) =
                w2_formats::internet_directory::InternetDirectory::parse(inspection.raw_bytes())
        {
            for (index, record) in directory.records().take(12).enumerate() {
                match (record.label_bytes(), record.host_bytes()) {
                    (Ok(label), Ok(host)) => {
                        ui.label(format!(
                            "Server {}: {} · {}",
                            index + 1,
                            crate::team_library::display_narrow(label),
                            crate::team_library::display_narrow(host)
                        ));
                    }
                    _ => {
                        ui.label(format!(
                            "Server {}: retained entry has an unterminated name",
                            index + 1
                        ));
                    }
                }
            }
            if directory.len() > 12 {
                ui.label("Showing the first twelve stored entries.");
            }
        }
        if let Some(inspection) = self.legacy_inspection.as_ref()
            && let LegacyMetadata::Session {
                teams: Ok(teams), ..
            } = inspection.metadata()
        {
            for team in teams {
                ui.label(format!(
                    "Team {}: {} · CPU value {} · speech bank {}",
                    team.slot + 1,
                    crate::team_library::display_narrow(&team.name),
                    team.cpu_raw,
                    crate::team_library::display_narrow(&team.speech_bank)
                ));
                for name in team.worm_names.iter().filter(|name| !name.is_empty()) {
                    ui.label(format!(
                        "Worm: {}",
                        crate::team_library::display_narrow(name)
                    ));
                }
            }
        }
    }
}
