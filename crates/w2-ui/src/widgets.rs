//! Native client controls implemented on the game-owned interaction boundary.
use crate::*;
use std::{hash::Hash, ops::RangeInclusive, sync::Arc};

mod button;
mod numeric;
mod text_edit;
pub use button::*;
pub use numeric::*;
pub use text_edit::*;

pub trait Widget {
    fn ui(self, ui: &mut Ui) -> Response;
}
impl<F: FnOnce(&mut Ui) -> Response> Widget for F {
    fn ui(self, ui: &mut Ui) -> Response {
        self(ui)
    }
}

#[derive(Clone, Debug)]
pub struct WidgetText {
    pub text: String,
    pub text_style: Option<TextStyle>,
    pub size: Option<f32>,
    pub color: Option<Color32>,
    pub galley: Option<Arc<Galley>>,
}
impl WidgetText {
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn into_galley(
        self,
        ui: &Ui,
        wrap: Option<TextWrapMode>,
        width: f32,
        style: TextStyle,
    ) -> Arc<Galley> {
        if let Some(galley) = self.galley {
            return galley;
        }
        let mut font = self.text_style.unwrap_or(style).resolve(ui.style());
        if let Some(size) = self.size {
            font.size = size;
        }
        let color = self.color.unwrap_or_else(|| ui.visuals().text_color());
        if wrap == Some(TextWrapMode::Wrap) {
            ui.painter().layout(self.text, font, color, width.max(1.0))
        } else {
            ui.painter().layout_no_wrap(self.text, font, color)
        }
    }
}
impl From<String> for WidgetText {
    fn from(text: String) -> Self {
        Self {
            text,
            text_style: None,
            size: None,
            color: None,
            galley: None,
        }
    }
}
impl From<&str> for WidgetText {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}
impl From<&String> for WidgetText {
    fn from(text: &String) -> Self {
        text.clone().into()
    }
}
impl From<RichText> for WidgetText {
    fn from(text: RichText) -> Self {
        Self {
            text: text.text,
            text_style: text.text_style,
            size: text.size,
            color: text.color,
            galley: None,
        }
    }
}
impl From<Arc<Galley>> for WidgetText {
    fn from(galley: Arc<Galley>) -> Self {
        Self {
            text: galley.job.text.clone(),
            text_style: None,
            size: None,
            color: None,
            galley: Some(galley),
        }
    }
}

fn visuals(ui: &Ui, response: &Response, selected: bool) -> WidgetVisuals {
    if selected {
        let mut v = ui.visuals().widgets.active;
        v.bg_fill = ui.visuals().selection.bg_fill;
        v.fg_stroke = ui.visuals().selection.stroke;
        v
    } else if !response.enabled() {
        ui.visuals().widgets.noninteractive
    } else if response.is_pointer_button_down_on() {
        ui.visuals().widgets.active
    } else if response.hovered() || response.has_focus() {
        ui.visuals().widgets.hovered
    } else {
        ui.visuals().widgets.inactive
    }
}
/// Classic two-pixel EDGE_RAISED/EDGE_SUNKEN rings (#168 captured palette).
pub(crate) fn paint_classic_edges(painter: &Painter, rect: Rect, sunken: bool) {
    let rings: [(Color32, Color32); 2] = if sunken {
        [
            (Color32::from_gray(166), Color32::WHITE),
            (Color32::from_gray(106), Color32::from_gray(227)),
        ]
    } else {
        [
            (Color32::WHITE, Color32::from_gray(106)),
            (Color32::from_gray(227), Color32::from_gray(166)),
        ]
    };
    for (index, (top, bottom)) in rings.into_iter().enumerate() {
        let r = rect.shrink(index as f32 + 0.5);
        painter.line_segment([r.left_bottom(), r.left_top()], Stroke::new(1.0, top));
        painter.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, top));
        painter.line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0, bottom));
        painter.line_segment(
            [r.right_bottom(), r.left_bottom()],
            Stroke::new(1.0, bottom),
        );
    }
}

/// Classic trackbar (#168): a narrow sunken channel and a raised thumb with
/// two-pixel edges, sampled from the pinned Proton frontend captures.
fn paint_trackbar(ui: &Ui, response: &Response, rect: Rect, t: f32) {
    const THUMB: Vec2 = vec2(11.0, 21.0);
    let edges = |rect: Rect, sunken: bool| paint_classic_edges(ui.painter(), rect, sunken);
    let travel = (rect.width() - THUMB.x).max(0.0);
    let channel = Rect::from_center_size(rect.center(), vec2(travel + 4.0, 4.0));
    ui.painter()
        .rect_filled(channel, CornerRadius::ZERO, Color32::from_gray(174));
    edges(channel.expand(1.0), true);
    let height = THUMB.y.min(rect.height());
    let thumb = Rect::from_min_size(
        pos2(rect.min.x + t * travel, rect.center().y - height / 2.0),
        vec2(THUMB.x, height),
    );
    // The captured enabled thumb face is white; disabled thumbs use the light edge grey.
    let face = if response.enabled() {
        Color32::WHITE
    } else {
        Color32::from_gray(227)
    };
    ui.painter().rect_filled(thumb, CornerRadius::ZERO, face);
    edges(thumb, false);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::ZERO,
            ui.visuals().selection.stroke,
            StrokeKind::Inside,
        );
    }
}

fn paint_frame(ui: &Ui, response: &Response, selected: bool) {
    let v = visuals(ui, response, selected);
    ui.painter().rect(
        response.rect,
        v.corner_radius,
        v.bg_fill,
        v.bg_stroke,
        StrokeKind::Inside,
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.shrink(1.0),
            v.corner_radius,
            ui.visuals().selection.stroke,
            StrokeKind::Inside,
        );
    }
}

pub trait IntoImageSource {
    fn image_source(self) -> (TextureId, Vec2);
}
impl IntoImageSource for (TextureId, Vec2) {
    fn image_source(self) -> (TextureId, Vec2) {
        self
    }
}
impl IntoImageSource for &TextureHandle {
    fn image_source(self) -> (TextureId, Vec2) {
        (self.id(), self.size_vec2())
    }
}
pub struct Image {
    texture: TextureId,
    size: Vec2,
    tint: Color32,
    sense: Sense,
}
impl Image {
    pub fn new(source: impl IntoImageSource) -> Self {
        let (texture, size) = source.image_source();
        Self {
            texture,
            size,
            tint: Color32::WHITE,
            sense: Sense::hover(),
        }
    }
    pub fn fit_to_exact_size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }
    pub fn tint(mut self, tint: Color32) -> Self {
        self.tint = tint;
        self
    }
    pub fn sense(mut self, sense: Sense) -> Self {
        self.sense = sense;
        self
    }
}
impl Widget for Image {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(self.size, self.sense);
        ui.painter().image(
            self.texture,
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            self.tint,
        );
        response
            .widget_info(|| WidgetInfo::labeled(WidgetType::Image, response.enabled(), "Image"));
        response
    }
}

#[cfg(test)]
mod tests;
