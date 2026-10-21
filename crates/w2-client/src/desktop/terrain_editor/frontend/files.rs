//! Original file-dialog presentation using the retained terrain import owner.
use super::*;
use crate::desktop::frontend_ui::controls::portable_button as file_button;

impl DesktopShell {
    pub(super) fn original_terrain_files(&mut self, ui: &mut ui::Ui) -> bool {
        let ctx = ui.ctx().clone();
        ui.set_width(480.0);
        ui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 120.0).max(100.0)).show(ui, |ui| {
            let busy = self.worker.busy();
            ui.label("Open landscape or drawing");
            let candidates: Vec<_> = self.source.as_ref().map(|source| source.files().filter(|file| {
                let path = file.path.to_ascii_lowercase();
                path.ends_with(".lnd") || matches!(path.as_str(), "data/land.dat" | "levels/start.dat" | "levels/preview.dat" | "levels/grafitti.dat")
            }).take(128).map(|file| file.path.clone()).collect()).unwrap_or_default();
            let chosen = ui::ScrollArea::vertical().id_salt("original-terrain-file-list").max_height(100.0).show(ui, |ui| {
                controls::portable_list(ui, "Terrain files", &candidates, Some(&self.terrain_panel.import_path), !busy)
            }).inner;
            if candidates.is_empty() {
                ui.label(if self.source.is_some() {
                    "No landscapes were found in the selected data folder. Enter a filename and optional user folder below."
                } else {
                    "No original data folder is selected. Enter a user filename and folder below, or choose original data in Settings."
                });
            }
            if let Some(index) = chosen {
                let path = candidates[index].clone();
                self.terrain_panel.import_kind = match path.to_ascii_lowercase().as_str() {
                    "levels/start.dat" => TerrainImportKind::StartLibrary,
                    "levels/preview.dat" | "levels/grafitti.dat" => TerrainImportKind::MonoImg,
                    _ => TerrainImportKind::Landscape,
                };
                self.terrain_panel.import_path = path;
                self.terrain_panel.user_root.clear();
            }
            controls::text_field(ui, "Import filename (relative to the selected folder)", "original-terrain-import-path", &mut self.terrain_panel.import_path, MAX_PATH_CHARS, 460.0, !busy);
            controls::text_field(ui, "Optional user import folder (outside original data)", "original-terrain-import-root", &mut self.terrain_panel.user_root, MAX_PATH_CHARS, 460.0, !busy);
            ui.label("Import format");
            ui.add_enabled_ui(!busy, |ui| {
                let response = ui::ComboBox::from_id_salt("original-terrain-import-format")
                    .selected_text(format_name(self.terrain_panel.import_kind)).show_ui(ui, |ui| {
                        for kind in [TerrainImportKind::Landscape, TerrainImportKind::MonoImg, TerrainImportKind::MonoBmp, TerrainImportKind::StartLibrary] {
                            ui.selectable_value(&mut self.terrain_panel.import_kind, kind, format_name(kind));
                        }
                    }).response;
                response.widget_info(|| controls::choice_info("Import format", response.enabled(), format_name(self.terrain_panel.import_kind)));
                controls::focus(ui, &response);
            });
            if file_button(ui, "Load selected terrain or drawing", !busy).clicked() { self.import_terrain_document(); }
            if file_button(ui, "Browse the five original starting terrains", !busy && self.source.is_some()).clicked() {
                self.original_load_terrain_choices();
                // Completion populates the same five-picture chooser. Closing
                // this file dialog never turns a thumbnail into selected terrain.
                self.terrain_panel.frontend.browser = true;
                self.terrain_panel.frontend.browser_requested = true;
            }
            if self.terrain_panel.library_selection.is_some()
                && file_button(ui, "Choose retained Library terrain", !busy).clicked() {
                self.terrain_panel.editor.select(self.terrain_panel.library_selection.clone().unwrap());
                self.terrain_panel.sync_settings();
            }
            ui.separator();
            self.named_terrain_library(ui);
            ui.separator();
            ui.label("Quick terrain snapshot");
            ui.horizontal_wrapped(|ui| {
                if file_button(ui, "Save terrain", !busy && self.terrain_panel.editor.document().is_some()).clicked() {
                    self.terrain_action(AfterGeneration::Save, ui.ctx());
                }
                if file_button(ui, "Restore saved terrain", !busy).clicked() { self.load_saved_terrain(); }
                if file_button(ui, "New empty drawing", !busy).clicked() {
                    let image = MonoImage { width: WIDTH as u16, height: HEIGHT as u16, rows: vec![0; MASK_BYTES] };
                    let result = self.terrain_panel.settings().and_then(|settings| TerrainDocument::from_drawing(&image, settings)
                        .map(|document| document.with_generation_preference(self.terrain_panel.editor.document().and_then(|document| document.generation_preference()))));
                    match result {
                        Ok(document) => {
                            self.terrain_panel.editor.select(document);
                            self.terrain_panel.sync_settings();
                            self.terrain_panel.frontend.drawing = true;
                            self.terrain_panel.frontend.browser = false;
                        },
                        Err(error) => self.terrain_panel.message = error,
                    }
                }
                if file_button(ui, "Invert terrain", !busy && self.terrain_panel.editor.document().is_some()).clicked() {
                    self.invert_terrain_drawing();
                }
            });
            if let Some(store) = &self.walk_preferences { ui.label(store.directory().join(crate::terrain_editor::FILE_NAME).display().to_string()); }
            ui.add_enabled_ui(!busy, |ui| {
                ui::CollapsingHeader::new("Additional generation controls").show(ui, |ui| self.terrain_generation_controls(ui));
            });
            controls::status(ui, &self.terrain_panel.message);
            if busy && self.terrain_panel.pending.is_some()
                && !self.terrain_write_pending()
                && file_button(ui, "Cancel terrain operation", true).clicked() {
                self.worker.cancel();
                self.terrain_panel.pending = None;
                self.terrain_panel.editor.cancel_job();
                        self.terrain_panel.opening_controller = false;
                self.terrain_panel.message = "Terrain operation cancelled. Previous terrain retained.".to_owned();
            }
            let back = file_button(ui, "Return to landscape", true);
            controls::default_focus(ui, &back);
            back.clicked()
        }).inner
    }
}

