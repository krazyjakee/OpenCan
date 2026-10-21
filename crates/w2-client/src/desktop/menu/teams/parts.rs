//! The barracks' own widgets: roster cards, name inputs, the dice, chips.

use super::*;
use focus::{ItemState, Kind};

/// Run `add` with painting and hit-testing clipped to `clip` (scrolling lists).
pub(super) fn clipped<R>(kit: &mut Kit, clip: Rect, add: impl FnOnce(&mut Kit) -> R) -> R {
    let clip = clip.intersect(kit.ui.clip_rect());
    let mut child = kit.ui.new_child(
        ui::UiBuilder::new()
            .max_rect(clip)
            .id_salt("menu-teams-clip"),
    );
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

/// A team in the roster: paper card, name and meta line; the team being
/// edited carries a crimson bar, the focused one slides right.
pub(super) fn roster_card(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    name: &str,
    meta: &str,
    current: bool,
    seed: u32,
) -> ItemState {
    let rem = kit.rem;
    let state = kit.item(id, rect, Kind::Button, true);
    kit.describe(
        id,
        rect,
        ui::WidgetType::Button,
        &format!("{name}: {meta}"),
        true,
    );
    let pop = kit.anim.focus(id, state.focused);
    let r = theme::scaled(rect, 1.0 + 0.03 * pop).translate(vec2(0.6 * rem * pop, 0.0));
    kit.paper(r, 0.9 * rem, seed);
    let painter = kit.painter();
    if state.focused {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(r.expand(3.0), 1.0 * rem),
            3.0,
            theme::CRIMSON,
        );
    }
    let mut left = r.left() + 0.9 * rem;
    if current {
        let bar = Rect::from_min_max(
            pos2(r.left() + 0.1 * rem, r.top() + 0.35 * rem),
            pos2(r.left() + 0.55 * rem, r.bottom() - 0.35 * rem),
        );
        theme::rounded(&painter, bar, 0.2 * rem, Fill::Solid(theme::CRIMSON));
        left += 0.3 * rem;
    }
    let width = r.right() - 0.9 * rem - left;
    let style = TextStyle::DisplayPlain(theme::INK);
    let size = theme::fit_size(painter.ctx(), name, 1.15 * rem, width, style);
    let name_height = theme::measure(painter.ctx(), name, size, style).y;
    let meta_size = theme::fit_size(
        painter.ctx(),
        meta,
        0.72 * rem,
        width,
        TextStyle::Plain(theme::INK_SOFT),
    );
    let total = name_height + 1.1 * rem;
    let top = r.center().y - total / 2.0;
    theme::text(&painter, pos2(left, top), name, size, style);
    theme::text(
        &painter,
        pos2(left, top + name_height + 0.1 * rem),
        meta,
        meta_size,
        TextStyle::Plain(theme::INK_SOFT),
    );
    state
}

/// "+ New team" (dashed, pale) or "Statistics" (dark) at the roster's foot.
pub(super) fn roster_action(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    label: &str,
    dark: bool,
    enabled: bool,
) -> ItemState {
    let rem = kit.rem;
    let state = kit.item(id, rect, Kind::Button, enabled);
    kit.describe(id, rect, ui::WidgetType::Button, label, enabled);
    let pop = kit.anim.focus(id, state.focused);
    let r = theme::scaled(rect, 1.0 + 0.03 * pop).translate(vec2(0.6 * rem * pop, 0.0));
    let painter = kit.painter();
    let radius = 0.9 * rem;
    let alpha = if enabled { 1.0 } else { 0.5 };
    let colour = if dark {
        theme::rounded(&painter, r, radius, Fill::Solid(theme::dusk(0.6)));
        theme::PAPER
    } else {
        theme::rounded(
            &painter,
            r,
            radius,
            Fill::Solid(Color32::from_rgba_unmultiplied(255, 250, 240, 191)),
        );
        dashed(
            &painter,
            &theme::rounded_outline(r.shrink(1.5), radius),
            3.0,
            0.55 * rem,
            0.4 * rem,
            theme::ink(0.4),
        );
        theme::CRIMSON
    };
    if state.focused {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(r.expand(3.0), radius + 1.0),
            3.0,
            if dark { theme::GOLD } else { theme::CRIMSON },
        );
    }
    theme::text_in(
        &painter,
        r,
        vec2(0.5, 0.5),
        label,
        1.05 * rem,
        TextStyle::DisplayPlain(theme::with_alpha(colour, alpha)),
    );
    if state.activated {
        kit.cue(Cue::Confirm);
    }
    state
}

