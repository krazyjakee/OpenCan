//! Dialog288's five-picture chooser, borrowing the existing retained previews.

use super::*;

pub(super) struct CodeDialog {
    draft: String,
    profile: TerrainCodeProfile,
    focus: bool,
    error: String,
}

impl DesktopShell {
    pub(super) fn original_terrain_browser(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        self.ensure_terrain_family_center_texture(ui.ctx());
        if self.terrain_panel.start_browser.is_none()
            && !self.worker.busy()
            && !self.terrain_panel.frontend.browser_requested
        {
            self.terrain_panel.frontend.browser_requested = true;
            self.load_initial_terrain_choices();
        }
        let layout = Layout::new(&self.menu_panel, 288, origin + ui::vec2(3.0, 25.0));
        layout.apply_font(ui);
        self.original_terrain_saved_choices(ui, &layout);
        let Some(browser) = &self.terrain_panel.start_browser else {
            controls::label(
                ui,
                rect(origin, 30.0, 77.0, 570.0, 35.0),
                "Load the five original starting landscapes to choose a preview.",
            );
            if controls::button(
                ui,
                rect(origin, 191.0, 160.0, 254.0, 29.0),
                "load-original-choices",
                "Load original landscapes",
                !self.worker.busy() && self.source.is_some(),
                false,
            )
            .clicked()
            {
                self.original_load_terrain_choices();
            }
            return;
        };
        let same_root = browser.root == self.selected_root;
        let mut chosen = None;
        //442d44 record order and288's actual control positions: center, upper
        //left, lower right, lower left, upper right. No sorted-order guess.
        for (index, units) in chooser_layout::CARDS {
            let control = chooser_layout::card_control(index);
            let area = layout.control(control, units);
            let image_area = chooser_layout::content(area);
            controls::bevel(ui.painter(), area, true, Some(controls::GRAY));
            let label = format!("Choose original terrain {}", index + 1);
            let choice = &browser.cards[index];
            let name = choice
                .raw_label
                .iter()
                .all(|byte| (0x20..=0x7e).contains(byte))
                .then(|| std::str::from_utf8(&choice.raw_label).ok())
                .flatten()
                .filter(|name| !name.is_empty());
            let name = name.unwrap_or(if choice.raw_label.is_empty() {
                "No original landscape name was supplied."
            } else {
                "Original landscape name is unavailable in this display encoding."
            });
            let collection_origin = if browser.choices.is_some() {
                "Original starting landscape."
            } else {
                "Saved landscape choice."
            };
            let mut description = format!(
                "{collection_origin} {name} Shape code {}. Roughness {}/{}. Theme: {}. Water: {}. Prepare a complete landscape for the preview; Setup changes only after Use landscape.",
                choice.settings.code(),
                choice.settings.roughness[0],
                choice.settings.roughness[1],
                choice.settings.theme,
                choice.settings.water
            );
            // Initial, regenerated and custom-centre thumbnails share the
            // checked flat chooser-colour owner. A textured complete-landscape
            // preview is a different page, never an implicit chooser fallback.
            let texture = browser.original_texture(index);
            if texture.is_none() {
                description
                    .push_str(" Thumbnail unavailable; the checked landscape choice is retained.");
            }
            if !same_root {
                description.push_str(
                    " These choices belong to another data folder. Reload landscapes first.",
                );
            } else if self.worker.busy() {
                description.push_str(" Another terrain or data operation is finishing.");
            }
            let response = controls::at(ui, area, ("original-terrain-choice", index), |ui| {
                if self.worker.busy() || !same_root {
                    ui.disable();
                }
                let response = ui.interact(area, ui.id().with("choice"), ui::Sense::click());
                response.widget_info(|| {
                    ui::WidgetInfo::labeled(ui::WidgetType::Button, ui.is_enabled(), &label)
                });
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_description(description.as_str());
                    // The retained current landscape is always controller0.
                    // Hover and focus do not choose or create another selection.
                    node.set_selected(index == 0);
                });
                if let Some(texture) = texture {
                    ui.painter().image(
                        texture.id(),
                        image_area,
                        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                        ui::Color32::WHITE,
                    );
                } else {
                    ui.painter().text(
                        area.center(),
                        ui::Align2::CENTER_CENTER,
                        format!("Landscape {}", index + 1),
                        controls::font_roles::current(ui),
                        ui::Color32::WHITE,
                    );
                }
                controls::picture_focus(ui, &response);
                response
                    .on_hover_text(&description)
                    .on_disabled_hover_text(&description)
            });
            layout.track(control, &response);
            if response.clicked() {
                chosen = Some(index);
            }
        }
        let code = controls::button(
            ui,
            layout.control(1030, [328, 97, 82, 14]),
            "original-terrain-enter-code",
            &terrain_caption(&self.menu_panel, 720, "Terrain code..."),
            !self.worker.busy() && same_root,
            self.terrain_panel.frontend.restore_code,
        );
        layout.track(1030, &code);
        code.widget_info(|| {
            ui::WidgetInfo::labeled(
                ui::WidgetType::Button,
                code.enabled(),
                "Enter landscape code",
            )
        });
        self.terrain_panel.frontend.restore_code = false;
        if code.clicked() {
            let draft = if self.terrain_panel.code_profile == TerrainCodeProfile::Numeric {
                self.terrain_panel.settings.canonical_code()
            } else {
                self.terrain_panel.code.clone()
            };
            let profile = if self.terrain_panel.code_profile == TerrainCodeProfile::Windows1252 {
                TerrainCodeProfile::Windows1252
            } else {
                TerrainCodeProfile::OriginalText
            };
            self.terrain_panel.frontend.code_dialog = Some(CodeDialog {
                draft,
                profile,
                focus: true,
                error: String::new(),
            });
            self.request_frontend_waveform(25);
        }
        let invert = controls::button(
            ui,
            layout.control(1057, [13, 80, 62, 14]),
            "original-terrain-invert",
            &terrain_caption(&self.menu_panel, 739, "Invert terrain"),
            !self.worker.busy() && self.terrain_panel.editor.document().is_some(),
            false,
        );
        layout.track(1057, &invert);
        controls::resource_hint(ui, &invert, self.menu_panel.original_string(615));
        if invert.clicked() {
            self.invert_terrain_drawing();
            self.request_frontend_waveform(25);
        }
        controls::label(
            ui,
            layout.control(1000, [13, 117, 294, 8]),
            "Choose a landscape to prepare it for the preview.",
        );
        let themes = self.terrain_theme_choices(false);
        let waters = self.terrain_resource_choices("Water.dir");
        let mut resources_changed = false;
        for (slot, label, y, choices) in [(0, "Terrain theme", 9, themes), (1, "Water", 37, waters)]
        {
            let caption =
                terrain_caption(&self.menu_panel, if slot == 0 { 727 } else { 728 }, label);
            let control = if slot == 0 { 1019 } else { 1020 };
            controls::label(
                ui,
                layout.control(if slot == 0 { 1028 } else { 1027 }, [328, y, 63, 8]),
                &caption,
            );
            let area = layout.closed_control(
                control,
                [
                    328,
                    if slot == 0 { 19 } else { 46 },
                    82,
                    if slot == 0 { 82 } else { 68 },
                ],
                14,
            );
            layout.capture(ui, control, |ui| {
                controls::at(ui, area, ("terrain-family-resource", slot), |ui| {
                    ui.spacing_mut().interact_size.y = area.height();
                    ui.spacing_mut().button_padding.y = 0.0;
                    let value = if slot == 0 {
                        &mut self.terrain_panel.settings.theme
                    } else {
                        &mut self.terrain_panel.settings.water
                    };
                    let selected = Path::new(value)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    let response = ui
                        .add_enabled_ui(!self.worker.busy() && same_root, |ui| {
                            ui::ComboBox::from_id_salt(("terrain-family-choice", slot))
                                .selected_text(selected)
                                .width(area.width())
                                .show_ui(ui, |ui| {
                                    for choice in choices {
                                        resources_changed |= themes::resource_choice(
                                            ui,
                                            value,
                                            choice,
                                            &self.menu_panel.terrain_colours,
                                        );
                                    }
                                })
                                .response
                        })
                        .inner;
                    response
                        .widget_info(|| controls::choice_info(label, response.enabled(), value));
                    controls::resource_hint(
                        ui,
                        &response,
                        self.menu_panel
                            .original_string(if slot == 0 { 604 } else { 605 }),
                    );
                    controls::focus(ui, &response);
                })
            });
        }
        if resources_changed && let Err(error) = self.apply_terrain_family_resource_controls() {
            self.terrain_panel.message = error;
        }
        let previous_type = self
            .terrain_panel
            .start_browser
            .as_ref()
            .map_or(1, |browser| browser.cards[0].preference);
        let mut preferred_type = previous_type;
        controls::label(
            ui,
            layout.control(1029, [328, 64, 63, 8]),
            terrain_caption(&self.menu_panel, 729, "Landscape type"),
        );
        let type_area = layout.closed_control(1021, [328, 73, 82, 49], 14);
        layout.capture(ui, 1021, |ui| {
            controls::at(ui, type_area, "terrain-family-type", |ui| {
                ui.spacing_mut().interact_size.y = type_area.height();
                ui.spacing_mut().button_padding.y = 0.0;
                let response = ui
                    .add_enabled_ui(!self.worker.busy() && same_root, |ui| {
                        ui::ComboBox::from_id_salt("terrain-family-type-choice")
                            .selected_text(terrain_type_label(preferred_type))
                            .width(type_area.width())
                            .show_ui(ui, |ui| {
                                for (value, label) in [
                                    (0, "Random type"),
                                    (1, "Open terrain"),
                                    (2, "Cavern terrain"),
                                ] {
                                    ui.selectable_value(&mut preferred_type, value, label);
                                }
                            })
                            .response
                    })
                    .inner;
                response.widget_info(|| {
                    controls::choice_info(
                        "Landscape type",
                        response.enabled(),
                        terrain_type_label(preferred_type),
                    )
                });
                controls::focus(ui, &response);
            })
        });
        if preferred_type != previous_type
            && let Err(error) = self.change_terrain_family_type(preferred_type, ui.ctx())
        {
            self.terrain_panel.message = error;
        }
        if !same_root {
            controls::label(
                ui,
                rect(origin, 27.0, 318.0, 442.0, 27.0),
                "These choices belong to another data folder. Reload them first.",
            );
        }
        let mut action = 0;
        for (index, label, y) in [
            (1, "Refresh variations", 116),
            (2, "Preview", 154),
            (3, "Edit drawing", 135),
            (4, "Reload landscapes", 205),
        ] {
            let caption = match index {
                1 => terrain_caption(&self.menu_panel, 721, "Generate"),
                2 => terrain_caption(&self.menu_panel, 723, label),
                3 => terrain_caption(&self.menu_panel, 722, label),
                _ => label.to_owned(),
            };
            // Reload is a portable extension below the original dialog.
            let control = match index {
                1 => Some(1031),
                2 => Some(1034),
                3 => Some(1032),
                _ => None,
            };
            let area = control.map_or_else(
                || chooser_layout::outer(origin, [328, y, 82, 14]),
                |id| layout.control(id, [328, y, 82, 14]),
            );
            let response = controls::button(
                ui,
                area,
                ("original-terrain-browser-action", index),
                &caption,
                !self.worker.busy(),
                false,
            );
            if let Some(control) = control {
                layout.track(control, &response);
            }
            if index == 1 {
                response.widget_info(|| {
                    ui::WidgetInfo::labeled(
                        ui::WidgetType::Button,
                        response.enabled(),
                        "Refresh variations",
                    )
                });
            }
            if let Some(hint) = match index {
                2 => Some(610),
                3 => Some(609),
                _ => None,
            } {
                controls::resource_hint(ui, &response, self.menu_panel.original_string(hint));
            }
            if response.clicked() {
                action = index;
            }
        }
        layout.finish(ui);
        if let Some(index) = chosen {
            self.choose_terrain_family_card(index);
        }
        match action {
            1 => {
                let factors = (|| {
                    Ok::<_, String>([
                        Self::terrain_frontend_factor()?,
                        Self::terrain_frontend_factor()?,
                        Self::terrain_frontend_factor()?,
                        Self::terrain_frontend_factor()?,
                    ])
                })();
                if let Err(error) =
                    factors.and_then(|factors| self.refresh_terrain_variations(factors, ui.ctx()))
                {
                    self.terrain_panel.message = error;
                }
            }
            2 => {
                self.terrain_panel.frontend.browser = false;
                self.terrain_panel.frontend.drawing = false;
            }
            3 => {
                self.terrain_panel.frontend.browser = false;
                self.terrain_panel.frontend.drawing = true;
            }
            4 => self.original_load_terrain_choices(),
            _ => {}
        }
    }

    pub(in crate::desktop::terrain_editor) fn original_load_terrain_choices(&mut self) {
        // Browsing original choices uses the existing import service without
        // replacing unfinished user-file inputs in the Files and tools dialog.
        let path = std::mem::replace(
            &mut self.terrain_panel.import_path,
            "Levels/start.dat".to_owned(),
        );
        let root = std::mem::take(&mut self.terrain_panel.user_root);
        let kind = self.terrain_panel.import_kind;
        self.terrain_panel.import_kind = TerrainImportKind::StartLibrary;
        self.import_terrain_document();
        self.terrain_panel.import_path = path;
        self.terrain_panel.user_root = root;
        self.terrain_panel.import_kind = kind;
    }
}

