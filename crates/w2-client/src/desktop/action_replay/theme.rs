//! Modern replay transport, painted over the existing full-size scene.
//!
//! The original TV/REPLAY artwork, 428650 envelope, 428220 admissions and
//! 4496e0 resource binding remain in match_ui::replay_overlay. In particular,
//! this extension owns no animation clock, phase, fade or replay state.
use crate::action_replay::{ReplayCommand, ReplaySpeed, ReplayStatus};
use w2_ui::{self as ui, Color32, Rect};

// Reuse the verified ordinary HUD RGB roles (448bb0/45bf40). These are
// colours, not an invented original transport or original font assignment.
const BLACK: Color32 = Color32::from_rgb(0, 0, 0);
const BORDER: Color32 = Color32::from_rgb(157, 157, 157);
const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
const GAP: f32 = 6.0;
const INSET: f32 = 8.0;
const CONTROL_COUNT: usize = 5;
const SAVE_INDEX: usize = 3;
const RETURN_INDEX: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TransportAction {
    Command(ReplayCommand),
    Save,
}

#[derive(Clone, Copy, Debug)]
struct TransportLayout {
    bounds: Rect,
    status: Rect,
    progress: Rect,
    controls: [Rect; CONTROL_COUNT],
}

impl TransportLayout {
    fn new(viewport: Rect, line_height: f32, widths: [f32; CONTROL_COUNT]) -> Self {
        let width = viewport.width().min(760.0 + line_height * 4.0);
        let inner = (width - INSET * 2.0).max(1.0);
        let max_width = widths.iter().copied().fold(0.0_f32, f32::max);
        let columns = if widths.iter().sum::<f32>() + GAP * (CONTROL_COUNT - 1) as f32 <= inner {
            5
        } else if widths[0].max(widths[3]) + widths[1].max(widths[4]) + widths[2] + GAP * 2.0
            <= inner
        {
            3
        } else if max_width * 2.0 + GAP <= inner {
            2
        } else {
            1
        };
        let rows = CONTROL_COUNT.div_ceil(columns);
        let button_height = (line_height + 14.0).max(30.0);
        let height = INSET * 2.0
            + line_height
            + GAP
            + 3.0
            + GAP
            + rows as f32 * button_height
            + (rows - 1) as f32 * GAP;
        let bounds = Rect::from_min_size(
            ui::pos2(
                viewport.center().x - width * 0.5,
                viewport.bottom() - height,
            ),
            ui::vec2(width, height),
        );
        let status = Rect::from_min_size(
            bounds.min + ui::vec2(INSET, INSET),
            ui::vec2(inner, line_height),
        );
        let progress = Rect::from_min_size(
            ui::pos2(status.left(), status.bottom() + GAP),
            ui::vec2(inner, 3.0),
        );
        let cell_width = (inner - GAP * (columns - 1) as f32) / columns as f32;
        let controls = std::array::from_fn(|index| {
            Rect::from_min_size(
                ui::pos2(
                    status.left() + (index % columns) as f32 * (cell_width + GAP),
                    progress.bottom() + GAP + (index / columns) as f32 * (button_height + GAP),
                ),
                ui::vec2(cell_width, button_height),
            )
        });
        Self {
            bounds,
            status,
            progress,
            controls,
        }
    }
}

fn controls(
    status: &ReplayStatus,
) -> [(&'static str, &'static str, TransportAction); CONTROL_COUNT] {
    let quarter = status.speed == ReplaySpeed::Quarter;
    [
        (
            if status.paused { "Play" } else { "Pause" },
            if status.paused {
                "Play replay"
            } else {
                "Pause replay"
            },
            TransportAction::Command(ReplayCommand::SetPaused(!status.paused)),
        ),
        (
            if quarter { "1x speed" } else { "1/4 speed" },
            if quarter {
                "Normal replay speed"
            } else {
                "Quarter-speed replay"
            },
            TransportAction::Command(ReplayCommand::SetSpeed(if quarter {
                ReplaySpeed::Normal
            } else {
                ReplaySpeed::Quarter
            })),
        ),
        (
            "To end",
            "Fast-forward to end",
            TransportAction::Command(ReplayCommand::FastForward),
        ),
        (
            "Save replay",
            "Save action replay to file",
            TransportAction::Save,
        ),
        (
            "Return",
            "Return to live match (Escape)",
            TransportAction::Command(ReplayCommand::Cancel),
        ),
    ]
}

