//! Original Home Credits dispatch7 creates302 and reads Data/About.rtf.
//! The supplied reference file contains patch notes. The real data remains
//! external; this route does not invent a credits list or a replacement manual.
use super::*;
use crate::frontend_menu::document::Document;

mod layout;
mod projection;

// The native vertical ScrollArea paints its fixed eight-point track over
// the content viewport. Keep source text clear of that same track.
const DOCUMENT_SCROLLBAR_WIDTH: f32 = 8.0;

struct Request {
    source: Arc<NativeDirectory>,
    root: Option<PathBuf>,
    discovery_revision: u64,
    id: u64,
}

#[derive(Default)]
pub(super) struct AboutPanel {
    pub(super) open: bool,
    document: Option<Arc<Document>>,
    pending: Option<Request>,
    sequence: u64,
    // Changes only when a matching document is accepted, preserving viewport
    // and selection identity while Reload is pending, cancelled or fails.
    document_revision: u64,
    message: String,
    // Derived renderer diagnostics; never part of the accepted document/cache.
    layout_notice: String,
}

impl DesktopShell {
    pub(super) fn reset_frontend_about(&mut self) {
        if self.menu_panel.about.pending.take().is_some() {
            self.worker.cancel();
        }
        self.menu_panel.about.document = None;
        self.menu_panel.about.message =
            "The selected data folder changed. Load its supplied About document.".to_owned();
    }

    pub(super) fn open_frontend_about(&mut self) {
        self.menu_panel.about.open = true;
        if self.menu_panel.about.document.is_none() {
            self.load_frontend_about();
        }
    }

    fn load_frontend_about(&mut self) {
        if self
            .menu_panel
            .original_string(3500)
            .is_some_and(|name| !name.eq_ignore_ascii_case("\\about.rtf"))
        {
            self.menu_panel.about.message = "This frontend profile names an unsupported About document. Reimport the supported frontend resources; accepted text is retained.".to_owned();
            return;
        }
        if self.worker.busy() {
            self.menu_panel.about.message =
                "Another data operation is finishing. Retry when it has completed.".to_owned();
            return;
        }
        let Some(source) = self.source.clone() else {
            self.menu_panel.about.message =
                "Choose your original data folder in Settings to read Data/About.rtf.".to_owned();
            return;
        };
        let Some(id) = self.menu_panel.about.sequence.checked_add(1) else {
            self.menu_panel.about.message =
                "The document request limit has been reached. Restart to load another document."
                    .to_owned();
            return;
        };
        match self.worker.frontend_about(source.clone(), id) {
            Ok(()) => {
                self.menu_panel.about.sequence = id;
                self.worker.bind_owner(self.job_owner_stamp());
                self.menu_panel.about.pending = Some(Request {
                    source,
                    id,
                    root: self.selected_root.clone(),
                    discovery_revision: self.discovery_revision,
                });
                self.menu_panel.about.message = "Loading supplied About document…".to_owned();
            }
            Err(error) => self.menu_panel.about.message = error,
        }
    }

    fn cancel_frontend_about(&mut self) {
        // Only this modal's outstanding operation may be cancelled. An unrelated
        // bank/save/source operation continues when this modal opens or closes.
        if self.menu_panel.about.pending.take().is_some() {
            self.worker.cancel();
            self.menu_panel.about.message =
                "Document loading cancelled. Accepted text is retained.".to_owned();
        }
    }

    pub(super) fn note_frontend_about_completion(&mut self, result: &WorkerPoll) {
        if self.menu_panel.about.pending.is_none() {
            return;
        }
        match result {
            WorkerPoll::Finished(Err(error)) => {
                self.menu_panel.about.pending = None;
                self.menu_panel.about.message =
                    format!("About document could not be loaded: {error}");
            }
            WorkerPoll::Cancelled => {
                self.menu_panel.about.pending = None;
                self.menu_panel.about.message =
                    "Document loading cancelled. Retry when the data operation has finished."
                        .to_owned();
            }
            _ => {}
        }
    }

    pub(in crate::desktop) fn accept_frontend_about(&mut self, document: Document, request: u64) {
        // A stale completion must not consume a newer modal's request.
        if self
            .menu_panel
            .about
            .pending
            .as_ref()
            .is_none_or(|pending| pending.id != request)
        {
            return;
        }
        let pending = self
            .menu_panel
            .about
            .pending
            .take()
            .expect("matching document request");
        if !self.menu_panel.about.open
            || self.selected_root != pending.root
            || self.discovery_revision != pending.discovery_revision
            || !self
                .source
                .as_ref()
                .is_some_and(|source| Arc::ptr_eq(source, &pending.source))
        {
            self.menu_panel.about.message = "Document result belongs to a previous data folder or closed dialog. Previous setup retained.".to_owned();
            return;
        }
        self.menu_panel.about.document = Some(Arc::new(document));
        self.menu_panel.about.document_revision = request;
        self.menu_panel.about.message = "Supplied About document loaded.".to_owned();
    }