fn format_name(kind: TerrainImportKind) -> &'static str {
    match kind {
        TerrainImportKind::Landscape => "Complete landscape (LND)",
        TerrainImportKind::MonoImg => "Monochrome drawing (IMG)",
        TerrainImportKind::MonoBmp => "Monochrome bitmap (BMP)",
        TerrainImportKind::StartLibrary => "Original five-terrain library (start.dat)",
    }
}

impl DesktopShell {
    /// 441530/444e1f/4451a0/445378: named terrain list with explicit mutation
    /// confirmation. The existing Apply route remains the Setup commit point.
    pub(in crate::desktop::terrain_editor) fn named_terrain_library(&mut self, ui: &mut ui::Ui) {
        if !self.terrain_panel.library.attempted
            && !self.worker.busy()
            && self.terrain_panel.pending.is_none()
        {
            self.read_named_terrains(None);
        }
        ui.label("Named terrain library");
        let enabled = !self.worker.busy() && self.terrain_panel.pending.is_none();
        let enabled = enabled
            && self.terrain_panel.library.confirmation.is_none()
            && self.terrain_panel.library.name_dialog.is_none();
        ui.add_enabled_ui(enabled, |ui| {
            if file_button(ui, "Refresh terrain library", enabled).clicked() {
                self.read_named_terrains(None);
            }
            let loaded = self.terrain_panel.library.loaded;
            ui.add_enabled_ui(loaded, |ui| {
                let names: Vec<_> = self
                    .terrain_panel
                    .library
                    .content
                    .entries
                    .iter()
                    .map(|(name, _)| name.clone())
                    .collect();
                ui::ScrollArea::vertical()
                    .id_salt("named-terrain-list")
                    .max_height(105.0)
                    .show(ui, |ui| {
                        let chosen = controls::portable_list(
                            ui,
                            "Saved named terrains",
                            &names,
                            self.terrain_panel.library.selected.as_deref(),
                            enabled,
                        );
                        if let Some(index) = chosen {
                            self.terrain_panel.library.selected = Some(names[index].clone());
                            self.terrain_panel.library.name = names[index].clone();
                        }
                    });
                ui.label(terrain_caption(
                    &self.menu_panel,
                    742,
                    "Terrain name (up to 32 letters, digits and spaces)",
                ));
                let before = self.terrain_panel.library.name.clone();
                let response = ui.add(
                    ui::TextEdit::singleline(&mut self.terrain_panel.library.name)
                        .id_salt("named-terrain-name")
                        .char_limit(32),
                );
                response.widget_info(|| {
                    controls::text_info(
                        "Terrain name",
                        response.enabled(),
                        &before,
                        &self.terrain_panel.library.name,
                    )
                });
                controls::resource_hint(ui, &response, self.menu_panel.original_string(626));
                controls::focus(ui, &response);
                ui.horizontal_wrapped(|ui| {
                    let save = file_button(
                        ui,
                        "Save named terrain",
                        self.terrain_panel.editor.document().is_some(),
                    );
                    if save.enabled() && self.terrain_panel.library.restore_save {
                        save.request_focus();
                        self.terrain_panel.library.restore_save = false;
                    }
                    if save.clicked() {
                        // 444e1f opens139 with25; its OK/Cancel have separate cues.
                        self.request_frontend_waveform(25);
                        self.terrain_action(AfterGeneration::SaveNamed, ui.ctx());
                    }
                    let selected = self.terrain_panel.library.selected.clone();
                    if file_button(ui, "Load named terrain", selected.is_some()).clicked() {
                        self.request_frontend_waveform(24);
                        self.read_named_terrains(selected.clone());
                    }
                    if file_button(ui, "Delete named terrain", selected.is_some()).clicked() {
                        self.request_named_terrain_delete();
                    }
                });
            });
        });
        self.named_terrain_dialogs(ui.ctx());
    }

