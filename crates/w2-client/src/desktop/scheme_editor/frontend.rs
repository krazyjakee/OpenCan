//! Original scheme dialog presentation over the existing lossless transactions.

use super::*;
use crate::StringErr;
use crate::desktop::frontend_ui::controls;

mod dialog_layout;
mod files;
mod save;
pub(super) use save::SaveConfirmation;
mod options;

mod weapons;

/// The scheme editors as data, for the modern menu's Workshop.
pub(in crate::desktop) mod modern;

use controls::rect;

impl DesktopShell {
    pub(in crate::desktop) fn original_scheme_escape(&mut self) -> bool {
        if active_kind(self.shell.view()).is_none() {
            return false;
        }
        if self.scheme_panel.frontend_reserved_name.is_some() {
            //The Save As presenter consumes the actual key before drawing its
            //parent modal, so the same Escape cannot close both layers.
            return true;
        }
        if self.scheme_panel.frontend_overwrite.take().is_some() {
            self.scheme_panel.frontend_restore_save_as = !self.scheme_panel.frontend_more;
            return true;
        }
        if self.scheme_panel.frontend_delete.take().is_some() {
            self.scheme_panel.frontend_restore_delete = true;
            return true;
        }
        if self.scheme_panel.frontend_save_as {
            self.cancel_original_scheme_save();
            self.scheme_panel.frontend_save_as = false;
            self.scheme_panel.frontend_restore_save_as = true;
            return true;
        }
        if self.scheme_panel.frontend_more {
            self.scheme_panel.frontend_more = false;
            self.scheme_panel.frontend_restore_more = true;
            return true;
        }
        false
    }

