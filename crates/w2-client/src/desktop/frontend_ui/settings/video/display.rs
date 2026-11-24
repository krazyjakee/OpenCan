//! Modern presentation choices. Original detail levels and previews retain their owner.
//! The native host resolves integer fitting; this module never changes world state.
use crate::desktop::{DesktopShell, frontend_ui::controls};
use crate::ui_display::{Selection, UiSize, WorldZoom};
use w2_ui as ui;

pub(in crate::desktop) mod store;
pub(in crate::desktop) use store::open as open_display_store;

const AUTO: &str = "Auto (largest fitting integer)";
const SCOPE: &str = "UI size uses whole pixels, independently of system DPI. World framing changes only how much landscape is visible.";

fn size_label(size: UiSize) -> String {
    match size {
        UiSize::Auto => AUTO.to_owned(),
        UiSize::Integer(value) => format!("{value}x"),
    }
}

/// One shared consumer for the original Video page and the data-only settings.
/// The caller accepts a proposed choice only after its storage transaction.
fn choices(ui: &mut ui::Ui, current: Selection, maximum: u8) -> Option<(UiSize, WorldZoom)> {
    let maximum = maximum.max(1);
    let mut size = current.ui_size();
    let mut zoom = current.world_zoom();
    ui.label("UI size");
    let combo = ui::ComboBox::from_label("UI size")
        .width(250.0)
        .selected_text(size_label(size))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut size, UiSize::Auto, AUTO);
            for value in 1..=maximum {
                ui.selectable_value(&mut size, UiSize::Integer(value), format!("{value}x"));
            }
        });
    controls::focus(ui, &combo.response);
    if let UiSize::Integer(value) = current.ui_size()
        && value > maximum
    {
        ui.label(format!(
            "Saved {value}x choice retained; this window fits up to {maximum}x."
        ));
    }
    ui.label("World zoom");
    for (value, label) in [
        (WorldZoom::Original, "Original framing"),
        (WorldZoom::MoreLandscape, "Show more landscape"),
        (WorldZoom::Wide, "Wide landscape"),
    ] {
        let response = ui.radio_value(&mut zoom, value, label);
        controls::focus(ui, &response);
    }
    ui.add(ui::Label::new(SCOPE).wrap());
    (size != current.ui_size() || zoom != current.world_zoom()).then_some((size, zoom))
}

impl DesktopShell {
    pub(in crate::desktop) fn configure_display_preferences(
        &mut self,
        store: Result<Option<crate::preview_preferences::settings_file::TextFile>, String>,
    ) {
        let loaded = store.and_then(|store| {
            self.display_store = store;
            let Some(store) = &self.display_store else {
                return Ok(None);
            };
            self.user_storage_allowed(store.directory())?;
            store::load(store)
        });
        match loaded {
            Ok(Some((size, zoom))) => match self.display_preferences.changed(size, zoom) {
                Ok(selection) => {
                    self.display_preferences = selection;
                    self.menu_panel.settings.video.message =
                        "Saved display choices loaded.".to_owned();
                }
                Err(error) => self.menu_panel.settings.video.message = error,
            },
            Ok(None) => {}
            Err(error) => {
                self.menu_panel.settings.video.message =
                    format!("Display choices not loaded: {error}. Current choices retained.")
            }
        }
    }

    pub(in crate::desktop) fn apply_display_preferences(
        &mut self,
        size: UiSize,
        zoom: WorldZoom,
    ) -> Result<(), String> {
        // Includes range and revision validation before the first storage write.
        let next = self.display_preferences.changed(size, zoom)?;
        if let Some(store) = &self.display_store {
            self.user_storage_allowed(store.directory())?;
            store::save(store, size, zoom)?;
        }
        self.display_preferences = next;
        Ok(())
    }

    /// The Display page's status line, shared with the comfort section.
    pub(in crate::desktop) fn set_display_message(&mut self, message: String) {
        self.menu_panel.settings.video.message = message;
    }

    pub(in crate::desktop) fn display_status(&self, ui: &mut ui::Ui) {
        controls::status(ui, &self.menu_panel.settings.video.message);
    }

    pub(in crate::desktop) fn display_settings(&mut self, ui: &mut ui::Ui) {
        self.display_size_settings(ui);
        // Comfort and accessibility choices share this page.
        self.comfort_settings(ui);
    }

    fn display_size_settings(&mut self, ui: &mut ui::Ui) {
        let maximum = Selection::max_integer(ui.ctx());
        if let Some((size, zoom)) = choices(ui, self.display_preferences, maximum) {
            match self.apply_display_preferences(size, zoom) {
                Ok(()) => {
                    // Publish immediately after acceptance; the root also publishes
                    // on subsequent frames, including normal and replay drawing.
                    self.display_preferences.publish(ui.ctx());
                    self.menu_panel.settings.video.message = if self.display_store.is_some() {
                        "Display choices saved.".to_owned()
                    } else {
                        "Display choices apply for this run.".to_owned()
                    };
                }
                Err(error) => {
                    self.menu_panel.settings.video.message =
                        format!("Display choices not applied: {error}. Current choices retained.")
                }
            }
        }
    }
}
