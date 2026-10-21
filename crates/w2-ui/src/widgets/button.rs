//! Labels, push buttons and their check/radio indicator variants.
use super::*;

pub struct Label {
    text: WidgetText,
    wrap: Option<TextWrapMode>,
    sense: Sense,
}
impl Label {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            wrap: None,
            sense: Sense::hover(),
        }
    }
    pub fn wrap(mut self) -> Self {
        self.wrap = Some(TextWrapMode::Wrap);
        self
    }
    pub fn truncate(mut self) -> Self {
        self.wrap = Some(TextWrapMode::Truncate);
        self
    }
    pub fn sense(mut self, sense: Sense) -> Self {
        self.sense = sense;
        self
    }
    pub fn selectable(self, _: bool) -> Self {
        self
    }
}
impl Widget for Label {
    fn ui(self, ui: &mut Ui) -> Response {
        let label = self.text.text.clone();
        let color = self.text.color.unwrap_or_else(|| ui.visuals().text_color());
        let galley = self.text.into_galley(
            ui,
            self.wrap
                .or(ui.style().wrap_mode)
                .or(Some(TextWrapMode::Wrap)),
            ui.available_width(),
            TextStyle::Body,
        );
        // Advances alone omit negative glyph bearings. Allocate the full
        // logical and ink bounds, then place that same box at the layout
        // origin so a label at a scroll edge keeps every actual glyph pixel.
        let bounds = galley.rect.union(galley.ink_rect);
        let (rect, response) = ui.allocate_exact_size(bounds.size(), self.sense);
        ui.painter()
            .galley(rect.min - bounds.min.to_vec2(), galley, color);
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, ui.is_enabled(), label));
        response
    }
}

#[derive(Clone, Copy)]
enum Indicator {
    Check(bool),
    Radio(bool),
    Disclosure(bool),
}

