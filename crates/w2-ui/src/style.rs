use crate::{Color32, CornerRadius, FontId, Stroke, Vec2, vec2};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TextStyle {
    Small,
    Body,
    Monospace,
    Button,
    Heading,
    Name(String),
}
impl TextStyle {
    pub fn resolve(&self, style: &Style) -> FontId {
        style
            .override_font_id
            .clone()
            .or_else(|| style.text_styles.get(self).cloned())
            .or_else(|| style.text_styles.get(&Self::Body).cloned())
            .unwrap_or_default()
    }
}
#[derive(Clone, Debug)]
pub struct RichText {
    pub text: String,
    pub text_style: Option<TextStyle>,
    pub size: Option<f32>,
    pub color: Option<Color32>,
}
impl RichText {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            text_style: None,
            size: None,
            color: None,
        }
    }
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }
    pub fn heading(mut self) -> Self {
        self.text_style = Some(TextStyle::Heading);
        self
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}
impl From<&str> for RichText {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}
impl From<String> for RichText {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

#[derive(Clone, Debug)]
pub struct Spacing {
    pub item_spacing: Vec2,
    pub button_padding: Vec2,
    pub interact_size: Vec2,
    pub slider_width: f32,
    pub text_edit_width: f32,
    pub combo_width: f32,
    pub icon_width: f32,
    pub icon_spacing: f32,
}
impl Default for Spacing {
    fn default() -> Self {
        Self {
            item_spacing: vec2(8.0, 4.0),
            button_padding: vec2(6.0, 4.0),
            interact_size: vec2(40.0, 18.0),
            slider_width: 160.0,
            text_edit_width: 280.0,
            combo_width: 200.0,
            icon_width: 14.0,
            icon_spacing: 4.0,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct WidgetVisuals {
    pub bg_fill: Color32,
    pub weak_bg_fill: Color32,
    pub bg_stroke: Stroke,
    pub corner_radius: CornerRadius,
    pub fg_stroke: Stroke,
}
impl Default for WidgetVisuals {
    fn default() -> Self {
        Self {
            bg_fill: Color32::from_gray(52),
            weak_bg_fill: Color32::from_gray(44),
            bg_stroke: Stroke::new(1.0, Color32::from_gray(110)),
            corner_radius: CornerRadius::ZERO,
            fg_stroke: Stroke::new(1.0, Color32::WHITE),
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Widgets {
    pub noninteractive: WidgetVisuals,
    pub inactive: WidgetVisuals,
    pub hovered: WidgetVisuals,
    pub active: WidgetVisuals,
    pub open: WidgetVisuals,
}
#[derive(Clone, Copy, Debug)]
pub struct Selection {
    pub bg_fill: Color32,
    pub stroke: Stroke,
}
#[derive(Clone, Debug)]
pub struct Visuals {
    pub dark_mode: bool,
    pub override_text_color: Option<Color32>,
    pub widgets: Widgets,
    pub selection: Selection,
    pub warn_fg_color: Color32,
    pub panel_fill: Color32,
    pub window_fill: Color32,
    pub faint_bg_color: Color32,
    pub extreme_bg_color: Color32,
}
impl Visuals {
    pub fn dark() -> Self {
        Self {
            dark_mode: true,
            override_text_color: None,
            widgets: Widgets::default(),
            selection: Selection {
                bg_fill: Color32::from_rgb(0, 70, 130),
                stroke: Stroke::new(1.0, Color32::WHITE),
            },
            warn_fg_color: Color32::from_rgb(255, 200, 80),
            panel_fill: Color32::from_gray(24),
            window_fill: Color32::from_gray(30),
            faint_bg_color: Color32::from_gray(40),
            extreme_bg_color: Color32::BLACK,
        }
    }
    pub fn light() -> Self {
        let mut v = Self::dark();
        v.dark_mode = false;
        v.panel_fill = Color32::from_gray(212);
        v.window_fill = v.panel_fill;
        v.override_text_color = Some(Color32::BLACK);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.bg_fill = Color32::from_gray(212);
            w.weak_bg_fill = w.bg_fill;
            w.fg_stroke.color = Color32::BLACK;
        }
        v
    }
    pub fn text_color(&self) -> Color32 {
        self.override_text_color
            .unwrap_or(self.widgets.noninteractive.fg_stroke.color)
    }
    pub fn weak_text_color(&self) -> Color32 {
        self.text_color().gamma_multiply(0.65)
    }
}
impl Default for Visuals {
    fn default() -> Self {
        Self::dark()
    }
}
/// Scrolling is always immediate; callers pass `none()` for API parity.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollAnimation;
impl ScrollAnimation {
    pub fn none() -> Self {
        Self
    }
}
#[derive(Clone, Debug)]
pub struct Style {
    pub spacing: Spacing,
    pub visuals: Visuals,
    pub text_styles: BTreeMap<TextStyle, FontId>,
    pub override_font_id: Option<FontId>,
    pub wrap_mode: Option<TextWrapMode>,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            spacing: Spacing::default(),
            visuals: Visuals::default(),
            text_styles: [
                (TextStyle::Small, FontId::proportional(11.0)),
                (TextStyle::Body, FontId::proportional(14.0)),
                (TextStyle::Button, FontId::proportional(14.0)),
                (TextStyle::Heading, FontId::proportional(22.0)),
                (TextStyle::Monospace, FontId::monospace(13.0)),
            ]
            .into(),
            override_font_id: None,
            wrap_mode: None,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextWrapMode {
    Extend,
    Truncate,
    #[default]
    Wrap,
}