fn terrain_type_label(preference: u8) -> &'static str {
    match preference {
        0 => "Random type",
        2 => "Cavern terrain",
        _ => "Open terrain",
    }
}

impl DesktopShell {
    pub(super) fn cancel_original_terrain_code(&mut self) {
        self.terrain_panel.frontend.code_dialog = None;
        self.terrain_panel.frontend.restore_code = true;
        self.request_frontend_waveform(21);
    }

    //444a77 only applies the draft after dialog140 returns OK. Use the same
    //checked text-code and generation owners as the normal additional tools.
    fn accept_original_terrain_code(&mut self) {
        let Some(dialog) = self.terrain_panel.frontend.code_dialog.as_ref() else {
            return;
        };
        let result = if dialog.draft.is_empty() {
            Ok(())
        } else {
            match dialog.profile {
                TerrainCodeProfile::Windows1252 => {
                    TerrainCodeProvenance::parse_windows1252(&dialog.draft)
                }
                _ => TerrainCodeProvenance::parse_text(&dialog.draft),
            }
            .map(|_| ())
        };
        if let Err(error) = result {
            let dialog = self.terrain_panel.frontend.code_dialog.as_mut().unwrap();
            dialog.error = error;
            dialog.focus = true;
            return;
        }
        let dialog = self.terrain_panel.frontend.code_dialog.take().unwrap();
        self.terrain_panel.code = dialog.draft;
        self.terrain_panel.code_profile = dialog.profile;
        self.terrain_panel.frontend.restore_code = true;
        //The generation owns its worker before optional playback can borrow it.
        self.start_terrain_generation(Some(Mode::Generate), AfterGeneration::Preview);
        self.request_frontend_waveform(0);
    }

