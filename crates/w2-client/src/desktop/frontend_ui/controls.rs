//! Shared original frontend control drawing; application state stays with callers.

mod modal_palette;
pub(in crate::desktop) use modal_palette::{match_menu_focus, match_menu_style};

use super::*;

pub(in crate::desktop) mod font_roles;
mod hints;
pub(in crate::desktop) use hints::{
    context_hint, control_hint, footer_hint, hint_status, hint_status_at,
    landscape_controller_hint, resource_hint,
};

/// Classic control palette sampled from the pinned Proton frontend captures
/// : face 245, two-pixel edges 255/227 and 166/106, list selection
/// RGB(48,150,250) with white text. Other OS themes are not asserted.
pub(in crate::desktop) const GRAY: ui::Color32 = ui::Color32::from_rgb(245, 245, 245);
const LIGHT: ui::Color32 = ui::Color32::from_rgb(227, 227, 227);
const SHADOW: ui::Color32 = ui::Color32::from_rgb(166, 166, 166);
const DARK: ui::Color32 = ui::Color32::from_rgb(106, 106, 106);
pub(in crate::desktop) const SELECTION: ui::Color32 = ui::Color32::from_rgb(48, 150, 250);

/// Setup/editor property-page tab strip measured in the original captures:
/// caption, source x and width; every tab spans y 3..24 (21 px).
pub(in crate::desktop) const EDITOR_TABS: [(&str, f32, f32); 4] = [
    ("Game controls", 4.0, 93.0),
    ("Option editor", 100.0, 85.0),
    ("Weapon editor", 188.0, 95.0),
    ("Terrain editor", 286.0, 88.0),
];
pub(in crate::desktop) const TAB_Y: f32 = 3.0;
pub(in crate::desktop) const TAB_HEIGHT: f32 = 21.0;

/// Pushed/checked face (DFCS_PUSHED|DFCS_CHECKED in the captures): outer dark
/// and inner shadow top-left, light and white bottom-right, over a one-pixel
/// 255/245 checkerboard.
pub(in crate::desktop) fn checked_face(ui: &ui::Ui, rect: ui::Rect) {
    let key = ui::Id::new("classic-checked-face-texture");
    let texture = ui
        .ctx()
        .data(|data| data.get_temp::<ui::TextureHandle>(key))
        .unwrap_or_else(|| {
            let (w, f) = ([255u8, 255, 255, 255], [245u8, 245, 245, 255]);
            let pixels: Vec<u8> = [w, f, f, w].concat();
            let handle = ui.ctx().load_texture(
                "classic checked face",
                ui::ColorImage::from_rgba_unmultiplied([2, 2], &pixels),
                ui::TextureOptions {
                    wrap_mode: ui::TextureWrapMode::Repeat,
                    ..ui::TextureOptions::NEAREST
                },
            );
            ui.ctx()
                .data_mut(|data| data.insert_temp(key, handle.clone()));
            handle
        });
    let uv = ui::Rect::from_min_size(ui::Pos2::ZERO, rect.size() / 2.0);
    ui.painter()
        .image(texture.id(), rect, uv, ui::Color32::WHITE);
    pushed_edges(ui.painter(), rect);
}

fn pushed_edges(painter: &ui::Painter, rect: ui::Rect) {
    for (index, (top, bottom)) in [(DARK, ui::Color32::WHITE), (SHADOW, LIGHT)]
        .into_iter()
        .enumerate()
    {
        let r = rect.shrink(index as f32);
        painter.line_segment([r.left_bottom(), r.left_top()], ui::Stroke::new(1.0, top));
        painter.line_segment([r.left_top(), r.right_top()], ui::Stroke::new(1.0, top));
        painter.line_segment(
            [r.right_top(), r.right_bottom()],
            ui::Stroke::new(1.0, bottom),
        );
        painter.line_segment(
            [r.right_bottom(), r.left_bottom()],
            ui::Stroke::new(1.0, bottom),
        );
    }
}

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

