//! Editor-modal controls built on the menu kit: clipped scrolling regions,
//! dropdown pickers, ranged sliders, list rows and confirmations.

use super::*;
use theme::{Fill, TextStyle};
use widgets::ButtonStyle;

/// Draw with a child Ui clipped to `clip`: items outside it are neither
/// painted nor clickable, but still take part in directional focus.
pub(in crate::desktop::menu) fn clipped<R>(
    kit: &mut Kit,
    clip: Rect,
    add: impl FnOnce(&mut Kit) -> R,
) -> R {
    let clip = clip.intersect(kit.ui.clip_rect());
    let mut child = kit.ui.new_child(ui::UiBuilder::new().max_rect(clip));
    child.set_clip_rect(clip);
    let mut inner = Kit {
        ui: &mut child,
        nav: &mut *kit.nav,
        art: kit.art,
        anim: &mut *kit.anim,
        cues: &mut *kit.cues,
        rem: kit.rem,
        toast: &mut *kit.toast,
    };
    add(&mut inner)
}

/// A vertically scrolling region's offset, kept between frames.
#[derive(Default, Clone, Copy)]
pub(in crate::desktop::menu) struct Scroll {
    pub offset: f32,
    content: f32,
    /// The bar drawn last frame: its track and thumb length.
    bar: Option<(Rect, f32)>,
    /// While the bar is held: the pointer's distance below the thumb's top.
    grab: Option<f32>,
}

impl Scroll {
    /// Apply the wheel while the pointer is over `view` (the region owns the
    /// wheel; controls inside it never take it), and a held bar, then clamp.
    pub fn begin(&mut self, kit: &mut Kit, view: Rect) -> f32 {
        let overflow = (self.content - view.height()).max(0.0);
        if overflow > 0.0 && kit.nav.live() {
            let delta = kit.ui.ctx().input_mut(|input| {
                let over = input
                    .pointer
                    .hover_pos()
                    .is_some_and(|pos| view.contains(pos));
                if !over {
                    return 0.0;
                }
                let delta = input.raw_scroll_delta.y;
                input.raw_scroll_delta = Vec2::ZERO;
                input.smooth_scroll_delta = Vec2::ZERO;
                delta
            });
            self.offset -= delta;
            self.drag(kit, overflow);
        } else {
            self.grab = None;
        }
        self.offset = self.offset.clamp(0.0, overflow);
        self.offset
    }

    /// The content height measured by the last `end`.
    pub fn content(&self) -> f32 {
        self.content
    }

    /// Hold the thumb and drag it, or press the track to bring the thumb
    /// there and keep dragging, as a desktop scroll bar does.
    fn drag(&mut self, kit: &Kit, overflow: f32) {
        let Some((track, length)) = self.bar else {
            self.grab = None;
            return;
        };
        let (pressed, down, pos) = kit.ui.input(|input| {
            (
                input.pointer.button_pressed(ui::PointerButton::Primary),
                input.pointer.primary_down(),
                input.pointer.interact_pos(),
            )
        });
        let Some(pos) = pos else {
            return;
        };
        let travel = (track.height() - length).max(1.0);
        // A thin bar is hard to hit: accept a press a little either side.
        let hit = track.expand2(vec2(0.35 * kit.rem, 0.0));
        if pressed && hit.contains(pos) {
            let top = track.top() + travel * (self.offset / overflow).clamp(0.0, 1.0);
            self.grab = Some(if pos.y >= top && pos.y <= top + length {
                pos.y - top
            } else {
                length / 2.0
            });
        }
        if let Some(grab) = self.grab {
            self.offset = ((pos.y - grab - track.top()) / travel).clamp(0.0, 1.0) * overflow;
            kit.hold_scroll();
            kit.ui.ctx().request_repaint();
        }
        if !down {
            self.grab = None;
        }
    }

