//! Audio, display, music, controls and accessibility.

use super::*;

/// What the Settings screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct SettingsState {}

impl DesktopShell {
    pub(super) fn menu_settings(&mut self, kit: &mut Kit, area: Rect) {
        self.menu_placeholder(kit, area, Screen::Settings);
    }
}