pub struct Button {
    id: Option<Id>,
    text: WidgetText,
    selected: bool,
    selectable: bool,
    frame: bool,
    wrap: Option<TextWrapMode>,
    min_size: Vec2,
    small: bool,
    fill: Option<Color32>,
    stroke: Option<Stroke>,
    sense: Sense,
    indicator: Option<Indicator>,
}
impl Button {
    pub fn selectable(selected: bool, text: impl Into<WidgetText>) -> Self {
        Self::new(text).selected(selected)
    }
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            id: None,
            text: text.into(),
            selected: false,
            selectable: false,
            frame: true,
            wrap: None,
            min_size: Vec2::ZERO,
            small: false,
            fill: None,
            stroke: None,
            sense: Sense::click(),
            indicator: None,
        }
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self.selectable = true;
        self
    }
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }
    pub fn frame(mut self, frame: bool) -> Self {
        self.frame = frame;
        self
    }
    pub fn wrap(mut self) -> Self {
        self.wrap = Some(TextWrapMode::Wrap);
        self
    }
    pub fn truncate(mut self) -> Self {
        self.wrap = Some(TextWrapMode::Truncate);
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    pub fn min_size(mut self, size: Vec2) -> Self {
        self.min_size = size;
        self
    }
    pub fn fill(mut self, color: Color32) -> Self {
        self.fill = Some(color);
        self
    }
    pub fn stroke(mut self, stroke: Stroke) -> Self {
        self.stroke = Some(stroke);
        self
    }
    pub fn sense(mut self, sense: Sense) -> Self {
        self.sense = sense;
        self
    }
    pub(crate) fn disclosure(mut self, open: bool) -> Self {
        self.indicator = Some(Indicator::Disclosure(open));
        self
    }
}
impl Widget for Button {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let label = self.text.text.clone();
        // A selected row draws its caption in the selection ink (white on the
        // classic blue), unless the caller chose an explicit colour.
        if self.selected && self.text.color.is_none() {
            self.text.color = Some(ui.visuals().selection.stroke.color);
        }
        let color = self.text.color.unwrap_or_else(|| ui.visuals().text_color());
        let padding = if matches!(
            self.indicator,
            Some(Indicator::Check(_) | Indicator::Radio(_))
        ) {
            // These controls paint an indicator beside their caption, not a
            // framed button. Extra frame padding would clip two-line captions
            // in the original 32-point radio rows.
            Vec2::ZERO
        } else if self.small {
            vec2(3.0, 1.0)
        } else {
            ui.spacing().button_padding
        };
        let indicator_width = if self.indicator.is_some() {
            ui.spacing().icon_width
        } else {
            0.0
        };
        let indicator_gap = if self.indicator.is_some() {
            ui.spacing().icon_spacing
        } else {
            0.0
        };
        let wrap = self
            .wrap
            .or(ui.style().wrap_mode)
            .unwrap_or(TextWrapMode::Wrap);
        // add_sized/put reserve their exact rectangle after this layout step.
        // Measure the caption against that rectangle before reserve consumes it.
        let available_width = ui
            .next_size
            .map_or_else(|| ui.available_width(), |size| size.x);
        let text_width =
            (available_width - padding.x * 2.0 - indicator_width - indicator_gap).max(1.0);
        let galley = self
            .text
            .into_galley(ui, Some(wrap), text_width, TextStyle::Button);
        let galley = if wrap == TextWrapMode::Wrap && galley.size().x > text_width {
            // Documents retain indivisible words. A bounded command caption
            // needs an emergency character wrap when one cannot fit its cell.
            let mut job = (*galley.job).clone();
            job.wrap.max_width = text_width;
            job.wrap.break_anywhere = true;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        } else {
            galley
        };
        let mut size = vec2(
            galley.size().x + indicator_width + indicator_gap,
            galley.size().y.max(indicator_width),
        ) + padding * 2.0;
        size = size.max(self.min_size);
        if !self.small {
            size.y = size.y.max(ui.spacing().interact_size.y);
        }
        let (auto_id, rect) = ui.allocate_space(size);
        let response = ui.interact(rect, self.id.unwrap_or(auto_id), self.sense);
        if self.frame || self.selected {
            let mut v = visuals(ui, &response, self.selected);
            if let Some(fill) = self.fill {
                v.bg_fill = fill;
            }
            if let Some(stroke) = self.stroke {
                v.bg_stroke = stroke;
            }
            ui.painter().rect(
                rect,
                v.corner_radius,
                v.bg_fill,
                v.bg_stroke,
                StrokeKind::Inside,
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                CornerRadius::ZERO,
                ui.visuals().selection.stroke,
                StrokeKind::Inside,
            );
        }
        let mut left = rect.min.x + padding.x;
        if let Some(indicator) = self.indicator {
            let icon = Rect::from_center_size(
                pos2(left + indicator_width / 2.0, rect.center().y),
                Vec2::splat(indicator_width),
            );
            let appearance = visuals(ui, &response, false);
            match indicator {
                Indicator::Check(checked) => {
                    // Classic sunken white 13x13 box with a black tick (#168).
                    let square = Rect::from_center_size(
                        icon.center(),
                        Vec2::splat(13.0_f32.min(indicator_width)),
                    );
                    let face = if response.enabled() {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(245)
                    };
                    ui.painter().rect_filled(square, CornerRadius::ZERO, face);
                    paint_classic_edges(ui.painter(), square, true);
                    if checked ^ response.clicked() {
                        let ink = if response.enabled() {
                            Color32::BLACK
                        } else {
                            Color32::from_gray(166)
                        };
                        let tick = Stroke::new(2.0, ink);
                        let c = square.center();
                        ui.painter()
                            .line_segment([pos2(c.x - 3.0, c.y), pos2(c.x - 1.0, c.y + 2.0)], tick);
                        ui.painter().line_segment(
                            [pos2(c.x - 1.0, c.y + 2.0), pos2(c.x + 3.0, c.y - 2.0)],
                            tick,
                        );
                    }
                }
                Indicator::Radio(checked) => {
                    // Classic sunken white disc with a black centre dot (#168).
                    let radius = 6.0_f32.min(indicator_width / 2.0);
                    let face = if response.enabled() {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(245)
                    };
                    ui.painter().circle_filled(icon.center(), radius, face);
                    ui.painter().circle_stroke(
                        icon.center(),
                        radius - 0.5,
                        Stroke::new(1.0, Color32::from_gray(166)),
                    );
                    ui.painter().circle_stroke(
                        icon.center(),
                        radius - 1.5,
                        Stroke::new(1.0, Color32::from_gray(106)),
                    );
                    if checked {
                        let ink = if response.enabled() {
                            Color32::BLACK
                        } else {
                            Color32::from_gray(166)
                        };
                        ui.painter().circle_filled(icon.center(), 2.0, ink);
                    }
                }
                Indicator::Disclosure(open) => {
                    let points = if open {
                        vec![
                            pos2(icon.min.x + 2.0, icon.min.y + 4.0),
                            pos2(icon.max.x - 2.0, icon.min.y + 4.0),
                            pos2(icon.center().x, icon.max.y - 3.0),
                        ]
                    } else {
                        vec![
                            pos2(icon.min.x + 4.0, icon.min.y + 2.0),
                            pos2(icon.max.x - 3.0, icon.center().y),
                            pos2(icon.min.x + 4.0, icon.max.y - 2.0),
                        ]
                    };
                    ui.painter().add(Shape::convex_polygon(
                        points,
                        appearance.fg_stroke.color,
                        Stroke::NONE,
                    ));
                }
            }
            left += indicator_width + indicator_gap;
        }
        ui.painter().galley(
            pos2(left, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        response.widget_info(|| {
            if self.selectable {
                WidgetInfo::selected(WidgetType::Button, response.enabled(), self.selected, label)
            } else {
                WidgetInfo::labeled(WidgetType::Button, response.enabled(), label)
            }
        });
        response
    }
}

pub struct Checkbox<'a> {
    checked: &'a mut bool,
    text: WidgetText,
}
impl<'a> Checkbox<'a> {
    pub fn new(checked: &'a mut bool, text: impl Into<WidgetText>) -> Self {
        Self {
            checked,
            text: text.into(),
        }
    }
}
impl Widget for Checkbox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let label = self.text.text.clone();
        let mut button = Button::new(self.text).frame(false);
        button.indicator = Some(Indicator::Check(*self.checked));
        let mut response = button.ui(ui);
        if response.clicked() {
            *self.checked = !*self.checked;
            response.mark_changed();
        }
        response.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::Checkbox,
                response.enabled(),
                *self.checked,
                label,
            )
        });
        response
    }
}
pub struct RadioButton {
    checked: bool,
    text: WidgetText,
}
impl RadioButton {
    pub fn new(checked: bool, text: impl Into<WidgetText>) -> Self {
        Self {
            checked,
            text: text.into(),
        }
    }
}
impl Widget for RadioButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let label = self.text.text.clone();
        let mut button = Button::new(self.text).frame(false);
        button.indicator = Some(Indicator::Radio(self.checked));
        let response = button.ui(ui);
        response.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::RadioButton,
                response.enabled(),
                self.checked,
                label,
            )
        });
        response
    }
}
