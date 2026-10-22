//! Accessors the modern menu's Settings screen shares with these pages, and
//! the "Modern menus" switch that leads back to it from the original page.
use super::*;

impl DesktopShell {
    pub(in crate::desktop) fn set_censor_chat(&mut self, censor: bool) {
        self.menu_panel.settings.video.censor = censor;
    }

    /// Choose original video detail 0..=5 and save it, as the Video page does.
    pub(in crate::desktop) fn choose_video_detail(&mut self, detail: u8) -> Result<(), String> {
        self.apply_original_video_detail(detail)?;
        self.restore_original_video_detail(detail)
    }

    /// The original caption for video detail `detail` (strings 2002..2007).
    pub(in crate::desktop) fn video_detail_caption(&self, detail: u8) -> String {
        let index = usize::from(detail.min(5));
        self.menu_panel
            .original_string(2002 + u16::from(detail.min(5)))
            .unwrap_or(video::LEVELS[index])
            .to_owned()
    }

    /// The original menu artwork's import status.
    pub(in crate::desktop) fn artwork_status(&self) -> &str {
        if self.menu_panel.message.is_empty() {
            "Choose your original game-data folder to import its menu artwork."
        } else {
            &self.menu_panel.message
        }
    }

    /// Import the original menu artwork again on the next frame.
    pub(in crate::desktop) fn retry_artwork(&mut self) {
        self.menu_panel.attempted = false;
    }

    /// The original Settings page's way back to the modern menu.
    pub(super) fn modern_menu_switch(&mut self, ui: &mut ui::Ui) {
        let mut modern = self.menu.enabled;
        let response = ui.checkbox(&mut modern, "Modern menus");
        controls::focus(ui, &response);
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_description("Use the full-window menus instead of the original pages.");
        });
        if response.changed() {
            self.set_classic_menus(!modern);
        }
        ui.separator();
    }
}
