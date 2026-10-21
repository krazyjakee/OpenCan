//! BankEditor's saved Sound Configuration dialog, over the retained bank owner.

use super::resources::Control;
use super::*;
use crate::desktop::frontend_ui::{controls, dialog_geometry::Layout};

mod files;
mod metadata;
mod ownership;
mod samples;

/// The bank editor as data, for the modern menu's Workshop.
pub(in crate::desktop) mod modern;

#[derive(Default)]
pub(super) struct OriginalBank {
    more: bool,
    restore_more: bool,
    delete: bool,
    new_scheme: bool,
    scheme_name: String,
    restore_save_as: bool,
    metadata: Option<metadata::Metadata>,
    sound_file: bool,
    open_file: bool,
    dirty_open: bool,
    open_after_save: bool,
    pub(super) operation_owner: Option<ownership::OperationOwner>,
    restore_set: bool,
    restore_open: bool,
    staged_overwrite: Option<StagedOverwrite>,
    restore_delete: bool,
}

struct StagedOverwrite {
    before: BankLibrary,
    editor: BankEditor,
    selected: Option<u64>,
    phrase: usize,
    fields: (String, String, String),
    source: Option<Arc<NativeDirectory>>,
    root: Option<PathBuf>,
    discovery_revision: u64,
}

/// Common-controls tooltip initial delay (TTDT_INITIAL, 500 ms).
const HINT_DELAY_SECONDS: f64 = 0.5;
/// The system info-tip background (COLOR_INFOBK).
const HINT_FILL: ui::Color32 = ui::Color32::from_rgb(255, 255, 225);

fn rect(origin: ui::Pos2, x: f32, y: f32, w: f32, h: f32) -> ui::Rect {
    ui::Rect::from_min_size(origin + ui::vec2(x, y), ui::vec2(w, h))
}

