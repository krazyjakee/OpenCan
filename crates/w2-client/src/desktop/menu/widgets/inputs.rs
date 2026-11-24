//! Interactive input widgets: steppers, sliders, toggles, segmented rows,
//! carousels, tabs and text fields.

use w2_ui as ui;
use w2_ui::{Color32, Id, Pos2, Rect, pos2, vec2};

use super::super::focus::Kind;
use super::super::theme::{self, Fill, TextStyle};
use super::{Action, Cue, Kit};

impl Kit<'_> {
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
        self.toggle_control(id, inner, *value, enabled, false);
        changed
    }

    /// The animated on/off pill, right-aligned in `inner`.
    pub fn toggle_control(
        &mut self,
        id: Id,
        inner: Rect,
        checked: bool,
        enabled: bool,
        compact: bool,
    ) {
        let rem = self.rem;
        let (width, radius, travel, knob_radius) = if compact {
            (2.8 * rem, 0.72 * rem, 1.36 * rem, 0.55 * rem)
        } else {
            (3.2 * rem, 0.85 * rem, 1.5 * rem, 0.65 * rem)
        };
        let on = self
            .anim
            .toward(id.with("on"), if checked { 1.0 } else { 0.0 }, 6.0);
        let switch = Rect::from_min_size(
            pos2(inner.right() - width, inner.center().y - radius),
            vec2(width, radius * 2.0),
        );
        let painter = self.painter();
        let colour = theme::lerp_colour(theme::ink(0.3), theme::CRIMSON, on);
        theme::rounded(
            &painter,
            switch,
            radius,
            Fill::Solid(theme::with_alpha(colour, if enabled { 1.0 } else { 0.45 })),
        );
        let knob = pos2(
            switch.left() + radius + travel * theme::ease_pop(on),
            switch.center().y,
        );
        painter.circle_filled(knob, knob_radius, Color32::WHITE);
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
}
