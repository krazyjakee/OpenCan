//! Classic Win32-styled buttons, checkboxes, labels, group boxes, bevels and indicators.

use super::*;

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
fn disabled_text(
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

fn label_with_font(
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
/// two- or three-state cycle. The existing w2-ui interaction owns all activation.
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

/// 40b313/40b5a2: white field, centred black integer half-diameter circle.
/// The control clips large values; it never scales or clamps the brush itself.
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
