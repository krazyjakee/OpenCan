//! Accessibility semantics, status lines, popup closing and input helpers for
//! classic frontend controls.

use super::*;

/// Presentation derived from the actual response, including disabled parents
/// and modal capture. It never generates a second activation event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct State {
    pub enabled: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
}

impl State {
    pub(in crate::desktop) fn of(response: &ui::Response) -> Self {
        let enabled = response.enabled();
        let focused = enabled && response.has_focus();
        Self {
            enabled,
            focused,
            hovered: enabled && response.hovered(),
            pressed: enabled
                && (response.is_pointer_button_down_on()
                    || (focused
                        && response.ctx.input(|input| {
                            input.key_down(ui::Key::Enter) || input.key_down(ui::Key::Space)
                        }))),
        }
    }
}

pub(in crate::desktop) fn selected_info(
    label: &str,
    response: &ui::Response,
    selected: bool,
) -> ui::WidgetInfo {
    ui::WidgetInfo::selected(ui::WidgetType::Button, response.enabled(), selected, label)
}

pub(in crate::desktop) fn selection_semantics(
    ui: &ui::Ui,
    response: &ui::Response,
    selected: bool,
    tab: bool,
) {
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(if tab {
            ui::accesskit::Role::Tab
        } else {
            ui::accesskit::Role::ListBoxOption
        });
        node.clear_toggled();
        node.set_selected(selected);
    });
}

/// Describe the retained list's actual container and item positions. The
/// existing row responses keep their activation, focus and transaction owners.
pub(in crate::desktop) fn list_semantics(
    ui: &ui::Ui,
    label: &str,
    rows: &[ui::Response],
    multiple: bool,
) {
    ui.ctx().accesskit_node_builder(ui.response().id, |node| {
        node.set_role(ui::accesskit::Role::ListBox);
        node.set_label(label);
        node.set_orientation(ui::accesskit::Orientation::Vertical);
        node.set_size_of_set(rows.len());
        if multiple {
            node.set_multiselectable();
        } else {
            node.clear_multiselectable();
        }
        if !ui.is_enabled() || (!rows.is_empty() && rows.iter().all(|row| !row.enabled())) {
            node.set_disabled();
        } else {
            node.clear_disabled();
        }
    });
    for (index, row) in rows.iter().enumerate() {
        ui.ctx().accesskit_node_builder(row.id, |node| {
            node.set_position_in_set(index + 1);
            node.set_size_of_set(rows.len());
        });
    }
}

pub(in crate::desktop) fn tab_semantics(
    ui: &ui::Ui,
    label: &str,
    rows: &[ui::Response],
    selected: usize,
) {
    ui.ctx().accesskit_node_builder(ui.response().id, |node| {
        node.set_role(ui::accesskit::Role::TabList);
        node.set_label(label);
        node.set_orientation(ui::accesskit::Orientation::Horizontal);
        node.set_size_of_set(rows.len());
    });
    for (index, row) in rows.iter().enumerate() {
        selection_semantics(ui, row, index == selected, true);
        ui.ctx().accesskit_node_builder(row.id, |node| {
            node.set_position_in_set(index + 1);
            node.set_size_of_set(rows.len());
        });
    }
}

pub(in crate::desktop) fn status(ui: &mut ui::Ui, text: &str) -> ui::Response {
    let response = ui.add(ui::Label::new(text).wrap());
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_live(ui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
    response
}

pub(in crate::desktop) fn close_popup(ctx: &ui::Context) {
    let key = ui::Id::new("original-frontend-popup-anchor");
    let anchor = ctx.data_mut(|data| {
        let anchor = data.get_temp::<ui::Id>(key);
        data.remove::<ui::Id>(key);
        anchor
    });
    let anchor = anchor.filter(|id| ui::ComboBox::is_open(ctx, *id));
    ui::Popup::close_all(ctx);
    if let Some(id) = anchor {
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
}

pub(in crate::desktop) fn edit_requested(ui: &ui::Ui, response: &ui::Response) -> bool {
    if !response.enabled() {
        return false;
    }
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.add_action(ui::accesskit::Action::ShowContextMenu)
    });
    // has_focus reads w2-ui input too; calling it inside input_mut would
    // reacquire the same context lock while Setup is drawing its edit targets.
    let focused = response.has_focus();
    let requested = ui.input_mut(|input| {
        let semantic =
            input.has_accesskit_action_request(response.id, ui::accesskit::Action::ShowContextMenu);
        if semantic {
            input.consume_accesskit_action_requests(response.id, |request| {
                request.action == ui::accesskit::Action::ShowContextMenu
            });
        }
        let keyboard = focused
            && (input.consume_key(ui::Modifiers::NONE, ui::Key::F2)
                || input.consume_key(ui::Modifiers::SHIFT, ui::Key::F10));
        semantic || keyboard
    });
    response.secondary_clicked() || requested
}

pub(in crate::desktop) fn text_info(
    label: &str,
    enabled: bool,
    previous: &str,
    current: &str,
) -> ui::WidgetInfo {
    let mut info = ui::WidgetInfo::text_edit(enabled, previous, current, "");
    info.label = Some(label.to_owned());
    info
}

pub(in crate::desktop) fn text_field(
    ui: &mut ui::Ui,
    label: &str,
    id: &str,
    value: &mut String,
    limit: usize,
    width: f32,
    enabled: bool,
) -> ui::Response {
    ui.label(label);
    let previous = value.clone();
    let response = ui.add_enabled(
        enabled,
        ui::TextEdit::singleline(value)
            .id_salt(id)
            .char_limit(limit)
            .desired_width(width),
    );
    response.widget_info(|| text_info(label, response.enabled(), &previous, value));
    focus(ui, &response);
    response
}

pub(in crate::desktop) fn portable_button(
    ui: &mut ui::Ui,
    label: &str,
    enabled: bool,
) -> ui::Response {
    let response = ui.add_enabled(enabled, ui::Button::new(label));
    focus(ui, &response);
    response
}

pub(in crate::desktop) fn choice_info(label: &str, enabled: bool, value: &str) -> ui::WidgetInfo {
    let mut info = ui::WidgetInfo::labeled(ui::WidgetType::ComboBox, enabled, label);
    info.current_text_value = Some(value.to_owned());
    info
}

/// 4313b0 handles a configured original button cue on pointer press; the
/// keyboard/controller/semantic equivalent uses activation without a release
/// duplicate. This helper returns intent; the sole frontend audio owner draws
/// any random variant and admits the external sound.
pub(in crate::desktop) fn button_press(ui: &ui::Ui, response: &ui::Response) -> bool {
    response.enabled()
        && ((response.hovered()
            && ui.input(|input| input.pointer.button_pressed(ui::PointerButton::Primary)))
            || (response.clicked()
                && !ui.input(|input| input.pointer.button_released(ui::PointerButton::Primary))))
}

/// 456ccd's enabled bitmap-button class selects by actual resource control ID.
/// Do not use this for unrelated modern buttons or 4313b0 configured buttons.
pub(in crate::desktop) fn control_press_cue(
    ui: &ui::Ui,
    response: &ui::Response,
    control: u16,
) -> Option<u32> {
    if !button_press(ui, response) {
        return None;
    }
    Some(match control {
        1121 => 9,
        1066 => 28,
        1248 => 23,
        4000..=4001 => 17,
        _ => 25,
    })
}
