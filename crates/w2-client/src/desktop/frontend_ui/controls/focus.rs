//! Focus rings, default modal focus and flashing attention ink for classic controls.

use super::*;

/// Entering a modal (or returning from a nested one) focuses its conservative
/// action. Existing text/list focus in the same modal remains undisturbed.
pub(in crate::desktop) fn default_focus(ui: &ui::Ui, response: &ui::Response) {
    if ui::Popup::is_any_open(ui.ctx()) {
        return;
    }
    let focused_here = ui
        .ctx()
        .memory(|memory| memory.focused())
        .and_then(|id| ui.ctx().read_response(id))
        .is_some_and(|focused| focused.layer_id == ui.layer_id() && focused.enabled());
    if response.enabled() && !focused_here {
        response.request_focus();
        response
            .scroll_to_me_animation(Some(ui::Align::Center), ui::style::ScrollAnimation::none());
    }
}

pub(in crate::desktop) fn focus(ui: &ui::Ui, response: &ui::Response) {
    focus_with_ink(ui, response, ui::Color32::BLACK, true);
}

pub(in crate::desktop) fn selection_focus(ui: &ui::Ui, response: &ui::Response, selected: bool) {
    focus_with_ink(
        ui,
        response,
        if selected {
            ui::Color32::WHITE
        } else {
            ui::Color32::BLACK
        },
        true,
    );
}

/// A light line with dark edging stays visible over either sky or terrain.
pub(in crate::desktop) fn picture_focus(ui: &ui::Ui, response: &ui::Response) {
    if response.enabled() && response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.shrink(2.0),
            0.0,
            ui::Stroke::new(3.0, ui::Color32::BLACK),
            ui::StrokeKind::Inside,
        );
    }
    focus_with_ink(ui, response, ui::Color32::WHITE, false);
}

/// Win32 DrawFocusRect: alternate one-pixel dots two pixels
/// inside the control edge. Custom picture focus keeps a solid ring.
fn dotted_rect(painter: &ui::Painter, rect: ui::Rect, ink: ui::Color32) {
    let dot = |x: f32, y: f32| {
        painter.rect_filled(
            ui::Rect::from_min_size(ui::pos2(x, y), ui::vec2(1.0, 1.0)),
            0.0,
            ink,
        );
    };
    let (left, top) = (rect.left().round(), rect.top().round());
    let (right, bottom) = (rect.right().round() - 1.0, rect.bottom().round() - 1.0);
    let mut x = left;
    while x <= right {
        dot(x, top);
        dot(x, bottom);
        x += 2.0;
    }
    let mut y = top + 2.0;
    while y < bottom {
        dot(left, y);
        dot(right, y);
        y += 2.0;
    }
}

pub(super) fn focus_with_ink(ui: &ui::Ui, response: &ui::Response, ink: ui::Color32, dotted: bool) {
    if response.enabled() && ui::ComboBox::is_open(ui.ctx(), response.id) {
        ui.ctx().data_mut(|data| {
            data.insert_temp(ui::Id::new("original-frontend-popup-anchor"), response.id)
        });
    }
    if response.enabled() && response.has_focus() {
        if dotted {
            dotted_rect(ui.painter(), response.rect.shrink(2.0), ink);
        } else {
            ui.painter().rect_stroke(
                response.rect.shrink(2.0),
                0.0,
                ui::Stroke::new(1.0, ink),
                ui::StrokeKind::Inside,
            );
        }
        if response.gained_focus() || !response.interact_rect.contains_rect(response.rect) {
            response.scroll_to_me_animation(
                Some(ui::Align::Center),
                ui::style::ScrollAnimation::none(),
            );
        }
    }
}

#[derive(Clone)]
struct AttentionStart {
    time: f64,
    frame: u64,
}

/// 4191a2/4191e7/419232: invalid speech-bank text alternates black/red every
/// 500ms; clearing attention stops repainting and restores the normal ink.
pub(in crate::desktop) fn attention_ink(ui: &ui::Ui, id: ui::Id, active: bool) -> ui::Color32 {
    coloured_edit_ink(ui, id, ui::Color32::BLACK, ui::Color32::RED, active)
}

/// 4191a2 stores both caller-selected colours. 419232 cancels the timer and
/// restores the first colour; 419299 destruction is represented by frame-gap
/// retirement. Password 206 deliberately supplies red for both colours.
pub(in crate::desktop) fn coloured_edit_ink(
    ui: &ui::Ui,
    id: ui::Id,
    first: ui::Color32,
    second: ui::Color32,
    active: bool,
) -> ui::Color32 {
    let key = id.with("attention-start");
    if !active {
        ui.ctx().data_mut(|data| data.remove::<AttentionStart>(key));
        return first;
    }
    let now = ui.input(|input| input.time);
    let frame = ui.ctx().cumulative_frame_nr();
    let start = ui.ctx().data_mut(|data| {
        let previous = data.get_temp::<AttentionStart>(key);
        let start = previous
            .filter(|previous| {
                previous.frame == frame || previous.frame.checked_add(1) == Some(frame)
            })
            .map_or(now, |previous| previous.time);
        data.insert_temp(key, AttentionStart { time: start, frame });
        start
    });
    let elapsed = (now - start).max(0.0);
    ui.ctx().request_repaint_after(Duration::from_secs_f64(
        (0.5 - elapsed.rem_euclid(0.5)).max(0.001),
    ));
    if ((elapsed / 0.5).floor() as u64).is_multiple_of(2) {
        first
    } else {
        second
    }
}
