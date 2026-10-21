//! Match overlays retain their game palette independently of frontend dialogs.
use super::ui;

pub(in crate::desktop) fn match_menu_style(ui: &mut ui::Ui) {
    // Keep the shared source font/spacing policy. Only this game surface uses
    // the black panel and light text observed in the original Escape menu.
    super::classic_style(ui);
    let visuals = ui.visuals_mut();
    *visuals = ui::Visuals::dark();
    visuals.window_fill = ui::Color32::BLACK;
    visuals.panel_fill = ui::Color32::BLACK;
    visuals.override_text_color = Some(ui::Color32::WHITE);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.open,
    ] {
        widget.bg_fill = ui::Color32::BLACK;
        widget.weak_bg_fill = ui::Color32::BLACK;
        widget.bg_stroke = ui::Stroke::new(1.0, ui::Color32::from_gray(128));
        widget.corner_radius = ui::CornerRadius::ZERO;
        widget.fg_stroke = ui::Stroke::new(1.0, ui::Color32::WHITE);
    }
    visuals.widgets.noninteractive.fg_stroke.color = ui::Color32::from_gray(160);
}

pub(in crate::desktop) fn match_menu_focus(ui: &ui::Ui, response: &ui::Response) {
    super::focus_with_ink(ui, response, ui::Color32::WHITE, false);
}