    pub(super) fn original_frontend_about(&mut self, ctx: &ui::Context) {
        if !self.menu_panel.about.open {
            return;
        }
        let response = ui::Modal::new(ui::Id::new("original-supplied-about-document"))
            .frame(ui::Frame::NONE).backdrop_color(ui::Color32::BLACK).show(ctx, |ui| {
            let declaration = dialog_geometry::Layout::new(&self.menu_panel, 302, ui::Pos2::ZERO);
            let frame = dialog_geometry::Layout::new(&self.menu_panel, 102, ui::Pos2::ZERO);
            declaration.apply_font(ui);
            let preferred_size = frame.size([424, 265]);
            // Preserve the selected original frame when it fits. Portable
            // Reload/Cancel/Back and diagnostics live BELOW it, never over the
            // speech footer. Enlarged/small windows retain a compact action row.
            let available = (ui.ctx().content_rect().size() - ui::vec2(4.0, 4.0))
                .max(ui::vec2(120.0, 120.0));
            let compact_actions = available.x.min(preferred_size.x) < 400.0;
            let action_row_height = ui.painter().layout_no_wrap(
                "Ag".to_owned(), ui::TextStyle::Button.resolve(ui.style()),
                ui.visuals().text_color(),
            ).size().y + 2.0 * ui.spacing().button_padding.y;
            let action_row_height = action_row_height.max(ui.spacing().interact_size.y);
            let action_height = if compact_actions {
                2.0 * action_row_height + ui.spacing().item_spacing.y
            } else { action_row_height.max(24.0) };
            let status_height = ui.painter().layout_no_wrap("M".to_owned(),
                ui::TextStyle::Body.resolve(ui.style()), ui::Color32::WHITE).size().y.max(18.0);
            let extension_height = action_height + status_height + 4.0;
            let size = ui::vec2(available.x.min(preferred_size.x),
                (available.y - extension_height).max(72.0).min(preferred_size.y));
            // This original canvas plus portable actions owns its complete
            // screen-fitted rectangle. The generic modal's default12px inset
            // is for ordinary dialogs and cannot offset this full-size page.
            let group_size = size + ui::vec2(0.0, extension_height);
            let ppp = ui.ctx().pixels_per_point();
            let origin = ((ui.ctx().content_rect().center() - group_size * 0.5) * ppp).round() / ppp;
            let container = ui::Rect::from_min_size(origin, group_size);
            ui.advance_cursor_after_rect(container);
            let canvas = ui::Rect::from_min_size(container.min, size);
            let title = self.menu_panel.original_string(3512).unwrap_or("Credits");
            ui.ctx().accesskit_node_builder(ui.response().id, |node| { node.set_label(title); });
            self.menu_panel.paint_background(ui.painter(), 227, canvas.min);
            // These portable172 controls and their white diagnostic text lived
            // on the black backdrop below the original canvas. Retain that
            // exact region/palette while extending only its surrounding art.
            ui.painter().rect_filled(
                ui::Rect::from_min_max(canvas.left_bottom(), container.right_bottom()),
                0.0,
                ui::Color32::BLACK,
            );
            let painter = ui.painter().with_clip_rect(canvas);
            self.menu_panel.image(&painter, 227, canvas.min + ui::vec2(0.0, -23.0));
            self.menu_panel.image(&painter, 249, canvas.min + ui::vec2(3.0, 5.0));
            //302 has no resource controls.4071ca creates one read-only
            //RichEdit dynamically with a literal5px inset.102/1302 supplies
            //its page origin; the retained native child-client correction is
            //(0,+2), with one pixel removed from302's projected client size.
            //Together these keep the observed(8,31)..(627,360) fallback pane.
            let frame = dialog_geometry::Layout::new(&self.menu_panel, 102, canvas.min);
            let page_origin = frame.control(1302, [2, 15, 419, 218]).min + ui::vec2(0.0, 2.0);
            let page_size = (declaration.size([420, 209]) - ui::vec2(1.0, 1.0)
                + size - preferred_size).max(ui::vec2(11.0, 11.0));
            let text_rect = ui::Rect::from_min_size(page_origin, page_size).shrink(5.0);
            controls::bevel(&painter, text_rect, true, Some(ui::Color32::WHITE));
            let document = self.menu_panel.about.document.clone();
            let mut layout_notice = String::new();
            controls::at(ui, text_rect.shrink(2.0), "original-credits-text", |ui| {
                if let Some(document) = document {
                    ui::ScrollArea::vertical()
                        .id_salt(("frontend-about-text", self.menu_panel.about.document_revision))
                        .max_height((text_rect.height() - 4.0).max(1.0))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.visuals_mut().override_text_color = Some(ui::Color32::BLACK);
                            // A single immutable TextBuffer retains real text
                            // selection/copy across source paragraph boundaries.
                            // The shared font engine supplies the SAME geometry
                            // to paint, cursor hit testing and keyboard movement.
                            let mut text = document.text.as_str();
                            let mut layouter = |ui: &ui::Ui, _: &dyn ui::TextBuffer, width: f32| {
                                match layout::document(ui, &document, width) {
                                    Ok(layout) => {
                                        layout_notice = layout.diagnostics.join(" ");
                                        layout.galley
                                    }
                                    Err(error) => {
                                        // Keep the accepted text selectable if
                                        // its formatting is outside this view.
                                        // Explain the fallback; never invent
                                        // font metrics or mutate accepted data.
                                        layout_notice = format!("Document formatting unavailable: {error} Plain text retained.");
                                        ui.fonts_mut(|fonts| fonts.layout(
                                            document.text.clone(), ui::FontId::proportional(16.0),
                                            ui::Color32::BLACK, width,
                                        ))
                                    }
                                }
                            };
                            let response = ui.add(ui::TextEdit::multiline(&mut text)
                                .id_salt(("about-document", self.menu_panel.about.document_revision))
                                .desired_width((ui.available_width() - DOCUMENT_SCROLLBAR_WIDTH).max(1.0)).desired_rows(1)
                                .frame(false).layouter(&mut layouter));
                            // Retain the actual multiline TextEdit role,
                            // selection children and text value. A second
                            // generic WidgetInfo would replace it with the
                            // backend's single-line TextInput role.
                            ui.ctx().accesskit_node_builder(response.id, |node| {
                                node.set_label("Supplied About text");
                                node.set_read_only();
                            });
                            // The full document exceeds its viewport by design.
                            // Centering that complete response on every focused
                            // visit would override wheel and caret navigation.
                            if response.has_focus() {
                                painter.rect_stroke(text_rect.shrink(1.0), 0.0,
                                    ui::Stroke::new(1.0, ui::Color32::BLACK),
                                    ui::StrokeKind::Inside);
                            }
                        });
                } else {
                    ui.label("The supplied About document will appear here.");
                }
            });
            self.menu_panel.about.layout_notice = layout_notice;
            let toolbar = ui::Rect::from_min_size(canvas.min + ui::vec2(8.0, size.y + 2.0),
                ui::vec2(size.x - 16.0, action_height));
            let back = controls::at(ui, toolbar, "original-credits-actions", |ui| {
                let actions = |ui: &mut ui::Ui| {
                    let load = if self.menu_panel.about.pending.is_some() {
                        let cancel = ui.button("Cancel loading");
                        if cancel.clicked() { self.cancel_frontend_about(); }
                        cancel
                    } else {
                        let reload = ui.add_enabled(!self.worker.busy() && self.source.is_some(), ui::Button::new("Reload About document"));
                        if reload.clicked() { self.load_frontend_about(); }
                        reload
                    };
                    controls::focus(ui, &load);
                    let back = ui.button(if self.frontend_help_open() { "Back to Help" } else { "Back to main menu" });
                    controls::focus(ui, &back);
                    //302 declares no native default/cancel controls. This
                    //portable return action keeps its own focus/Escape owner;
                    //the dynamic document and extensions acquire no template IDs.
                    controls::default_focus(ui, &back);
                    back.clicked()
                };
                if compact_actions { ui.vertical(actions).inner } else { ui.horizontal(actions).inner }
            });
            controls::at(ui, ui::Rect::from_min_size(canvas.min + ui::vec2(8.0, size.y + action_height + 4.0),
                ui::vec2(size.x - 16.0, status_height)), "original-credits-status", |ui| {
                let message = if self.menu_panel.original_texture(249).is_none() {
                    format!("{} Credits artwork is missing; reimport frontend resources in Settings.", self.menu_panel.about.message)
                } else { self.menu_panel.about.message.clone() };
                let message = if self.menu_panel.about.layout_notice.is_empty() { message }
                    else { format!("{message} {}", self.menu_panel.about.layout_notice) };
                // Keep one measured row visible below the original footer.
                // The complete diagnostic remains in the semantic live label
                // and hover text; no provider error is silently discarded.
                let rect = ui.max_rect();
                let mut job = ui::text::LayoutJob::default();
                job.wrap.max_width = rect.width().max(1.0);
                job.wrap.max_rows = 1;
                job.append(&message, 0.0, ui::TextFormat {
                    font_id: ui::TextStyle::Body.resolve(ui.style()),
                    color: ui::Color32::WHITE,
                    ..Default::default()
                });
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                ui.painter().with_clip_rect(rect).galley(rect.min, galley, ui::Color32::WHITE);
                let status = ui.interact(rect, ui.id().with("status"), ui::Sense::hover());
                status.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &message));
                ui.ctx().accesskit_node_builder(status.id, |node| {
                    node.set_live(ui::accesskit::Live::Polite);
                    node.set_live_atomic();
                });
                status.on_hover_text(&message);
            });
            back
        });
        if response.inner || response.should_close() {
            self.cancel_frontend_about();
            self.menu_panel.about.open = false;
            self.menu_panel.restore_action = Some(Action::Credits);
        }
    }
}
