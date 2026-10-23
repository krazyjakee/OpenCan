//! Menu widgets on the parchment theme. Each registers with the shared focus
//! model, paints itself and reports what happened.

use std::collections::HashMap;

use w2_ui as ui;
use w2_ui::{Color32, Id, Pos2, Rect, Vec2, pos2, vec2};

use super::art::MenuArt;
use super::focus::{Device, ItemState, Kind, Nav};
use super::theme::{self, Fill, TextStyle};

/// A sound the menu plays in response to input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    Move,
    Confirm,
    Back,
    Tab,
    Adjust,
    Toggle,
    Denied,
    Open,
    Start,
    Pop,
    Boom,
    Splash,
}

/// Eased per-widget values (focus pops, presses).
#[derive(Default)]
pub struct Anim {
    values: HashMap<Id, f32>,
    pub dt: f32,
    pub time: f64,
    pub reduce_motion: bool,
    /// Solid paper with ink outlines instead of texture and torn edges.
    pub high_contrast: bool,
}

impl Anim {
    /// Move the value for `id` toward `target` at `speed` per second.
    pub fn toward(&mut self, id: Id, target: f32, speed: f32) -> f32 {
        let value = self.values.entry(id).or_insert(target);
        if self.reduce_motion {
            *value = target;
        } else {
            let step = speed * self.dt;
            if (*value - target).abs() <= step {
                *value = target;
            } else {
                *value += step * (target - *value).signum();
            }
        }
        *value
    }

    /// Focus amount with the pop curve: 0 → 1 (overshoots slightly).
    pub fn focus(&mut self, id: Id, focused: bool) -> f32 {
        let raw = self.toward(
            id.with("focus"),
            if focused { 1.0 } else { 0.0 },
            1.0 / 0.28,
        );
        if focused {
            theme::ease_pop(raw)
        } else {
            theme::ease_out(raw)
        }
    }
}

/// Everything a screen needs to draw one frame.
pub struct Kit<'a> {
    pub ui: &'a mut ui::Ui,
    pub nav: &'a mut Nav,
    pub art: &'a MenuArt,
    pub anim: &'a mut Anim,
    pub cues: &'a mut Vec<Cue>,
    /// The menu's size unit, in points.
    pub rem: f32,
    /// A message shown big in the middle of the screen.
    pub toast: &'a mut Option<Toast>,
}

