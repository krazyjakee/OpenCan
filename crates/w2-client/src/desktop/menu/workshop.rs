//! Terrain, weapon, option and speech-bank editors.

use super::*;

/// What the Workshop screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct WorkshopState {}

impl DesktopShell {
    pub(super) fn menu_workshop(&mut self, kit: &mut Kit, area: Rect) {
        self.menu_placeholder(kit, area, Screen::Workshop);
    }
}