    pub(in crate::desktop) fn original_scheme_editor(&mut self, ui: &mut ui::Ui) -> bool {
        let Some(kind) = active_kind(self.shell.view()) else {
            return false;
        };
        if self.menu_panel.original_texture(227).is_none() {
            return false;
        }
        let options = kind == SchemeKind::Options;
        self.finish_scheme_error();
        self.maintain_original_scheme_save();
        if !options && self.weapon_restore_focus.is_some() {
            self.scheme_panel.restore_focus = self.weapon_restore_focus.take();
        }
        if !self.scheme_panel.library_loaded
            && !self.scheme_panel.frontend_library_attempted
            && self.walk_preferences.is_some()
            && !self.worker.busy()
        {
            self.scheme_panel.frontend_library_attempted = true;
            self.start_scheme_library_load();
        }
        let mut back = false;
        let mut target_tab = None;
        let mut root_tab_clicked = false;
        let mut apply = false;
        let baseline = ui::vec2(636.0, 431.0);
        self.show_original_canvas(ui, baseline, 22.0, |this, ui, origin| {
            let modal = this.scheme_panel.option_prompt
                || this.weapon_back.is_some()
                || this.scheme_panel.frontend_more
                || this.scheme_panel.frontend_delete.is_some()
                || this.scheme_panel.frontend_save_as
                || this.scheme_panel.frontend_overwrite.is_some();
            controls::at(
                ui,
                ui::Rect::from_min_size(origin, baseline),
                "original-option-editor",
                |ui| {
                    if modal {
                        ui.disable();
                    }
                    if let Some(texture) = this.menu_panel.original_texture(227) {
                        ui.painter().image(
                            texture.id(),
                            rect(origin, 0.0, -23.0, 638.0, 454.0),
                            ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                            ui::Color32::WHITE,
                        );
                    }
                    if let Some(texture) = this.menu_panel.original_texture(248) {
                        ui.painter().image(
                            texture.id(),
                            rect(origin, 3.0, 5.0, 630.0, 360.0),
                            ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                            ui::Color32::WHITE,
                        );
                    } else {
                        controls::bevel(
                            ui.painter(),
                            rect(origin, 3.0, 25.0, 630.0, 340.0),
                            false,
                            Some(controls::GRAY),
                        );
                    }
                    let from_setup = matches!(this.shell.view(), View::Editor(_));
                    let mut tabs = Vec::new();
                    for (index, ((label, x, width), target)) in controls::EDITOR_TABS
                        .into_iter()
                        .zip([
                            None,
                            Some(EditorKind::Options),
                            Some(EditorKind::Weapons),
                            Some(EditorKind::Terrain),
                        ])
                        .enumerate()
                    {
                        let selected = target
                            == Some(if options {
                                EditorKind::Options
                            } else {
                                EditorKind::Weapons
                            });
                        let response = controls::selection_button(
                            ui,
                            rect(origin, x, controls::TAB_Y, width, controls::TAB_HEIGHT),
                            ("scheme-tab", label),
                            label,
                            !this.worker.busy() && (from_setup || selected || target.is_none()),
                            selected,
                        );
                        track(&response, &mut this.scheme_panel);
                        this.original_root_tab_hint(ui, &response, 283 + index as u16);
                        root_tab_clicked |= controls::button_press(ui, &response);
                        if response.clicked() && !selected {
                            if let Some(target) = target {
                                target_tab = Some(target);
                            } else {
                                back = true;
                            }
                        }
                        tabs.push(response);
                    }
                    if let Some(index) = controls::tab_navigation(ui, &tabs) {
                        root_tab_clicked = true;
                        match index {
                            0 => back = true,
                            1 if !options => target_tab = Some(EditorKind::Options),
                            2 if options => target_tab = Some(EditorKind::Weapons),
                            3 => target_tab = Some(EditorKind::Terrain),
                            _ => (),
                        }
                    }
                    controls::tab_semantics(
                        ui,
                        "Scheme editor pages",
                        &tabs,
                        if options { 1 } else { 2 },
                    );
                    let back_response = controls::bitmap_button(
                        ui,
                        &this.menu_panel,
                        rect(origin, 554.0, 0.0, 80.0, 25.0),
                        [451, 452, 451],
                        "Back",
                        !this.worker.busy(),
                        false,
                    );
                    track(&back_response, &mut this.scheme_panel);
                    back |= back_response.clicked();
                    let geometry = crate::desktop::frontend_ui::dialog_geometry::Layout::new(
                        &this.menu_panel,
                        if options { 155 } else { 200 },
                        origin + ui::vec2(3.0, 25.0),
                    );
                    geometry.apply_font(ui);
                    if options {
                        let viewport = geometry.control(2071, [9, 9, 401, 154]);
                        controls::bevel(
                            ui.painter(),
                            geometry.item(5, [7, 7, 405, 158]).shrink(1.0),
                            true,
                            None,
                        );
                        controls::bevel(
                            ui.painter(),
                            viewport.expand(1.0),
                            true,
                            Some(controls::GRAY),
                        );
                        geometry.capture(ui, 2071, |ui| {
                            controls::at(ui, viewport, "original-options-scroll", |ui| {
                                ui::ScrollArea::vertical()
                                    .animated(false)
                                    .auto_shrink([false, false])
                                    .max_height(viewport.height())
                                    .id_salt("original-options-page")
                                    .show(ui, |ui| {
                                        if this.scheme_panel.options.is_some() {
                                            this.original_option_fields(ui);
                                        } else {
                                            ui.label(
                                                "Choose a scheme below or use Default to begin.",
                                            );
                                        }
                                    });
                            })
                        });
                    } else {
                        this.original_weapon_page(ui, &geometry);
                    }
                    this.original_scheme_presets(ui, origin, kind, &geometry);
                    geometry.finish(ui);
                    let diagnostic = if options {
                        this.scheme_panel
                            .options
                            .as_ref()
                            .and_then(|editor| editor.diagnostic())
                    } else {
                        this.weapon_editor
                            .as_ref()
                            .and_then(|editor| editor.diagnostic())
                    };
                    let message = if !this.data_message.is_empty() {
                        this.data_message.as_str()
                    } else if diagnostic.is_some() {
                        "Some values are outside the supported profile; edits are retained."
                    } else if options {
                        "Edit the game options."
                    } else {
                        "Edit the weapon options."
                    };
                    controls::at(
                        ui,
                        rect(origin, 119.0, 376.0, 487.0, 46.0),
                        "original-option-status",
                        |ui| {
                            controls::hint_status(ui, message);
                        },
                    );
                },
            );
            // Modern transaction controls are deliberately outside the
            // original page/footer clip, without moving the source canvas.
            controls::at(
                ui,
                dialog_layout::tools_rect(origin),
                "original-scheme-extensions",
                |ui| {
                    if modal {
                        ui.disable();
                    }
                    controls::bevel(
                        ui.painter(),
                        dialog_layout::tools_rect(origin),
                        false,
                        Some(controls::GRAY),
                    );
                    let y = 431.0;
                    let more = controls::button(
                        ui,
                        rect(origin, 0.0, y, 137.0, 22.0),
                        "scheme-more",
                        "Scheme files and tools",
                        true,
                        this.scheme_panel.frontend_restore_more,
                    );
                    this.scheme_panel.frontend_restore_more = false;
                    track(&more, &mut this.scheme_panel);
                    if more.clicked() {
                        this.scheme_panel.frontend_more = true;
                    }
                    let (undo, redo) = if options {
                        this.scheme_panel
                            .options
                            .as_ref()
                            .map(|editor| (editor.can_undo(), editor.can_redo()))
                            .unwrap_or_default()
                    } else {
                        this.weapon_editor
                            .as_ref()
                            .map(|editor| (editor.can_undo(), editor.can_redo()))
                            .unwrap_or_default()
                    };
                    if controls::button(
                        ui,
                        rect(origin, 143.0, y, 70.0, 22.0),
                        "original-options-undo",
                        "Undo",
                        undo && !this.worker.busy(),
                        false,
                    )
                    .clicked()
                    {
                        if options {
                            this.scheme_panel
                                .options
                                .as_mut()
                                .expect("enabled undo")
                                .undo();
                        } else {
                            this.weapon_editor.as_mut().expect("enabled undo").undo();
                        }
                    }
                    if controls::button(
                        ui,
                        rect(origin, 219.0, y, 70.0, 22.0),
                        "original-options-redo",
                        "Redo",
                        redo && !this.worker.busy(),
                        false,
                    )
                    .clicked()
                    {
                        if options {
                            this.scheme_panel
                                .options
                                .as_mut()
                                .expect("enabled redo")
                                .redo();
                        } else {
                            this.weapon_editor.as_mut().expect("enabled redo").redo();
                        }
                    }
                    let apply_response = controls::button(
                        ui,
                        rect(origin, 295.0, y, 126.0, 22.0),
                        "scheme-apply",
                        if options {
                            "Apply options"
                        } else {
                            "Apply weapons"
                        },
                        !this.worker.busy() && this.scheme_bytes(kind).is_some(),
                        false,
                    );
                    track(&apply_response, &mut this.scheme_panel);
                    apply = apply_response.clicked();
                },
            );
        });
        if !options {
            self.weapon_editor_focus = self.scheme_panel.last_focus;
        }
        if apply {
            if options {
                self.apply_option_changes();
            } else {
                self.apply_weapon_changes();
            }
        }
        if let Some(target) = target_tab {
            self.request_scheme_tab(ui.ctx(), kind, target);
        } else if back {
            self.request_back();
        }
        if root_tab_clicked {
            self.request_frontend_control_waveform(24);
        }
        self.original_scheme_tools(ui.ctx(), kind);
        self.show_option_back_choice(ui.ctx());
        self.show_weapon_back_choice(ui.ctx());
        self.finish_scheme_tab(ui.ctx(), kind);
        true
    }