/// A dashed stroke along a closed outline.
fn dashed(painter: &ui::Painter, outline: &[Pos2], width: f32, on: f32, off: f32, colour: Color32) {
    let stroke = ui::Stroke::new(width, colour);
    let mut travelled = 0.0f32;
    for (index, start) in outline.iter().enumerate() {
        let end = outline[(index + 1) % outline.len()];
        let length = start.distance(end);
        let mut at = 0.0;
        while at < length {
            let phase = travelled % (on + off);
            let span = if phase < on {
                on - phase
            } else {
                on + off - phase
            };
            // Always advance, so float rounding can never stall the walk.
            let next = (at + span.max(0.25)).min(length);
            if phase < on {
                let a = *start + (end - *start) * (at / length);
                let b = *start + (end - *start) * (next / length);
                painter.line_segment([a, b], stroke);
            }
            travelled += next - at;
            at = next;
        }
    }
}

/// A borderless parchment input in the display face (team and worm names).
#[allow(clippy::too_many_arguments)]
pub(super) fn input(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    label: &str,
    text: &mut String,
    limit: usize,
    size: f32,
    colour: Color32,
    enabled: bool,
) -> ItemState {
    let rem = kit.rem;
    let state = kit.item(id, rect, Kind::Text, enabled);
    let typing = kit.ui.ctx().memory(|memory| memory.focused() == Some(id));
    let painter = kit.painter();
    let lit = state.focused || typing;
    theme::rounded(
        &painter,
        rect,
        0.7 * rem,
        Fill::Solid(if lit {
            theme::WHITE
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 140)
        }),
    );
    if lit {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(rect, 0.7 * rem),
            2.0,
            theme::CRIMSON,
        );
    }
    let inner = rect.shrink2(vec2(0.7 * rem, 0.0));
    let edit_rect = Rect::from_center_size(inner.center(), vec2(inner.width(), size * 1.35));
    let mut child = kit
        .ui
        .new_child(ui::UiBuilder::new().max_rect(edit_rect).id_salt(id));
    if !enabled {
        child.disable();
    }
    {
        let style = child.style_mut();
        style.override_font_id = Some(theme::display(size));
        style.visuals.override_text_color = Some(colour);
        style.visuals.extreme_bg_color = Color32::TRANSPARENT;
    }
    let response = child.add(
        ui::TextEdit::singleline(text)
            .id(id)
            .frame(false)
            .char_limit(limit)
            .desired_width(edit_rect.width()),
    );
    response.widget_info(|| ui::WidgetInfo::text_edit(enabled, text.as_str(), label, ""));
    if enabled && (state.gained || (state.focused && kit.nav.actions.activate)) {
        kit.ui.ctx().memory_mut(|memory| memory.request_focus(id));
    }
    state
}

/// The Human/Computer pill. Saved teams keep their controller, so it stays
/// full colour but refuses.
pub(super) fn controller_pill(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    label: &str,
    cpu: bool,
    enabled: bool,
) -> ItemState {
    let rem = kit.rem;
    let state = kit.item(id, rect, Kind::Button, enabled);
    kit.describe(
        id,
        rect,
        ui::WidgetType::Button,
        &format!("Controller: {label}"),
        enabled,
    );
    let pop = kit.anim.focus(id, state.focused && enabled);
    let r = theme::scaled(rect, 1.0 + 0.06 * pop);
    let painter = kit.painter();
    let (fill, colour) = if state.focused && enabled {
        (theme::CRIMSON, theme::WHITE)
    } else if cpu {
        (theme::INK_SOFT, theme::PAPER)
    } else {
        (theme::ink(0.12), theme::INK)
    };
    theme::rounded(&painter, r, r.height() / 2.0, Fill::Solid(fill));
    if state.focused && !enabled {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(r.expand(2.0), r.height() / 2.0 + 2.0),
            2.0,
            theme::ink(0.5),
        );
    }
    theme::text_in(
        &painter,
        r,
        vec2(0.5, 0.5),
        label,
        1.0 * rem,
        TextStyle::DisplayPlain(colour),
    );
    if state.activated {
        kit.cue(Cue::Toggle);
    }
    state
}

/// Width of the dice button for its label.
pub(super) fn dice_width(kit: &Kit) -> f32 {
    let rem = kit.rem;
    theme::measure(
        kit.ui.ctx(),
        "Randomise",
        1.0 * rem,
        TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
    )
    .x + 4.8 * rem
}