pub(in crate::desktop) fn status(ui: &mut ui::Ui, text: &str) -> ui::Response {
    let response = ui.add(ui::Label::new(text).wrap());
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_live(ui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
    response
}

/// Arrow/Home/End navigation acts only inside the focused retained list. Mouse,
/// Enter/Space and the existing controller Tab/Enter bridge use these same rows.
pub(in crate::desktop) fn list_navigation(ui: &ui::Ui, rows: &[ui::Response]) -> Option<usize> {
    navigation(ui, rows, false)
}

pub(in crate::desktop) fn tab_navigation(ui: &ui::Ui, rows: &[ui::Response]) -> Option<usize> {
    navigation(ui, rows, true)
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
    // egui records spatial arrow navigation before widgets consume the event,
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
/// suppresses that fill in the installed egui version. Keep full row hit areas,
/// original square styling and the existing native activation/semantic owner.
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

///Portable file lists are outside the observed original page palette. Keep
///their selected text readable using the toolkit selection; preserve an
///explicit accessibility palette when the caller has already supplied one.
pub(in crate::desktop) fn portable_list_row(
    ui: &mut ui::Ui,
    text: &str,
    selected: bool,
    enabled: bool,
) -> ui::Response {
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
    // has_focus reads egui input too; calling it inside input_mut would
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

pub(in crate::desktop) fn at<R>(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    salt: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut ui::Ui) -> R,
) -> R {
    let mut child = ui.new_child(
        ui::UiBuilder::new()
            .id_salt(salt)
            .max_rect(rect)
            .layout(ui::Layout::top_down(ui::Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    classic_style(&mut child);
    add(&mut child)
}

/// Restore saved modern text sizing inside a portable tool's classic frame.
/// Recovered original controls keep their explicit fonts and geometry.
pub(in crate::desktop) fn modern_text_style(ui: &mut ui::Ui) {
    ui.style_mut().text_styles = ui.ctx().style().text_styles.clone();
}

pub(in crate::desktop) fn classic_style(ui: &mut ui::Ui) {
    let selection = classic_selection(ui);
    let font = font_roles::current(ui);
    let style = ui.style_mut();
    style.visuals = ui::Visuals::light();
    style.visuals.override_text_color = Some(ui::Color32::BLACK);
    style.visuals.selection = selection;
    style.visuals.widgets.inactive.bg_fill = GRAY;
    style.visuals.widgets.inactive.weak_bg_fill = GRAY;
    for visuals in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.noninteractive,
    ] {
        visuals.corner_radius = ui::CornerRadius::ZERO;
    }
    style.text_styles.insert(ui::TextStyle::Body, font.clone());
    style.text_styles.insert(ui::TextStyle::Button, font);
    style.spacing.item_spacing = ui::vec2(3.0, 2.0);
    style.spacing.button_padding = ui::vec2(4.0, 2.0);
}

pub(in crate::desktop) fn bevel(
    painter: &ui::Painter,
    rect: ui::Rect,
    sunken: bool,
    fill: Option<ui::Color32>,
) {
    if let Some(fill) = fill {
        painter.rect_filled(rect, 0.0, fill);
    }
    // EDGE_RAISED / EDGE_SUNKEN: outer then inner ring. Tiny rectangles keep
    // only the outer ring so the face never disappears.
    let rings: &[(ui::Color32, ui::Color32)] = if sunken {
        &[(SHADOW, ui::Color32::WHITE), (DARK, LIGHT)]
    } else {
        &[(ui::Color32::WHITE, DARK), (LIGHT, SHADOW)]
    };
    let rings = if rect.width().min(rect.height()) >= 6.0 {
        rings
    } else {
        &rings[..1]
    };
    for (index, (top, bottom)) in rings.iter().enumerate() {
        let r = rect.shrink(index as f32);
        painter.line_segment([r.left_bottom(), r.left_top()], ui::Stroke::new(1.0, *top));
        painter.line_segment([r.left_top(), r.right_top()], ui::Stroke::new(1.0, *top));
        painter.line_segment(
            [r.right_top(), r.right_bottom()],
            ui::Stroke::new(1.0, *bottom),
        );
        painter.line_segment(
            [r.right_bottom(), r.left_bottom()],
            ui::Stroke::new(1.0, *bottom),
        );
    }
}

/// Classic disabled text: a white emboss one pixel down-right under grey ink.
pub(in crate::desktop) fn disabled_text(
    painter: &ui::Painter,
    pos: ui::Pos2,
    anchor: ui::Align2,
    text: &str,
    font: ui::FontId,
) {
    painter.text(
        pos + ui::vec2(1.0, 1.0),
        anchor,
        text,
        font.clone(),
        ui::Color32::WHITE,
    );
    painter.text(pos, anchor, text, font, SHADOW);
}

pub(in crate::desktop) fn label(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    text: impl Into<String>,
) -> ui::Response {
    let font = font_roles::current(ui);
    ui.style_mut()
        .text_styles
        .insert(ui::TextStyle::Body, font.clone());
    label_with_font(ui, rect, text, font)
}

pub(in crate::desktop) fn label_with_font(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    text: impl Into<String>,
    font: ui::FontId,
) -> ui::Response {
    let text = text.into();
    let previous = ui.style().override_font_id.clone();
    ui.style_mut().override_font_id = Some(font);
    let response = ui
        .put(
            rect,
            ui::Label::new(ui::RichText::new(&text).color(ui::Color32::BLACK)).truncate(),
        )
        .on_hover_text(text);
    ui.style_mut().override_font_id = previous;
    response
}

pub(in crate::desktop) fn group(ui: &mut ui::Ui, rect: ui::Rect, title: &str) {
    let font = font_roles::current(ui);
    group_with_font(ui, rect, title, font);
}

pub(in crate::desktop) fn group_with_font(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    title: &str,
    font: ui::FontId,
) {
    bevel(ui.painter(), rect.shrink(1.0), true, None);
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_owned(), font.clone(), ui::Color32::BLACK);
    // BS_GROUPBOX|BS_CENTER: GDI centres the caption with integer division,
    // then erases the frame 3 px either side of it.
    let left = centred_left(rect, galley.size().x);
    let text = ui::Rect::from_min_size(
        ui::pos2(left, rect.top() - galley.size().y * 0.5),
        galley.size(),
    );
    ui.painter()
        .rect_filled(text.expand2(ui::vec2(3.0, 0.0)), 0.0, GRAY);
    label_with_font(ui, text, title, font);
}

/// DT_CENTER/SS_CENTER placement: `(left + right - width) / 2` in whole pixels.
fn centred_left(rect: ui::Rect, width: f32) -> f32 {
    ((rect.left() + rect.right() - width) * 0.5).floor()
}

/// An SS_CENTER static: its text is centred in the control rectangle.
pub(in crate::desktop) fn centred_label_with_font(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    text: impl Into<String>,
    font: ui::FontId,
) -> ui::Response {
    let text = text.into();
    let width = ui
        .painter()
        .layout_no_wrap(text.clone(), font.clone(), ui::Color32::BLACK)
        .size()
        .x
        .min(rect.width());
    let placed = ui::Rect::from_min_size(
        ui::pos2(centred_left(rect, width), rect.top()),
        ui::vec2(width, rect.height()),
    );
    label_with_font(ui, placed, text, font)
}

pub(in crate::desktop) fn button(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    enabled: bool,
    restore: bool,
) -> ui::Response {
    let font = font_roles::current(ui);
    draw_button(ui, rect, id, text, enabled, restore, None, false, font)
}

pub(in crate::desktop) fn checked_button(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    enabled: bool,
    restore: bool,
) -> ui::Response {
    let font = font_roles::current(ui);
    draw_button(ui, rect, id, text, enabled, restore, None, true, font)
}

/// A Setup tab other than the checked page: the same bold caption role.
pub(in crate::desktop) fn setup_tab_button(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    enabled: bool,
    restore: bool,
) -> ui::Response {
    draw_button(
        ui,
        rect,
        id,
        text,
        enabled,
        restore,
        None,
        false,
        font_roles::setup_heading_font_id(),
    )
}

pub(in crate::desktop) fn setup_heading_button(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    enabled: bool,
    restore: bool,
) -> ui::Response {
    draw_button(
        ui,
        rect,
        id,
        text,
        enabled,
        restore,
        None,
        true,
        font_roles::setup_heading_font_id(),
    )
}

pub(in crate::desktop) fn selection_button(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    enabled: bool,
    selected: bool,
) -> ui::Response {
    let font = font_roles::current(ui);
    draw_button(
        ui,
        rect,
        id,
        text,
        enabled,
        false,
        Some(selected),
        selected,
        font,
    )
}

/// BM_SETCHECK/BM_GETCHECK consumers retain the supplied automatic button's
/// two- or three-state cycle. The existing egui interaction owns all activation.
pub(in crate::desktop) fn checkbox(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    label: &str,
    value: &mut u32,
    states: u8,
    enabled: bool,
) -> ui::Response {
    let mut response = ui
        .add_enabled_ui(enabled, |ui| {
            ui.interact(rect, ui.id().with("checkbox"), ui::Sense::click())
        })
        .inner;
    if response.clicked() && matches!(states, 2 | 3) && *value < u32::from(states) {
        *value = (*value + 1) % u32::from(states);
        response.mark_changed();
    }
    response.widget_info(|| {
        ui::WidgetInfo::selected(
            ui::WidgetType::Checkbox,
            response.enabled(),
            *value == 1,
            label,
        )
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_toggled(match *value {
            0 => ui::accesskit::Toggled::False,
            1 => ui::accesskit::Toggled::True,
            _ => ui::accesskit::Toggled::Mixed,
        });
    });
    let side = rect.height().min(14.0);
    let square = ui::Rect::from_min_size(rect.min, ui::Vec2::splat(side));
    bevel(
        ui.painter(),
        square,
        true,
        Some(if response.enabled() {
            ui::Color32::WHITE
        } else {
            GRAY
        }),
    );
    let ink = if response.enabled() {
        ui::Color32::BLACK
    } else {
        SHADOW
    };
    if *value == 1 {
        let mark = square.shrink(3.0);
        ui.painter().add(ui::Shape::line(
            vec![mark.left_center(), mark.center_bottom(), mark.right_top()],
            ui::Stroke::new(2.0, ink),
        ));
    } else if *value == 2 {
        ui.painter().rect_filled(square.shrink(3.0), 0.0, SHADOW);
    }
    focus(ui, &response);
    response
}

#[allow(clippy::too_many_arguments)]
fn draw_button(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    enabled: bool,
    restore: bool,
    selected: Option<bool>,
    checked_look: bool,
    font: ui::FontId,
) -> ui::Response {
    at(ui, rect, id, |ui| {
        if !enabled {
            ui.disable();
        }
        let response = ui.interact(rect, ui.id().with("button"), ui::Sense::click());
        let state = State::of(&response);
        if restore && state.enabled {
            response.request_focus();
            response.scroll_to_me_animation(
                Some(ui::Align::Center),
                ui::style::ScrollAnimation::none(),
            );
        }
        response.widget_info(|| match selected {
            Some(selected) => selected_info(text, &response, selected),
            None => ui::WidgetInfo::labeled(ui::WidgetType::Button, state.enabled, text),
        });
        if let Some(selected) = selected {
            selection_semantics(ui, &response, selected, true);
        }
        // Selected tabs and held buttons use the captured pushed edges; a
        // selected tab also shows the checked checkerboard face.
        if checked_look {
            checked_face(ui, rect.shrink(0.5));
        } else if state.pressed {
            ui.painter().rect_filled(rect.shrink(0.5), 0.0, GRAY);
            pushed_edges(ui.painter(), rect.shrink(0.5));
        } else {
            bevel(ui.painter(), rect.shrink(0.5), false, Some(GRAY));
        }
        let centre = rect.center()
            + if state.pressed {
                ui::vec2(1.0, 1.0)
            } else {
                ui::Vec2::ZERO
            };
        if state.enabled {
            ui.painter().text(
                centre,
                ui::Align2::CENTER_CENTER,
                text,
                font,
                ui::Color32::BLACK,
            );
        } else {
            disabled_text(ui.painter(), centre, ui::Align2::CENTER_CENTER, text, font);
        }
        focus(ui, &response);
        response.on_hover_text(text).on_disabled_hover_text(text)
    })
}

pub(in crate::desktop) fn bitmap_button(
    ui: &mut ui::Ui,
    panel: &MenuPanel,
    rect: ui::Rect,
    ids: [u16; 3],
    label: &str,
    enabled: bool,
    restore: bool,
) -> ui::Response {
    bitmap_button_with_ink(ui, panel, (rect, rect), ids, label, enabled, restore)
}

pub(in crate::desktop) fn bitmap_button_with_ink(
    ui: &mut ui::Ui,
    panel: &MenuPanel,
    bounds: (ui::Rect, ui::Rect),
    ids: [u16; 3],
    label: &str,
    enabled: bool,
    restore: bool,
) -> ui::Response {
    let (rect, ink_rect) = bounds;
    at(ui, rect, ("original-image-button", label), |ui| {
        if !enabled {
            ui.disable();
        }
        let response = ui.interact(rect, ui.id().with("button"), ui::Sense::click());
        let state = State::of(&response);
        if restore && state.enabled {
            response.request_focus();
            response.scroll_to_me_animation(
                Some(ui::Align::Center),
                ui::style::ScrollAnimation::none(),
            );
        }
        response
            .widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Button, state.enabled, label));
        let id = if !state.enabled {
            ids[2]
        } else if state.hovered || state.focused || state.pressed {
            ids[1]
        } else {
            ids[0]
        };
        if let Some(texture) = panel.original_texture(id) {
            ui.painter().image(
                texture.id(),
                ink_rect,
                ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        }
        focus(ui, &response);
        response.on_hover_text(label).on_disabled_hover_text(label)
    })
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

fn focus_with_ink(ui: &ui::Ui, response: &ui::Response, ink: ui::Color32, dotted: bool) {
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

///4313b0 handles a configured original button cue on pointer press; the
///keyboard/controller/semantic equivalent uses activation without a release
///duplicate. This helper returns intent; the sole frontend audio owner draws
///any random variant and admits the external sound.
pub(in crate::desktop) fn button_press(ui: &ui::Ui, response: &ui::Response) -> bool {
    response.enabled()
        && ((response.hovered()
            && ui.input(|input| input.pointer.button_pressed(ui::PointerButton::Primary)))
            || (response.clicked()
                && !ui.input(|input| input.pointer.button_released(ui::PointerButton::Primary))))
}

///456ccd's enabled bitmap-button class selects by actual resource control ID.
///Do not use this for unrelated modern buttons or4313b0 configured buttons.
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

///40b313/40b5a2: white field, centred black integer half-diameter circle.
///The control clips large values; it never scales or clamps the brush itself.
pub(in crate::desktop) fn value_indicator(
    ui: &mut ui::Ui,
    rect: ui::Rect,
    id: impl std::hash::Hash,
    diameter: u16,
) -> ui::Response {
    bevel(ui.painter(), rect, true, Some(ui::Color32::WHITE));
    let painter = ui
        .painter()
        .with_clip_rect(rect.shrink(2.0).intersect(ui.clip_rect()));
    if diameter < 2 {
        painter.rect_filled(
            ui::Rect::from_min_size(rect.center(), ui::vec2(1.0, 1.0)),
            0.0,
            ui::Color32::BLACK,
        );
    } else {
        painter.circle_filled(rect.center(), f32::from(diameter / 2), ui::Color32::BLACK);
    }
    let response = ui.interact(rect, ui.id().with(id), ui::Sense::hover());
    response.widget_info(|| {
        ui::WidgetInfo::labeled(
            ui::WidgetType::Label,
            ui.is_enabled(),
            "Brush diameter preview",
        )
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label("Brush diameter preview");
        node.set_value(format!("{diameter} pixels"))
    });
    response
}

#[derive(Clone)]
struct AttentionStart {
    time: f64,
    frame: u64,
}

///4191a2/4191e7/419232: invalid speech-bank text alternates black/red every
///500ms; clearing attention stops repainting and restores the normal ink.
pub(in crate::desktop) fn attention_ink(ui: &ui::Ui, id: ui::Id, active: bool) -> ui::Color32 {
    coloured_edit_ink(ui, id, ui::Color32::BLACK, ui::Color32::RED, active)
}

///4191a2 stores both caller-selected colours.419232 cancels the timer and
///restores the first colour;419299 destruction is represented by frame-gap
///retirement. Password206 deliberately supplies red for both colours.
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