    fn original_scheme_presets(
        &mut self,
        ui: &mut ui::Ui,
        origin: ui::Pos2,
        kind: SchemeKind,
        layout: &crate::desktop::frontend_ui::dialog_geometry::Layout,
    ) {
        layout.apply_font(ui);
        let picker = if kind == SchemeKind::Options {
            2121
        } else {
            1266
        };
        let copies: Vec<_> = self
            .scheme_panel
            .library
            .copies()
            .iter()
            .filter(|copy| copy.kind == kind)
            .cloned()
            .collect();
        let current = self
            .scheme_panel
            .frontend_selected
            .as_ref()
            .filter(|(selected_kind, name, bytes)| {
                *selected_kind == kind
                    && self.scheme_bytes(kind) == Some(bytes.as_slice())
                    && copies
                        .iter()
                        .any(|copy| &copy.name == name && copy.bytes() == bytes.as_slice())
            })
            .map(|(_, name, _)| name.clone())
            .or_else(|| {
                copies
                    .iter()
                    .find(|copy| self.scheme_bytes(kind) == Some(copy.bytes()))
                    .map(|copy| copy.name.clone())
            });
        let paths = self.frontend_scheme_paths(kind);
        let mut preset = None;
        let mut supplied = None;
        let title = if kind == SchemeKind::Options {
            "Options scheme"
        } else {
            "Weapon scheme"
        };
        controls::label(
            ui,
            dialog_layout::preset_rect(&self.menu_panel, origin, kind, 0),
            title,
        );
        controls::at(
            ui,
            dialog_layout::preset_rect(&self.menu_panel, origin, kind, 1),
            "original-scheme-presets",
            |ui| {
                ui.spacing_mut().interact_size.y =
                    dialog_layout::preset_rect(&self.menu_panel, origin, kind, 1).height();
                ui.spacing_mut().button_padding.y = 0.0;
                let response = ui.add_enabled_ui(!self.worker.busy(), |ui| {
                ui::ComboBox::from_id_salt("saved-and-supplied-schemes")
                    .selected_text(current.as_deref().unwrap_or("Custom")).width(dialog_layout::preset_rect(&self.menu_panel,origin, kind, 1).width()).show_ui(ui, |ui| {
                        for (index, copy) in copies.iter().enumerate() {
                            if ui.selectable_label(current.as_deref() == Some(copy.name.as_str()), &copy.name).clicked() { preset = Some(index); }
                        }
                        if !copies.is_empty() && !paths.is_empty() { ui.separator(); }
                        for path in &paths {
                            if ui.add_enabled(!self.scheme_dirty(kind), ui::Button::new(path).frame(false)).clicked() { supplied = Some(path.clone()); }
                        }
                        if copies.is_empty() && paths.is_empty() { ui.label("No saved schemes. Use Default or open Scheme files and tools."); }
                    }).response
            }).inner;
                track(&response, &mut self.scheme_panel);
                layout.track(picker, &response);
                controls::control_hint(ui, &response, &self.menu_panel, picker as u16);
                response.widget_info(|| {
                    controls::choice_info(
                        title,
                        response.enabled(),
                        current.as_deref().unwrap_or("Custom"),
                    )
                });
            },
        );
        if let Some(index) = preset {
            if kind == SchemeKind::Weapons {
                self.request_frontend_waveform(24);
            }
            let result = self.use_scheme_preset(kind, copies[index].bytes());
            if result.is_ok() {
                self.scheme_panel.frontend_selected = Some((
                    kind,
                    copies[index].name.clone(),
                    copies[index].bytes().to_vec(),
                ));
            }
            self.data_message = result
                .map(|_| "Scheme selected as an undoable draft. Apply to use it.".to_owned())
                .unwrap_or_else(|error| error);
        }
        if let Some(path) = supplied
            && let Some(source) = self.source.clone()
        {
            if kind == SchemeKind::Weapons {
                self.request_frontend_waveform(24);
            }
            let result = match kind {
                SchemeKind::Options => {
                    self.options_path = path.clone();
                    self.worker.options(Arc::clone(&source), path)
                }
                SchemeKind::Weapons => {
                    self.weapon_path = path.clone();
                    self.worker.weapons(Arc::clone(&source), path)
                }
            };
            if result.is_ok() {
                self.worker.bind_owner(self.job_owner_stamp());
            }
            self.data_message = result
                .map(|_| "Loading supplied scheme…".to_owned())
                .unwrap_or_else(|error| error);
        }
        let save_as = controls::button(
            ui,
            dialog_layout::preset_rect(&self.menu_panel, origin, kind, 2),
            "original-scheme-save-as",
            "Save as…",
            !self.worker.busy() && self.scheme_bytes(kind).is_some(),
            self.scheme_panel.frontend_restore_save_as,
        );
        let save_id = if kind == SchemeKind::Options {
            2120
        } else {
            1002
        };
        layout.track(save_id, &save_as);
        controls::control_hint(ui, &save_as, &self.menu_panel, save_id as u16);
        if save_as.clicked() {
            self.scheme_panel.frontend_save_as = true;
        }
        if ui.is_enabled() && !self.worker.busy() {
            self.scheme_panel.frontend_restore_save_as = false;
        }
        let default = controls::button(
            ui,
            dialog_layout::preset_rect(&self.menu_panel, origin, kind, 3),
            "original-scheme-default",
            "Default",
            !self.worker.busy()
                && (kind == SchemeKind::Options
                    || self.menu_panel.original_weapon_defaults().is_some()),
            false,
        );
        let default_id = if kind == SchemeKind::Options {
            2102
        } else {
            1003
        };
        layout.track(default_id, &default);
        controls::control_hint(ui, &default, &self.menu_panel, default_id as u16);
        if kind == SchemeKind::Weapons {
            default.clone().on_disabled_hover_text(
                "Original weapon defaults have not been imported yet. Choose a supplied scheme.",
            );
        }
        if default.clicked() {
            self.data_message = self
                .original_scheme_defaults(kind)
                .map(|_| "Original defaults selected. Apply to use them.".to_owned())
                .unwrap_or_else(|error| error);
        }
        let current_exists = current.is_some();
        let delete = controls::button(
            ui,
            dialog_layout::preset_rect(&self.menu_panel, origin, kind, 4),
            "original-scheme-delete",
            "Delete…",
            !self.worker.busy() && self.scheme_panel.library_loaded && current.is_some(),
            self.scheme_panel.frontend_restore_delete,
        );
        let delete_id = if kind == SchemeKind::Options {
            2235
        } else {
            1267
        };
        layout.track(delete_id, &delete);
        controls::control_hint(ui, &delete, &self.menu_panel, delete_id as u16);
        if delete.clicked() {
            self.scheme_panel.frontend_delete = current;
        }
        if ui.is_enabled() && !self.worker.busy() && self.scheme_panel.frontend_restore_delete {
            self.scheme_panel.frontend_restore_delete = false;
            if !current_exists {
                self.scheme_panel.frontend_restore_more = true;
            }
        }
    }

