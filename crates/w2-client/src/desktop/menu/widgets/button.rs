//! Styled buttons on the parchment theme.

use w2_ui as ui;
use w2_ui::{Color32, Id, Pos2, Rect, Vec2, pos2, vec2};

use super::super::focus::{ItemState, Kind};
use super::super::theme::{self, Fill, TextStyle};
use super::{Cue, Kit};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    /// Full-width, larger primary.
    Wide,
    Ghost,
    Small,
    Link,
    Danger,
    /// The big pulsing Start battle button.
    Start,
}

impl Kit<'_> {
    /// A crimson (or styled) button.
    pub fn button(
        &mut self,
        id: Id,
        rect: Rect,
        label: &str,
        style: ButtonStyle,
        enabled: bool,
    ) -> ItemState {
        let state = self.item(id, rect, Kind::Button, enabled);
        self.describe(id, rect, ui::WidgetType::Button, label, enabled);
        let pop = self.anim.focus(id, state.focused);
        let press = self.anim.toward(id.with("press"), 0.0, 4.0);
        if state.activated {
            self.anim.toward(id.with("press"), 1.0, 1e6);
        }
        let rem = self.rem;
        let painter = self.painter();
        let alpha = if enabled { 1.0 } else { 0.45 };
        match style {
            ButtonStyle::Link => {
                let colour = if state.focused {
                    theme::CRIMSON
                } else {
                    theme::INK_SOFT
                };
                let drawn = theme::text_in(
                    &painter,
                    rect,
                    vec2(0.5, 0.5),
                    label,
                    0.85 * rem,
                    TextStyle::Plain(theme::with_alpha(colour, alpha)),
                );
                painter.line_segment(
                    [
                        pos2(drawn.left(), drawn.bottom()),
                        pos2(drawn.right(), drawn.bottom()),
                    ],
                    ui::Stroke::new(1.0, theme::with_alpha(colour, alpha)),
                );
            }
            ButtonStyle::Danger => {
                let colour = if state.focused {
                    theme::CRIMSON
                } else {
                    theme::CRIMSON_DEEP
                };
                theme::text_in(
                    &painter,
                    rect,
                    vec2(0.5, 0.5),
                    label,
                    0.9 * rem,
                    TextStyle::Plain(theme::with_alpha(colour, alpha)),
                );
            }
            ButtonStyle::Ghost => {
                let scale = 1.0 + 0.04 * pop - 0.06 * press;
                let r = theme::scaled(rect, scale).translate(vec2(0.0, -0.15 * rem * pop));
                let fill = if state.focused {
                    theme::with_alpha(Color32::from_rgb(138, 13, 34), 0.85 * alpha)
                } else {
                    theme::dusk(0.6 * alpha)
                };
                let outline = theme::rounded_outline(r, 0.8 * rem);
                theme::fill_outline(&painter, &outline, Fill::Solid(fill), 1.0);
                let border = if state.focused {
                    theme::GOLD
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 77)
                };
                theme::stroke_outline(&painter, &outline, 2.0, theme::with_alpha(border, alpha));
                let size = theme::fit_size(
                    painter.ctx(),
                    label,
                    1.0 * rem,
                    r.width() - rem,
                    TextStyle::DisplayPlain(theme::WHITE),
                );
                theme::text_in(
                    &painter,
                    r,
                    vec2(0.5, 0.5),
                    label,
                    size,
                    TextStyle::DisplayPlain(theme::with_alpha(theme::WHITE, alpha)),
                );
            }
            _ => {
                let (top, bottom, radius, size) = match style {
                    ButtonStyle::Start => {
                        (theme::START_TOP, theme::CRIMSON_DEEP, 1.2 * rem, 2.0 * rem)
                    }
                    ButtonStyle::Wide => {
                        (theme::CRIMSON, theme::CRIMSON_DEEP, 0.8 * rem, 1.4 * rem)
                    }
                    ButtonStyle::Small => {
                        (theme::CRIMSON, theme::CRIMSON_DEEP, 0.6 * rem, 0.8 * rem)
                    }
                    _ => (theme::CRIMSON, theme::CRIMSON_DEEP, 0.8 * rem, 1.15 * rem),
                };
                let grow = if style == ButtonStyle::Start {
                    0.08
                } else {
                    0.04
                };
                let scale = 1.0 + grow * pop - 0.06 * press;
                let r = theme::scaled(rect, scale).translate(vec2(0.0, -0.15 * rem * pop));
                let outline = theme::rounded_outline(r, radius);
                if enabled {
                    theme::soft_shadow(
                        &painter,
                        &outline,
                        vec2(0.0, 0.8 * rem),
                        1.0 * rem,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 80),
                    );
                    if style == ButtonStyle::Start {
                        let glow = 0.5 + 0.5 * (self.anim.time as f32 * std::f32::consts::PI).sin();
                        theme::soft_shadow(
                            &painter,
                            &outline,
                            Vec2::ZERO,
                            2.5 * rem,
                            Color32::from_rgba_unmultiplied(255, 69, 96, (110.0 * glow) as u8),
                        );
                    }
                }
                let lip: Vec<Pos2> = outline.iter().map(|p| *p + vec2(0.0, 0.3 * rem)).collect();
                theme::fill_outline(
                    &painter,
                    &lip,
                    Fill::Solid(theme::with_alpha(theme::CRIMSON_LIP, alpha)),
                    1.0,
                );
                theme::fill_outline(
                    &painter,
                    &outline,
                    Fill::Vertical(
                        theme::with_alpha(top, alpha),
                        theme::with_alpha(bottom, alpha),
                    ),
                    1.0,
                );
                // Inset highlight along the top edge.
                let highlight = Rect::from_min_size(
                    r.min + vec2(radius * 0.6, 0.15 * rem),
                    vec2(r.width() - radius * 1.2, 0.12 * rem),
                );
                painter.rect_filled(
                    highlight,
                    0.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, (70.0 * alpha) as u8),
                );
                if state.focused && style != ButtonStyle::Start {
                    theme::stroke_outline(
                        &painter,
                        &theme::rounded_outline(r.expand(3.0), radius + 3.0),
                        2.0,
                        theme::CRIMSON,
                    );
                }
                let size = theme::fit_size(
                    painter.ctx(),
                    label,
                    size,
                    r.width() - 0.8 * rem,
                    TextStyle::DisplayPlain(theme::WHITE),
                );
                let text_colour = theme::with_alpha(theme::WHITE, alpha);
                let drawn = theme::measure(
                    painter.ctx(),
                    label,
                    size,
                    TextStyle::DisplayPlain(text_colour),
                );
                let pos = r.center() - drawn / 2.0;
                theme::text(
                    &painter,
                    pos + vec2(0.0, 0.08 * size),
                    label,
                    size,
                    TextStyle::DisplayPlain(theme::with_alpha(theme::CRIMSON_LIP, 0.6 * alpha)),
                );
                theme::text(
                    &painter,
                    pos,
                    label,
                    size,
                    TextStyle::DisplayPlain(text_colour),
                );
            }
        }
        if state.activated {
            self.cue(Cue::Confirm);
        }
        state
    }
}
