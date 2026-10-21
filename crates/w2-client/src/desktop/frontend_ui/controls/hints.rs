//! Original context help: the hovered or focused control's hint, its footer
//! and the status line that shows it.

use super::*;

#[derive(Clone)]
struct ContextHint {
    pass: u64,
    pointer: bool,
    text: Option<String>,
}

/// 4081fb/40d078/48a0c4 resolve the hovered control's ID+500. The native
/// port also exposes the same description to keyboard and controller focus.
pub(in crate::desktop) fn control_hint(
    ui: &ui::Ui,
    response: &ui::Response,
    panel: &MenuPanel,
    control: u16,
) {
    resource_hint(
        ui,
        response,
        control
            .checked_add(500)
            .and_then(|id| panel.original_string(id))
            .or_else(|| {
                (control == 2121)
                    .then(|| panel.original_string(111))
                    .flatten()
            }),
    );
}

/// Explicit hint IDs cover terrain, team and custom list controls. Unknown
/// hints clear the current footer; no stale text survives a frame or modal.
pub(in crate::desktop) fn resource_hint(ui: &ui::Ui, response: &ui::Response, text: Option<&str>) {
    if let Some(text) = text.filter(|text| !text.is_empty()) {
        response.clone().on_hover_text(text);
        ui.ctx().accesskit_node_builder(response.id, |node| {
            if node.description().is_none() {
                node.set_description(text);
            }
        });
    }
    footer_hint(ui, response, text);
}

///4189cb belongs to the read-only controller preview, not the regenerating
///Setup thumbnail. Receipt/owner presence survives asynchronous pixel work;
///absence explicitly clears the previous status rather than implying readiness.
pub(in crate::desktop) fn landscape_controller_hint(
    ui: &ui::Ui,
    response: &ui::Response,
    panel: &MenuPanel,
    present: bool,
) {
    resource_hint(
        ui,
        response,
        present.then(|| panel.original_string(371)).flatten(),
    );
}

///The shared status message route without imposing a tooltip policy. Custom
///lists retain their recovered delayed tooltip while using the same footer.
pub(in crate::desktop) fn footer_hint(ui: &ui::Ui, response: &ui::Response, text: Option<&str>) {
    let pointer = response.hovered();
    if response.enabled() && (pointer || response.has_focus()) {
        let pass = ui.ctx().cumulative_pass_nr();
        let key = ui::Id::new("original-context-help");
        ui.ctx().data_mut(|data| {
            let previous = data.get_temp::<ContextHint>(key);
            if previous.is_none_or(|previous| previous.pass != pass || pointer || !previous.pointer)
            {
                data.insert_temp(
                    key,
                    ContextHint {
                        pass,
                        pointer,
                        text: text.filter(|text| !text.is_empty()).map(str::to_owned),
                    },
                );
            }
        });
        // A modal is often composed after its parent's footer. Replace the
        // reserved shape in place so that the same frame shows the modal hint,
        // rather than painting another text run over an old diagnostic.
        refresh_hint_footer(ui);
    }
}

#[derive(Clone)]
struct HintFooter {
    pass: u64,
    id: ui::Id,
    shape: ui::ShapeIdx,
    rect: ui::Rect,
    font: ui::FontId,
    fallback: String,
}

fn footer_text(ui: &ui::Ui, footer: &HintFooter) -> (String, String) {
    let hint = context_hint(ui);
    let full = hint.as_deref().unwrap_or(&footer.fallback).to_owned();
    //43169f measures the actual control font and reserves5 horizontal pixels.
    //Visible ellipsis is the portable bounded single-line policy; explicit
    //newlines and diagnostic fallback keep their existing wrapped layout.
    if hint.is_none() || full.contains('\n') {
        return (full.clone(), full);
    }
    let width = (footer.rect.width() - 5.0).max(0.0);
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), footer.font.clone(), ui::Color32::BLACK)
            .size()
            .x
    };
    if measure(&full) <= width {
        return (full.clone(), full);
    }
    if measure("...") > width {
        return (full, String::new());
    }
    let boundaries: Vec<_> = full
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(full.len()))
        .collect();
    let (mut low, mut high) = (0, boundaries.len() - 1);
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        let candidate = format!("{}...", &full[..boundaries[middle]]);
        if measure(&candidate) <= width {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let visible = format!("{}...", &full[..boundaries[low]]);
    (full, visible)
}

fn refresh_hint_footer(ui: &ui::Ui) {
    let footer = ui
        .ctx()
        .data(|data| data.get_temp::<HintFooter>(ui::Id::new("original-hint-footer")));
    let Some(footer) = footer.filter(|footer| footer.pass == ui.ctx().cumulative_pass_nr()) else {
        return;
    };
    let (full, visible) = footer_text(ui, &footer);
    let galley = ui.painter().layout(
        visible,
        footer.font,
        ui::Color32::BLACK,
        footer.rect.width(),
    );
    ui.ctx().set_shape(
        footer.shape,
        ui::Shape::Text(ui::TextShape {
            pos: footer.rect.min,
            galley,
            fallback_color: ui::Color32::BLACK,
            foreground_override: None,
        }),
    );
    ui.ctx().accesskit_node_builder(footer.id, |node| {
        node.set_value(full);
        node.set_live(ui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
}

/// One footer target for all retained hint producers, including late modal
/// producers. Full external text stays in semantics even when visible ink fits
/// only a prefix. No focus stop, wall-clock timer or game-state mutation.
pub(in crate::desktop) fn hint_status_at(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    salt: impl std::hash::Hash,
    fallback: &str,
    font: ui::FontId,
) -> ui::Response {
    let response = ui.interact(rect, ui.id().with(salt), ui::Sense::hover());
    response
        .widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, ui.is_enabled(), fallback));
    let shape = ui
        .painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .add(ui::Shape::Noop);
    let footer = HintFooter {
        pass: ui.ctx().cumulative_pass_nr(),
        id: response.id,
        shape,
        rect,
        font,
        fallback: fallback.to_owned(),
    };
    ui.ctx()
        .data_mut(|data| data.insert_temp(ui::Id::new("original-hint-footer"), footer));
    refresh_hint_footer(ui);
    response
}

pub(in crate::desktop) fn hint_status(ui: &mut ui::Ui, fallback: &str) -> ui::Response {
    let font = ui
        .style()
        .override_font_id
        .clone()
        .or_else(|| ui.style().text_styles.get(&ui::TextStyle::Body).cloned())
        .unwrap_or_else(font_roles::font_id);
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), ui::Sense::hover());
    hint_status_at(ui, rect, "original-status-help", fallback, font)
}

pub(in crate::desktop) fn context_hint(ui: &ui::Ui) -> Option<String> {
    ui.ctx()
        .data(|data| data.get_temp::<ContextHint>(ui::Id::new("original-context-help")))
        .filter(|hint| hint.pass == ui.ctx().cumulative_pass_nr())
        .and_then(|hint| hint.text)
}