fn state_label(status: &ReplayStatus) -> &'static str {
    if status.preparing {
        "Preparing replay…"
    } else if status.fast_forwarding {
        "Replay fast-forwarding"
    } else if status.paused {
        "Replay paused"
    } else if status.speed == ReplaySpeed::Quarter {
        "Replay · 1/4 speed"
    } else {
        "Replay · 1x speed"
    }
}

/// Paint after the world, using the available viewport captured *before* the
/// world consumed its layout. The caller consumes Escape and held Space first,
/// applies the returned command through its existing owner, and restores focus
/// after Cancel. This renderer cannot advance or modify either match.
pub(super) fn paint(
    ui: &mut ui::Ui,
    viewport: Rect,
    status: &ReplayStatus,
    save_message: &str,
) -> Option<TransportAction> {
    if !status.viewing || !viewport.is_positive() {
        return None;
    }
    let items = controls(status);
    // The extension uses the player's ordinary UI text settings. No recovered
    // original bitmap face is assigned an unproved transport role.
    let font = ui::TextStyle::Button.resolve(ui.style());
    let line_height = ui
        .painter()
        .layout_no_wrap("Replay".into(), font.clone(), WHITE)
        .size()
        .y;
    let widths = items.map(|(caption, _, _)| {
        ui.painter()
            .layout_no_wrap(caption.into(), font.clone(), WHITE)
            .size()
            .x
            + 24.0
    });
    let layout = TransportLayout::new(viewport, line_height, widths);
    let id = ui.id().with("action-replay-modern-transport");
    let layer = ui::LayerId::new(ui::Order::Foreground, id);
    ui.ctx().register_floating_area(layer, layout.bounds);
    let mut overlay = ui.new_child(
        ui::UiBuilder::new()
            .id(id)
            .max_rect(viewport)
            .layer_id(layer),
    );
    overlay.set_clip_rect(viewport.intersect(ui.clip_rect()));
    let painter = overlay.painter().clone();
    painter.rect(
        layout.bounds,
        0.0,
        BLACK,
        ui::Stroke::new(1.0, BORDER),
        ui::StrokeKind::Inside,
    );
    let state = state_label(status);
    let status_line = if save_message.is_empty() {
        state.to_owned()
    } else {
        format!("{state} · {save_message}")
    };
    let description = if save_message.is_empty() {
        status.message.as_str()
    } else {
        save_message
    };
    painter.with_clip_rect(layout.status).text(
        layout.status.left_center(),
        ui::Align2::LEFT_CENTER,
        &status_line,
        font.clone(),
        WHITE,
    );
    // Recorded tick counts stay in the progress semantics only: painted as a
    // second status column they read as a diagnostic toolbar over the scene.
    let notice = overlay.interact(layout.status, id.with("state"), ui::Sense::hover());
    notice.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &status_line));
    overlay.ctx().accesskit_node_builder(notice.id, |node| {
        node.set_label(status_line.clone());
        node.set_description(description.to_owned());
        node.set_live(ui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
    notice.on_hover_text(description);

    // Preparation may be reconstructing ticks before the selected action;
    // present it as indeterminate rather than inventing elapsed time.
    painter.rect_filled(layout.progress, 0.0, BORDER);
    if !status.preparing && status.total > 0 {
        let fraction = status.tick.min(status.total) as f64 / status.total as f64;
        painter.rect_filled(
            Rect::from_min_size(
                layout.progress.min,
                ui::vec2(layout.progress.width() * fraction as f32, 3.0),
            ),
            0.0,
            WHITE,
        );
    }
    let progress = overlay.interact(layout.progress, id.with("progress"), ui::Sense::hover());
    let progress_text = if status.preparing {
        "Preparing the recorded action…".to_owned()
    } else {
        format!("Recorded ticks: {} / {}", status.tick, status.total)
    };
    progress.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &progress_text));
    overlay.ctx().accesskit_node_builder(progress.id, |node| {
        node.set_label(progress_text.clone());
        node.set_role(ui::accesskit::Role::ProgressIndicator);
        if !status.preparing && status.total > 0 {
            node.set_min_numeric_value(0.0);
            node.set_max_numeric_value(status.total as f64);
            node.set_numeric_value(status.tick.min(status.total) as f64);
        }
        node.set_description(if status.preparing {
            "Preparing the recorded action. Return or Escape cancels immediately."
        } else {
            "Recorded action progress. Hold Space to fast-forward; release to resume normal playback."
        });
    });

    let mut chosen = None;
    for (index, (caption, label, action)) in items.into_iter().enumerate() {
        let rect = layout.controls[index];
        // A pending worker has no playback transport to change yet. Keep the
        // same positions, with immediate Return and Save enabled, then let the
        // existing owner's status enable transport when preparation finishes.
        let enabled = index == RETURN_INDEX || index == SAVE_INDEX || !status.preparing;
        let mut control = overlay.new_child(
            ui::UiBuilder::new()
                .id(id.with(("control", index)))
                .max_rect(rect),
        );
        control.set_enabled(enabled);
        let response = control.interact(rect, id.with(index), ui::Sense::click());
        response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Button, enabled, label));
        overlay.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description(if index == RETURN_INDEX {
                "Return immediately to the live match. Keyboard: Escape."
            } else if index == SAVE_INDEX {
                "Save this action replay to the user replays folder."
            } else {
                "Change replay playback. The live match remains frozen. Hold Space to fast-forward."
            });
        });
        painter.rect(
            rect,
            0.0,
            BLACK,
            ui::Stroke::new(
                if response.has_focus() { 2.0 } else { 1.0 },
                if response.has_focus() || response.hovered() {
                    WHITE
                } else {
                    BORDER
                },
            ),
            ui::StrokeKind::Inside,
        );
        painter.with_clip_rect(rect.shrink(3.0)).text(
            rect.center(),
            ui::Align2::CENTER_CENTER,
            caption,
            font.clone(),
            if enabled { WHITE } else { BORDER },
        );
        if index == RETURN_INDEX && overlay.memory(|memory| memory.focused().is_none()) {
            response.request_focus();
        }
        if enabled
            && response.clicked()
            && (chosen.is_none() || action == TransportAction::Command(ReplayCommand::Cancel))
        {
            chosen = Some(action);
        }
        response.on_hover_text(label);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_control_layout_fits_inside_bounds_across_viewport_widths() {
        let widths = [90.0, 110.0, 90.0, 115.0, 95.0];
        for width in [1280.0_f32, 480.0, 280.0, 160.0] {
            let viewport = Rect::from_min_size(ui::pos2(0.0, 0.0), ui::vec2(width, 720.0));
            let layout = TransportLayout::new(viewport, 16.0, widths);
            for (i, rect) in layout.controls.iter().enumerate() {
                assert!(
                    layout.bounds.contains_rect(*rect),
                    "control {i} outside bounds at width {width}: {rect:?} vs {:?}",
                    layout.bounds
                );
                for (j, other) in layout.controls.iter().enumerate().skip(i + 1) {
                    assert!(
                        !rect.intersects(*other),
                        "controls {i} and {j} overlap at width {width}"
                    );
                }
            }
        }
    }
}
