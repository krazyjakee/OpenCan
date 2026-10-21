//! Local setup: teams, terrain, rules and Start battle (takes over Setup).

use super::*;

/// What the Play screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct PlayState {}

impl DesktopShell {
    pub(super) fn menu_play(&mut self, kit: &mut Kit, area: Rect) {
        self.menu_placeholder(kit, area, Screen::Play);
    }
}

impl DesktopShell {
    /// Whether the modern Play screen draws Setup.
    pub(super) fn menu_play_owns(&self) -> bool {
        false
    }
}