    /// Bring a focused item drawn at `item` into `view` on the next frame.
    pub fn reveal(&mut self, kit: &Kit, view: Rect, item: Rect) {
        let margin = 0.4 * kit.rem;
        if item.top() < view.top() {
            self.offset -= view.top() - item.top() + margin;
        } else if item.bottom() > view.bottom() {
            self.offset += item.bottom() - view.bottom() + margin;
        } else {
            return;
        }
        self.offset = self.offset.max(0.0);
        kit.ui.ctx().request_repaint();
    }

    /// Record the content height and draw a thin bar when it overflows.
    pub fn end(&mut self, kit: &Kit, view: Rect, content: f32) {
        self.content = content;
        self.bar = None;
        let overflow = content - view.height();
        if overflow <= 1.0 {
            return;
        }
        let rem = kit.rem;
        let painter = kit.painter();
        let track = Rect::from_min_max(
            pos2(view.right() + 0.25 * rem, view.top()),
            pos2(view.right() + 0.55 * rem, view.bottom()),
        );
        theme::rounded(&painter, track, 0.15 * rem, Fill::Solid(theme::ink(0.12)));
        let length = (view.height() / content * track.height()).max(2.0 * rem);
        let top =
            track.top() + (track.height() - length) * (self.offset / overflow).clamp(0.0, 1.0);
        let thumb = Rect::from_min_size(pos2(track.left(), top), vec2(track.width(), length));
        let alpha = if self.grab.is_some() { 0.95 } else { 0.7 };
        theme::rounded(
            &painter,
            thumb,
            0.15 * rem,
            Fill::Solid(theme::with_alpha(theme::INK_SOFT, alpha)),
        );
        self.bar = Some((track, length));
    }
}

/// Keyboard step for a ranged control: single units for small ranges, a
/// round hundredth of wide ones (dragging still reaches every value).
pub(super) fn range_step(minimum: i32, maximum: i32) -> i32 {
    let span = (maximum - minimum).max(0);
    if span <= 200 {
        return 1;
    }
    let wanted = span as f32 / 100.0;
    [2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000]
        .into_iter()
        .find(|step| *step as f32 >= wanted)
        .unwrap_or(1000)
}

/// The next value after stepping `value` by `steps` within the range.
pub(super) fn stepped(value: i32, steps: i32, minimum: i32, maximum: i32) -> i32 {
    let step = range_step(minimum, maximum);
    let next = if value < minimum || value > maximum {
        // Imported values outside the editor range move to the nearest end.
        if steps > 0 {
            minimum.max(value.min(maximum))
        } else {
            maximum.min(value.max(minimum))
        }
    } else if steps > 0 {
        // Land on the step grid, so 7 + 5 → 10 rather than 12.
        (value / step + steps) * step
    } else {
        ((value + step - 1) / step + steps) * step
    };
    next.clamp(minimum, maximum)
}

/// The paper row behind a field: caption on the left. Returns the area for
/// the control on the right of the caption.
pub(super) fn row_frame(
    kit: &mut Kit,
    rect: Rect,
    caption: &str,
    focus: f32,
    enabled: bool,
) -> Rect {
    let rem = kit.rem;
    let painter = kit.painter();
    let r = theme::scaled(rect, 1.0 + 0.015 * focus);
    let fill = theme::lerp_colour(
        theme::ink(0.07),
        Color32::from_rgba_unmultiplied(255, 255, 255, 140),
        focus.clamp(0.0, 1.0),
    );
    theme::rounded(&painter, r, 0.5 * rem, Fill::Solid(fill));
    if focus > 0.5 {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(r, 0.5 * rem),
            2.0,
            theme::with_alpha(theme::CRIMSON, focus.min(1.0)),
        );
    }
    let inner = r.shrink2(vec2(0.7 * rem, 0.0));
    let caption_width = inner.width() * 0.46;
    let size = theme::fit_size(
        painter.ctx(),
        caption,
        0.82 * rem,
        caption_width,
        TextStyle::Plain(theme::INK),
    );
    theme::text_in(
        &painter,
        Rect::from_min_size(inner.min, vec2(caption_width, inner.height())),
        vec2(0.0, 0.5),
        caption,
        size,
        TextStyle::Plain(if enabled {
            theme::INK
        } else {
            theme::ink(0.45)
        }),
    );
    Rect::from_min_max(
        pos2(inner.left() + caption_width + 0.5 * rem, inner.top()),
        inner.max,
    )
}

