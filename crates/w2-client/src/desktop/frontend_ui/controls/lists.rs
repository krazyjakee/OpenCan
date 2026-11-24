//! Classic and portable list-box rows, selection styling and arrow/tab navigation.

use super::*;

/// Arrow/Home/End navigation acts only inside the focused retained list. Mouse,
/// Enter/Space and the existing controller Tab/Enter bridge use these same rows.
pub(in crate::desktop) fn list_navigation(ui: &ui::Ui, rows: &[ui::Response]) -> Option<usize> {
    navigation(ui, rows, false)
}

pub(in crate::desktop) fn tab_navigation(ui: &ui::Ui, rows: &[ui::Response]) -> Option<usize> {
    navigation(ui, rows, true)
}

fn navigation(ui: &ui::Ui, rows: &[ui::Response], horizontal: bool) -> Option<usize> {
    let enabled: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.enabled())
        .map(|(index, _)| index)
        .collect();
    let current = enabled.iter().position(|index| rows[*index].has_focus())?;
    let target = ui.input_mut(|input| {
        if input.consume_key(ui::Modifiers::NONE, ui::Key::Home) {
            Some(0)
        } else if input.consume_key(ui::Modifiers::NONE, ui::Key::End) {
            Some(enabled.len() - 1)
        } else if input.consume_key(
            ui::Modifiers::NONE,
            if horizontal {
                ui::Key::ArrowLeft
            } else {
                ui::Key::ArrowUp
            },
        ) {
            Some(current.saturating_sub(1))
        } else if input.consume_key(
            ui::Modifiers::NONE,
            if horizontal {
                ui::Key::ArrowRight
            } else {
                ui::Key::ArrowDown
            },
        ) {
            Some((current + 1).min(enabled.len() - 1))
        } else if !horizontal && input.consume_key(ui::Modifiers::NONE, ui::Key::PageUp) {
            Some(current.saturating_sub(8))
        } else if !horizontal && input.consume_key(ui::Modifiers::NONE, ui::Key::PageDown) {
            Some((current + 8).min(enabled.len() - 1))
        } else {
            None
        }
    })?;
    let target = enabled[target];
    // w2-ui records spatial arrow navigation before widgets consume the event,
    // then applies it at end_pass. This handler owns that arrow: cancel the
    // deferred traversal so it cannot move focus a second time or escape a
    // boundary on the same frame (including held/repeated keys).
    ui.memory_mut(|memory| memory.move_focus(ui::FocusDirection::None));
    rows[target].request_focus();
    rows[target]
        .scroll_to_me_animation(Some(ui::Align::Center), ui::style::ScrollAnimation::none());
    Some(target)
}

/// A selected list row needs its fill even while inactive. `frame(false)`
/// suppresses that fill in w2-ui. Keep full row hit areas, original square
/// styling and the existing native activation/semantic owner.
/// Compact owner list row: the 13 px list-box item height of the
/// MS Sans Serif 8 dialog font, classic selection fill and white caption.
/// Keeps full row hit areas and the existing activation/semantic owner.
pub(in crate::desktop) fn classic_selection(ui: &ui::Ui) -> ui::Selection {
    if crate::ui_display::Comfort::current(ui.ctx())
        .unwrap_or_default()
        .high_contrast
    {
        crate::desktop::comfort::high_contrast_visuals(&ui::Visuals::light()).selection
    } else {
        ui::Selection {
            bg_fill: SELECTION,
            stroke: ui::Stroke::new(1.0, ui::Color32::WHITE),
        }
    }
}

pub(in crate::desktop) fn list_row(
    ui: &mut ui::Ui,
    text: &str,
    selected: bool,
    enabled: bool,
) -> ui::Response {
    let palette = classic_selection(ui);
    list_row_palette(
        ui,
        text,
        selected,
        enabled,
        ListRowStyle {
            palette,
            font: font_roles::current(ui),
            height: 13.0,
        },
    )
}

/// Portable file lists are outside the observed original page palette. Keep
/// their selected text readable using the toolkit selection; preserve an
/// explicit accessibility palette when the caller has already supplied one.
fn portable_list_row(ui: &mut ui::Ui, text: &str, selected: bool, enabled: bool) -> ui::Response {
    let palette = if ui.visuals().selection.bg_fill == SELECTION {
        ui::Visuals::light().selection
    } else {
        ui.visuals().selection
    };
    let font = ui::TextStyle::Body.resolve(ui.style());
    let height = font.size.ceil() + 4.0;
    list_row_palette(
        ui,
        text,
        selected,
        enabled,
        ListRowStyle {
            palette,
            font,
            height,
        },
    )
}

/// File pickers share input and semantics, while callers own selection effects
/// such as clearing an import folder or choosing a format. Keep the caller's
/// UI scope so existing row IDs and focus survive across frames.
pub(in crate::desktop) fn portable_list(
    ui: &mut ui::Ui,
    label: &str,
    items: &[impl AsRef<str>],
    selected: Option<&str>,
    enabled: bool,
) -> Option<usize> {
    let mut chosen = None;
    let mut rows = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let text = item.as_ref();
        let response = portable_list_row(ui, text, selected == Some(text), enabled);
        if response.clicked() {
            chosen = Some(index);
        }
        rows.push(response);
    }
    chosen = list_navigation(ui, &rows).or(chosen);
    let selected = chosen.map(|index| items[index].as_ref()).or(selected);
    for (item, row) in items.iter().zip(&rows) {
        selection_semantics(ui, row, selected == Some(item.as_ref()), false);
    }
    list_semantics(ui, label, &rows, false);
    chosen
}

struct ListRowStyle {
    palette: ui::Selection,
    font: ui::FontId,
    height: f32,
}

fn list_row_palette(
    ui: &mut ui::Ui,
    text: &str,
    selected: bool,
    enabled: bool,
    style: ListRowStyle,
) -> ui::Response {
    let (id, rect) = ui.allocate_space(ui::vec2(ui.available_width(), style.height));
    let response = ui
        .add_enabled_ui(enabled, |ui| ui.interact(rect, id, ui::Sense::click()))
        .inner;
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if selected {
        painter.rect_filled(rect, 0.0, style.palette.bg_fill);
    }
    let ink = if selected {
        style.palette.stroke.color
    } else if response.enabled() {
        ui::Color32::BLACK
    } else {
        SHADOW
    };
    painter.text(
        ui::pos2(rect.left() + 2.0, rect.center().y),
        ui::Align2::LEFT_CENTER,
        text,
        style.font,
        ink,
    );
    response.widget_info(|| selected_info(text, &response, selected));
    selection_semantics(ui, &response, selected, false);
    selection_focus(ui, &response, selected);
    response.on_hover_text(text).on_disabled_hover_text(text)
}
