//! Modern/accessible terrain editor panel layout, maintenance and file browser.

use super::*;

impl DesktopShell {
    pub(in crate::desktop) fn terrain_editor(&mut self, ui: &mut ui::Ui) {
        ui.heading("Terrain browser and editor");
        self.maintain_terrain_editor(ui.ctx());
        self.terrain_editor_contents(ui);
    }

    pub(super) fn maintain_terrain_editor(&mut self, ctx: &ui::Context) {
        self.finish_terrain_error();
        if !self.worker.busy()
            && self.terrain_panel.pending.is_none()
            && let Some(id) = self.terrain_panel.pending_focus.take()
        {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        if !self.terrain_panel.storage_initialized && !self.worker.busy() {
            self.terrain_panel.storage_initialized = true;
            self.load_saved_terrain();
        } else if self.terrain_panel.opening_import
            && !self.worker.busy()
            && self.terrain_panel.pending.is_none()
        {
            self.terrain_panel.opening_import = false;
            if self.source.is_some() {
                if self.shell.view() == View::Editor(EditorKind::Terrain)
                    && self.terrain_panel.editor.document().is_none()
                    && self
                        .scene_landscape_path
                        .eq_ignore_ascii_case("Data/land.dat")
                {
                    self.terrain_panel.opening_controller = true;
                    self.load_initial_terrain_choices();
                } else {
                    self.import_terrain_document();
                }
            }
        }
        if !self.worker.busy()
            && self.terrain_panel.pending.is_none()
            && self.terrain_panel.start_browser.is_some()
            && self.terrain_panel.family_dirty
            && !self.terrain_panel.family_storage_blocked
            && self.walk_preferences.is_some()
        {
            self.save_terrain_family();
        }
    }

    fn terrain_editor_contents(&mut self, ui: &mut ui::Ui) {
        ui.label(&self.terrain_panel.message);
        self.named_terrain_library(ui);
        if self.worker.busy() {
            ui.label("Terrain operation in progress… Previous Setup terrain remains selected.");
            if self.terrain_panel.pending.is_some()
                && !self.terrain_write_pending()
                && terrain_button(ui, "Cancel terrain operation", true).clicked()
            {
                self.worker.cancel();
                self.terrain_panel.pending = None;
                self.terrain_panel.editor.cancel_job();
                self.terrain_panel.opening_controller = false;
                self.terrain_panel.message =
                    "Terrain operation cancelled. Previous terrain retained.".to_owned();
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let enabled = !self.worker.busy();
        ui.push_id("terrain-interactive-controls", |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                ui.push_id("terrain-browser", |ui| self.terrain_browser(ui));
                ui.push_id("terrain-generation-controls", |ui| {
                    self.terrain_generation_controls(ui)
                });
                ui.separator();
                ui.push_id("terrain-brush-toolbar", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        terrain_pick(
                            ui,
                            &mut self.terrain_panel.brush,
                            Brush::Paint,
                            "Paint solid terrain",
                        );
                        terrain_pick(
                            ui,
                            &mut self.terrain_panel.brush,
                            Brush::Erase,
                            "Erase terrain",
                        );
                        let label = ui.label("Brush radius (terrain pixels)");
                        terrain_scroll(
                            &ui.add(
                                ui::DragValue::new(&mut self.terrain_panel.radius).range(1..=80),
                            )
                            .labelled_by(label.id),
                        );
                        if terrain_button(
                            ui,
                            "Undo terrain change",
                            self.terrain_panel.editor.can_undo(),
                        )
                        .clicked()
                        {
                            self.terrain_panel.editor.undo();
                            self.terrain_panel.sync_settings();
                        }
                        if terrain_button(
                            ui,
                            "Redo terrain change",
                            self.terrain_panel.editor.can_redo(),
                        )
                        .clicked()
                        {
                            self.terrain_panel.editor.redo();
                            self.terrain_panel.sync_settings();
                        }
                        if terrain_button(
                            ui,
                            "Invert terrain",
                            !self.worker.busy() && self.terrain_panel.editor.document().is_some(),
                        )
                        .clicked()
                        {
                            self.invert_terrain_drawing();
                        }
                    });
                });
                ui.push_id("terrain-drawing", |ui| self.terrain_canvas(ui));
                ui.push_id("terrain-preview-actions", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if terrain_button(
                            ui,
                            "Update terrain preview",
                            self.terrain_panel.editor.document().is_some(),
                        )
                        .clicked()
                        {
                            self.start_terrain_generation(None, AfterGeneration::Preview);
                        }
                        if terrain_button(ui, "New empty drawing", true).clicked() {
                            let image = MonoImage {
                                width: WIDTH as u16,
                                height: HEIGHT as u16,
                                rows: vec![0; MASK_BYTES],
                            };
                            let result = self.terrain_panel.settings().and_then(|settings| {
                                TerrainDocument::from_drawing(&image, settings).map(|document| {
                                    document.with_generation_preference(
                                        self.terrain_panel
                                            .editor
                                            .document()
                                            .and_then(|document| document.generation_preference()),
                                    )
                                })
                            });
                            match result {
                                Ok(document) => {
                                    self.terrain_panel.editor.select(document);
                                    self.terrain_panel.sync_settings();
                                }
                                Err(error) => self.terrain_panel.message = error,
                            }
                        }
                    });
                });
                ui.separator();
                ui.push_id("terrain-primary-actions", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if terrain_button(ui, "Save terrain", true).clicked() {
                            self.terrain_action(AfterGeneration::Save, ui.ctx());
                        }
                        if terrain_button(ui, "Restore saved terrain", true).clicked() {
                            self.load_saved_terrain();
                        }
                        if self.shell.view() == View::Editor(EditorKind::Terrain) {
                            if terrain_button(
                                ui,
                                "Apply terrain to setup",
                                self.terrain_panel.editor.document().is_some(),
                            )
                            .clicked()
                            {
                                self.terrain_action(AfterGeneration::Apply, ui.ctx());
                            }
                        } else if terrain_button(
                            ui,
                            "Keep terrain and return to Library",
                            self.terrain_panel.editor.document().is_some(),
                        )
                        .clicked()
                        {
                            self.terrain_action(AfterGeneration::KeepLibrary, ui.ctx());
                        }
                        if terrain_button(ui, "Cancel terrain edits", true).clicked() {
                            self.back();
                        }
                    });
                });
            });
        });
        if enabled && self.worker.busy() {
            self.terrain_panel.pending_focus = ui.ctx().memory(|memory| memory.focused());
        }
        if let Some(document) = self.terrain_panel.editor.document() {
            ui.label(if document.needs_render() {
                "Drawing changed. Update preview, Apply or Save to texture these edits."
            } else {
                "Complete terrain ready for Setup."
            });
            ui.label(if self.terrain_panel.editor.unsaved() {
                "Terrain has not been saved to your user folder."
            } else {
                "Saved terrain unchanged."
            });
        }
        if let Some(texture) = &self.terrain_panel.color_texture {
            let current = self.terrain_panel.editor.document();
            let current_complete = current.is_some_and(|document| {
                !document.needs_render()
                    && self
                        .terrain_panel
                        .preview_landscape
                        .as_ref()
                        .is_some_and(|source| Arc::ptr_eq(source, document.landscape()))
            });
            let caption = match self.terrain_panel.preview_kind {
                TerrainPreviewKind::Complete if current_complete => {
                    "Complete terrain appearance".to_owned()
                }
                TerrainPreviewKind::Complete => {
                    "Previous complete appearance (the current terrain differs)".to_owned()
                }
                TerrainPreviewKind::Drawing
                    if self.terrain_panel.preview_revision
                        == self.terrain_panel.editor.revision() =>
                {
                    "Imported drawing preview (prepare complete terrain before Apply)".to_owned()
                }
                TerrainPreviewKind::Drawing => {
                    "Previous imported drawing preview (the drawing or controls changed)".to_owned()
                }
                TerrainPreviewKind::Shape { code, roughness } => format!(
                    "Shape preview from code {code}, roughness {}/{} (this preview does not select a complete landscape)",
                    roughness[0], roughness[1]
                ),
                TerrainPreviewKind::Thumbnail { code, roughness } => format!(
                    "Thumbnail preview from code {code}, roughness {}/{} (this preview does not select a complete landscape)",
                    roughness[0], roughness[1]
                ),
            };
            ui.label(caption);
            let width = ui.available_width().min(WIDTH as f32);
            ui.add(
                ui::Image::new(texture)
                    .fit_to_exact_size(ui::vec2(width, width * HEIGHT as f32 / WIDTH as f32)),
            );
        }
    }

    fn terrain_browser(&mut self, ui: &mut ui::Ui) {
        ui.heading("Browse and import");
        let candidates: Vec<String> = self
            .source
            .as_ref()
            .map(|source| {
                source
                    .files()
                    .filter(|file| {
                        let p = file.path.to_ascii_lowercase();
                        p.ends_with(".lnd")
                            || matches!(
                                p.as_str(),
                                "data/land.dat"
                                    | "levels/start.dat"
                                    | "levels/preview.dat"
                                    | "levels/grafitti.dat"
                            )
                    })
                    .take(128)
                    .map(|file| file.path.clone())
                    .collect()
            })
            .unwrap_or_default();
        ui.small("Browse up to 128 original entries, or enter another supported relative filename below.");
        let label = ui.label("Original terrain file");
        let mut selected = None;
        let browser = ui::ComboBox::from_id_salt("terrain-original-browser")
            .selected_text(&self.terrain_panel.import_path)
            .show_ui(ui, |ui| {
                for path in candidates {
                    if ui
                        .selectable_label(path == self.terrain_panel.import_path, &path)
                        .clicked()
                    {
                        selected = Some(path);
                    }
                }
            })
            .response
            .labelled_by(label.id);
        terrain_scroll(&browser);
        if let Some(path) = selected {
            self.terrain_panel.import_path = path;
            self.terrain_panel.user_root.clear();
            self.terrain_panel.import_kind =
                match self.terrain_panel.import_path.to_ascii_lowercase().as_str() {
                    "levels/start.dat" => TerrainImportKind::StartLibrary,
                    "levels/preview.dat" | "levels/grafitti.dat" => TerrainImportKind::MonoImg,
                    _ => TerrainImportKind::Landscape,
                };
        }
        terrain_field(
            ui,
            "Import filename (relative to the selected folder)",
            "terrain-import-file",
            &mut self.terrain_panel.import_path,
        );
        terrain_field(
            ui,
            "Optional user import folder (outside original data)",
            "terrain-import-root",
            &mut self.terrain_panel.user_root,
        );
        let label = ui.label("Import format");
        let format = ui::ComboBox::from_id_salt("terrain-import-kind")
            .selected_text(match self.terrain_panel.import_kind {
                TerrainImportKind::Landscape => "Complete landscape (LND)",
                TerrainImportKind::MonoImg => "Monochrome drawing (IMG)",
                TerrainImportKind::MonoBmp => "Monochrome bitmap (BMP)",
                TerrainImportKind::StartLibrary => "Original five-terrain library (start.dat)",
            })
            .show_ui(ui, |ui| {
                terrain_pick(
                    ui,
                    &mut self.terrain_panel.import_kind,
                    TerrainImportKind::Landscape,
                    "Complete landscape (LND)",
                );
                terrain_pick(
                    ui,
                    &mut self.terrain_panel.import_kind,
                    TerrainImportKind::MonoImg,
                    "Monochrome drawing (IMG)",
                );
                terrain_pick(
                    ui,
                    &mut self.terrain_panel.import_kind,
                    TerrainImportKind::MonoBmp,
                    "Monochrome bitmap (BMP)",
                );
                terrain_pick(
                    ui,
                    &mut self.terrain_panel.import_kind,
                    TerrainImportKind::StartLibrary,
                    "Original five-terrain library (start.dat)",
                );
            })
            .response
            .labelled_by(label.id);
        terrain_scroll(&format);
        if terrain_button(ui, "Load selected terrain or drawing", true).clicked() {
            self.import_terrain_document();
        }
        if terrain_button(
            ui,
            "Browse the five original starting terrains",
            self.source.is_some(),
        )
        .clicked()
        {
            self.terrain_panel.import_path = "Levels/start.dat".to_owned();
            self.terrain_panel.user_root.clear();
            self.terrain_panel.import_kind = TerrainImportKind::StartLibrary;
            self.import_terrain_document();
        }
        ui.small("Drawings use 1920×696 mono pixels. Conventional black/white BMPs can also enlarge by whole pixels to that size. Fractional scaling, reduction and other palettes are unsupported; invalid imports keep your current terrain.");
        if self.terrain_panel.library_selection.is_some()
            && terrain_button(ui, "Choose retained Library terrain", true).clicked()
        {
            self.terrain_panel
                .editor
                .select(self.terrain_panel.library_selection.clone().unwrap());
            self.terrain_panel.sync_settings();
        }
        self.terrain_start_browser(ui);
    }
}