    fn original_scheme_defaults(&mut self, kind: SchemeKind) -> Result<(), String> {
        if kind == SchemeKind::Options {
            if let Some(editor) = &mut self.scheme_panel.options {
                return editor.frontend_defaults();
            }
            let options =
                w2_formats::option_rules::ImportedOptions::frontend_defaults().string_err()?;
            self.scheme_panel.options = Some(OptionEditor::from_bytes(options.raw_bytes())?);
        } else {
            let defaults = self
                .menu_panel
                .original_weapon_defaults()
                .ok_or("Original weapon defaults have not been imported yet.")?;
            if let Some(editor) = &mut self.weapon_editor {
                // Original489fe5 resets only the5320-byte row body. Preserve
                // the current scheme identity/header instead of copying a GUID.
                let mut bytes = editor.working().raw_bytes().to_vec();
                bytes[24..].copy_from_slice(&defaults[24..]);
                editor.preset(&bytes)?;
            } else {
                self.weapon_editor =
                    Some(Box::new(WeaponEditor::from_bytes(defaults).string_err()?));
            }
        }
        Ok(())
    }

    fn original_scheme_tools(&mut self, ctx: &ui::Context, kind: SchemeKind) {
        if active_kind(self.shell.view()) != Some(kind) {
            return;
        }
        if self.scheme_panel.frontend_save_as {
            self.original_scheme_save_as(ctx, kind);
        }
        self.original_scheme_reserved_message(ctx, kind);
        if self.scheme_panel.frontend_more {
            let response = ui::Modal::new(ui::Id::new("original-scheme-tools")).show(ctx, |ui| {
                controls::classic_style(ui);
                controls::modern_text_style(ui);
                if self.scheme_panel.frontend_overwrite.is_some() {
                    ui.disable();
                }
                self.original_scheme_files(ui, kind)
            });
            if response.inner || response.should_close() {
                self.scheme_panel.frontend_more = false;
                self.scheme_panel.frontend_restore_more = true;
            }
        }
        if let Some(name) = self.scheme_panel.frontend_delete.clone() {
            let response =
                ui::Modal::new(ui::Id::new("original-scheme-delete-choice")).show(ctx, |ui| {
                    controls::classic_style(ui);
                    controls::modern_text_style(ui);
                    ui.label(format!("Delete saved user scheme {name}?"));
                    let remove =
                        ui.add_enabled(!self.worker.busy(), ui::Button::new("Delete saved scheme"));
                    let cancel = ui.button("Keep scheme");
                    controls::default_focus(ui, &cancel);
                    (remove.clicked(), cancel.clicked())
                });
            if response.inner.0 {
                self.data_message = self
                    .delete_original_user_scheme(kind, &name)
                    .map(|_| "Saving the updated user scheme library…".to_owned())
                    .unwrap_or_else(|error| error);
                self.scheme_panel.frontend_delete = None;
                self.scheme_panel.frontend_restore_delete = true;
            } else if response.inner.1 || response.should_close() {
                self.scheme_panel.frontend_delete = None;
                self.scheme_panel.frontend_restore_delete = true;
            }
        }
        self.original_scheme_overwrite(ctx);
    }