/// A trackbar over `minimum..=maximum` with the original readout. Returns
/// the new value when it changed.
#[allow(clippy::too_many_arguments)]
pub(super) fn range_row(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    caption: &str,
    value: i32,
    (minimum, maximum): (i32, i32),
    readout: &str,
    enabled: bool,
) -> (focus::ItemState, Option<i32>) {
    let state = kit.item(id, rect, focus::Kind::Adjust, enabled);
    kit.describe(
        id,
        rect,
        ui::WidgetType::Slider,
        &format!("{caption}: {readout}"),
        enabled,
    );
    let pop = kit.anim.focus(id, state.focused);
    let control = row_frame(kit, rect, caption, pop, enabled);
    let rem = kit.rem;
    let readout_width = 5.6 * rem;
    let track = Rect::from_min_max(
        pos2(control.left(), control.center().y - 0.28 * rem),
        pos2(
            control.right() - readout_width - 0.6 * rem,
            control.center().y + 0.28 * rem,
        ),
    );
    let mut next = None;
    if state.step != 0 {
        let candidate = stepped(value, state.step, minimum, maximum);
        if candidate == value {
            kit.cue(Cue::Denied);
        } else {
            next = Some(candidate);
            kit.cue(Cue::Adjust);
        }
    }
    let pressed = kit.ui.input(|input| input.pointer.primary_down());
    if enabled
        && state.hovered
        && pressed
        && track.width() > 1.0
        && let Some(pos) = kit.ui.input(|input| input.pointer.interact_pos())
        && pos.x >= track.left() - 0.6 * rem
        && pos.x <= track.right() + 0.6 * rem
    {
        let t = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let candidate = minimum + ((maximum - minimum) as f32 * t).round() as i32;
        if candidate != value {
            next = Some(candidate);
            kit.cue(Cue::Adjust);
        }
    }
    let shown = next.unwrap_or(value);
    let painter = kit.painter();
    let alpha = if enabled { 1.0 } else { 0.45 };
    theme::rounded(
        &painter,
        track,
        0.28 * rem,
        Fill::Solid(theme::ink(0.2 * alpha)),
    );
    let span = (maximum - minimum).max(1) as f32;
    let t = ((shown - minimum) as f32 / span).clamp(0.0, 1.0);
    let filled = Rect::from_min_max(
        track.min,
        pos2(track.left() + track.width() * t, track.bottom()),
    );
    if filled.width() > 1.0 {
        theme::fill_outline(
            &painter,
            &theme::rounded_outline(filled, 0.28 * rem),
            Fill::Horizontal(
                theme::with_alpha(theme::CRIMSON_DEEP, alpha),
                theme::with_alpha(theme::CRIMSON, alpha),
            ),
            1.0,
        );
    }
    let knob = pos2(filled.right(), track.center().y);
    let radius = 0.55 * rem * (1.0 + 0.25 * pop.clamp(0.0, 1.2));
    painter.circle_filled(
        knob + vec2(0.0, 0.08 * rem),
        radius,
        theme::ink(0.3 * alpha),
    );
    painter.circle_filled(knob, radius, theme::with_alpha(theme::CRIMSON, alpha));
    painter.circle_filled(knob, radius - 0.2 * rem, Color32::WHITE);
    let readout_rect = Rect::from_min_max(
        pos2(control.right() - readout_width, control.top()),
        control.max,
    );
    let size = theme::fit_size(
        painter.ctx(),
        readout,
        0.95 * rem,
        readout_width,
        TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
    );
    theme::text_in(
        &painter,
        readout_rect,
        vec2(1.0, 0.5),
        readout,
        size,
        TextStyle::DisplayPlain(if enabled {
            theme::CRIMSON_DEEP
        } else {
            theme::ink(0.4)
        }),
    );
    (state, next)
}