#[derive(Clone)]
pub struct Toast {
    pub title: String,
    pub sub: String,
    pub started: f64,
}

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
    pub fn painter(&self) -> ui::Painter {
        self.ui.painter().clone()
    }

    pub fn cue(&mut self, cue: Cue) {
        self.cues.push(cue);
    }

    /// Drop the click of the button just activated, when its action plays a
    /// sound of its own.
    pub fn silence_confirm(&mut self) {
        if self.cues.last() == Some(&Cue::Confirm) {
            self.cues.pop();
        }
    }

    /// A scroll bar holds the pointer this frame: rows it passes over must
    /// not take the held button for a drag of their own.
    pub fn hold_scroll(&self) {
        let ctx = self.ui.ctx();
        let frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|data| data.insert_temp(Id::new("menu-scroll-held"), frame));
    }

    /// Whether a scroll bar held the pointer this frame or the last.
    pub fn scroll_held(&self) -> bool {
        let ctx = self.ui.ctx();
        let frame = ctx.cumulative_frame_nr();
        ctx.data(|data| data.get_temp::<u64>(Id::new("menu-scroll-held")))
            .is_some_and(|held| held + 1 >= frame)
    }

    pub fn toast(&mut self, title: &str, sub: &str) {
        *self.toast = Some(Toast {
            title: title.to_owned(),
            sub: sub.to_owned(),
            started: self.anim.time,
        });
    }

    pub fn device(&self) -> Device {
        self.nav.device
    }

    /// Register an interactive item, play move/denied cues.
    pub fn item(&mut self, id: Id, rect: Rect, kind: Kind, enabled: bool) -> ItemState {
        let state = self.nav.item(self.ui, id, rect, kind, enabled);
        if state.gained && self.nav.moved {
            self.cues.push(Cue::Move);
        }
        if !enabled && state.focused && self.nav.actions.activate {
            self.cues.push(Cue::Denied);
        }
        state
    }

    /// Accessibility description for an item.
    pub fn describe(&self, id: Id, rect: Rect, typ: ui::WidgetType, label: &str, enabled: bool) {
        let response = self.ui.interact(rect, id, ui::Sense::hover());
        response.widget_info(|| ui::WidgetInfo::labeled(typ, enabled, label));
    }

    /// The parchment fill for a panel over `rect`, or plain paper colour.
    pub fn paper_fill(&self, rect: Rect) -> Fill {
        match self.art.get("paper") {
            Some(paper) => Fill::Texture {
                id: paper.id,
                cover: theme::cover(rect, paper.size),
                uv: theme::full_uv(),
                tint: Color32::WHITE,
            },
            None => Fill::Solid(theme::PAPER),
        }
    }

    /// A torn parchment panel with a hard lip and soft drop shadow.
    pub fn paper(&self, rect: Rect, radius: f32, seed: u32) {
        let painter = self.ui.painter();
        if self.anim.high_contrast {
            let outline = theme::rounded_outline(rect, radius);
            theme::fill_outline(painter, &outline, Fill::Solid(theme::PAPER), 1.0);
            theme::stroke_outline(painter, &outline, 3.0, theme::INK);
            return;
        }
        let outline = theme::torn_outline(rect, radius, 0.32 * self.rem, seed);
        theme::soft_shadow(
            painter,
            &outline,
            vec2(0.0, 1.2 * self.rem),
            1.4 * self.rem,
            Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        );
        let lip: Vec<Pos2> = outline
            .iter()
            .map(|p| *p + vec2(0.0, 0.35 * self.rem))
            .collect();
        theme::fill_outline(painter, &lip, Fill::Solid(theme::ink(0.55)), 1.0);
        theme::fill_outline(painter, &outline, self.paper_fill(rect), 1.0);
    }

    /// A titled paper panel; returns the content rect below the title.
    pub fn panel(&mut self, rect: Rect, title: Option<&str>, seed: u32) -> Rect {
        self.paper(rect, 1.2 * self.rem, seed);
        let inner = rect.shrink2(vec2(1.4 * self.rem, 1.3 * self.rem));
        match title {
            Some(title) => {
                let painter = self.painter();
                theme::text(&painter, inner.min, title, 1.7 * self.rem, TextStyle::Title);
                Rect::from_min_max(pos2(inner.left(), inner.top() + 2.6 * self.rem), inner.max)
            }
            None => inner,
        }
    }

    /// A dark translucent rounded box (join box, lobby bar).
    pub fn dusk_box(&self, rect: Rect, radius: f32, alpha: f32) {
        theme::rounded(
            self.ui.painter(),
            rect,
            radius,
            Fill::Solid(theme::dusk(alpha)),
        );
    }

    /// Draw a named art texture contained in `rect`; returns where it landed.
    pub fn image(&self, name: &str, rect: Rect, degrees: f32, tint: Color32) -> Option<Rect> {
        let texture = self.art.get(name)?;
        let at = theme::contain(rect, texture.size);
        theme::image_rotated(
            self.ui.painter(),
            texture.id,
            at,
            theme::full_uv(),
            degrees,
            tint,
        );
        Some(at)
    }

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

    /// The row behind a setting: label on the left, control on the right.
    /// Returns the rect for the control.
    pub fn field_row(&mut self, rect: Rect, label: &str, focused: f32) -> Rect {
        let rem = self.rem;
        let painter = self.painter();
        let r = theme::scaled(rect, 1.0 + 0.02 * focused);
        let fill = theme::lerp_colour(
            theme::ink(0.08),
            Color32::from_rgba_unmultiplied(255, 255, 255, 140),
            focused.clamp(0.0, 1.0),
        );
        theme::rounded(&painter, r, 0.7 * rem, Fill::Solid(fill));
        if focused > 0.5 {
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(r, 0.7 * rem),
                2.0,
                theme::with_alpha(theme::CRIMSON, focused.min(1.0)),
            );
        }
        let inner = r.shrink2(vec2(0.9 * rem, 0.0));
        theme::text_in(
            &painter,
            inner,
            vec2(0.0, 0.5),
            label,
            0.95 * rem,
            TextStyle::Plain(theme::INK),
        );
        inner
    }

    /// `‹ value ›`. Returns −1/0/+1; the caller clamps and plays Denied at limits.
    pub fn stepper(&mut self, id: Id, rect: Rect, label: &str, value: &str, enabled: bool) -> i32 {
        let mut state = self.item(id, rect, Kind::Adjust, enabled);
        self.describe(
            id,
            rect,
            ui::WidgetType::Slider,
            &format!("{label}: {value}"),
            enabled,
        );
        let pop = self.anim.focus(id, state.focused);
        let inner = self.field_row(rect, label, pop);
        if state.activated && state.step == 0 {
            state.step = self.stepper_click_step(rect, inner, value, state.click_at);
        }
        self.stepper_control(id, inner, value, state.focused, enabled, state.step);
        if state.step != 0 {
            self.cue(Cue::Adjust);
        }
        state.step
    }

    /// −1 for a click on the drawn left arrow, otherwise +1 (activation by
    /// key or pad also steps up). `click_at` is relative to `rect`; the arrow
    /// is found from the same layout that draws it, so a wide value such as
    /// "Player 2" cannot move the arrow away from its hit area.
    pub fn stepper_click_step(
        &self,
        rect: Rect,
        inner: Rect,
        value: &str,
        click_at: Option<(f32, f32)>,
    ) -> i32 {
        let Some((x, _)) = click_at else {
            return 1;
        };
        let px = rect.left() + x * rect.width();
        let (left, _, _) = self.stepper_layout(inner, value);
        if (px - left.x).abs() <= 1.6 * self.rem / 2.0 + 0.4 * self.rem {
            -1
        } else {
            1
        }
    }

    /// Centres of the left and right arrows and the value's rectangle.
    fn stepper_layout(&self, inner: Rect, value: &str) -> (Pos2, Pos2, Rect) {
        let rem = self.rem;
        let arrow = 1.6 * rem;
        let value_width = theme::measure(
            self.painter().ctx(),
            value,
            1.25 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        )
        .x
        .max(3.1 * rem);
        let right = inner.right();
        let cy = inner.center().y;
        let right_arrow = pos2(right - arrow / 2.0, cy);
        let value_rect = Rect::from_center_size(
            pos2(right - arrow - 0.4 * rem - value_width / 2.0, cy),
            vec2(value_width, inner.height()),
        );
        let left_arrow = pos2(value_rect.left() - 0.4 * rem - arrow / 2.0, cy);
        (left_arrow, right_arrow, value_rect)
    }

    /// The arrows and value of a stepper, right-aligned in `inner`.
    pub fn stepper_control(
        &mut self,
        id: Id,
        inner: Rect,
        value: &str,
        focused: bool,
        enabled: bool,
        step: i32,
    ) {
        let rem = self.rem;
        let painter = self.painter();
        let arrow = 1.6 * rem;
        let value_size = 1.25 * rem;
        let (left_arrow, right_arrow, value_rect) = self.stepper_layout(inner, value);
        let alpha = if !enabled {
            0.25
        } else if focused {
            1.0
        } else {
            0.35
        };
        let left_bump = self.anim.toward(id.with("left"), 0.0, 6.0);
        let right_bump = self.anim.toward(id.with("right"), 0.0, 6.0);
        if step < 0 {
            self.anim.toward(id.with("left"), 1.0, 1e6);
        } else if step > 0 {
            self.anim.toward(id.with("right"), 1.0, 1e6);
        }
        for (centre, glyph, bump) in [(left_arrow, "‹", left_bump), (right_arrow, "›", right_bump)]
        {
            let radius = arrow / 2.0 * (1.0 + 0.35 * bump);
            painter.circle_filled(centre, radius, theme::with_alpha(theme::CRIMSON, alpha));
            theme::text_in(
                &painter,
                Rect::from_center_size(centre - vec2(0.0, 0.08 * rem), vec2(arrow, arrow)),
                vec2(0.5, 0.5),
                glyph,
                1.2 * rem,
                TextStyle::DisplayPlain(theme::with_alpha(theme::WHITE, alpha.max(0.6))),
            );
        }
        let pop = self
            .anim
            .toward(id.with("value"), if step != 0 { 0.0 } else { 1.0 }, 6.0);
        let size = value_size * (0.6 + 0.4 * theme::ease_pop(pop));
        theme::text_in(
            &painter,
            value_rect,
            vec2(0.5, 0.5),
            value,
            size,
            TextStyle::DisplayPlain(if enabled {
                theme::CRIMSON_DEEP
            } else {
                theme::ink(0.4)
            }),
        );
    }

    /// A 0..1 slider in a field row, stepping 0.05. Returns true when changed.
    pub fn slider(&mut self, id: Id, rect: Rect, label: &str, value: &mut f32) -> bool {
        let state = self.item(id, rect, Kind::Adjust, true);
        self.describe(
            id,
            rect,
            ui::WidgetType::Slider,
            &format!("{label}: {:.0}%", *value * 100.0),
            true,
        );
        let pop = self.anim.focus(id, state.focused);
        let inner = self.field_row(rect, label, pop);
        let rem = self.rem;
        let track = Rect::from_min_max(
            pos2(
                inner.right() - inner.width() * 0.45,
                inner.center().y - 0.4 * rem,
            ),
            pos2(inner.right(), inner.center().y + 0.4 * rem),
        );
        let mut changed = false;
        if state.step != 0 {
            let next = ((*value + 0.05 * state.step as f32) * 20.0).round() / 20.0;
            let next = next.clamp(0.0, 1.0);
            if next == *value {
                self.cue(Cue::Denied);
            } else {
                *value = next;
                changed = true;
                self.cue(Cue::Adjust);
            }
        }
        let dragging = self.ui.input(|input| input.pointer.primary_down());
        if state.hovered
            && dragging
            && !self.scroll_held()
            && let Some(pos) = self.ui.input(|input| input.pointer.interact_pos())
            && pos.x >= track.left() - rem
        {
            let next =
                (((pos.x - track.left()) / track.width()).clamp(0.0, 1.0) * 20.0).round() / 20.0;
            if next != *value {
                *value = next;
                changed = true;
                self.cue(Cue::Adjust);
            }
        }
        let painter = self.painter();
        theme::rounded(&painter, track, 0.4 * rem, Fill::Solid(theme::ink(0.2)));
        let filled = Rect::from_min_max(
            track.min,
            pos2(track.left() + track.width() * *value, track.bottom()),
        );
        if filled.width() > 1.0 {
            theme::fill_outline(
                &painter,
                &theme::rounded_outline(filled, 0.4 * rem),
                Fill::Horizontal(theme::CRIMSON_DEEP, theme::CRIMSON),
                1.0,
            );
        }
        let knob = pos2(filled.right(), track.center().y);
        let radius = 0.75 * rem * (1.0 + 0.25 * pop.clamp(0.0, 1.2));
        painter.circle_filled(knob + vec2(0.0, 0.1 * rem), radius, theme::ink(0.3));
        painter.circle_filled(knob, radius, theme::CRIMSON);
        painter.circle_filled(knob, radius - 0.25 * rem, Color32::WHITE);
        changed
    }

    /// An on/off switch in a field row. Returns true when toggled.
    pub fn toggle(
        &mut self,
        id: Id,
        rect: Rect,
        label: &str,
        value: &mut bool,
        enabled: bool,
    ) -> bool {
        let state = self.item(id, rect, Kind::Button, enabled);
        self.describe(id, rect, ui::WidgetType::Checkbox, label, enabled);
        let pop = self.anim.focus(id, state.focused);
        let inner = self.field_row(rect, label, pop);
        let mut changed = false;
        if state.activated {
            *value = !*value;
            changed = true;
            self.cue(Cue::Toggle);
        }
        let rem = self.rem;
        let on = self
            .anim
            .toward(id.with("on"), if *value { 1.0 } else { 0.0 }, 6.0);
        let switch = Rect::from_min_size(
            pos2(inner.right() - 3.2 * rem, inner.center().y - 0.85 * rem),
            vec2(3.2 * rem, 1.7 * rem),
        );
        let painter = self.painter();
        let colour = theme::lerp_colour(theme::ink(0.3), theme::CRIMSON, on);
        theme::rounded(
            &painter,
            switch,
            0.85 * rem,
            Fill::Solid(theme::with_alpha(colour, if enabled { 1.0 } else { 0.45 })),
        );
        let knob = pos2(
            switch.left() + 0.85 * rem + 1.5 * rem * theme::ease_pop(on),
            switch.center().y,
        );
        painter.circle_filled(knob, 0.65 * rem, Color32::WHITE);
        changed
    }

    /// A row of choices, one selected (Open/Cavern). Returns true on change.
    pub fn segmented(
        &mut self,
        id: Id,
        rect: Rect,
        options: &[&str],
        selected: &mut usize,
    ) -> bool {
        let rem = self.rem;
        let painter = self.painter();
        theme::rounded(&painter, rect, 0.9 * rem, Fill::Solid(theme::ink(0.15)));
        let inner = rect.shrink(0.3 * rem);
        let width = inner.width() / options.len().max(1) as f32;
        let mut changed = false;
        for (index, option) in options.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(inner.left() + width * index as f32, inner.top()),
                vec2(width, inner.height()),
            );
            let item = id.with(index);
            let state = self.item(item, r, Kind::Button, true);
            self.describe(item, r, ui::WidgetType::RadioButton, option, true);
            if state.activated && *selected != index {
                *selected = index;
                changed = true;
                self.cue(Cue::Toggle);
            }
            let chosen = *selected == index;
            let painter = self.painter();
            if chosen {
                let lip = r.translate(vec2(0.0, 0.2 * rem));
                theme::rounded(&painter, lip, 0.7 * rem, Fill::Solid(theme::CRIMSON_DEEP));
                theme::rounded(&painter, r, 0.7 * rem, Fill::Solid(theme::CRIMSON));
            } else if state.focused {
                theme::rounded(
                    &painter,
                    r,
                    0.7 * rem,
                    Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
                );
            }
            if state.focused {
                theme::stroke_outline(
                    &painter,
                    &theme::rounded_outline(r.expand(2.0), 0.7 * rem),
                    2.0,
                    if chosen { theme::GOLD } else { theme::CRIMSON },
                );
            }
            let colour = if chosen {
                theme::WHITE
            } else if state.focused {
                theme::CRIMSON
            } else {
                theme::INK
            };
            theme::text_in(
                &painter,
                r,
                vec2(0.5, 0.5),
                option,
                1.0 * rem,
                TextStyle::DisplayPlain(colour),
            );
        }
        changed
    }

    /// A dark pill with gold arrows around a value (the theme picker).
    pub fn carousel(&mut self, id: Id, rect: Rect, label: &str, value: &str) -> i32 {
        let mut state = self.item(id, rect, Kind::Adjust, true);
        self.describe(
            id,
            rect,
            ui::WidgetType::ComboBox,
            &format!("{label}: {value}"),
            true,
        );
        let pop = self.anim.focus(id, state.focused);
        if state.activated && state.step == 0 {
            state.step = match state.click_at {
                Some((x, _)) if x < 0.25 => -1,
                _ => 1,
            };
        }
        let rem = self.rem;
        let painter = self.painter();
        let r = theme::scaled(rect, 1.0 + 0.05 * pop);
        let outline = theme::rounded_outline(r, r.height() / 2.0);
        theme::fill_outline(&painter, &outline, Fill::Solid(theme::dusk(0.7)), 1.0);
        if state.focused {
            theme::stroke_outline(&painter, &outline, 3.0, theme::GOLD);
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(r.expand(4.0), r.height() / 2.0 + 4.0),
                2.0,
                theme::CRIMSON,
            );
        }
        let arrows = r.shrink2(vec2(1.0 * rem, 0.0));
        theme::text_in(
            &painter,
            arrows,
            vec2(0.0, 0.5),
            "‹",
            1.4 * rem,
            TextStyle::DisplayPlain(theme::GOLD),
        );
        theme::text_in(
            &painter,
            arrows,
            vec2(1.0, 0.5),
            "›",
            1.4 * rem,
            TextStyle::DisplayPlain(theme::GOLD),
        );
        let size = theme::fit_size(
            painter.ctx(),
            value,
            1.3 * rem,
            r.width() - 4.0 * rem,
            TextStyle::DisplayPlain(theme::WHITE),
        );
        theme::text_in(
            &painter,
            r,
            vec2(0.5, 0.5),
            value,
            size,
            TextStyle::DisplayPlain(theme::WHITE),
        );
        if state.step != 0 {
            self.cue(Cue::Adjust);
        }
        state.step
    }

    /// The centred tab pill with bumper glyphs; Q/E (LB/RB) switch too.
    /// Returns true when the tab changed.
    pub fn tabs(
        &mut self,
        id: Id,
        centre_top: Pos2,
        labels: &[&str],
        selected: &mut usize,
    ) -> bool {
        let rem = self.rem;
        let painter = self.painter();
        let size = 1.15 * rem;
        let pad = vec2(1.1 * rem, 0.55 * rem);
        let widths: Vec<f32> = labels
            .iter()
            .map(|label| {
                theme::measure(
                    painter.ctx(),
                    label,
                    size,
                    TextStyle::DisplayPlain(theme::PAPER),
                )
                .x + pad.x * 2.0
            })
            .collect();
        let glyph = vec2(2.0 * rem, 1.6 * rem);
        let height = size * 1.3 + pad.y * 2.0;
        let total: f32 = widths.iter().sum::<f32>() + glyph.x * 2.0 + 1.6 * rem;
        let bar = Rect::from_min_size(
            pos2(centre_top.x - total / 2.0, centre_top.y),
            vec2(total, height + 0.6 * rem),
        );
        theme::rounded(
            &painter,
            bar,
            bar.height() / 2.0,
            Fill::Solid(theme::dusk(0.7)),
        );
        let mut changed = false;
        let (prev, next) = (self.nav.actions.tab_prev, self.nav.actions.tab_next);
        if self.nav.live() && (prev || next) && !labels.is_empty() {
            let count = labels.len();
            let target = if next {
                (*selected + 1) % count
            } else {
                (*selected + count - 1) % count
            };
            if target != *selected {
                *selected = target;
                changed = true;
            }
        }
        let device = self.nav.device;
        let left_glyph = Rect::from_min_size(
            pos2(bar.left() + 0.5 * rem, bar.center().y - glyph.y / 2.0),
            glyph,
        );
        self.glyph(left_glyph.center(), Action::TabPrev, device);
        let mut x = left_glyph.right() + 0.3 * rem;
        for (index, label) in labels.iter().enumerate() {
            let r =
                Rect::from_min_size(pos2(x, bar.top() + 0.3 * rem), vec2(widths[index], height));
            x += widths[index];
            let item = id.with(index);
            let state = self.item(item, r, Kind::Button, true);
            self.describe(item, r, ui::WidgetType::RadioButton, label, true);
            if state.activated && *selected != index {
                *selected = index;
                changed = true;
            }
            let chosen = *selected == index;
            let painter = self.painter();
            if chosen {
                theme::rounded(
                    &painter,
                    r.translate(vec2(0.0, 0.2 * rem)),
                    r.height() / 2.0,
                    Fill::Solid(theme::PAPER_DEEP),
                );
                theme::rounded(&painter, r, r.height() / 2.0, Fill::Solid(theme::PAPER));
            }
            if state.focused {
                theme::stroke_outline(
                    &painter,
                    &theme::rounded_outline(r.expand(2.0), r.height() / 2.0 + 2.0),
                    2.0,
                    theme::GOLD,
                );
            }
            let colour = if chosen { theme::CRIMSON } else { theme::PAPER };
            theme::text_in(
                &painter,
                r,
                vec2(0.5, 0.5),
                label,
                size,
                TextStyle::DisplayPlain(colour),
            );
        }
        let right_glyph =
            Rect::from_min_size(pos2(x + 0.3 * rem, bar.center().y - glyph.y / 2.0), glyph);
        self.glyph(right_glyph.center(), Action::TabNext, device);
        if changed {
            self.cue(Cue::Tab);
        }
        changed
    }

    /// A text field with the menu's look. Returns the w2-ui response.
    pub fn text_field(
        &mut self,
        id: Id,
        rect: Rect,
        text: &mut String,
        hint: &str,
        limit: usize,
        dark: bool,
    ) -> ui::Response {
        let state = self.item(id, rect, Kind::Text, true);
        let rem = self.rem;
        let painter = self.painter();
        let (fill, border, colour) = if dark {
            (
                theme::dusk(0.55),
                if state.focused {
                    theme::GOLD
                } else {
                    Color32::from_rgba_unmultiplied(255, 250, 240, 90)
                },
                theme::WHITE,
            )
        } else {
            (
                Color32::from_rgba_unmultiplied(255, 250, 240, 200),
                if state.focused {
                    theme::CRIMSON
                } else {
                    theme::INPUT_BORDER
                },
                theme::INK,
            )
        };
        let outline = theme::rounded_outline(rect, 0.6 * rem);
        theme::fill_outline(&painter, &outline, Fill::Solid(fill), 1.0);
        theme::stroke_outline(&painter, &outline, 2.0, border);
        let inner = rect.shrink2(vec2(0.7 * rem, 0.0));
        let size = (rect.height() * 0.5).min(1.2 * rem);
        let edit_rect = Rect::from_center_size(inner.center(), vec2(inner.width(), size * 1.4));
        let mut child = self
            .ui
            .new_child(ui::UiBuilder::new().max_rect(edit_rect).id_salt(id));
        {
            let style = child.style_mut();
            style.override_font_id = Some(theme::body(size));
            style.visuals.override_text_color = Some(colour);
            style.visuals.extreme_bg_color = Color32::TRANSPARENT;
        }
        let response = child.add(
            ui::TextEdit::singleline(text)
                .id(id)
                .frame(false)
                .char_limit(limit)
                .hint_text(hint)
                .desired_width(edit_rect.width()),
        );
        // Focus moving onto the field gives it the keyboard.
        if state.gained || (state.focused && self.nav.actions.activate) {
            self.ui.ctx().memory_mut(|memory| memory.request_focus(id));
        }
        response
    }

    /// A control glyph (keycap or pad button) centred at `centre`.
    pub fn glyph(&self, centre: Pos2, action: Action, device: Device) {
        let rem = self.rem;
        let painter = self.painter();
        let label = action.glyph(device);
        let size = 0.75 * rem;
        match device {
            Device::Xbox | Device::PlayStation
                if !matches!(action, Action::TabPrev | Action::TabNext) =>
            {
                let radius = 0.85 * rem;
                let (fill, text) = action.pad_colours(device);
                painter.circle_filled(centre, radius, fill);
                theme::text_in(
                    &painter,
                    Rect::from_center_size(centre, vec2(2.0 * radius, 2.0 * radius)),
                    vec2(0.5, 0.5),
                    label,
                    size * 1.1,
                    TextStyle::DisplayPlain(text),
                );
            }
            _ => {
                let width = theme::measure(
                    painter.ctx(),
                    label,
                    size,
                    TextStyle::DisplayPlain(theme::INK),
                )
                .x + 0.8 * rem;
                let r = Rect::from_center_size(centre, vec2(width.max(1.7 * rem), 1.7 * rem));
                theme::rounded(
                    &painter,
                    r.translate(vec2(0.0, 0.18 * rem)),
                    0.35 * rem,
                    Fill::Solid(Color32::from_rgb(0x9a, 0x8a, 0x70)),
                );
                theme::rounded(&painter, r, 0.35 * rem, Fill::Solid(theme::WHITE));
                theme::text_in(
                    &painter,
                    r,
                    vec2(0.5, 0.5),
                    label,
                    size,
                    TextStyle::DisplayPlain(theme::INK),
                );
            }
        }
    }

    /// A small section caption (kickers, column headers).
    pub fn kicker(&self, pos: Pos2, text: &str, colour: Color32) -> Vec2 {
        let spaced: String = text
            .to_uppercase()
            .chars()
            .flat_map(|c| [c, '\u{200a}'])
            .collect();
        theme::text(
            &self.painter(),
            pos,
            &spaced,
            0.72 * self.rem,
            TextStyle::Plain(colour),
        )
    }
}

