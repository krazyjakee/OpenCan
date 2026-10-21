//! Original143/145 landscape preview/drawing composition, using real terrain owners.

use super::*;
use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};
mod browser;
mod chooser_layout;
mod files;
mod viewport;

#[derive(Default)]
pub(super) struct OriginalTerrain {
    drawing: bool,
    pub(super) browser: bool,
    pub(super) browser_requested: bool,
    more: bool,
    restore_more: bool,
    pending_from_more: bool,
    preview: viewport::PreviewViewport,
    brush_diameter: Option<u16>,
    object_code: Option<String>,
    object_code_value: Option<u32>,
    code_dialog: Option<browser::CodeDialog>,
    restore_code: bool,
}

fn terrain_caption(
    panel: &crate::desktop::frontend_ui::MenuPanel,
    id: u16,
    fallback: &str,
) -> String {
    panel.original_string(id).unwrap_or(fallback).to_owned()
}

// Missing old-cache templates retain pinned keyboard actions. A supplied
// template with no declared action deliberately has no implicit fallback.
fn terrain_default(
    panel: &crate::desktop::frontend_ui::MenuPanel,
    dialog: u16,
    legacy: u32,
) -> Option<u32> {
    panel
        .original_template(dialog)
        .map_or(Some(legacy), |template| template.default_button())
}

fn terrain_cancel(panel: &crate::desktop::frontend_ui::MenuPanel, dialog: u16) -> Option<u32> {
    panel
        .original_template(dialog)
        .map_or(Some(2), |template| template.cancel_button())
}

fn rect(origin: ui::Pos2, x: f32, y: f32, w: f32, h: f32) -> ui::Rect {
    ui::Rect::from_min_size(origin + ui::vec2(x, y), ui::vec2(w, h))
}

impl DesktopShell {
    pub(in crate::desktop) fn original_terrain_escape(&mut self, ctx: &ui::Context) -> bool {
        if self.in_terrain_editor() && self.terrain_panel.library.name_attention {
            self.dismiss_named_terrain_attention();
            ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
            return true;
        }
        if self.in_terrain_editor() && self.terrain_panel.frontend.code_dialog.is_some() {
            if terrain_cancel(&self.menu_panel, 140) == Some(2) {
                self.cancel_original_terrain_code();
            }
            ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
            return true;
        }
        if self.in_terrain_editor() && self.terrain_panel.library.confirmation.is_some() {
            self.confirm_named_terrain(false);
            ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
            return true;
        }
        if self.in_terrain_editor() && self.terrain_panel.library.name_dialog.is_some() {
            if terrain_cancel(&self.menu_panel, 139) == Some(2) {
                self.cancel_named_terrain_name();
            }
            ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
            return true;
        }
        if self.in_terrain_editor() && self.terrain_panel.frontend.more {
            self.terrain_panel.frontend.more = false;
            self.terrain_panel.frontend.restore_more = true;
            self.terrain_panel.pending_focus = None;
            return true;
        }
        false
    }