/// An on/off switch row. Returns the new value when toggled.
pub(super) fn toggle_row(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    caption: &str,
    value: bool,
    enabled: bool,
) -> (focus::ItemState, Option<bool>) {
    let state = kit.item(id, rect, focus::Kind::Button, enabled);
    kit.describe(id, rect, ui::WidgetType::Checkbox, caption, enabled);
    let pop = kit.anim.focus(id, state.focused);
    let control = row_frame(kit, rect, caption, pop, enabled);
    let next = state.activated.then_some(!value);
    if next.is_some() {
        kit.cue(Cue::Toggle);
    }
    let shown = next.unwrap_or(value);
    let rem = kit.rem;
    let on = kit
        .anim
        .toward(id.with("on"), if shown { 1.0 } else { 0.0 }, 6.0);
    let switch = Rect::from_min_size(
        pos2(control.right() - 2.8 * rem, control.center().y - 0.72 * rem),
        vec2(2.8 * rem, 1.44 * rem),
    );
    let painter = kit.painter();
    let colour = theme::lerp_colour(theme::ink(0.3), theme::CRIMSON, on);
    theme::rounded(
        &painter,
        switch,
        0.72 * rem,
        Fill::Solid(theme::with_alpha(colour, if enabled { 1.0 } else { 0.45 })),
    );
    let knob = pos2(
        switch.left() + 0.72 * rem + 1.36 * rem * theme::ease_pop(on),
        switch.center().y,
    );
    painter.circle_filled(knob, 0.55 * rem, Color32::WHITE);
    (state, next)
}

/// `‹ caption ›` over a fixed list of original choices. Returns the chosen
/// value when it changed.
pub(super) fn choice_row(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    caption: &str,
    (value, readout): (i32, &str),
    choices: &[(i32, &'static str)],
    enabled: bool,
) -> (focus::ItemState, Option<i32>) {
    let mut state = kit.item(id, rect, focus::Kind::Adjust, enabled);
    kit.describe(
        id,
        rect,
        ui::WidgetType::ComboBox,
        &format!("{caption}: {readout}"),
        enabled,
    );
    let pop = kit.anim.focus(id, state.focused);
    let control = row_frame(kit, rect, caption, pop, enabled);
    if state.activated && state.step == 0 {
        state.step = kit.stepper_click_step(rect, control, readout, state.click_at);
    }
    let mut next = None;
    if state.step != 0 && !choices.is_empty() {
        let position = choices
            .iter()
            .position(|(candidate, _)| *candidate == value);
        let target = match position {
            Some(index) => index as i32 + state.step,
            None if state.step > 0 => 0,
            None => choices.len() as i32 - 1,
        };
        if (0..choices.len() as i32).contains(&target) {
            next = Some(choices[target as usize].0);
            kit.cue(Cue::Adjust);
        } else {
            kit.cue(Cue::Denied);
            state.step = 0;
        }
    }
    let shown = next
        .and_then(|value| choices.iter().find(|(candidate, _)| *candidate == value))
        .map_or(readout, |(_, label)| label);
    kit.stepper_control(id, control, shown, state.focused, enabled, state.step);
    (state, next)
}

/// A read-only value row (imported values the original control cannot
/// show). Focusable; activating explains why it cannot change.
pub(super) fn value_row(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    caption: &str,
    value: &str,
) -> focus::ItemState {
    let state = kit.item(id, rect, focus::Kind::Button, false);
    kit.describe(
        id,
        rect,
        ui::WidgetType::Label,
        &format!("{caption}: {value}"),
        false,
    );
    let pop = kit.anim.focus(id, state.focused);
    let control = row_frame(kit, rect, caption, pop, true);
    let painter = kit.painter();
    theme::text_in(
        &painter,
        control,
        vec2(1.0, 0.5),
        value,
        0.85 * kit.rem,
        TextStyle::Plain(theme::INK_SOFT),
    );
    if state.focused && kit.nav.actions.activate {
        kit.toast(
            "Kept as imported",
            "This value is outside what the editor can set",
        );
    }
    state
}

/// A selectable list entry (weapon rows, speech cues).
pub(super) fn list_row(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    label: &str,
    marker: bool,
    selected: bool,
) -> focus::ItemState {
    let state = kit.item(id, rect, focus::Kind::Button, true);
    kit.describe(id, rect, ui::WidgetType::RadioButton, label, true);
    let rem = kit.rem;
    let painter = kit.painter();
    if selected {
        theme::rounded(
            &painter,
            rect,
            0.4 * rem,
            Fill::Solid(theme::with_alpha(theme::CRIMSON, 0.16)),
        );
    }
    if state.focused {
        theme::rounded(
            &painter,
            rect,
            0.4 * rem,
            Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 120)),
        );
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(rect, 0.4 * rem),
            2.0,
            theme::CRIMSON,
        );
    }
    let inner = rect.shrink2(vec2(0.6 * rem, 0.0));
    let colour = if selected {
        theme::CRIMSON_DEEP
    } else {
        theme::INK
    };
    let text = if marker {
        format!("{label} ●")
    } else {
        label.to_owned()
    };
    let size = theme::fit_size(
        painter.ctx(),
        &text,
        0.85 * rem,
        inner.width(),
        TextStyle::Plain(colour),
    );
    theme::text_in(
        &painter,
        inner,
        vec2(0.0, 0.5),
        &text,
        size,
        TextStyle::Plain(colour),
    );
    if state.activated && !selected {
        kit.cue(Cue::Toggle);
    }
    state
}