/// Prompt-bar and glyph actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Confirm,
    Back,
    Alt,
    Menu,
    TabPrev,
    TabNext,
}

impl Action {
    pub fn glyph(self, device: Device) -> &'static str {
        match (self, device) {
            (Self::Confirm, Device::Keyboard) => "Enter",
            (Self::Confirm, Device::Mouse) => "Click",
            (Self::Confirm, Device::Xbox) => "A",
            (Self::Confirm, Device::PlayStation) => "✕",
            (Self::Back, Device::Keyboard) => "Esc",
            (Self::Back, Device::Mouse) => "Right-click",
            (Self::Back, Device::Xbox) => "B",
            (Self::Back, Device::PlayStation) => "○",
            (Self::Alt, Device::PlayStation) => "□",
            (Self::Alt, _) => "X",
            (Self::Menu, Device::Xbox) => "Y",
            (Self::Menu, Device::PlayStation) => "△",
            (Self::Menu, _) => "F1",
            (Self::TabPrev, Device::Xbox) => "LB",
            (Self::TabPrev, Device::PlayStation) => "L1",
            (Self::TabPrev, _) => "Q",
            (Self::TabNext, Device::Xbox) => "RB",
            (Self::TabNext, Device::PlayStation) => "R1",
            (Self::TabNext, _) => "E",
        }
    }

    fn pad_colours(self, device: Device) -> (Color32, Color32) {
        let xbox = |c| (c, Color32::WHITE);
        let ps = |c| (Color32::from_rgb(0x33, 0x33, 0x33), c);
        match (self, device) {
            (Self::Confirm, Device::Xbox) => xbox(Color32::from_rgb(0x3c, 0x9d, 0x34)),
            (Self::Back, Device::Xbox) => xbox(Color32::from_rgb(0xd0, 0x34, 0x2c)),
            (Self::Alt, Device::Xbox) => xbox(Color32::from_rgb(0x2d, 0x6b, 0xd0)),
            (Self::Menu, Device::Xbox) => (Color32::from_rgb(0xe0, 0xb3, 0x1f), theme::INK),
            (Self::Confirm, _) => ps(Color32::from_rgb(0x8f, 0xb6, 0xff)),
            (Self::Back, _) => ps(Color32::from_rgb(0xff, 0x7d, 0x7d)),
            (Self::Alt, _) => ps(Color32::from_rgb(0xff, 0x9b, 0xe6)),
            _ => ps(Color32::from_rgb(0x6f, 0xe0, 0xc4)),
        }
    }
}
