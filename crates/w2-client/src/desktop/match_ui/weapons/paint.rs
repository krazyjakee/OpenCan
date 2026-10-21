//! Absolute compact palette painting over unchanged authoritative HUD entries.
//! Cached453db0/453fe0 establish geometry, state colors and font selectors.
//! Selector7/8 and both icon variant bindings are independently proved.
//! The supplied readable fallback is explicitly modern.
use super::{CachedIcon, HotseatAction, HotseatHud, HotseatRuntime, compact};
use crate::desktop::hotseat::HudWeapon;
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_ui::{self as ui, Color32, Painter, Rect};

const BORDER: Color32 = Color32::from_gray(157);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextRole {
    Category { highlighted: bool },
    Caption { delay: Option<i32> },
    Quantity,
    MissingIcon,
}

impl TextRole {
    /// Checked453db0/453fe0 selector arguments. An absent delay observation
    /// cannot claim the normal or delayed original caption branch.
    pub fn original_selector(self) -> Option<u8> {
        match self {
            Self::Category { highlighted } => Some(if highlighted { 7 } else { 8 }),
            Self::Caption { delay: Some(0) } | Self::Quantity => Some(15),
            Self::Caption { delay: Some(_) } => Some(9),
            Self::Caption { delay: None } | Self::MissingIcon => None,
        }
    }
}