/// A small caption above a control.
pub(super) fn caption(kit: &Kit, pos: Pos2, text: &str) {
    theme::text(
        &kit.painter(),
        pos,
        text,
        0.78 * kit.rem,
        TextStyle::Plain(theme::INK_SOFT),
    );
}

/// The closed picker: a white box with the current value and a ▾.
pub(super) fn select_box(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    label: &str,
    value: &str,
    enabled: bool,
) -> focus::ItemState {
    let state = kit.item(id, rect, focus::Kind::Button, enabled);
    kit.describe(
        id,
        rect,
        ui::WidgetType::ComboBox,
        &format!("{label}: {value}"),
        enabled,
    );
    let rem = kit.rem;
    let painter = kit.painter();
    let outline = theme::rounded_outline(rect, 0.45 * rem);
    theme::fill_outline(
        &painter,
        &outline,
        Fill::Solid(Color32::from_rgba_unmultiplied(
            255,
            250,
            240,
            if enabled { 230 } else { 140 },
        )),
        1.0,
    );
    theme::stroke_outline(
        &painter,
        &outline,
        2.0,
        if state.focused {
            theme::CRIMSON
        } else {
            theme::INPUT_BORDER
        },
    );
    let inner = rect.shrink2(vec2(0.7 * rem, 0.0));
    let text_area = Rect::from_min_max(inner.min, pos2(inner.right() - 1.6 * rem, inner.bottom()));
    let colour = if enabled {
        theme::INK
    } else {
        theme::ink(0.45)
    };
    let size = theme::fit_size(
        painter.ctx(),
        value,
        0.95 * rem,
        text_area.width(),
        TextStyle::Plain(colour),
    );
    theme::text_in(
        &painter,
        text_area,
        vec2(0.0, 0.5),
        value,
        size,
        TextStyle::Plain(colour),
    );
    theme::text_in(
        &painter,
        inner,
        vec2(1.0, 0.5),
        "▾",
        1.0 * rem,
        TextStyle::DisplayPlain(if state.focused {
            theme::CRIMSON
        } else {
            theme::INK_SOFT
        }),
    );
    state
}

/// One entry of an open dropdown.
pub(super) struct Entry {
    pub label: String,
    pub enabled: bool,
    pub selected: bool,
}