impl DesktopShell {
    pub(in crate::desktop) fn original_bank_escape(&mut self) -> bool {
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::SoundBanks) | View::LibraryFeature(EditorKind::SoundBanks)
        ) {
            return false;
        }
        if self.bank_panel.back_prompt {
            return true;
        }
        if self.bank_panel.overwrite_target.is_some() {
            return false;
        }
        if self.bank_panel.frontend.metadata.take().is_some() {
            self.bank_panel.frontend.restore_more = true;
            return true;
        }
        if std::mem::take(&mut self.bank_panel.frontend.sound_file) {
            self.stop_bank_preview();
            self.bank_panel.frontend.restore_set = true;
            return true;
        }
        if std::mem::take(&mut self.bank_panel.frontend.dirty_open) {
            self.bank_panel.frontend.open_file = false;
            self.bank_panel.frontend.restore_open = true;
            return true;
        }
        if std::mem::take(&mut self.bank_panel.frontend.open_file) {
            self.bank_panel.frontend.restore_open = true;
            return true;
        }
        if std::mem::take(&mut self.bank_panel.frontend.new_scheme) {
            self.bank_panel.frontend.restore_save_as = true;
            return true;
        }
        if std::mem::take(&mut self.bank_panel.frontend.delete) {
            self.bank_panel.frontend.restore_delete = true;
            return true;
        }
        if self.bank_panel.frontend.more {
            self.bank_panel.frontend.more = false;
            self.bank_panel.frontend.restore_more = true;
            return true;
        }
        false
    }

    pub(in crate::desktop) fn original_bank_editor(&mut self, ui: &mut ui::Ui) -> bool {
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::SoundBanks) | View::LibraryFeature(EditorKind::SoundBanks)
        ) || self.menu_panel.original_texture(227).is_none()
        {
            return false;
        }
        self.finish_bank_job_error();
        if self.bank_panel.overwrite_target.is_none() {
            self.bank_panel.frontend.staged_overwrite = None;
        }
        if !self.bank_panel.initialized && !self.worker.busy() {
            self.load_bank_library();
        }
        self.refresh_bank_presentation(ui.ctx());
        self.restore_bank_wave_directory();
        let modal = self.bank_panel.back_prompt
            || self.bank_panel.overwrite_target.is_some()
            || self.bank_panel.frontend.metadata.is_some()
            || self.bank_panel.frontend.sound_file
            || self.bank_panel.frontend.open_file
            || self.bank_panel.frontend.dirty_open;
        if !modal
            && !self.bank_panel.frontend.more
            && !self.bank_panel.frontend.delete
            && !self.bank_panel.frontend.new_scheme
        {
            if std::mem::take(&mut self.bank_panel.restore_bank_focus)
                && let Some(id) = self.bank_panel.last_focus
            {
                ui.ctx().memory_mut(|memory| memory.request_focus(id));
            }
            self.bank_panel.last_focus = ui.ctx().memory(|memory| memory.focused());
        }
        ui::CentralPanel::default()
            .frame(ui::Frame::NONE.fill(ui::Color32::BLACK))
            .show(ui, |ui| {
                let viewport = ui.available_size();
                let baseline = ui::vec2(636.0, 431.0);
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
                            "original-bank-editor",
                            |ui| {
                                if modal
                                    || self.bank_panel.frontend.more
                                    || self.bank_panel.frontend.delete
                                    || self.bank_panel.frontend.new_scheme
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
                                if controls::button(
                                    ui,
                                    rect(origin, 8.0, 5.0, 66.0, 22.0),
                                    "bank-back",
                                    "Back",
                                    true,
                                    false,
                                )
                                .clicked()
                                {
                                    self.request_back();
                                }
                                controls::label(
                                    ui,
                                    rect(origin, 88.0, 7.0, 270.0, 20.0),
                                    "Sound banks",
                                );
                                if controls::button(
                                    ui,
                                    rect(origin, 375.0, 5.0, 249.0, 22.0),
                                    "bank-files",
                                    "Bank library, metadata and sound files",
                                    true,
                                    self.bank_panel.frontend.restore_more,
                                )
                                .clicked()
                                {
                                    self.bank_panel.frontend.more = true;
                                }
                                self.bank_panel.frontend.restore_more = false;
                                let client = self.bank_layout(102, ui::Pos2::ZERO).size([246, 176]);
                                let dialog = ui::Rect::from_min_size(
                                    origin + ui::vec2(129.0, 54.0),
                                    client + ui::vec2(8.0, 28.0),
                                );
                                controls::bevel(ui.painter(), dialog, false, Some(controls::GRAY));
                                // 0x405a0b mode 0: the user's own bitmap 130
                                // tiles the client area; labels stay transparent.
                                self.tile_bank_background(ui.painter(), dialog.shrink(2.0));
                                let title = self
                                    .bank_presentation()
                                    .and_then(|resources| resources.title())
                                    .unwrap_or_else(|| "Sound Configuration".to_owned());
                                controls::label(ui, rect(dialog.min, 7.0, 2.0, 360.0, 20.0), title);
                                self.original_bank_configuration(
                                    ui,
                                    dialog.min + ui::vec2(4.0, 24.0),
                                );
                                controls::at(
                                    ui,
                                    rect(origin, 119.0, 380.0, 490.0, 44.0),
                                    "original-bank-status",
                                    |ui| {
                                        let status =
                                            ui.add(ui::Label::new(&self.bank_panel.message).wrap());
                                        ui.ctx().accesskit_node_builder(status.id, |node| {
                                            node.set_live(ui::accesskit::Live::Polite);
                                            node.set_live_atomic();
                                        });
                                    },
                                );
                            },
                        );
                    });
            });
        self.original_bank_tools(ui.ctx());
        self.original_bank_files(ui.ctx());
        self.original_bank_metadata(ui.ctx());
        self.original_bank_sound_file(ui.ctx());
        self.show_bank_overwrite_prompt(ui.ctx());
        self.show_bank_back_prompt(ui.ctx());
        true
    }

    fn original_bank_configuration(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let layout = self.bank_layout(102, origin);
        layout.apply_font(ui);
        let busy = self.worker.busy();
        let selected = self.bank_panel.selected;
        controls::bevel(
            ui.painter(),
            layout.control(u32::MAX, [7, 7, 232, 43]),
            true,
            None,
        );
        let scheme_caption = self.bank_caption(Control::Scheme, "Scheme:");
        controls::label(ui, layout.control(1018, [13, 14, 46, 8]), scheme_caption);
        let mut next_bank = selected;
        let mut scheme_response = None;
        controls::at(
            ui,
            layout.closed_control(1001, [64, 12, 117, 65], 14),
            "original-bank-scheme",
            |ui| {
                let name = selected
                    .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
                    .map(|bank| bank.name())
                    .unwrap_or("Choose a user bank");
                let response = ui
                    .add_enabled_ui(!busy, |ui| {
                        ui::ComboBox::from_id_salt("original-bank-scheme-picker")
                            .selected_text(name)
                            .width((layout.control(1001, [64, 12, 117, 65]).width() - 9.0).max(1.0))
                            .show_ui(ui, |ui| {
                                for bank in self.bank_panel.editor.library().banks() {
                                    ui.selectable_value(
                                        &mut next_bank,
                                        Some(bank.id()),
                                        bank.name(),
                                    );
                                }
                            })
                            .response
                    })
                    .inner;
                response.widget_info(|| {
                    controls::choice_info("User bank to edit", response.enabled(), name)
                });
                controls::focus(ui, &response);
                layout.track(1001, &response);
                scheme_response = Some(response);
            },
        );
        if let Some(response) = &scheme_response {
            self.bank_hint(ui, response, Control::SchemeList);
        }
        if next_bank != selected {
            match self.bank_panel.commit_fields() {
                Ok(()) => {
                    // The original stops playback when the scheme changes.
                    self.stop_bank_preview();
                    self.bank_panel.select(next_bank, 0);
                }
                Err(error) => self.bank_panel.message = error,
            }
        }
        let can_copy = self.bank_panel.selected.is_some() || self.bank_catalogue.is_some();
        let save_as = self.bank_caption(Control::SaveAs, "Save as…");
        let response = controls::button(
            ui,
            layout.control(1002, [45, 30, 64, 14]),
            "bank-save-as",
            &save_as,
            !busy && can_copy,
            self.bank_panel.frontend.restore_save_as,
        );
        layout.track(1002, &response);
        self.bank_hint(ui, &response, Control::SaveAs);
        if response.clicked() {
            self.bank_panel.frontend.new_scheme = true;
        }
        self.bank_panel.frontend.restore_save_as = false;
        let delete = self.bank_caption(Control::Delete, "Delete…");
        let response = controls::button(
            ui,
            layout.control(1003, [127, 30, 64, 14]),
            "bank-delete",
            &delete,
            !busy && self.bank_panel.selected.is_some(),
            !busy && self.bank_panel.frontend.restore_delete,
        );
        layout.track(1003, &response);
        self.bank_hint(ui, &response, Control::Delete);
        if response.clicked() {
            self.bank_panel.frontend.delete = true;
        }
        if !busy {
            self.bank_panel.frontend.restore_delete = false;
        }
        let samples_caption = self.bank_caption(Control::Samples, "Samples:");
        controls::label(ui, layout.control(1016, [7, 53, 87, 8]), samples_caption);
        let list = layout.control(1005, [7, 64, 169, 105]);
        // The original owner-draw list box paints black between and below rows.
        controls::bevel(
            ui.painter(),
            list.expand(1.0),
            true,
            Some(ui::Color32::BLACK),
        );
        let mut phrases: Vec<_> = self
            .bank_panel
            .selected
            .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
            .map(|bank| samples::SampleRow::collect(bank, self.source.as_deref()))
            .unwrap_or_default();
        // 0x4019d0: the sorted list box orders rows by byte-wise name.
        samples::sort_rows(&mut phrases);
        let mut next_phrase = None;
        let mut play_phrase = false;
        let rows = layout.capture(ui, 1005, |ui| controls::at(ui, list, "original-bank-samples", |ui| {
            ui::ScrollArea::vertical().max_height(list.height()).auto_shrink([false, false]).show(ui, |ui| {
                let mut rows = Vec::new();
                ui.spacing_mut().item_spacing.y = 0.0;
                for sample in &phrases {
                    let response = samples::row(ui, sample, sample.index == self.bank_panel.phrase, !busy);
                    if response.clicked() {
                        next_phrase = Some(sample.index);
                        // 0x403050: a double-click plays the row.
                        play_phrase |= samples::double_click(ui, sample.index);
                    }
                    rows.push(response);
                }
                if let Some(index) = controls::list_navigation(ui, &rows) { next_phrase = Some(phrases[index].index); }
                controls::list_semantics(ui, "Bank samples", &rows, false);
                if self.bank_panel.selected.is_none() {
                    ui.visuals_mut().override_text_color = Some(ui::Color32::from_rgb(0, 255, 255));
                    ui.label("Create or choose a user bank through Bank library, metadata and sound files.");
                }
                rows
            }).inner
        }));
        if let Some(phrase) = next_phrase {
            match self.bank_panel.commit_fields() {
                Ok(()) => {
                    self.bank_panel.select(self.bank_panel.selected, phrase);
                    if play_phrase {
                        self.preview_bank_sound();
                    }
                }
                Err(error) => self.bank_panel.message = error,
            }
        }
        if let Some(list) = rows.iter().find(|row| row.hovered()) {
            self.bank_hint(ui, list, Control::SampleList);
        }
        for (index, row) in rows.iter().enumerate() {
            controls::selection_semantics(
                ui,
                row,
                self.bank_panel.phrase == phrases[index].index,
                false,
            );
        }
        let selected = self.bank_panel.selected;
        let has_phrase = selected
            .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
            .is_some_and(|bank| bank.phrases().get(self.bank_panel.phrase).is_some());
        // 0x404560: Play/Stop/Set need a selected sample; Restore only for a
        // sample that differs from the common default (the original's
        // replaced-sample flag), i.e. when Restore would change something.
        let user_sound = selected
            .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
            .and_then(|bank| {
                let phrase = bank.phrases().get(self.bank_panel.phrase)?;
                let default = AssetPath::parse(&format!(
                    "Data/Wav/{}/{}",
                    phrase.kind.directory(),
                    phrase.filename
                ))
                .ok()?;
                Some(bank.sound(phrase.kind, &phrase.filename) != Some(&Sound::Original(default)))
            })
            .unwrap_or(false);
        let mut disabled_focus = false;
        let selected_row = phrases
            .iter()
            .position(|row| row.index == self.bank_panel.phrase)
            .and_then(|index| rows.get(index))
            .map(|row| row.id);
        for (index, source_id, control, client, y, enabled) in [
            (0, 1007, Control::Play, "Play", 63, !busy && has_phrase),
            (1, 1010, Control::Stop, "Stop", 82, has_phrase),
            (2, 1008, Control::Set, "Set…", 101, !busy && has_phrase),
            (
                3,
                1020,
                Control::Restore,
                "Restore",
                120,
                !busy && has_phrase && user_sound,
            ),
            (4, 1, Control::Finish, "Finish", 155, !busy),
        ] {
            let label = self.bank_caption(control, client);
            let response = controls::button(
                ui,
                layout.control(source_id, [183, y, 56, 14]),
                ("original-bank-action", index),
                &label,
                enabled,
                index == 2 && !busy && self.bank_panel.frontend.restore_set,
            );
            layout.track(source_id, &response);
            self.bank_hint(ui, &response, control);
            disabled_focus |= !enabled && response.has_focus();
            if response.clicked() {
                match index {
                    0 => self.preview_bank_sound(),
                    1 => self.stop_bank_preview(),
                    2 => self.bank_panel.frontend.sound_file = true,
                    3 => {
                        if let Err(error) = self
                            .bank_panel
                            .editor
                            .restore_default_sound(selected.unwrap(), self.bank_panel.phrase)
                        {
                            self.bank_panel.message = error;
                        }
                    }
                    _ => self.request_back(),
                }
            }
        }
        if !busy {
            self.bank_panel.frontend.restore_set = false;
        }
        // Focus repair: a control that just became disabled hands focus to
        // the selected sample row.
        if disabled_focus && let Some(row) = selected_row {
            ui.ctx().memory_mut(|memory| memory.request_focus(row));
        }
        layout.finish(ui);
    }

    /// Reload the user's BankEditor.exe presentation when the data folder or
    /// the selected original language changes. Missing resources keep the
    /// client presentation.
    fn refresh_bank_presentation(&mut self, ctx: &ui::Context) {
        let key = (
            self.source
                .as_ref()
                .map_or(0, |source| Arc::as_ptr(source) as usize),
            self.menu_panel.original_language(),
        );
        if self
            .bank_panel
            .presentation
            .as_ref()
            .is_some_and(|p| p.key == key)
        {
            return;
        }
        let resources = self
            .source
            .as_ref()
            .and_then(|source| resources::BankEditorResources::load(source.as_ref(), key.1).ok());
        let background = resources
            .as_ref()
            .and_then(|resources| resources.background.as_ref())
            .map(|image| {
                ctx.load_texture(
                    "original-bank-background",
                    ui::ColorImage::from_rgba_unmultiplied(
                        [image.width, image.height],
                        &image.rgba,
                    ),
                    ui::TextureOptions {
                        wrap_mode: ui::TextureWrapMode::Repeat,
                        ..ui::TextureOptions::NEAREST
                    },
                )
            });
        self.bank_panel.presentation = Some(super::Presentation {
            key,
            resources,
            background,
        });
    }

    fn bank_presentation(&self) -> Option<&resources::BankEditorResources> {
        self.bank_panel.presentation.as_ref()?.resources.as_ref()
    }

    fn bank_layout(&self, id: u16, origin: ui::Pos2) -> Layout {
        Layout::from_template(
            self.bank_presentation()
                .and_then(|resources| resources.template(id)),
            origin,
        )
    }

    fn bank_caption(&self, control: Control, client: &str) -> String {
        self.bank_presentation().map_or_else(
            || client.to_owned(),
            |resources| resources.caption(control, client).into_owned(),
        )
    }

    fn tile_bank_background(&self, painter: &ui::Painter, area: ui::Rect) {
        let Some(texture) = self
            .bank_panel
            .presentation
            .as_ref()
            .and_then(|p| p.background.as_ref())
        else {
            return;
        };
        let tile = texture.size_vec2();
        let uv = ui::Rect::from_min_size(
            ui::Pos2::ZERO,
            ui::vec2(area.width() / tile.x, area.height() / tile.y),
        );
        painter.image(texture.id(), area, uv, ui::Color32::WHITE);
    }

    /// The original tooltip: the control's string-table hint, shown after the
    /// common-controls initial delay beside the pointer, and always exposed
    /// to assistive technology.
    pub(super) fn bank_hint(&self, ui: &ui::Ui, response: &ui::Response, control: Control) {
        let Some(text) = self.bank_presentation().and_then(|r| r.hint(control)) else {
            return;
        };
        let text = text.to_owned();
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(text.clone()));
        let key = response.id.with("original-bank-hint");
        let now = ui.input(|input| input.time);
        if !response.hovered() {
            ui.ctx().data_mut(|data| data.remove::<f64>(key));
            return;
        }
        let since = ui.ctx().data_mut(|data| {
            let since = data.get_temp::<f64>(key).unwrap_or(now);
            data.insert_temp(key, since);
            since
        });
        if now - since < HINT_DELAY_SECONDS {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(HINT_DELAY_SECONDS));
            return;
        }
        let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) else {
            return;
        };
        let painter = ui
            .ctx()
            .layer_painter(ui::LayerId::new(ui::Order::Tooltip, key));
        let galley =
            painter.layout_no_wrap(text, controls::font_roles::font_id(), ui::Color32::BLACK);
        let area = ui::Rect::from_min_size(
            pointer + ui::vec2(0.0, 20.0),
            galley.size() + ui::vec2(8.0, 4.0),
        );
        painter.rect_filled(area, 0.0, HINT_FILL);
        painter.rect_stroke(
            area,
            0.0,
            ui::Stroke::new(1.0, ui::Color32::BLACK),
            ui::StrokeKind::Inside,
        );
        painter.galley(area.min + ui::vec2(4.0, 2.0), galley, ui::Color32::BLACK);
    }

    fn original_bank_tools(&mut self, ctx: &ui::Context) {
        if !matches!(
            self.shell.view(),
            View::Editor(EditorKind::SoundBanks) | View::LibraryFeature(EditorKind::SoundBanks)
        ) {
            return;
        }
        if self.bank_panel.frontend.new_scheme {
            let response =
                ui::Modal::new(ui::Id::new("original-bank-new-scheme")).show(ctx, |ui| {
                    let imported = self
                        .bank_presentation()
                        .and_then(|r| r.template(144))
                        .is_some();
                    let declaration = self.bank_layout(144, ui::Pos2::ZERO);
                    declaration.apply_font(ui);
                    let (body, _) = ui.allocate_exact_size(
                        if imported {
                            declaration.size([186, 55])
                        } else {
                            ui::vec2(279.0, 95.0)
                        },
                        ui::Sense::hover(),
                    );
                    let layout = self.bank_layout(144, body.min);
                    controls::label(ui, layout.control(1015, [7, 7, 150, 8]), "Scheme name:");
                    let mut enter = false;
                    layout.at(ui, 1014, [7, 17, 172, 12], |ui| {
                        let previous = self.bank_panel.frontend.scheme_name.clone();
                        let response = ui.add_enabled(
                            !self.worker.busy(),
                            ui::TextEdit::singleline(&mut self.bank_panel.frontend.scheme_name)
                                .desired_width(ui.available_width())
                                .char_limit(32),
                        );
                        response.widget_info(|| {
                            controls::text_info(
                                "New sound-bank scheme name",
                                response.enabled(),
                                &previous,
                                &self.bank_panel.frontend.scheme_name,
                            )
                        });
                        controls::focus(ui, &response);
                        if imported {
                            controls::default_focus(ui, &response);
                        }
                        if !self.worker.busy()
                            && response.has_focus()
                            && layout.default_button().is_none_or(|id| id == 1)
                        {
                            enter = ui.input_mut(|input| {
                                input.consume_key(ui::Modifiers::NONE, ui::Key::Enter)
                            });
                        }
                    });
                    let actions = if imported {
                        let create = controls::button(
                            ui,
                            layout.control(1, [109, 34, 50, 14]),
                            "original-new-bank-create",
                            "OK",
                            !self.worker.busy(),
                            false,
                        );
                        create.widget_info(|| {
                            ui::WidgetInfo::labeled(
                                ui::WidgetType::Button,
                                create.enabled(),
                                "Create scheme",
                            )
                        });
                        let cancel = controls::button(
                            ui,
                            layout.control(2, [27, 34, 50, 14]),
                            "original-new-bank-cancel",
                            "Cancel",
                            true,
                            false,
                        );
                        cancel.widget_info(|| {
                            ui::WidgetInfo::labeled(
                                ui::WidgetType::Button,
                                cancel.enabled(),
                                "Cancel new scheme",
                            )
                        });
                        layout.track(1, &create);
                        layout.track(layout.cancel_button().unwrap_or(2), &cancel);
                        (create.clicked() || enter, cancel.clicked())
                    } else {
                        controls::at(
                            ui,
                            rect(body.min, 10.0, 64.0, 259.0, 22.0),
                            "original-new-bank-actions",
                            |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    let cancel = bank_button(ui, "Cancel new scheme");
                                    controls::default_focus(ui, &cancel);
                                    let create =
                                        bank_enabled(ui, !self.worker.busy(), "Create scheme");
                                    (create.clicked() || enter, cancel.clicked())
                                })
                                .inner
                            },
                        )
                    };
                    layout.finish(ui);
                    ui.add(ui::Label::new(&self.bank_panel.message).wrap());
                    actions
                });
            if response.inner.0 {
                let name = self.bank_panel.frontend.scheme_name.clone();
                match self.submit_original_bank_save_as(&name) {
                    Ok(()) => {
                        self.bank_panel.frontend.new_scheme = false;
                        self.bank_panel.frontend.restore_save_as = true;
                    }
                    Err(error) => self.bank_panel.message = error,
                }
            } else if response.inner.1 || response.should_close() {
                self.bank_panel.frontend.new_scheme = false;
                self.bank_panel.frontend.restore_save_as = true;
            }
        }
        if self.bank_panel.frontend.delete {
            let name = self
                .bank_panel
                .selected
                .and_then(|id| self.bank_panel.editor.library().bank(id).ok())
                .map(|bank| bank.name().to_owned())
                .unwrap_or_default();
            let response = ui::Modal::new(ui::Id::new("original-bank-delete")).show(ctx, |ui| {
                controls::classic_style(ui);
                ui.label(format!("Remove user bank {name} from the working library?"));
                ui.label(
                    "Saving the library commits this change. Original sounds remain available.",
                );
                let remove =
                    ui.add_enabled(!self.worker.busy(), ui::Button::new("Remove user bank"));
                let keep = ui.button("Keep user bank");
                controls::default_focus(ui, &keep);
                (remove.clicked(), keep.clicked())
            });
            if response.inner.0 {
                if let Some(id) = self.bank_panel.selected {
                    match self.bank_panel.editor.delete(id) {
                        Ok(()) => {
                            self.bank_panel.select(None, 0);
                            self.bank_panel.frontend.restore_more = true;
                        }
                        Err(error) => {
                            self.bank_panel.message = error;
                            self.bank_panel.frontend.restore_delete = true;
                        }
                    }
                }
                self.bank_panel.frontend.delete = false;
            } else if response.inner.1 || response.should_close() {
                self.bank_panel.frontend.delete = false;
                self.bank_panel.frontend.restore_delete = true;
            }
        }
    }

    fn submit_original_bank_save_as(&mut self, name: &str) -> Result<(), String> {
        if self.worker.busy() {
            return Err("Wait for the current bank operation.".to_owned());
        }
        validate_bank_name(name)?;
        let mut editor = self.bank_panel.editor.clone();
        if self.bank_panel.fields_changed
            && let Some(id) = self.bank_panel.selected
        {
            editor.edit_metadata(
                id,
                &self.bank_panel.name,
                self.bank_panel.phrase,
                &self.bank_panel.phrase_name,
                &self.bank_panel.description,
            )?;
        }
        let id = if let Some(source) = self.bank_panel.selected {
            if let Some(target) = editor
                .library()
                .banks()
                .iter()
                .find(|bank| bank.name().eq_ignore_ascii_case(name))
                .map(|bank| bank.id())
            {
                if target == source {
                    return Err("Choose a different name for the copied scheme.".to_owned());
                }
                self.bank_panel.frontend.staged_overwrite = Some(StagedOverwrite {
                    before: self.bank_panel.editor.library().clone(),
                    editor,
                    selected: self.bank_panel.selected,
                    phrase: self.bank_panel.phrase,
                    fields: (
                        self.bank_panel.name.clone(),
                        self.bank_panel.phrase_name.clone(),
                        self.bank_panel.description.clone(),
                    ),
                    source: self.source.clone(),
                    root: self.selected_root.clone(),
                    discovery_revision: self.discovery_revision,
                });
                self.bank_panel.overwrite_target = Some((source, target));
                self.bank_panel.back_prompt_fresh = true;
                return Ok(());
            }
            editor.duplicate(source, name)?
        } else {
            editor.create(name, self.bank_catalogue.as_deref().ok_or("Load a speech cue catalogue through Bank library, metadata and sound files first.")?, &self.bank_directory)?
        };
        self.bank_panel.editor = editor;
        let phrase = if self.bank_panel.selected.is_some() {
            self.bank_panel.phrase
        } else {
            0
        };
        self.bank_panel.select(Some(id), phrase);
        self.bank_panel.message =
            "User scheme created. Save the library to retain it after restart.".to_owned();
        Ok(())
    }

    pub(in crate::desktop::bank_editor) fn confirm_original_bank_copy_over(
        &mut self,
        source: u64,
        target: u64,
    ) -> Result<(), String> {
        let Some(mut staged) = self.bank_panel.frontend.staged_overwrite.take() else {
            return self.bank_panel.editor.copy_over(source, target);
        };
        if !ownership::same_source(&staged.source, &self.source)
            || staged.root != self.selected_root
            || staged.discovery_revision != self.discovery_revision
            || self.bank_panel.editor.library() != &staged.before
            || self.bank_panel.selected != staged.selected
            || self.bank_panel.phrase != staged.phrase
            || staged.fields
                != (
                    self.bank_panel.name.clone(),
                    self.bank_panel.phrase_name.clone(),
                    self.bank_panel.description.clone(),
                )
        {
            return Err(
                "Bank or metadata changed. Open Save as again before replacing it.".to_owned(),
            );
        }
        staged.editor.copy_over(source, target)?;
        self.bank_panel.editor = staged.editor;
        self.bank_panel.fields_changed = false;
        Ok(())
    }
}
