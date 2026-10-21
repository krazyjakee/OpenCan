//! The barracks: team roster and team editor.

use super::*;

/// What the Teams screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct TeamsState {}

impl DesktopShell {
    pub(super) fn menu_teams(&mut self, kit: &mut Kit, area: Rect) {
        self.menu_placeholder(kit, area, Screen::Teams);
    }
}