/// An open dropdown list below `anchor`, drawn above everything else.
/// Returns the chosen entry, or `Some(None)` when it should close.
pub(super) fn dropdown(
    kit: &mut Kit,
    id: Id,
    anchor: Rect,
    entries: &[Entry],
    scroll: &mut Scroll,
    reason: &str,
) -> Option<Option<usize>> {
    let rem = kit.rem;
    let screen = kit.ui.ctx().content_rect();
    let row = 2.0 * rem;
    let height = (entries.len().max(1) as f32 * row + 0.6 * rem).min(18.0 * rem);
    let below = screen.bottom() - anchor.bottom() - rem;
    let top = if below >= height.min(10.0 * rem) {
        anchor.bottom() + 0.2 * rem
    } else {
        (anchor.top() - 0.2 * rem - height).max(screen.top() + rem)
    };
    let frame = Rect::from_min_size(
        pos2(anchor.left(), top),
        vec2(anchor.width(), height.min(below.max(height))),
    );
    let mut result = None;
    chrome::scoped(kit, |kit| {
        let painter = kit.painter();
        let outline = theme::rounded_outline(frame, 0.5 * rem);
        theme::soft_shadow(
            &painter,
            &outline,
            vec2(0.0, 0.6 * rem),
            1.0 * rem,
            Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        );
        theme::fill_outline(&painter, &outline, Fill::Solid(theme::WHITE), 1.0);
        theme::stroke_outline(&painter, &outline, 2.0, theme::INPUT_BORDER);
        let view = frame.shrink2(vec2(0.3 * rem, 0.3 * rem));
        // Open on the selected entry, scrolled into view.
        let entry_id = |index: usize| id.with(("entry", index));
        if !(0..entries.len()).any(|index| kit.nav.focused() == Some(entry_id(index))) {
            let start = entries
                .iter()
                .position(|entry| entry.selected)
                .or_else(|| entries.iter().position(|entry| entry.enabled))
                .unwrap_or(0);
            kit.nav.set_focus(entry_id(start));
            scroll.offset = start as f32 * row - (view.height() - row) / 2.0;
            scroll.content = entries.len() as f32 * row;
        }
        let offset = scroll.begin(kit, view);
        let chosen = clipped(kit, view, |kit| {
            let mut chosen = None;
            for (index, entry) in entries.iter().enumerate() {
                let rect = Rect::from_min_size(
                    pos2(view.left(), view.top() + index as f32 * row - offset),
                    vec2(view.width() - 0.8 * rem, row - 0.15 * rem),
                );
                let item = entry_id(index);
                let state = kit.item(item, rect, focus::Kind::Button, entry.enabled);
                kit.describe(
                    item,
                    rect,
                    ui::WidgetType::RadioButton,
                    &entry.label,
                    entry.enabled,
                );
                let painter = kit.painter();
                if entry.selected {
                    theme::rounded(
                        &painter,
                        rect,
                        0.35 * rem,
                        Fill::Solid(theme::with_alpha(theme::CRIMSON, 0.16)),
                    );
                }
                if state.focused {
                    theme::stroke_outline(
                        &painter,
                        &theme::rounded_outline(rect, 0.35 * rem),
                        2.0,
                        theme::CRIMSON,
                    );
                }
                let colour = if !entry.enabled {
                    theme::ink(0.4)
                } else if entry.selected {
                    theme::CRIMSON_DEEP
                } else {
                    theme::INK
                };
                let inner = rect.shrink2(vec2(0.6 * rem, 0.0));
                let size = theme::fit_size(
                    painter.ctx(),
                    &entry.label,
                    0.88 * rem,
                    inner.width(),
                    TextStyle::Plain(colour),
                );
                theme::text_in(
                    &painter,
                    inner,
                    vec2(0.0, 0.5),
                    &entry.label,
                    size,
                    TextStyle::Plain(colour),
                );
                if state.gained && kit.nav.moved {
                    scroll.reveal(kit, view, rect);
                }
                if state.activated {
                    chosen = Some(index);
                }
                if !entry.enabled && state.focused && kit.nav.actions.activate && !reason.is_empty()
                {
                    kit.toast("Not now", reason);
                }
            }
            chosen
        });
        scroll.end(kit, view, entries.len() as f32 * row);
        if let Some(index) = chosen {
            result = Some(Some(index));
        }
        // A click anywhere else closes the list.
        let clicked_outside = kit.ui.input(|input| {
            input.pointer.any_click()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !frame.contains(pos) && !anchor.contains(pos))
        });
        if kit.nav.actions.back || clicked_outside {
            kit.nav.actions.back = false;
            result.get_or_insert(None);
        }
    });
    result
}

