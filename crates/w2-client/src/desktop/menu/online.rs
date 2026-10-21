//! Internet and local-network multiplayer, and the game lobby.

use super::*;

/// What the Online screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct OnlineState {}

impl DesktopShell {
    pub(super) fn menu_online(&mut self, kit: &mut Kit, area: Rect) {
        self.menu_placeholder(kit, area, Screen::Online);
    }
}

impl DesktopShell {
    /// Whether the modern Online screen draws the current multiplayer phase.
    pub(super) fn menu_online_owns(&self) -> bool {
        false
    }
}