    pub(super) fn named_terrain_dialogs(&mut self, ctx: &ui::Context) {
        self.named_terrain_name_dialog(ctx);
        self.named_terrain_attention(ctx);
        if self.terrain_panel.library.confirmation.is_some() {
            let response =
                ui::Modal::new(ui::Id::new("named-terrain-confirmation")).show(ctx, |ui| {
                    controls::classic_style(ui);
                    controls::modern_text_style(ui);
                    let (title_id, body_id, name, fallback_title, fallback_body) =
                        match self.terrain_panel.library.confirmation.as_ref().unwrap() {
                            library::Confirmation::Replace { name, .. } => (
                                2242,
                                506,
                                name.as_str(),
                                "Replace saved terrain",
                                format!("Replace saved terrain “{name}”?"),
                            ),
                            library::Confirmation::Delete(name) => (
                                211,
                                505,
                                name.as_str(),
                                "Delete saved terrain",
                                format!("Delete saved terrain “{name}”?"),
                            ),
                        };
                    let title = terrain_caption(&self.menu_panel, title_id, fallback_title);
                    let question = self
                        .menu_panel
                        .original_string(body_id)
                        .and_then(|format| named_terrain_question(format, name))
                        .unwrap_or(fallback_body);
                    ui.heading(title);
                    ui.label(question);
                    let mut answer = None;
                    ui.horizontal_wrapped(|ui| {
                        if file_button(
                            ui,
                            &terrain_caption(&self.menu_panel, 140, "Yes"),
                            !self.worker.busy(),
                        )
                        .clicked()
                        {
                            answer = Some(true);
                        }
                        let no =
                            file_button(ui, &terrain_caption(&self.menu_panel, 141, "No"), true);
                        controls::default_focus(ui, &no);
                        if no.clicked() {
                            answer = Some(false);
                        }
                    });
                    answer
                });
            if let Some(answer) = response.inner {
                self.confirm_named_terrain(answer);
            } else if response.should_close() {
                self.confirm_named_terrain(false);
            }
        }
    }