/// A small confirmation over the editor. Returns the chosen button's index;
/// Back picks `cancel`.
pub(in crate::desktop::menu) fn confirm(
    kit: &mut Kit,
    id: Id,
    title: &str,
    message: &str,
    buttons: &[(&str, ButtonStyle)],
    cancel: usize,
) -> Option<usize> {
    let rem = kit.rem;
    let screen = kit.ui.ctx().content_rect();
    let mut result = None;
    chrome::scoped(kit, |kit| {
        let inner = kit.modal_box(screen, vec2(34.0 * rem, 15.0 * rem), title, None, 0.0);
        let painter = kit.painter();
        theme::paragraph(
            &painter,
            inner.min,
            inner.width(),
            message,
            0.95 * rem,
            theme::INK,
        );
        let width = ((inner.width() - (buttons.len() as f32 - 1.0) * 0.8 * rem)
            / buttons.len() as f32)
            .min(11.0 * rem);
        let total = width * buttons.len() as f32 + (buttons.len() as f32 - 1.0) * 0.8 * rem;
        let mut x = inner.center().x - total / 2.0;
        let y = inner.bottom() - 3.0 * rem;
        // Open on the safe answer.
        if !(0..buttons.len()).any(|index| kit.nav.focused() == Some(id.with(index))) {
            kit.nav.set_focus(id.with(cancel));
        }
        for (index, (label, style)) in buttons.iter().enumerate() {
            let item = id.with(index);
            let rect = Rect::from_min_size(pos2(x, y), vec2(width, 2.8 * rem));
            if kit.button(item, rect, label, *style, true).activated {
                result = Some(index);
            }
            x += width + 0.8 * rem;
        }
        if kit.nav.actions.back {
            kit.nav.actions.back = false;
            kit.cue(Cue::Back);
            result.get_or_insert(cancel);
        }
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::menu::art::MenuArt;

    const VIEW: Rect = Rect {
        min: pos2(100.0, 100.0),
        max: pos2(400.0, 300.0),
    };

    /// Everything one frame of the test region keeps between frames.
    #[derive(Default)]
    struct Region {
        ctx: ui::Context,
        nav: Nav,
        anim: Anim,
        scroll: Scroll,
    }

    impl Region {
        /// One frame of `events` over a region of `content` points holding a
        /// stepper row near its top. Returns the stepper's step.
        fn frame(&mut self, content: f32, events: Vec<ui::Event>) -> i32 {
            let art = MenuArt::default();
            let raw = ui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                ..ui::RawInput::default()
            };
            let (nav, anim, scroll) = (&mut self.nav, &mut self.anim, &mut self.scroll);
            let mut step = 0;
            let _ = self.ctx.run_ui(raw, |ui| {
                nav.begin(ui.ctx());
                let mut cues = Vec::new();
                let mut toast = None;
                let mut kit = Kit {
                    ui,
                    nav: &mut *nav,
                    art: &art,
                    anim: &mut *anim,
                    cues: &mut cues,
                    rem: 10.0,
                    toast: &mut toast,
                };
                let offset = scroll.begin(&mut kit, VIEW);
                let row = Rect::from_min_size(
                    pos2(VIEW.left(), VIEW.top() + 20.0 - offset),
                    vec2(VIEW.width(), 30.0),
                );
                step = kit.stepper(Id::new("test-stepper"), row, "Value", "5", true);
                scroll.end(&kit, VIEW, content);
            });
            step
        }
    }

    fn moved(pos: Pos2) -> ui::Event {
        ui::Event::PointerMoved(pos)
    }

    fn button(pos: Pos2, pressed: bool) -> ui::Event {
        ui::Event::PointerButton {
            pos,
            button: ui::PointerButton::Primary,
            pressed,
            modifiers: ui::Modifiers::NONE,
        }
    }

    fn wheel(delta_y: f32) -> ui::Event {
        ui::Event::MouseWheel {
            unit: ui::MouseWheelUnit::Point,
            delta: vec2(0.0, delta_y),
            modifiers: ui::Modifiers::NONE,
            phase: ui::TouchPhase::Move,
        }
    }

    #[test]
    fn the_wheel_scrolls_past_a_stepper_without_changing_it() {
        let over = pos2(200.0, 135.0);
        // A long region: the wheel scrolls it.
        let mut region = Region::default();
        region.frame(1000.0, vec![moved(over)]);
        for delta in [-40.0, 40.0, -40.0] {
            assert_eq!(region.frame(1000.0, vec![moved(over), wheel(delta)]), 0);
        }
        assert_eq!(region.scroll.offset, 40.0);
        // A region that fits: nothing scrolls, and the stepper still ignores it.
        let mut region = Region::default();
        region.frame(150.0, vec![moved(over)]);
        for delta in [-40.0, 40.0] {
            assert_eq!(region.frame(150.0, vec![moved(over), wheel(delta)]), 0);
        }
        assert_eq!(region.scroll.offset, 0.0);
    }

    #[test]
    fn the_bar_can_be_held_and_dragged() {
        // 1000 points in a 200-point view: a 40-point thumb over 160 points
        // of travel for 800 points of offset.
        let mut region = Region::default();
        region.frame(1000.0, Vec::new());
        let thumb = pos2(VIEW.right() + 4.0, VIEW.top() + 5.0);
        region.frame(1000.0, vec![moved(thumb), button(thumb, true)]);
        assert_eq!(region.scroll.offset, 0.0);
        let held = thumb + vec2(-30.0, 80.0);
        region.frame(1000.0, vec![moved(held)]);
        assert_eq!(region.scroll.offset, 400.0);
        region.frame(1000.0, vec![button(held, false)]);
        region.frame(1000.0, vec![moved(held + vec2(0.0, 60.0))]);
        assert_eq!(region.scroll.offset, 400.0, "released");
        // Pressing the track below the thumb brings the thumb's middle there.
        let track = pos2(VIEW.right() + 4.0, VIEW.bottom() - 50.0);
        region.frame(1000.0, vec![moved(track), button(track, true)]);
        assert_eq!(region.scroll.offset, 650.0);
        region.frame(1000.0, vec![button(track, false)]);
    }

    #[test]
    fn steps_stay_on_a_round_grid() {
        assert_eq!(range_step(0, 10), 1);
        assert_eq!(range_step(10, 200), 1);
        assert_eq!(range_step(0, 2000), 20);
        assert_eq!(range_step(0, 2500), 25);
        assert_eq!(range_step(0, 8000), 100);
        assert_eq!(stepped(5, 1, 0, 10), 6);
        assert_eq!(stepped(0, -1, 0, 10), 0);
        assert_eq!(stepped(7, 1, 0, 2000), 20);
        assert_eq!(stepped(27, -1, 0, 2000), 20);
        assert_eq!(stepped(20, -1, 0, 2000), 0);
        assert_eq!(stepped(7990, 1, 0, 8000), 8000);
    }

    #[test]
    fn imported_values_outside_the_range_step_back_inside() {
        assert_eq!(stepped(-1, 1, 0, 10), 0);
        assert_eq!(stepped(99, -1, 0, 10), 10);
        assert_eq!(stepped(99, 1, 0, 10), 10);
    }
}
