//! Popups, combo boxes, modals and floating windows on foreground layers.
use super::*;

#[derive(Clone, Copy)]
struct PopupState {
    anchor: Id,
}
pub struct Popup;
impl Popup {
    pub fn is_any_open(ctx: &Context) -> bool {
        ctx.data(|d| d.get_temp::<PopupState>(Id::new("w2-ui-popup")))
            .is_some()
    }
    pub fn close_all(ctx: &Context) {
        if let Some(state) = ctx.data(|d| d.get_temp::<PopupState>(Id::new("w2-ui-popup"))) {
            ctx.release_modal_layer(LayerId::new(
                Order::Foreground,
                state.anchor.with("popup-layer"),
            ));
            ctx.memory_mut(|m| m.request_focus(state.anchor));
            ctx.accesskit_node_builder(state.anchor, |node| node.set_expanded(false));
        }
        ctx.data_mut(|d| d.remove::<PopupState>(Id::new("w2-ui-popup")));
    }
    pub(crate) fn anchor(ctx: &Context) -> Option<Id> {
        ctx.data(|d| d.get_temp::<PopupState>(Id::new("w2-ui-popup")))
            .map(|s| s.anchor)
    }
}
pub struct ComboBox {
    id: Id,
    label: Option<String>,
    selected: WidgetText,
    width: Option<f32>,
}
impl ComboBox {
    pub fn is_open(ctx: &Context, id: Id) -> bool {
        Popup::anchor(ctx) == Some(id)
    }
    pub fn from_id_salt(salt: impl Hash) -> Self {
        Self {
            id: Id::new(salt),
            label: None,
            selected: "".into(),
            width: None,
        }
    }
    pub fn from_label(label: impl Into<WidgetText>) -> Self {
        let label = label.into();
        Self {
            id: Id::new(&label.text),
            label: Some(label.text.clone()),
            selected: label,
            width: None,
        }
    }
    pub fn selected_text(mut self, text: impl Into<WidgetText>) -> Self {
        self.selected = text.into();
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    pub fn show_ui<R>(
        self,
        ui: &mut Ui,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        let id = ui.id().with(self.id);
        let width = self
            .width
            .unwrap_or(ui.spacing().combo_width)
            .min(ui.available_width())
            .max(1.0);
        let caption = self.selected.text.clone();
        let padding = ui.spacing().button_padding;
        let galley = self.selected.into_galley(
            ui,
            Some(TextWrapMode::Truncate),
            (width - padding.x * 2.0 - ui.spacing().icon_width).max(1.0),
            TextStyle::Button,
        );
        let height = (galley.size().y + padding.y * 2.0).max(ui.spacing().interact_size.y);
        let (_, rect) = ui.allocate_space(vec2(width, height));
        let mut response = ui.interact(rect, id, Sense::click());
        let open = Popup::anchor(ui.ctx()) == Some(id);
        if response.clicked() {
            if open {
                Popup::close_all(ui.ctx());
            } else {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(Id::new("w2-ui-popup"), PopupState { anchor: id }));
                response.request_focus();
            }
        }
        ui.painter().rect(
            rect,
            CornerRadius::ZERO,
            ui.visuals().widgets.inactive.bg_fill,
            ui.visuals().widgets.inactive.bg_stroke,
            StrokeKind::Inside,
        );
        let text_rect = rect.shrink2(padding);
        ui.painter_at(text_rect).galley(
            pos2(text_rect.min.x, rect.center().y - galley.size().y / 2.0),
            galley,
            ui.visuals().text_color(),
        );
        let arrow = pos2(
            rect.max.x - padding.x - ui.spacing().icon_width / 2.0,
            rect.center().y,
        );
        ui.painter().add(Shape::convex_polygon(
            vec![
                arrow + vec2(-4.0, -2.0),
                arrow + vec2(4.0, -2.0),
                arrow + vec2(0.0, 3.0),
            ],
            ui.visuals().text_color(),
            Stroke::NONE,
        ));
        response.widget_info(|| WidgetInfo {
            typ: WidgetType::ComboBox,
            enabled: response.enabled(),
            // The current selection is a value. An external labelled_by
            // relationship supplies the name for an otherwise unnamed picker.
            label: self.label,
            current_text_value: Some(caption),
            ..WidgetInfo::default()
        });
        let expanded = Popup::anchor(ui.ctx()) == Some(id);
        ui.ctx()
            .accesskit_node_builder(id, |n| n.set_expanded(expanded));
        let inner = if Popup::anchor(ui.ctx()) == Some(id) {
            let screen = ui.ctx().content_rect();
            let popup_height = (screen.max.y - rect.max.y - 4.0).clamp(80.0, 280.0);
            let top = if screen.max.y - rect.max.y < 80.0 {
                (rect.min.y - popup_height).max(screen.min.y)
            } else {
                rect.max.y
            };
            let popup_rect = Rect::from_min_size(
                pos2(rect.min.x.min(screen.max.x - width).max(screen.min.x), top),
                vec2(width, popup_height),
            );
            let layer = LayerId::new(Order::Foreground, id.with("popup-layer"));
            ui.ctx().set_modal_layer(layer);
            let painter = ui.ctx().painter(layer, screen);
            painter.rect(
                popup_rect,
                CornerRadius::ZERO,
                ui.visuals().window_fill,
                ui.visuals().widgets.inactive.bg_stroke,
                StrokeKind::Inside,
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id(id.with("popup"))
                    .max_rect(popup_rect.shrink(3.0))
                    .layer_id(layer),
            );
            child.set_clip_rect(popup_rect.intersect(screen));
            child.popup_anchor = Some(id);
            ui.ctx()
                .data_mut(|d| d.insert_temp(id.with("popup-rows"), Vec::<Id>::new()));
            let inner = ScrollArea::vertical()
                .max_height(popup_height - 6.0)
                .show(&mut child, add)
                .inner;
            let rows = ui
                .ctx()
                .data(|d| d.get_temp::<Vec<Id>>(id.with("popup-rows")))
                .unwrap_or_default();
            if !rows.is_empty() && Popup::anchor(ui.ctx()) == Some(id) {
                let focused = ui.ctx().memory(|m| m.focused());
                let current = rows
                    .iter()
                    .position(|row| Some(*row) == focused)
                    .unwrap_or(0);
                let target = ui.input_mut(|i| {
                    if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        Some((current + 1).min(rows.len() - 1))
                    } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        Some(current.saturating_sub(1))
                    } else if i.consume_key(Modifiers::NONE, Key::Home) {
                        Some(0)
                    } else if i.consume_key(Modifiers::NONE, Key::End) {
                        Some(rows.len() - 1)
                    } else {
                        None
                    }
                });
                if let Some(target) = target {
                    ui.ctx().memory_mut(|m| {
                        m.move_focus(FocusDirection::None);
                        m.request_focus(rows[target]);
                    });
                    if let Some(row) = ui.ctx().read_response(rows[target]) {
                        row.scroll_to_me(Some(Align::Center));
                    }
                } else if focused == Some(id) {
                    ui.ctx().memory_mut(|m| m.request_focus(rows[0]));
                }
            }
            let close = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
                || ui.input(|i| {
                    i.pointer.any_click()
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !popup_rect.contains(p) && !rect.contains(p))
                });
            if close {
                Popup::close_all(ui.ctx());
            }
            response.changed |= Popup::anchor(ui.ctx()) != Some(id);
            Some(inner)
        } else {
            // The open path creates one child UI for its floating content.
            // Reserve that same identity slot while closed so toggling this
            // popup cannot rename the parent's following command controls.
            ui.skip_ahead_auto_ids(1);
            None
        };
        InnerResponse { inner, response }
    }
}