    pub(super) fn original_terrain_code_dialog(&mut self, ctx: &ui::Context) {
        if self.terrain_panel.frontend.code_dialog.is_none() {
            return;
        }
        let title = terrain_caption(&self.menu_panel, 704, "Landscape code");
        let prompt = terrain_caption(&self.menu_panel, 745, "Enter a landscape code");
        let ok = terrain_caption(&self.menu_panel, 743, "OK");
        let cancel = terrain_caption(&self.menu_panel, 744, "Cancel");
        let available = !self.worker.busy() && self.terrain_panel.pending.is_none();
        let default = terrain_default(&self.menu_panel, 140, 1);
        let can_cancel = terrain_cancel(&self.menu_panel, 140) == Some(2);
        let response = ui::Modal::new(ui::Id::new("original-terrain-code140")).show(ctx, |ui| {
            let declaration = Layout::new(&self.menu_panel, 140, ui::Pos2::ZERO);
            declaration.apply_font(ui);
            ui.label(title);
            let (body, _) = ui.allocate_exact_size(declaration.size([186, 55]), ui::Sense::hover());
            let layout = Layout::new(&self.menu_panel, 140, body.min);
            controls::label(ui, layout.control(1015, [7, 7, 172, 8]), &prompt);
            let mut enter = None;
            layout.at(ui, 1056, [7, 17, 172, 12], |ui| {
                let state = self.terrain_panel.frontend.code_dialog.as_mut().unwrap();
                let before = state.draft.clone();
                let edit = ui.add(
                    ui::TextEdit::singleline(&mut state.draft)
                        .id_salt("terrain-code-draft")
                        .char_limit(32)
                        .desired_width(ui.available_width()),
                );
                edit.widget_info(|| {
                    controls::text_info(
                        "Landscape code draft",
                        edit.enabled(),
                        &before,
                        &state.draft,
                    )
                });
                controls::resource_hint(ui, &edit, self.menu_panel.original_string(629));
                if state.focus {
                    edit.request_focus();
                    ui::TextEdit::select_all(ctx, edit.id);
                    state.focus = false;
                } else if edit.has_focus()
                    && ui.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Enter))
                {
                    enter = default;
                }
                controls::focus(ui, &edit);
            });
            let accept = controls::button(
                ui,
                layout.control(1, [7, 34, 66, 14]),
                "terrain-code-ok",
                &ok,
                available,
                false,
            );
            controls::resource_hint(ui, &accept, self.menu_panel.original_string(627));
            let reject = controls::button(
                ui,
                layout.control(2, [113, 34, 66, 14]),
                "terrain-code-cancel",
                &cancel,
                can_cancel,
                false,
            );
            controls::resource_hint(ui, &reject, self.menu_panel.original_string(628));
            layout.track(1, &accept);
            layout.track(2, &reject);
            layout.finish(ui);
            controls::status(
                ui,
                &self
                    .terrain_panel
                    .frontend
                    .code_dialog
                    .as_ref()
                    .unwrap()
                    .error,
            );
            (
                accept.clicked() || (available && enter == Some(1)),
                can_cancel && (reject.clicked() || enter == Some(2)),
            )
        });
        if response.inner.0 {
            self.accept_original_terrain_code();
        } else if can_cancel && (response.inner.1 || response.should_close()) {
            self.cancel_original_terrain_code();
        }
    }
}
