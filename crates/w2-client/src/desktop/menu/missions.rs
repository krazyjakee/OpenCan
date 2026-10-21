//! The 45 missions: tiers, trail, briefing and passwords.

use super::*;

/// What the Missions screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct MissionsState {}

impl DesktopShell {
    pub(super) fn menu_missions(&mut self, kit: &mut Kit, area: Rect) {
        self.menu_placeholder(kit, area, Screen::Missions);
    }
}