pub struct Modal {
    id: Id,
    frame: Option<Frame>,
    backdrop: Color32,
    pub(super) preferred_rect: Option<Rect>,
}
#[derive(Clone, Copy)]
struct ModalPresence {
    last_seen_frame: u64,
    opening_frame: u64,
}

pub struct ModalResponse<R> {
    pub inner: R,
    pub response: Response,
    close: bool,
}
impl<R> ModalResponse<R> {
    pub fn should_close(&self) -> bool {
        self.close
    }
}
impl Modal {
    pub fn new(id: Id) -> Self {
        Self {
            id,
            frame: None,
            backdrop: Color32::from_rgba_unmultiplied(0, 0, 0, 160),
            preferred_rect: None,
        }
    }
    pub fn frame(mut self, frame: Frame) -> Self {
        self.frame = Some(frame);
        self
    }
    pub fn backdrop_color(mut self, color: Color32) -> Self {
        self.backdrop = color;
        self
    }
    pub fn show<R>(self, ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
        let screen = ctx.content_rect();
        let layer = LayerId::new(Order::Foreground, self.id);
        let frame_nr = ctx.cumulative_frame_nr();
        let presence_key = self.id.with("modal-presence");
        let opening_frame = ctx.data_mut(|data| {
            let opening_frame = data
                .get_temp::<ModalPresence>(presence_key)
                .filter(|presence| {
                    presence.last_seen_frame == frame_nr
                        || presence.last_seen_frame.saturating_add(1) == frame_nr
                })
                .map_or(frame_nr, |presence| presence.opening_frame);
            data.insert_temp(
                presence_key,
                ModalPresence {
                    last_seen_frame: frame_nr,
                    opening_frame,
                },
            );
            opening_frame
        });
        ctx.set_modal_layer(layer);
        let size_key = self.id.with("modal-size");
        let size = ctx
            .data(|d| d.get_temp::<Vec2>(size_key))
            .unwrap_or(vec2(480.0, 240.0))
            .min(screen.size() - vec2(24.0, 24.0))
            .max(vec2(1.0, 1.0));
        let pixels_per_point = ctx.pixels_per_point();
        let rect = self.preferred_rect.unwrap_or_else(|| {
            let min =
                ((screen.center() - size * 0.5) * pixels_per_point).round() / pixels_per_point;
            Rect::from_min_size(min, size)
        });
        let mut frame = self.frame.unwrap_or(Frame {
            fill: ctx.style().visuals.window_fill,
            stroke: ctx.style().visuals.widgets.inactive.bg_stroke,
            inner_margin: 12.0,
        });
        let painter = ctx.painter(layer, screen);
        painter.rect_filled(screen, CornerRadius::ZERO, self.backdrop);
        let backdrop = ctx.interact_layer(
            screen,
            screen,
            self.id.with("backdrop"),
            Sense {
                click: true,
                ..Sense::hover()
            },
            true,
            layer,
        );
        let background = painter.add(Shape::Noop);
        // A centered modal may grow down to the screen margin. Bounding its
        // height by the last fitted size would cap scrolling content there for
        // good, so a shorter page (a confirmation) would shrink it permanently.
        let max_rect = if self.preferred_rect.is_some() {
            rect
        } else {
            Rect::from_min_max(
                rect.min,
                pos2(rect.max.x, rect.max.y.max(screen.max.y - 12.0)),
            )
        };
        let mut ui = Ui::new(
            ctx.clone(),
            self.id,
            UiBuilder::new()
                .max_rect(max_rect.shrink(frame.inner_margin))
                .layer_id(layer),
        );
        ui.set_clip_rect(screen);
        let inner = add(&mut ui);
        if self.frame.is_none() {
            // The content can select a local theme without changing Context.
            // Resolve only default colors here; the original margin still owns
            // layout, and an explicitly supplied frame remains authoritative.
            frame.fill = ui.visuals().window_fill;
            frame.stroke = ui.visuals().widgets.inactive.bg_stroke;
        }
        let used = ui.min_rect.size() + vec2(frame.inner_margin * 2.0, frame.inner_margin * 2.0);
        let used = used.max(vec2(80.0, 32.0));
        let fitted = vec2(
            (used.x * pixels_per_point).ceil() / pixels_per_point,
            (used.y * pixels_per_point).ceil() / pixels_per_point,
        );
        ctx.data_mut(|d| d.insert_temp(size_key, fitted));
        let painted = ui.min_rect.expand(frame.inner_margin);
        ctx.memory_mut(|memory| memory.set_area_rect(self.id, painted));
        painter.set(
            background,
            Shape::Rect(RectShape {
                rect: painted,
                corner_radius: CornerRadius::ZERO,
                fill: frame.fill,
                stroke: frame.stroke,
                stroke_kind: StrokeKind::Inside,
            }),
        );
        let close = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            // The full-screen backdrop also sees a press/release that opened
            // this modal. That gesture belongs to its opener, even when another
            // layout pass renders the same modal again in this frame.
            || (opening_frame != frame_nr
                && backdrop.clicked()
                && backdrop
                    .interact_pointer_pos()
                    .is_some_and(|p| !painted.contains(p)));
        if close {
            ctx.data_mut(|data| data.remove::<ModalPresence>(presence_key));
        }
        ModalResponse {
            inner,
            response: ui.response(),
            close,
        }
    }
}