/// Paints without a title bar, scroll area, inventory mutation or command
/// submission. The caller remains responsible for opening/closing the menu and
/// submitting the single returned selection to the normal command owner.
pub(super) fn paint_palette_at(
    ui: &mut ui::Ui,
    viewport: Rect,
    hud: &HotseatHud,
    runtime: Option<&dyn HotseatRuntime>,
    fraction: i32,
    mut paint_text: impl FnMut(&Painter, Rect, &str, TextRole, f32),
) -> Option<HotseatAction> {
    let rows = compact::rows(hud.weapons.iter().map(|weapon| weapon.id.value()));
    let layout = compact::Layout::at_fraction(viewport, rows.len(), fraction);
    let painter = ui.painter_at(layout.panel);
    painter.rect_filled(layout.panel, 0.0, Color32::BLACK);
    painter.rect_stroke(
        layout.panel,
        0.0,
        ui::Stroke::new(layout.scale, BORDER),
        ui::StrokeKind::Inside,
    );
    //454240 emits one separator at each recovered coordinate. Adjacent
    //outlined modern cells would produce double-width grid lines.
    for column in 0..4 {
        painter.rect_filled(layout.column_divider(column), 0.0, BORDER);
    }
    for row in 0..rows.len() {
        painter.rect_filled(layout.row_divider(row), 0.0, BORDER);
    }
    let mut requested = None;
    let mut hovered = None;
    let mut hovered_empty = false;
    let mut focused = None;
    for (row_index, row) in rows.iter().enumerate() {
        let category = layout.category(row_index);
        let mut category_highlighted = false;
        // Empty columns remain painted cells; they are never synthetic buttons.
        for column in 0..4 {
            let cell = layout.cell(row_index, column);
            // Readonly geometry also describes unavailable/delayed cells.
            // Enabled responses remain the sole selection-command route.
            let actual_hover = ui
                .input(|input| input.pointer.hover_pos())
                .is_some_and(|point| cell.contains(point) && ui.clip_rect().contains(point));
            let Some(&entry_index) = row.entries.get(column) else {
                // Original hover coordinates include empty cells. They repaint
                // the row key and clear the description, but own no button.
                let empty_hover = actual_hover;
                category_highlighted |= empty_hover;
                hovered_empty |= empty_hover;
                painter.rect_stroke(
                    layout.icon(row_index, column).expand(layout.scale),
                    0.0,
                    ui::Stroke::new(
                        layout.scale,
                        if empty_hover { BORDER } else { Color32::BLACK },
                    ),
                    ui::StrokeKind::Inside,
                );
                continue;
            };
            let weapon = &hud.weapons[entry_index];
            let enabled =
                ui.is_enabled() && weapon.available && !hud.paused && viewport.contains_rect(cell);
            let selected = hud.selected_weapon == Some(weapon.id);
            let delay = runtime.and_then(|runtime| runtime.weapon_delay(weapon.id));
            let id = ui.make_persistent_id(("compact-weapon-cell", weapon.id));
            let mut cell_ui = ui.new_child(ui::UiBuilder::new().id(id).max_rect(cell));
            cell_ui.set_enabled(enabled);
            let response = cell_ui.interact(cell, id, ui::Sense::click());
            response.widget_info(|| ui::WidgetInfo {
                current_text_value: Some(accessible_state(weapon, delay, selected, hud.paused)),
                ..ui::WidgetInfo::selected(ui::WidgetType::Button, enabled, selected, &weapon.name)
            });
            if actual_hover {
                hovered = Some(entry_index);
                category_highlighted = true;
            }
            if response.has_focus() {
                focused = Some(entry_index);
            }
            if enabled && requested.is_none() && response.clicked() {
                requested = Some(HotseatAction::SelectWeapon(weapon.id));
            }
            //453db0 uses first_icon_x+29*column and4+29*row directly.
            //The original destination crop is24x24, not a centered27px card.
            let content = layout.icon(row_index, column);
            let highlighted = actual_hover && delay == Some(0);
            if let Some(texture) = icon_texture(ui, runtime, weapon.id, highlighted) {
                //453f62..85 passes(sourceX4,sourceY4,flags0) to the checked
                //eight-word43eef0 wrapper. Copy the native24x24 crop; never
                //fit the surrounding four-pixel source border into the cell.
                let source_size = texture.size_vec2();
                painter.with_clip_rect(cell).image(
                    texture.id(),
                    content,
                    Rect::from_min_max(
                        ui::pos2(4.0 / source_size.x, 4.0 / source_size.y),
                        ui::pos2(28.0 / source_size.x, 28.0 / source_size.y),
                    ),
                    Color32::WHITE,
                );
            } else {
                //The legacy diagnostic describes HI only. Do not attach it to
                //a missing LO source or silently borrow the other variant.
                ui.ctx().accesskit_node_builder(id, |node| {
                    node.set_description(format!(
                        "Original {} icon or its native 4,4 crop unavailable; readable fallback.",
                        if highlighted { "HI" } else { "LO" },
                    ));
                });
                paint_text(
                    &painter.with_clip_rect(content),
                    content,
                    "?",
                    TextRole::MissingIcon,
                    layout.scale,
                );
            }
            if delay.is_some_and(|delay| delay != 0) {
                paint_delay_checker(&painter.with_clip_rect(cell), content.min, layout.scale);
            }
            let border = if !actual_hover {
                Color32::BLACK
            } else if delay == Some(0) {
                Color32::WHITE
            } else {
                BORDER
            };
            painter.rect_stroke(
                content.expand(layout.scale),
                0.0,
                ui::Stroke::new(layout.scale, border),
                ui::StrokeKind::Inside,
            );
            if response.has_focus() && !actual_hover {
                // Explicit modern keyboard-focus affordance; it does not stand
                // in for the original hover flag or selected-weapon state.
                painter.rect_stroke(
                    content.shrink(layout.scale),
                    0.0,
                    ui::Stroke::new(layout.scale, Color32::from_rgb(128, 192, 255)),
                    ui::StrokeKind::Inside,
                );
            }
        }
        paint_text(
            &painter.with_clip_rect(category),
            Rect::from_min_max(
                category.min + ui::vec2(5.0, 3.0) * layout.scale,
                category.max,
            ),
            &format!("F{}", row.category),
            TextRole::Category {
                highlighted: category_highlighted,
            },
            layout.scale,
        );
    }
    let selected = hud
        .weapons
        .iter()
        .position(|weapon| hud.selected_weapon == Some(weapon.id));
    let caption_entry = if hovered_empty {
        None
    } else {
        hovered.or(focused).or(selected)
    };
    if let Some(index) = caption_entry {
        let weapon = &hud.weapons[index];
        let delay = runtime.and_then(|runtime| runtime.weapon_delay(weapon.id));
        //453fe0 clears this exact16px strip starting at panel_height-19.
        let footer = layout.footer();
        painter.rect_filled(footer, 0.0, Color32::BLACK);
        // The caption follows hover/focus, falling back to actual selection.
        // Longer delay observations retain their full accessible value even
        // when the caption is clipped to the original panel by its font owner.
        let quantity = weapon
            .ammunition
            .filter(|stock| *stock > 0)
            .filter(|_| delay == Some(0));
        let split = if quantity.is_some() {
            layout.panel.max.x - 30.0 * layout.scale
        } else {
            footer.max.x
        };
        let caption =
            Rect::from_min_max(footer.min + ui::vec2(3.0, 0.0) * layout.scale, footer.max);
        paint_text(
            &painter.with_clip_rect(caption),
            caption,
            &weapon.name,
            TextRole::Caption { delay },
            layout.scale,
        );
        if let Some(stock) = quantity {
            let quantity_rect = Rect::from_min_max(ui::pos2(split, footer.min.y), footer.max);
            paint_text(
                &painter.with_clip_rect(quantity_rect),
                quantity_rect,
                &format!("x{stock}"),
                TextRole::Quantity,
                layout.scale,
            );
        }
    }
    requested
}