    fn original_scheme_save_as(&mut self, ctx: &ui::Context, kind: SchemeKind) {
        if self.scheme_panel.frontend_reserved_name.is_some()
            && ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape))
        {
            self.scheme_panel.frontend_reserved_name = None;
        }
        let response =
            ui::Modal::new(ui::Id::new("original-scheme-save-as-dialog")).show(ctx, |ui| {
                controls::classic_style(ui);
                if self.scheme_panel.frontend_reserved_name.is_some() { ui.disable(); }
                //194's233x47DU body and2245 edit;466d32 binds a20-character limit.
                let declaration=crate::desktop::frontend_ui::dialog_geometry::Layout::new(&self.menu_panel,194,ui::Pos2::ZERO);
                let (dialog, _) = ui.allocate_exact_size(declaration.size([233,47]), ui::Sense::hover());
                let layout=crate::desktop::frontend_ui::dialog_geometry::Layout::new(&self.menu_panel,194,dialog.min);
                layout.apply_font(ui);
                let header = self.menu_panel.original_string(197).unwrap_or("Save as");
                controls::label(ui, layout.control(1268,[7,8,120,8]), header);
                let enter = layout.at(
                    ui,2245,[7,24,75,14],
                    |ui| {
                        let previous = self.scheme_panel.name.clone();
                        let response = ui.add_enabled(
                            !self.worker.busy(),
                            ui::TextEdit::singleline(&mut self.scheme_panel.name)
                                .char_limit(20)
                                .desired_width(layout.control(2245,[7,24,75,14]).width()),
                        );
                        response.widget_info(|| {
                            controls::text_info(
                                "Scheme user-copy name",
                                response.enabled(),
                                &previous,
                                &self.scheme_panel.name,
                            )
                        });
                        controls::focus(ui, &response);
                        response.has_focus() && layout.default_button().is_none_or(|id|id==1)
                            && ui.input(|input| input.key_pressed(ui::Key::Enter))
                    },
                );
                //A longer name admitted by modern Files stays intact until
                //explicitly shortened; opening the original prompt never truncates it.
                let name_valid = !self.scheme_panel.name.is_empty() && self.scheme_panel.name.chars().count() <= 20;
                let enabled = !self.worker.busy() && self.scheme_bytes(kind).is_some() && name_valid;
                let save_label = self.menu_panel.original_string(743).unwrap_or("Save user scheme").to_owned();
                let cancel_label = self.menu_panel.original_string(19).unwrap_or("Cancel save").to_owned();
                let save_button = controls::button(
                    ui,
                    layout.control(1,[134,7,92,14]),
                    "confirm-scheme-save-as",
                    &save_label,
                    enabled,
                    false,
                );
                if controls::button_press(ui,&save_button) || (enabled && enter) {self.request_frontend_control_waveform(0);}
                let save=save_button.clicked() || (enabled && enter);
                let cancel = controls::button(
                    ui,
                    layout.control(2,[134,24,92,14]),
                    "cancel-scheme-save-as",
                    &cancel_label,
                    true,
                    false,
                );
                layout.track(1,&save_button);
                layout.track(layout.cancel_button().unwrap_or(2),&cancel);
                if save_button.enabled() && layout.default_button().unwrap_or(1)==1 { controls::default_focus(ui, &save_button); }
                else { controls::default_focus(ui, &cancel); }
                if !name_valid {
                    ui.label("Enter a scheme name of one to twenty characters. Longer names can be saved in Scheme files and tools.");
                }
                ui.add(ui::Label::new(&self.data_message).wrap());
                layout.finish(ui);
                (save, cancel.clicked())
            });
        if response.inner.0 {
            if !self.reject_original_reserved_scheme_name(kind)
                && let Err(error) = self.request_original_scheme_save(kind, false)
            {
                self.data_message = error;
            }
        } else if response.inner.1 || response.should_close() {
            self.cancel_original_scheme_save();
            self.scheme_panel.frontend_save_as = false;
            self.scheme_panel.frontend_restore_save_as = true;
        }
    }

    fn reject_original_reserved_scheme_name(&mut self, kind: SchemeKind) -> bool {
        //48996f compares the typed name with the external default caption
        //before any file or library request.43919a is this actual recipient.
        if kind != SchemeKind::Weapons
            || !self
                .menu_panel
                .original_string(99)
                .is_some_and(|name| self.scheme_panel.name.eq_ignore_ascii_case(name))
        {
            return false;
        }
        if self
            .scheme_panel
            .frontend_reserved_name
            .replace(kind)
            .is_none()
        {
            self.request_frontend_waveform(15);
        }
        true
    }

    ///Shared222 message box, admitted only by its proven48996f caller.
    ///The parent Save As remains intact; redraw never repeats attention15.
    fn original_scheme_reserved_message(&mut self, ctx: &ui::Context, kind: SchemeKind) {
        let Some(owner) = self.scheme_panel.frontend_reserved_name else {
            return;
        };
        if owner != kind || !self.scheme_panel.frontend_save_as {
            self.scheme_panel.frontend_reserved_name = None;
            return;
        }
        let title = self
            .menu_panel
            .original_string(156)
            .unwrap_or("Scheme name unavailable");
        let message = self
            .menu_panel
            .original_string(157)
            .unwrap_or("Choose a different name for the saved user scheme.");
        let ok = self.menu_panel.original_string(743).unwrap_or("OK");
        let backdrop = self.menu_panel.original_texture(290).cloned();
        let bold_declaration = self
            .menu_panel
            .original_template(222)
            .and_then(|template| template.font.clone())
            .map(|mut font| {
                font.weight = Some(700);
                font
            });
        let response =
            ui::Modal::new(ui::Id::new("original-scheme-reserved-message")).show(ctx, |ui| {
                let declaration = crate::desktop::frontend_ui::dialog_geometry::Layout::new(
                    &self.menu_panel,
                    222,
                    ui::Pos2::ZERO,
                );
                //Native caption becomes the portable modal heading; the
                //resource body and controls retain their own client origin.
                ui.heading(title);
                let (area, _) =
                    ui.allocate_exact_size(declaration.size([226, 86]), ui::Sense::hover());
                let layout = crate::desktop::frontend_ui::dialog_geometry::Layout::new(
                    &self.menu_panel,
                    222,
                    area.min,
                );
                layout.apply_font(ui);
                let background = ui.painter().add(ui::Shape::Noop);
                let body_rect = layout.control(1220, [6, 1, 213, 78]);
                let body = ui
                    .scope(|ui| {
                        let mut font = if let Some(declaration) = &bold_declaration {
                            controls::font_roles::template_font(ui, Some(declaration));
                            controls::font_roles::current(ui)
                        } else {
                            controls::font_roles::setup_heading_font_id()
                        };
                        font.size += 4.0;
                        ui.style_mut().override_font_id = Some(font);
                        ui.set_clip_rect(body_rect.intersect(ui.clip_rect()));
                        ui.put(body_rect, ui::Label::new(message).wrap())
                    })
                    .inner;
                body.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, message));
                let response = controls::button(
                    ui,
                    layout.control(1, [149, 65, 70, 14]),
                    "original222-ok",
                    ok,
                    true,
                    false,
                );
                layout.track(1, &response);
                layout.finish(ui);
                controls::default_focus(ui, &response);
                controls::focus(ui, &response);
                if let Some(texture) = backdrop {
                    let mut mesh = ui::Mesh::with_texture(texture.id());
                    mesh.add_rect_with_uv(
                        area,
                        ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                        ui::Color32::WHITE,
                    );
                    ui.painter().set(background, ui::Shape::mesh(mesh));
                }
                response.clicked()
            });
        if response.inner || response.should_close() {
            self.scheme_panel.frontend_reserved_name = None;
        }
    }

    fn delete_original_user_scheme(&mut self, kind: SchemeKind, name: &str) -> Result<(), String> {
        if self.worker.busy() || !self.scheme_panel.library_loaded {
            return Err("Wait for the saved scheme library.".to_owned());
        }
        let mut library = SchemeLibrary::default();
        let mut found = false;
        for copy in self.scheme_panel.library.copies() {
            if copy.kind == kind && copy.name.to_lowercase() == name.to_lowercase() {
                found = true;
            } else {
                library.put(copy.clone())?;
            }
        }
        if !found {
            return Err("The saved scheme no longer exists. The library is unchanged.".to_owned());
        }
        let store = self.scheme_store(None)?;
        self.worker
            .save_content(store, library.encode()?, |bytes| {
                SchemeLibrary::decode(bytes).map(|_| ())
            })?;
        self.worker.bind_owner(self.job_owner_stamp());
        self.scheme_panel.pending = Some(Operation::Save(library));
        Ok(())
    }
}