pub struct Window<'a> {
    title: String,
    id: Id,
    open: Option<&'a mut bool>,
    width: f32,
    max_width: f32,
    scroll: bool,
    resizable: bool,
}
impl<'a> Window<'a> {
    pub fn new(title: impl ToString) -> Self {
        let title = title.to_string();
        Self {
            id: Id::new(&title),
            title,
            open: None,
            width: 400.0,
            max_width: f32::INFINITY,
            scroll: false,
            resizable: true,
        }
    }
    pub fn id(mut self, id: Id) -> Self {
        self.id = id;
        self
    }
    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }
    pub fn default_width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = width;
        self
    }
    pub fn vscroll(mut self, scroll: bool) -> Self {
        self.scroll = scroll;
        self
    }
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }
    pub fn show<R>(
        mut self,
        ctx: &Context,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        if self.open.as_deref() == Some(&false) {
            return None;
        }
        let close;
        let title = self.title;
        let screen = ctx.content_rect();
        let key = self.id.with("window-geometry");
        let size = vec2(
            self.width
                .min(self.max_width)
                .min((screen.width() - 48.0).max(80.0)),
            (screen.height() * 0.6).max(120.0),
        );
        let mut geometry = ctx
            .data(|d| d.get_temp::<Rect>(key))
            .unwrap_or_else(|| Rect::from_center_size(screen.center(), size));
        geometry.max.x = geometry.min.x
            + geometry
                .width()
                .min(self.max_width)
                .min(screen.width())
                .max(80.0);
        let mut drag_delta = Vec2::ZERO;
        let layer = LayerId::new(Order::Foreground, self.id);
        ctx.register_floating_area(layer, geometry);
        let mut frame = Frame {
            fill: ctx.style().visuals.window_fill,
            stroke: ctx.style().visuals.widgets.inactive.bg_stroke,
            inner_margin: 12.0,
        };
        let painter = ctx.painter(layer, screen);
        let background = painter.add(Shape::Noop);
        let mut window_ui = Ui::new(
            ctx.clone(),
            self.id,
            UiBuilder::new()
                .max_rect(geometry.shrink(frame.inner_margin))
                .layer_id(layer),
        );
        window_ui.set_clip_rect(screen);
        let title_shape = painter.add(Shape::Noop);
        let title_anchor;
        let (inner, content_visuals) = {
            let ui = &mut window_ui;
            ui.set_width((geometry.width() - 24.0).max(40.0));
            let (header, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
            title_anchor = header.left_center() + vec2(3.0, 0.0);
            let close_rect =
                Rect::from_min_size(pos2(header.max.x - 24.0, header.min.y), vec2(24.0, 24.0));
            close = ui.put(close_rect, Button::new("×")).clicked();
            let drag_rect = Rect::from_min_max(header.min, pos2(close_rect.min.x, header.max.y));
            let drag = ui.interact(
                drag_rect,
                self.id.with("title-drag"),
                Sense {
                    drag: true,
                    ..Sense::hover()
                },
            );
            if drag.dragged() && !drag.drag_started() {
                drag_delta = drag.drag_delta();
            }
            let add = |ui: &mut Ui| {
                let inner = add(ui);
                // With vscroll this is the actual content child, whose local
                // style deliberately does not propagate into its parent Ui.
                (inner, ui.visuals().clone())
            };
            if self.scroll {
                ScrollArea::vertical()
                    .max_height((geometry.height() - 64.0).max(60.0))
                    .auto_shrink([false, false])
                    .show(ui, add)
                    .inner
            } else {
                add(ui)
            }
        };
        frame.fill = content_visuals.window_fill;
        frame.stroke = content_visuals.widgets.inactive.bg_stroke;
        let title_color = content_visuals.text_color();
        let title_galley = painter.layout_no_wrap(title, FontId::proportional(18.0), title_color);
        let title_rect =
            Align2::LEFT_CENTER.anchor_rect(Rect::from_min_size(title_anchor, title_galley.size()));
        painter.set(
            title_shape,
            Shape::Text(TextShape {
                pos: title_rect.min,
                galley: title_galley,
                fallback_color: title_color,
                foreground_override: None,
            }),
        );
        let painted = geometry.union(window_ui.min_rect.expand(frame.inner_margin));
        ctx.register_floating_area(layer, painted);
        ctx.memory_mut(|memory| memory.set_area_rect(self.id, painted));
        painter.set(
            background,
            Shape::Rect(RectShape {
                rect: painted,
                corner_radius: CornerRadius::ZERO,
                fill: frame.fill,
                stroke: frame.stroke,
                stroke_kind: StrokeKind::Inside,
            }),
        );
        let response = ctx.interact_layer(painted, screen, self.id, Sense::hover(), true, layer);
        geometry = painted.translate(drag_delta);
        if self.resizable {
            let resize = Rect::from_center_size(painted.max - vec2(8.0, 8.0), vec2(16.0, 16.0));
            ctx.painter(layer, screen).line_segment(
                [resize.left_bottom(), resize.right_top()],
                Stroke::new(1.0, content_visuals.text_color()),
            );
            let handle = ctx.interact_layer(
                resize,
                screen,
                self.id.with("resize"),
                Sense {
                    drag: true,
                    ..Sense::hover()
                },
                true,
                layer,
            );
            if handle.dragged() && !handle.drag_started() {
                geometry.max += handle.drag_delta();
                geometry.max.x = geometry
                    .max
                    .x
                    .max(geometry.min.x + 120.0)
                    .min(geometry.min.x + self.max_width)
                    .min(screen.max.x);
                geometry.max.y = geometry.max.y.max(geometry.min.y + 100.0).min(screen.max.y);
            }
        }
        if geometry.min.x < screen.min.x {
            geometry = geometry.translate(vec2(screen.min.x - geometry.min.x, 0.0));
        }
        if geometry.min.y < screen.min.y {
            geometry = geometry.translate(vec2(0.0, screen.min.y - geometry.min.y));
        }
        ctx.data_mut(|d| d.insert_temp(key, geometry));
        if geometry != painted {
            ctx.request_repaint();
        }
        if close && let Some(open) = self.open.as_mut() {
            **open = false;
        }
        Some(InnerResponse {
            inner: Some(inner),
            response,
        })
    }
}

#[cfg(test)]
mod tests;