/// Randomise: the dice sticker (s212, s219 when focused) and its label.
pub(super) fn dice(kit: &mut Kit, id: Id, rect: Rect, enabled: bool) -> ItemState {
    let rem = kit.rem;
    let state = kit.item(id, rect, Kind::Button, enabled);
    kit.describe(id, rect, ui::WidgetType::Button, "Randomise", enabled);
    let pop = kit.anim.focus(id, state.focused);
    let r = theme::scaled(rect, 1.0 + 0.06 * pop);
    let painter = kit.painter();
    theme::rounded(
        &painter,
        r,
        0.8 * rem,
        Fill::Solid(theme::lerp_colour(
            theme::ink(0.1),
            Color32::from_rgba_unmultiplied(255, 255, 255, 153),
            pop.clamp(0.0, 1.0),
        )),
    );
    let art = Rect::from_min_size(
        pos2(r.left() + 0.3 * rem, r.center().y - 1.6 * rem),
        vec2(3.2 * rem, 3.2 * rem),
    );
    let alpha = if enabled { 1.0 } else { 0.5 };
    kit.image(
        if state.focused { "s219" } else { "s212" },
        art,
        -12.0 * pop,
        theme::with_alpha(Color32::WHITE, alpha),
    );
    theme::text_in(
        &painter,
        Rect::from_min_max(pos2(art.right() + 0.4 * rem, r.top()), r.max),
        vec2(0.0, 0.5),
        "Randomise",
        1.0 * rem,
        TextStyle::DisplayPlain(theme::with_alpha(theme::CRIMSON_DEEP, alpha)),
    );
    state
}

/// The crimson number badge before a worm's name.
pub(super) fn badge(kit: &Kit, centre: Pos2, number: usize) {
    let rem = kit.rem;
    let painter = kit.painter();
    painter.circle_filled(centre, 0.8 * rem, theme::CRIMSON);
    theme::text_in(
        &painter,
        Rect::from_center_size(centre, vec2(1.6 * rem, 1.6 * rem)),
        vec2(0.5, 0.5),
        &number.to_string(),
        0.85 * rem,
        TextStyle::DisplayPlain(theme::WHITE),
    );
}

/// The round `?` that draws one random worm name.
pub(super) fn random_button(
    kit: &mut Kit,
    id: Id,
    centre: Pos2,
    label: &str,
    enabled: bool,
) -> ItemState {
    let rem = kit.rem;
    let rect = Rect::from_center_size(centre, vec2(1.7 * rem, 1.7 * rem));
    let state = kit.item(id, rect, Kind::Button, enabled);
    kit.describe(id, rect, ui::WidgetType::Button, label, enabled);
    let pop = kit.anim.focus(id, state.focused);
    let painter = kit.painter();
    let radius = 0.8 * rem * (1.0 + 0.12 * pop);
    let alpha = if enabled { 1.0 } else { 0.5 };
    let (fill, colour) = if state.focused {
        (theme::CRIMSON, theme::WHITE)
    } else {
        (theme::PAPER_DEEP, theme::INK)
    };
    painter.circle_filled(centre, radius, theme::with_alpha(fill, alpha));
    theme::text_in(
        &painter,
        rect,
        vec2(0.5, 0.5),
        "?",
        0.95 * rem,
        TextStyle::DisplayPlain(theme::with_alpha(colour, alpha)),
    );
    state
}

/// A small preset chip (Easy / Good / Hard).
pub(super) fn chip(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    label: &str,
    selected: bool,
    enabled: bool,
) -> ItemState {
    let rem = kit.rem;
    let state = kit.item(id, rect, Kind::Button, enabled);
    kit.describe(id, rect, ui::WidgetType::RadioButton, label, enabled);
    let pop = kit.anim.focus(id, state.focused);
    let r = theme::scaled(rect, 1.0 + 0.06 * pop);
    let painter = kit.painter();
    let (fill, colour) = if state.focused {
        (theme::CRIMSON, theme::WHITE)
    } else if selected {
        (theme::INK_SOFT, theme::PAPER)
    } else {
        (theme::ink(0.1), theme::INK_SOFT)
    };
    let alpha = if enabled { 1.0 } else { 0.5 };
    theme::rounded(
        &painter,
        r,
        r.height() / 2.0,
        Fill::Solid(theme::with_alpha(fill, alpha)),
    );
    theme::text_in(
        &painter,
        r,
        vec2(0.5, 0.5),
        label,
        0.95 * rem,
        TextStyle::DisplayPlain(theme::with_alpha(colour, alpha)),
    );
    if state.activated {
        kit.cue(Cue::Adjust);
    }
    state
}

/// "Delete team": an underlined crimson link.
pub(super) fn danger_link(
    kit: &mut Kit,
    id: Id,
    rect: Rect,
    label: &str,
    enabled: bool,
) -> ItemState {
    let rem = kit.rem;
    let state = kit.item(id, rect, Kind::Button, enabled);
    kit.describe(id, rect, ui::WidgetType::Button, label, enabled);
    let painter = kit.painter();
    let colour = theme::with_alpha(
        if state.focused {
            theme::CRIMSON
        } else {
            theme::CRIMSON_DEEP
        },
        if enabled { 1.0 } else { 0.45 },
    );
    let drawn = theme::text_in(
        &painter,
        rect,
        vec2(0.0, 0.5),
        label,
        0.9 * rem,
        TextStyle::DisplayPlain(colour),
    );
    painter.line_segment(
        [
            pos2(drawn.left(), drawn.bottom()),
            pos2(drawn.right(), drawn.bottom()),
        ],
        ui::Stroke::new(1.5, colour),
    );
    state
}
