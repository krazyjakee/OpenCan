//! Shared original frontend control drawing; application state stays with callers.

use super::*;

mod buttons;
mod focus;
pub(in crate::desktop) mod font_roles;
mod hints;
mod lists;
mod modal_palette;
mod semantics;

pub(in crate::desktop) use buttons::{
    at, bevel, bitmap_button, bitmap_button_with_ink, button, centred_label_with_font, checkbox,
    checked_face, classic_style, group, group_with_font, label, modern_text_style,
    selection_button, setup_heading_button, setup_tab_button, value_indicator,
};
use focus::focus_with_ink;
pub(in crate::desktop) use focus::{
    attention_ink, coloured_edit_ink, default_focus, focus, picture_focus, selection_focus,
};
pub(in crate::desktop) use hints::{
    context_hint, control_hint, footer_hint, hint_status, hint_status_at,
    landscape_controller_hint, resource_hint,
};
pub(in crate::desktop) use lists::{
    classic_selection, list_navigation, list_row, portable_list, tab_navigation,
};
pub(in crate::desktop) use modal_palette::{match_menu_focus, match_menu_style};
pub(in crate::desktop) use semantics::{
    State, button_press, choice_info, close_popup, control_press_cue, edit_requested,
    list_semantics, portable_button, selected_info, selection_semantics, status, tab_semantics,
    text_field, text_info,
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

pub(in crate::desktop) fn rect(origin: ui::Pos2, x: f32, y: f32, w: f32, h: f32) -> ui::Rect {
    ui::Rect::from_min_size(origin + ui::vec2(x, y), ui::vec2(w, h))
}