    pub(in crate::desktop) fn original_terrain_editor(&mut self, ui: &mut ui::Ui) -> bool {
        if !self.in_terrain_editor() || self.menu_panel.original_texture(227).is_none() {
            return false;
        }
        if !self.terrain_panel.frontend.more
            && self.terrain_panel.frontend.pending_from_more
            && !self.worker.busy()
            && self.terrain_panel.pending_focus.is_some()
        {
            self.terrain_panel.pending_focus = None;
            self.terrain_panel.frontend.restore_more = true;
        }
        self.maintain_terrain_editor(ui.ctx());
        if !self.worker.busy() && self.terrain_panel.pending_focus.is_none() {
            self.terrain_panel.frontend.pending_from_more = false;
        }
        let was_busy = self.worker.busy();
        ui::CentralPanel::default()
            .frame(ui::Frame::NONE.fill(ui::Color32::BLACK))
            .show(ui, |ui| {
                let viewport = ui.available_size();
                let drawing =
                    self.terrain_panel.frontend.drawing && !self.terrain_panel.frontend.browser;
                let page_id = if self.terrain_panel.frontend.browser {
                    288
                } else if drawing {
                    145
                } else {
                    143
                };
                let page = Layout::new(&self.menu_panel, page_id, ui::Pos2::ZERO);
                let source_size = match page_id {
                    288 => [423, 202],
                    145 => [405, 237],
                    _ => [405, 215],
                };
                let page_size = page.size(source_size);
                let pinned_size = crate::desktop::frontend_ui::dialog_geometry::rect(
                    ui::Pos2::ZERO,
                    [0, 0, source_size[0], source_size[1]],
                )
                .size();
                let baseline = ui::vec2(636.0, if drawing { 550.0 } else { 431.0 })
                    + (page_size - pinned_size).max(ui::Vec2::ZERO);
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (space, _) =
                            ui.allocate_exact_size(viewport.max(baseline), ui::Sense::hover());
                        let origin = ui::pos2(
                            (space.center().x - baseline.x / 2.0).floor(),
                            (space.center().y - baseline.y / 2.0).floor(),
                        );
                        self.menu_panel.paint_background(ui.painter(), 227, origin);
                        controls::at(
                            ui,
                            ui::Rect::from_min_size(origin, baseline),
                            "original-terrain",
                            |ui| {
                                if self.terrain_panel.frontend.more
                                    || self.terrain_panel.frontend.code_dialog.is_some()
                                    || self.terrain_panel.library.name_dialog.is_some()
                                    || self.terrain_panel.library.confirmation.is_some()
                                {
                                    ui.disable();
                                }
                                if let Some(texture) = self.menu_panel.original_texture(227) {
                                    ui.painter().image(
                                        texture.id(),
                                        rect(origin, 0.0, -23.0, 638.0, 454.0),
                                        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                                        ui::Color32::WHITE,
                                    );
                                }
                                let page_id = if self.terrain_panel.frontend.browser {
                                    288
                                } else if self.terrain_panel.frontend.drawing {
                                    145
                                } else {
                                    143
                                };
                                let layout = Layout::new(
                                    &self.menu_panel,
                                    page_id,
                                    origin + ui::vec2(3.0, 25.0),
                                );
                                layout.apply_font(ui);
                                let back_area = match page_id {
                                    143 => layout.control(2, [110, 66, 85, 14]),
                                    145 => layout.control(2, [321, 87, 76, 14]),
                                    _ => rect(origin, 8.0, 5.0, 66.0, 22.0),
                                };
                                let back = controls::button(
                                    ui,
                                    back_area,
                                    "terrain-back",
                                    &terrain_caption(
                                        &self.menu_panel,
                                        if self.terrain_panel.frontend.drawing {
                                            744
                                        } else {
                                            732
                                        },
                                        "Back",
                                    ),
                                    true,
                                    false,
                                );
                                if page_id != 288 {
                                    layout.track(layout.cancel_button().unwrap_or(2), &back);
                                }
                                // The preview and drawing prefilters use
                                //different explicit help tables for control2.
                                controls::resource_hint(
                                    ui,
                                    &back,
                                    match page_id {
                                        143 => self.menu_panel.original_string(617),
                                        145 => self.menu_panel.original_string(628),
                                        _ => None,
                                    },
                                );
                                if back.clicked() {
                                    self.request_back();
                                }
                                controls::at(
                                    ui,
                                    rect(origin, 82.0, 5.0, 284.0, 22.0),
                                    "terrain-mode-tabs",
                                    |ui| {
                                        let rows = [
                                            controls::selection_button(
                                                ui,
                                                rect(origin, 82.0, 5.0, 99.0, 22.0),
                                                "terrain-select-level",
                                                "Select landscape",
                                                true,
                                                self.terrain_panel.frontend.browser,
                                            ),
                                            controls::selection_button(
                                                ui,
                                                rect(origin, 187.0, 5.0, 82.0, 22.0),
                                                "terrain-preview-tab",
                                                &terrain_caption(&self.menu_panel, 701, "Preview"),
                                                true,
                                                !self.terrain_panel.frontend.drawing
                                                    && !self.terrain_panel.frontend.browser,
                                            ),
                                            controls::selection_button(
                                                ui,
                                                rect(origin, 275.0, 5.0, 91.0, 22.0),
                                                "terrain-drawing-tab",
                                                &terrain_caption(
                                                    &self.menu_panel,
                                                    700,
                                                    "Edit drawing",
                                                ),
                                                true,
                                                self.terrain_panel.frontend.drawing
                                                    && !self.terrain_panel.frontend.browser,
                                            ),
                                        ];
                                        //422f39 binds353 to Select Level,286 to the
                                        //landscape page and352 to Edit Landscape.
                                        for (response, hint) in rows.iter().zip([353, 286, 352]) {
                                            controls::resource_hint(
                                                ui,
                                                response,
                                                self.menu_panel.original_string(hint),
                                            );
                                        }
                                        let clicked = rows.iter().position(ui::Response::clicked);
                                        let chosen =
                                            controls::tab_navigation(ui, &rows).or(clicked);
                                        if let Some(index) = chosen {
                                            if index == 0
                                                && (!self.terrain_panel.frontend.browser
                                                    || clicked == Some(0))
                                            {
                                                self.terrain_panel.frontend.browser_requested =
                                                    false;
                                            }
                                            self.terrain_panel.frontend.browser = index == 0;
                                            if index != 0 {
                                                self.terrain_panel.frontend.drawing = index == 2;
                                            }
                                        }
                                        let selected = if self.terrain_panel.frontend.browser {
                                            0
                                        } else if self.terrain_panel.frontend.drawing {
                                            2
                                        } else {
                                            1
                                        };
                                        controls::tab_semantics(
                                            ui,
                                            "Landscape pages",
                                            &rows,
                                            selected,
                                        );
                                    },
                                );
                                let import_caption = self
                                    .terrain_panel
                                    .frontend
                                    .drawing
                                    .then(|| self.menu_panel.original_string(447))
                                    .flatten();
                                let tools = controls::button(
                                    ui,
                                    if page_id == 145 {
                                        layout.control(1058, [86, 71, 58, 14])
                                    } else {
                                        rect(origin, 372.0, 5.0, 119.0, 22.0)
                                    },
                                    "terrain-files",
                                    import_caption.unwrap_or("Files and tools"),
                                    true,
                                    self.terrain_panel.frontend.restore_more,
                                );
                                if page_id == 145 {
                                    layout.track(1058, &tools);
                                }
                                tools.widget_info(|| {
                                    ui::WidgetInfo::labeled(
                                        ui::WidgetType::Button,
                                        tools.enabled(),
                                        import_caption.unwrap_or("Terrain files and tools"),
                                    )
                                });
                                if tools.clicked() {
                                    self.terrain_panel.frontend.more = true;
                                }
                                self.terrain_panel.frontend.restore_more = false;
                                let apply =
                                    if self.shell.view() == View::Editor(EditorKind::Terrain) {
                                        "Use landscape"
                                    } else {
                                        "Keep landscape"
                                    };
                                let apply_button = controls::button(
                                    ui,
                                    if page_id == 145 {
                                        layout.control(1053, [240, 87, 76, 14])
                                    } else {
                                        rect(origin, 497.0, 5.0, 130.0, 22.0)
                                    },
                                    "terrain-apply",
                                    apply,
                                    !self.worker.busy()
                                        && self.terrain_panel.editor.document().is_some(),
                                    false,
                                );
                                if page_id == 145 {
                                    layout.track(1053, &apply_button);
                                }
                                if apply_button.clicked() {
                                    self.terrain_action(
                                        if self.shell.view() == View::Editor(EditorKind::Terrain) {
                                            AfterGeneration::Apply
                                        } else {
                                            AfterGeneration::KeepLibrary
                                        },
                                        ui.ctx(),
                                    );
                                }
                                controls::bevel(
                                    ui.painter(),
                                    rect(origin, 8.0, 37.0, 620.0, 326.0),
                                    false,
                                    Some(controls::GRAY),
                                );
                                // Page changes take effect with their own template next frame.
                                if page_id == 288 {
                                    self.original_terrain_browser(ui, origin);
                                } else if page_id == 145 {
                                    self.original_terrain_drawing(ui, origin, &layout);
                                } else {
                                    self.original_terrain_preview(ui, &layout);
                                }
                                if page_id != 288 {
                                    layout.finish(ui);
                                }
                                if self.worker.busy()
                                    && self.terrain_panel.pending.is_some()
                                    && !self.terrain_write_pending()
                                    && controls::button(
                                        ui,
                                        rect(
                                            origin,
                                            15.0,
                                            if page_id == 145 { 410.0 } else { 366.0 },
                                            163.0,
                                            22.0,
                                        ),
                                        "terrain-cancel-job",
                                        "Cancel terrain operation",
                                        true,
                                        false,
                                    )
                                    .clicked()
                                {
                                    self.worker.cancel();
                                    self.terrain_panel.pending = None;
                                    self.terrain_panel.editor.cancel_job();
                                    self.terrain_panel.opening_controller = false;
                                    self.terrain_panel.message =
                                        "Terrain operation cancelled. Previous terrain retained."
                                            .to_owned();
                                }
                                controls::at(
                                    ui,
                                    rect(
                                        origin,
                                        119.0,
                                        if page_id == 145 { 513.0 } else { 389.0 },
                                        490.0,
                                        33.0,
                                    ),
                                    "terrain-original-status",
                                    |ui| {
                                        controls::hint_status(ui, &self.terrain_panel.message);
                                    },
                                );
                            },
                        );
                    });
            });
        if !was_busy && self.worker.busy() {
            self.terrain_panel.pending_focus = ui.ctx().memory(|memory| memory.focused());
            self.terrain_panel.frontend.pending_from_more = false;
        }
        if self.in_terrain_editor() && self.terrain_panel.frontend.more {
            let before_tools = self.worker.busy();
            let confirming = self.terrain_panel.library.confirmation.is_some()
                || self.terrain_panel.library.name_dialog.is_some();
            let response =
                ui::Modal::new(ui::Id::new("original-terrain-tools")).show(ui.ctx(), |ui| {
                    controls::classic_style(ui);
                    controls::modern_text_style(ui);
                    self.original_terrain_files(ui)
                });
            if response.inner || (response.should_close() && !confirming) {
                self.terrain_panel.frontend.more = false;
                self.terrain_panel.frontend.restore_more = true;
                self.terrain_panel.pending_focus = None;
            }
            if !before_tools && self.worker.busy() {
                self.terrain_panel.frontend.pending_from_more = true;
            }
        }
        if !self.terrain_panel.frontend.more {
            self.named_terrain_dialogs(ui.ctx());
        }
        self.original_terrain_code_dialog(ui.ctx());
        true
    }

    fn original_terrain_preview(&mut self, ui: &mut ui::Ui, layout: &Layout) {
        controls::group(
            ui,
            layout.control(1060, [5, 5, 197, 80]),
            &terrain_caption(&self.menu_panel, 733, "Landscape"),
        );
        controls::group(
            ui,
            layout.control(1064, [208, 5, 192, 80]),
            &terrain_caption(&self.menu_panel, 734, "Preview"),
        );
        let old = self.terrain_panel.settings.clone();
        let old_code = self.terrain_panel.code.clone();
        let old_profile = self.terrain_panel.code_profile;
        let object_caption = terrain_caption(&self.menu_panel, 730, "Object code");
        controls::label(ui, layout.control(1059, [10, 14, 57, 8]), &object_caption);
        if self.terrain_panel.frontend.object_code_value
            != Some(self.terrain_panel.settings.decoration_seed)
        {
            self.terrain_panel.frontend.object_code = Some(format!(
                "{:08X}",
                self.terrain_panel.settings.decoration_seed
            ));
            self.terrain_panel.frontend.object_code_value =
                Some(self.terrain_panel.settings.decoration_seed);
        }
        let mut object_code = self
            .terrain_panel
            .frontend
            .object_code
            .take()
            .unwrap_or_default();
        let mut enter = false;
        layout.at(ui, 1048, [10, 23, 86, 12], |ui| {
            let previous = object_code.clone();
            let response = ui.add_enabled(
                !self.worker.busy(),
                ui::TextEdit::singleline(&mut object_code)
                    .char_limit(8)
                    .desired_width(ui.available_width()),
            );
            response.widget_info(|| {
                controls::text_info(&object_caption, response.enabled(), &previous, &object_code)
            });
            controls::resource_hint(ui, &response, self.menu_panel.original_string(625));
            if response.enabled()
                && response.has_focus()
                && terrain_default(&self.menu_panel, 143, 1047) == Some(1047)
            {
                enter =
                    ui.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Enter));
            }
            controls::focus(ui, &response);
        });
        let parsed_object_code = (!object_code.is_empty()
            && object_code.len() <= 8
            && object_code.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(&object_code, 16).ok())
        .flatten();
        if let Some(value) = parsed_object_code {
            self.terrain_panel.settings.decoration_seed = value;
            self.terrain_panel.decoration = value.to_string();
            self.terrain_panel.frontend.object_code_value = Some(value);
        }
        self.terrain_panel.frontend.object_code = Some(object_code);
        if old_code != self.terrain_panel.code
            && self.terrain_panel.code_profile == TerrainCodeProfile::Canonical
        {
            self.terrain_panel.code_profile = TerrainCodeProfile::OriginalText;
        }
        controls::label(
            ui,
            layout.control(1028, [105, 14, 91, 8]),
            terrain_caption(&self.menu_panel, 727, "Theme"),
        );
        let themes = self.terrain_theme_choices(false);
        let theme_area = layout.closed_control(1019, [105, 23, 91, 74], 14);
        layout.capture(ui, 1019, |ui| {
            controls::at(ui, theme_area, "original-landscape-theme", |ui| {
                ui.spacing_mut().interact_size.y = theme_area.height();
                ui.spacing_mut().button_padding.y = 0.0;
                let selected = Path::new(&self.terrain_panel.settings.theme)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let response = ui
                    .add_enabled_ui(!self.worker.busy(), |ui| {
                        ui::ComboBox::from_id_salt("original-terrain-theme")
                            .selected_text(selected)
                            .width(theme_area.width())
                            .show_ui(ui, |ui| {
                                for theme in themes {
                                    themes::resource_choice(
                                        ui,
                                        &mut self.terrain_panel.settings.theme,
                                        theme,
                                        &self.menu_panel.terrain_colours,
                                    );
                                }
                            })
                            .response
                    })
                    .inner;
                response.widget_info(|| {
                    controls::choice_info(
                        "Terrain theme",
                        response.enabled(),
                        &self.terrain_panel.settings.theme,
                    )
                });
                controls::resource_hint(ui, &response, self.menu_panel.original_string(604));
                controls::focus(ui, &response);
            })
        });
        controls::label(
            ui,
            layout.control(1061, [13, 46, 54, 8]),
            terrain_caption(&self.menu_panel, 735, "Object amount"),
        );
        layout.at(ui, 1058, [75, 44, 76, 19], |ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            //45e160 exposes five positions;45e497 stores position*25.
            //An imported intermediate value remains unchanged until input.
            let mut position = self.terrain_panel.settings.object_amount / 25;
            let response = ui.add_enabled(
                !self.worker.busy(),
                ui::Slider::new(&mut position, 0..=4).show_value(false),
            );
            if response.changed() {
                self.terrain_panel.settings.object_amount = position * 25;
            }
            response.widget_info(|| {
                ui::WidgetInfo::slider(response.enabled(), f64::from(position), "Object amount")
            });
            controls::resource_hint(ui, &response, self.menu_panel.original_string(623));
            controls::focus(ui, &response);
        });
        controls::label(
            ui,
            layout.control(1062, [53, 37, 58, 8]),
            terrain_caption(&self.menu_panel, 736, "None"),
        );
        controls::label(
            ui,
            layout.control(1063, [114, 37, 63, 8]),
            terrain_caption(&self.menu_panel, 737, "Max"),
        );
        if (old_code != self.terrain_panel.code || old_profile != self.terrain_panel.code_profile)
            && self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
            && let Ok(mut settings) = self.terrain_panel.settings()
        {
            settings.use_drawing = false;
            self.terrain_panel.settings = settings;
        }
        if (old != self.terrain_panel.settings
            || old_code != self.terrain_panel.code
            || old_profile != self.terrain_panel.code_profile)
            && !self.terrain_reserved_code_entered()
            && !(self.terrain_panel.code_profile != TerrainCodeProfile::Numeric
                && (old_code != self.terrain_panel.code
                    || old_profile != self.terrain_panel.code_profile))
        {
            match self.terrain_panel.settings() {
                Ok(settings) if self.terrain_panel.editor.document().is_some() => {
                    if let Err(error) = self.terrain_panel.editor.edit_settings_with_code(
                        settings,
                        self.terrain_panel.code_profile,
                        &self.terrain_panel.code,
                    ) {
                        self.terrain_panel.message = error;
                    }
                }
                Err(error) => self.terrain_panel.message = error,
                _ => {}
            }
        }
        let generate = controls::button(
            ui,
            layout.control(1047, [11, 66, 85, 14]),
            "original-generate-landscape",
            &terrain_caption(&self.menu_panel, 731, "Generate landscape"),
            !self.worker.busy(),
            false,
        );
        layout.track(1047, &generate);
        controls::resource_hint(ui, &generate, self.menu_panel.original_string(622));
        if generate.clicked() || enter {
            if parsed_object_code.is_none() {
                self.terrain_panel.message = "Object code must contain one to eight hexadecimal digits. Previous objects retained.".to_owned();
            } else {
                self.start_terrain_generation(Some(Mode::Generate), AfterGeneration::Preview);
            }
        }
        let overview = layout.control(1043, [213, 14, 182, 66]);
        self.original_terrain_appearance(ui, overview);
        let viewport = layout.control(1042, [5, 90, 395, 120]);
        if self.terrain_panel.color_texture.is_some() {
            self.original_terrain_viewport(ui, viewport, overview, layout);
        } else {
            self.original_terrain_appearance(ui, viewport);
        }
    }

    fn original_terrain_appearance(&mut self, ui: &mut ui::Ui, area: ui::Rect) {
        controls::bevel(
            ui.painter(),
            area.expand(1.0),
            true,
            Some(ui::Color32::BLACK),
        );
        let edited_source = self.terrain_panel.color_texture.is_some()
            && self
                .terrain_panel
                .editor
                .document()
                .is_some_and(|document| {
                    document.needs_render()
                        && document.settings().use_drawing
                        && self.terrain_panel.preview_revision
                            != self.terrain_panel.editor.revision()
                })
            && self.refresh_terrain_drawing_texture(ui.ctx());
        let texture = if edited_source {
            self.terrain_panel.mask_texture.as_ref()
        } else {
            self.terrain_panel.color_texture.as_ref()
        };
        if let Some(texture) = texture {
            let current = self
                .terrain_panel
                .editor
                .document()
                .is_some_and(|document| {
                    !document.needs_render()
                        && self
                            .terrain_panel
                            .preview_landscape
                            .as_ref()
                            .is_some_and(|bytes| Arc::ptr_eq(bytes, document.landscape()))
                });
            let label = if edited_source {
                "Current terrain source drawing; prepare complete terrain before Apply".to_owned()
            } else {
                match self.terrain_panel.preview_kind {
                TerrainPreviewKind::Complete if current => "Current complete landscape appearance".to_owned(),
                TerrainPreviewKind::Complete => "Previous landscape appearance; update preview for the edited drawing or controls".to_owned(),
                TerrainPreviewKind::Drawing if self.terrain_panel.preview_revision == self.terrain_panel.editor.revision() =>
                    "Imported drawing preview; prepare complete terrain before Apply".to_owned(),
                TerrainPreviewKind::Drawing => "Previous imported drawing preview; the drawing or controls changed".to_owned(),
                TerrainPreviewKind::Shape { code, roughness } => format!(
                    "Shape preview from code {code}, roughness {}/{}; complete landscape remains unchanged", roughness[0], roughness[1]),
                TerrainPreviewKind::Thumbnail { code, roughness } => format!(
                    "Thumbnail preview from code {code}, roughness {}/{}; complete landscape remains unchanged", roughness[0], roughness[1]),
            }
            };
            let response = ui.interact(
                area,
                ui.id().with((
                    "original-terrain-appearance",
                    area.min.x.to_bits(),
                    area.min.y.to_bits(),
                )),
                ui::Sense::hover(),
            );
            response.widget_info(|| {
                //Image semantics must carry the name as a label. Label widgets
                //store their text in value, so changing only their role loses it.
                ui::WidgetInfo::labeled(ui::WidgetType::Image, ui.is_enabled(), &label)
            });
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.remove_action(ui::accesskit::Action::Focus);
                node.remove_action(ui::accesskit::Action::Click);
            });
            response.on_hover_text(label);
            let ratio = texture.size_vec2();
            let size = ratio * (area.width() / ratio.x).min(area.height() / ratio.y);
            ui.painter().image(
                texture.id(),
                ui::Rect::from_center_size(area.center(), size),
                ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        } else {
            let label = "Load or generate a landscape to preview it.";
            let response = ui.interact(
                area,
                ui.id().with((
                    "original-terrain-appearance",
                    area.min.x.to_bits(),
                    area.min.y.to_bits(),
                )),
                ui::Sense::hover(),
            );
            response.widget_info(|| {
                ui::WidgetInfo::labeled(ui::WidgetType::Label, ui.is_enabled(), label)
            });
            ui.painter().text(
                area.center(),
                ui::Align2::CENTER_CENTER,
                label,
                controls::font_roles::current(ui),
                ui::Color32::WHITE,
            );
        }
    }

    fn original_terrain_drawing(&mut self, ui: &mut ui::Ui, origin: ui::Pos2, layout: &Layout) {
        //41985a sets20..160 and90 initially;41b604/41b816 use integer half-diameter.
        let previous_diameter = self.terrain_panel.frontend.brush_diameter.unwrap_or(90);
        let mut diameter = previous_diameter;
        controls::label(
            ui,
            layout.control(1065, [7, 8, 132, 8]),
            terrain_caption(&self.menu_panel, 741, "Brush diameter"),
        );
        layout.at(ui, 1052, [7, 19, 135, 19], |ui| {
            ui.spacing_mut().slider_width = ui.available_width();
            let response = ui.add_enabled(
                !self.worker.busy(),
                ui::Slider::new(&mut diameter, 20..=160).show_value(false),
            );
            response.widget_info(|| {
                ui::WidgetInfo::slider(response.enabled(), f64::from(diameter), "Brush diameter")
            });
            controls::resource_hint(ui, &response, self.menu_panel.original_string(612));
            controls::focus(ui, &response);
        });
        self.terrain_panel.frontend.brush_diameter = Some(diameter);
        self.terrain_panel.radius = diameter / 2;
        if diameter != previous_diameter {
            self.request_frontend_waveform(16);
        }
        controls::at(
            ui,
            rect(origin, 19.0, 465.0, 205.0, 42.0),
            "original-brush-tool",
            |ui| {
                ui.add_enabled_ui(!self.worker.busy(), |ui| {
                    let paint = ui.radio_value(
                        &mut self.terrain_panel.brush,
                        Brush::Paint,
                        "Paint solid terrain",
                    );
                    controls::focus(ui, &paint);
                    let erase = ui.radio_value(
                        &mut self.terrain_panel.brush,
                        Brush::Erase,
                        "Erase terrain",
                    );
                    controls::focus(ui, &erase);
                });
            },
        );
        let indicator = layout.control(1051, [151, 7, 68, 68]);
        let preview = controls::value_indicator(ui, indicator, "brush-diameter-preview", diameter);
        controls::resource_hint(ui, &preview, self.menu_panel.original_string(619));
        controls::group(
            ui,
            layout.control(1064, [225, 3, 171, 72]),
            &terrain_caption(&self.menu_panel, 734, "Overview"),
        );
        controls::label(
            ui,
            layout.control(1066, [33, 43, 93, 8]),
            terrain_caption(&self.menu_panel, 729, "Landscape type"),
        );
        //419e57 populates501/502 with item values1/2;419f53 reads the
        //selection. Reuse the retained settings/history owner for this drawing.
        let previous_kind = self.terrain_panel.settings.kind;
        let type_area = layout.closed_control(1019, [31, 54, 87, 52], 14);
        layout.capture(ui, 1019, |ui| {
            controls::at(ui, type_area, "drawing-landscape-type", |ui| {
                ui.spacing_mut().interact_size.y = type_area.height();
                ui.spacing_mut().button_padding.y = 0.0;
                let open = terrain_caption(&self.menu_panel, 501, "Open terrain");
                let cavern = terrain_caption(&self.menu_panel, 502, "Cavern terrain");
                let selected = if previous_kind == TerrainKind::Cavern {
                    &cavern
                } else {
                    &open
                };
                let response = ui
                    .add_enabled_ui(!self.worker.busy(), |ui| {
                        ui::ComboBox::from_id_salt("drawing-landscape-kind")
                            .selected_text(selected)
                            .width(type_area.width())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.terrain_panel.settings.kind,
                                    TerrainKind::Open,
                                    &open,
                                );
                                ui.selectable_value(
                                    &mut self.terrain_panel.settings.kind,
                                    TerrainKind::Cavern,
                                    &cavern,
                                );
                            })
                            .response
                    })
                    .inner;
                response.widget_info(|| {
                    controls::choice_info("Drawing landscape type", response.enabled(), selected)
                });
                controls::resource_hint(ui, &response, self.menu_panel.original_string(613));
                controls::focus(ui, &response);
            })
        });
        if previous_kind != self.terrain_panel.settings.kind {
            if self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
                && let Ok(code) = crate::terrain_editor::parse_code(&self.terrain_panel.code)
            {
                self.terrain_panel.code =
                    w2_terrain::Request::shape_code(code, self.terrain_panel.settings.kind)
                        .to_string();
            }
            let mut settings = self.terrain_panel.settings.clone();
            settings.use_drawing = true;
            if let Err(error) = self.terrain_panel.editor.edit_settings_with_code(
                settings,
                self.terrain_panel.code_profile,
                &self.terrain_panel.code,
            ) {
                self.terrain_panel.message = error;
            } else {
                self.terrain_panel.sync_settings();
            }
        }
        self.original_terrain_appearance(ui, layout.control(1055, [230, 12, 160, 58]));
        for (index, label, enabled) in [
            (0, "Undo", self.terrain_panel.editor.can_undo()),
            (1, "Redo", self.terrain_panel.editor.can_redo()),
            (
                2,
                "Update preview",
                self.terrain_panel.editor.document().is_some(),
            ),
            (
                3,
                "Save terrain",
                self.terrain_panel.editor.document().is_some(),
            ),
            (
                4,
                "Clear drawing",
                self.terrain_panel.editor.document().is_some(),
            ),
            (
                5,
                "Fill drawing",
                self.terrain_panel.editor.document().is_some(),
            ),
            (
                6,
                "Invert terrain",
                self.terrain_panel.editor.document().is_some(),
            ),
        ] {
            let caption = match index {
                2 => terrain_caption(&self.menu_panel, 723, label),
                4 => terrain_caption(&self.menu_panel, 740, label),
                5 => terrain_caption(&self.menu_panel, 738, label),
                6 => terrain_caption(&self.menu_panel, 739, label),
                _ => label.to_owned(),
            };
            //419fb7's explicit help table binds these actions; the remaining
            //history/snapshot commands are portable additions below the page.
            let original = match index {
                2 => Some((1034, [163, 87, 72, 14])),
                4 => Some((1054, [9, 87, 72, 14])),
                5 => Some((1056, [9, 71, 72, 14])),
                6 => Some((1057, [86, 87, 72, 14])),
                _ => None,
            };
            let area = original.map_or_else(
                || rect(origin, 19.0 + index as f32 * 84.0, 435.0, 80.0, 24.0),
                |(id, units)| layout.control(id, units),
            );
            let response = controls::button(
                ui,
                area,
                ("original-terrain-action", index),
                &caption,
                enabled && !self.worker.busy(),
                false,
            );
            if let Some((id, _)) = original {
                layout.track(id, &response);
            }
            if let Some(hint) = match index {
                2 => Some(610),
                4 => Some(616),
                5 => Some(614),
                6 => Some(615),
                _ => None,
            } {
                controls::resource_hint(ui, &response, self.menu_panel.original_string(hint));
            }
            if response.clicked() {
                if matches!(index, 2 | 4 | 5 | 6) {
                    self.request_frontend_waveform(25);
                }
                match index {
                    0 => {
                        self.terrain_panel.editor.undo();
                        self.terrain_panel.sync_settings();
                    }
                    1 => {
                        self.terrain_panel.editor.redo();
                        self.terrain_panel.sync_settings();
                    }
                    2 => self.start_terrain_generation(None, AfterGeneration::Preview),
                    3 => self.terrain_action(AfterGeneration::Save, ui.ctx()),
                    4 => self.fill_original_terrain_drawing(false),
                    5 => self.fill_original_terrain_drawing(true),
                    _ => self.invert_terrain_drawing(),
                }
            }
        }
        layout.at(ui, 1050, [7, 105, 391, 125], |ui| {
            if self.worker.busy() {
                ui.disable();
            }
            self.terrain_drawing_surface(ui);
        });
    }

    ///419ad5/419b6d ->41ba9f/41bab4 ->41bac9 fills the whole mono plane.
    ///The existing import transaction owns history/custom drawing and retains
    ///the last complete landscape until the normal generation job succeeds.
    fn fill_original_terrain_drawing(&mut self, solid: bool) {
        if self.worker.busy() || self.terrain_panel.editor.pending().is_some() {
            return;
        }
        let Some(document) = self.terrain_panel.editor.document() else {
            return;
        };
        let mut drawing = document.drawing_image();
        drawing.rows.fill(if solid { 0xff } else { 0 });
        match self.terrain_panel.editor.import_drawing(&drawing) {
            Ok(()) => {
                self.terrain_panel.previous_pointer = None;
                self.terrain_panel.sync_settings();
                self.terrain_panel.sync_family_center();
                self.terrain_panel.message = if solid {
                    "Drawing filled. Update preview or Apply to prepare the complete landscape."
                } else {
                    "Drawing cleared. Update preview or Apply to prepare the complete landscape."
                }
                .to_owned();
            }
            Err(error) => self.terrain_panel.message = error,
        }
    }
}