    /// Dialog139: retained CString draft,32-character edit and configured
    /// button events from4415df/441989. Original template coordinates stay fixed.
    fn named_terrain_name_dialog(&mut self, ctx: &ui::Context) {
        if self.terrain_panel.library.name_dialog.is_none() {
            return;
        }
        let title = terrain_caption(&self.menu_panel, 703, "Save named terrain as");
        let prompt = terrain_caption(&self.menu_panel, 742, "Enter a terrain name");
        let ok = terrain_caption(&self.menu_panel, 743, "OK");
        let cancel = terrain_caption(&self.menu_panel, 744, "Cancel");
        let can_save = !self.worker.busy()
            && self.terrain_panel.pending.is_none()
            && self.terrain_panel.editor.document().is_some();
        let default = terrain_default(&self.menu_panel, 139, 1);
        let can_cancel = terrain_cancel(&self.menu_panel, 139) == Some(2);
        let response = ui::Modal::new(ui::Id::new("original-terrain-name139")).show(ctx, |ui| {
            if self.terrain_panel.library.name_attention {
                ui.disable();
            }
            let declaration = Layout::new(&self.menu_panel, 139, ui::Pos2::ZERO);
            declaration.apply_font(ui);
            ui.label(&title);
            let (dialog, _) =
                ui.allocate_exact_size(declaration.size([186, 55]), ui::Sense::hover());
            let layout = Layout::new(&self.menu_panel, 139, dialog.min);
            controls::label(ui, layout.control(1015, [7, 7, 172, 8]), &prompt);
            let mut enter = None;
            layout.at(ui, 1014, [31, 17, 123, 12], |ui| {
                let name = self.terrain_panel.library.name_dialog.as_mut().unwrap();
                let before = name.clone();
                let edit = ui.add(
                    ui::TextEdit::singleline(name)
                        .id_salt("terrain-save-draft")
                        .char_limit(32)
                        .desired_width(ui.available_width()),
                );
                edit.widget_info(|| {
                    controls::text_info("Terrain save name", edit.enabled(), &before, name)
                });
                controls::resource_hint(ui, &edit, self.menu_panel.original_string(626));
                controls::focus(ui, &edit);
                controls::default_focus(ui, &edit);
                if edit.enabled()
                    && std::mem::take(&mut self.terrain_panel.library.restore_name_focus)
                {
                    edit.request_focus();
                }
                if edit.has_focus()
                    && ui.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Enter))
                {
                    enter = default;
                }
            });
            let yes = controls::button(
                ui,
                layout.control(1, [109, 34, 70, 14]),
                "terrain-name-ok",
                &ok,
                can_save,
                false,
            );
            controls::resource_hint(ui, &yes, self.menu_panel.original_string(627));
            let no = controls::button(
                ui,
                layout.control(2, [7, 34, 70, 14]),
                "terrain-name-cancel",
                &cancel,
                can_cancel,
                false,
            );
            controls::resource_hint(ui, &no, self.menu_panel.original_string(628));
            layout.track(1, &yes);
            layout.track(2, &no);
            layout.finish(ui);
            controls::status(ui, &self.terrain_panel.library.name_error);
            (
                yes.clicked() || (can_save && enter == Some(1)),
                can_cancel && (no.clicked() || enter == Some(2)),
            )
        });
        if response.inner.0 {
            self.accept_named_terrain_name();
        } else if can_cancel && (response.inner.1 || response.should_close()) {
            self.cancel_named_terrain_name();
        }
    }
}

impl DesktopShell {
    /// Dialog288's saved choice1022 and commands1023/1024 use the same guarded
    /// user library as Files. Selecting a name loads the real terrain, never Setup.
    pub(super) fn original_terrain_saved_choices(&mut self, ui: &mut ui::Ui, layout: &Layout) {
        if !self.terrain_panel.library.attempted
            && !self.worker.busy()
            && self.terrain_panel.pending.is_none()
        {
            self.read_named_terrains(None);
        }
        let enabled = !self.worker.busy()
            && self.terrain_panel.pending.is_none()
            && self.terrain_panel.library.loaded;
        let names: Vec<_> = self
            .terrain_panel
            .library
            .content
            .entries
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        controls::label(
            ui,
            layout.control(1025, [14, 182, 63, 8]),
            terrain_caption(&self.menu_panel, 726, "Current terrain:"),
        );
        let mut chosen = self.terrain_panel.library.selected.clone();
        let area = layout.closed_control(1022, [82, 179, 133, 66], 14);
        layout.capture(ui, 1022, |ui| {
            controls::at(ui, area, "original-saved-terrain1022", |ui| {
                ui.spacing_mut().interact_size.y = area.height();
                ui.spacing_mut().button_padding.y = 0.0;
                let response = ui
                    .add_enabled_ui(enabled && !names.is_empty(), |ui| {
                        ui::ComboBox::from_id_salt("original-saved-terrain-choice")
                            .selected_text(chosen.as_deref().unwrap_or(""))
                            .width(area.width())
                            .show_ui(ui, |ui| {
                                for name in &names {
                                    ui.selectable_value(&mut chosen, Some(name.clone()), name);
                                }
                            })
                            .response
                    })
                    .inner;
                response.widget_info(|| {
                    controls::choice_info(
                        "Current saved terrain",
                        response.enabled(),
                        chosen.as_deref().unwrap_or(""),
                    )
                });
                controls::focus(ui, &response);
            })
        });
        if chosen != self.terrain_panel.library.selected {
            self.terrain_panel.library.selected = chosen.clone();
            self.terrain_panel.library.name = chosen.clone().unwrap_or_default();
            self.read_named_terrains(chosen);
            self.request_frontend_waveform(24);
        }
        let save = controls::button(
            ui,
            layout.control(1023, [222, 178, 90, 14]),
            "original-terrain-save-as1023",
            &terrain_caption(&self.menu_panel, 724, "Save As..."),
            enabled && self.terrain_panel.editor.document().is_some(),
            self.terrain_panel.library.restore_save,
        );
        layout.track(1023, &save);
        if save.enabled() {
            self.terrain_panel.library.restore_save = false;
        }
        if save.clicked() {
            self.terrain_action(AfterGeneration::SaveNamed, ui.ctx());
            self.request_frontend_waveform(25);
        }
        let delete = controls::button(
            ui,
            layout.control(1024, [317, 178, 92, 14]),
            "original-terrain-delete1024",
            &terrain_caption(&self.menu_panel, 725, "Delete"),
            enabled && self.terrain_panel.library.selected.is_some(),
            false,
        );
        layout.track(1024, &delete);
        if delete.clicked() {
            self.request_named_terrain_delete();
        }
    }
}