fn icon_texture(
    ui: &ui::Ui,
    runtime: Option<&dyn HotseatRuntime>,
    weapon: GameWeaponId,
    highlighted: bool,
) -> Option<ui::TextureHandle> {
    let (image, digest) = runtime?.weapon_icon_variant(weapon, highlighted)?;
    if image.width < 28 || image.height < 28 {
        return None;
    }
    let key = ui::Id::new(("original-weapon-icon-variant", weapon, highlighted));
    let cached = ui.ctx().data(|data| data.get_temp::<CachedIcon>(key));
    if let Some(cached) = cached.filter(|cached| cached.digest == digest) {
        return Some(cached.texture);
    }
    let texture = ui.ctx().load_texture(
        format!(
            "original-weapon-{}-{}",
            weapon.value(),
            if highlighted { "hi" } else { "lo" }
        ),
        ui::ColorImage::from_rgba_unmultiplied(
            [usize::from(image.width), usize::from(image.height)],
            &image.rgba,
        ),
        ui::TextureOptions::NEAREST,
    );
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            key,
            CachedIcon {
                digest,
                texture: texture.clone(),
            },
        )
    });
    Some(texture)
}

fn paint_delay_checker(painter: &Painter, origin: ui::Pos2, scale: f32) {
    let mut mesh = ui::Mesh::default();
    for row in 0..24 {
        for column in 0..24 {
            if (row ^ column) & 1 != 0 {
                mesh.add_colored_rect(
                    Rect::from_min_size(
                        origin + ui::vec2(column as f32, row as f32) * scale,
                        ui::vec2(scale, scale),
                    ),
                    Color32::BLACK,
                );
            }
        }
    }
    painter.add(mesh);
}

fn accessible_state(
    weapon: &HudWeapon,
    delay: Option<i32>,
    selected: bool,
    paused: bool,
) -> String {
    let mut parts = Vec::new();
    if let Some(stock) = weapon.ammunition {
        parts.push(if stock < 0 {
            "Stock: unlimited".to_owned()
        } else {
            format!("Stock: {stock}")
        });
    }
    if let Some(delay) = delay {
        parts.push(format!("Delay: {delay}"));
    }
    if selected {
        parts.push("Selected".to_owned());
    }
    if paused {
        parts.push("Paused".to_owned());
    }
    if !weapon.available {
        parts.push("Unavailable".to_owned());
    }
    parts.join(" · ")
}

/// Explicit readable modern fallback for absent/unsupported retained resources.
/// Original bitmap painting never calls this path or shrinks text to fit.
pub(super) fn readable_modern_text(
    painter: &Painter,
    rect: Rect,
    text: &str,
    role: TextRole,
    scale: f32,
) {
    if text.is_empty() || !rect.is_positive() {
        return;
    }
    //The original-format owner supplies completed display text. Actual delay
    //remains accessible even when that format or bitmap role is unavailable.
    let mut size = 10.0 * scale;
    let width = painter
        .layout_no_wrap(
            text.to_owned(),
            ui::FontId::proportional(size),
            Color32::WHITE,
        )
        .size()
        .x;
    if width > rect.width() {
        size *= rect.width() / width;
    }
    let (position, align) = match role {
        TextRole::MissingIcon => (rect.center(), ui::Align2::CENTER_CENTER),
        _ => (rect.left_center(), ui::Align2::LEFT_CENTER),
    };
    painter.with_clip_rect(rect).text(
        position,
        align,
        text,
        ui::FontId::proportional(size),
        Color32::WHITE,
    );
}