/// One supplied CString-format argument: accept literal text,%% and at most
/// one%s. Other conversion domains are deliberately not guessed.
fn named_terrain_question(format: &str, name: &str) -> Option<String> {
    let mut result = String::new();
    let mut chars = format.chars();
    let mut substituted = false;
    while let Some(next) = chars.next() {
        if next != '%' {
            result.push(next);
            continue;
        }
        match chars.next()? {
            '%' => result.push('%'),
            's' if !substituted => {
                result.push_str(name);
                substituted = true;
            }
            _ => return None,
        }
    }
    Some(result)
}

impl DesktopShell {
    ///The proven4416f0 invalid-name recipient of the shared222 class.
    ///The parent139 and its draft stay installed under this modal.
    fn named_terrain_attention(&mut self, ctx: &ui::Context) {
        if !self.terrain_panel.library.name_attention {
            return;
        }
        if self.terrain_panel.library.name_dialog.is_none() {
            self.terrain_panel.library.name_attention = false;
            return;
        }
        let title = terrain_caption(&self.menu_panel, 3533, "Terrain name unavailable");
        let body = terrain_caption(
            &self.menu_panel,
            507,
            &self.terrain_panel.library.name_error,
        );
        let ok = terrain_caption(&self.menu_panel, 743, "OK");
        let backdrop = self.menu_panel.original_texture(290).cloned();
        let bold = self
            .menu_panel
            .original_template(222)
            .and_then(|t| t.font.clone())
            .map(|mut font| {
                font.weight = Some(700);
                font
            });
        let response =
            ui::Modal::new(ui::Id::new("original-terrain-name-attention222")).show(ctx, |ui| {
                let declaration = Layout::new(&self.menu_panel, 222, ui::Pos2::ZERO);
                ui.heading(&title);
                let (area, _) =
                    ui.allocate_exact_size(declaration.size([226, 86]), ui::Sense::hover());
                let layout = Layout::new(&self.menu_panel, 222, area.min);
                layout.apply_font(ui);
                let background = ui.painter().add(ui::Shape::Noop);
                let bounds = layout.control(1220, [6, 1, 213, 78]);
                let text = ui
                    .scope(|ui| {
                        let mut font = if let Some(declaration) = &bold {
                            controls::font_roles::template_font(ui, Some(declaration));
                            controls::font_roles::current(ui)
                        } else {
                            controls::font_roles::setup_heading_font_id()
                        };
                        font.size += 4.0;
                        ui.style_mut().override_font_id = Some(font);
                        ui.set_clip_rect(bounds.intersect(ui.clip_rect()));
                        ui.put(bounds, ui::Label::new(&body).wrap())
                    })
                    .inner;
                text.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &body));
                let accept = controls::button(
                    ui,
                    layout.control(1, [149, 65, 70, 14]),
                    "terrain-attention222-ok",
                    &ok,
                    true,
                    false,
                );
                layout.track(1, &accept);
                layout.finish(ui);
                controls::default_focus(ui, &accept);
                controls::focus(ui, &accept);
                if let Some(texture) = &backdrop {
                    let mut mesh = ui::Mesh::with_texture(texture.id());
                    mesh.add_rect_with_uv(
                        area,
                        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                        ui::Color32::WHITE,
                    );
                    ui.painter().set(background, ui::Shape::mesh(mesh));
                }
                accept.clicked()
            });
        if response.inner || response.should_close() {
            self.dismiss_named_terrain_attention();
        }
    }
}
