//! Options in the match's Escape menu: sound and the presentation choices.
//!
//! None of these rows reach the battle. Volumes, the camera, captions and
//! chat filtering stay on this computer, so an online match is unaffected
//! and the lockstep peers never see a difference. Each row is the Settings
//! screen's own, so it saves the same way.

use super::pages::comfort_rows;
use super::*;
use widgets::ButtonStyle;

/// Indices into the comfort switches: Battle captions, Follow action,
/// Smooth motion and Reduce flashing.
const COMFORT: [usize; 4] = [3, 5, 4, 2];

pub(in crate::desktop::menu) const DONE: &str = "menu-match-options-done";

impl DesktopShell {
    /// Start the Options page: focus its first row, clear an old outcome.
    pub(in crate::desktop::menu) fn open_match_options(&mut self) {
        self.menu.settings.autofocus = true;
        self.menu.settings.message.clear();
        self.menu.settings.scroll[MATCH_OPTIONS].offset = 0.0;
    }

    /// Save what the page left unsaved (a held volume) on leaving it.
    pub(in crate::desktop::menu) fn close_match_options(&mut self) {
        self.leave_settings_page();
    }

    /// Draw the Options page over the match. Returns true when Done is chosen.
    pub(in crate::desktop::menu) fn match_options(
        &mut self,
        kit: &mut Kit,
        screen: Rect,
        opened: f64,
    ) -> bool {
        let rem = kit.rem;
        // Shown this frame, so a volume still held is saved on release (or
        // when the menu closes) rather than every frame.
        self.menu.settings.drawn = kit.ui.ctx().cumulative_frame_nr();
        let button = 2.8 * rem;
        let content = self.menu.settings.scroll[MATCH_OPTIONS].content();
        // The title and the box's padding take about seven rem.
        let height = 7.0 * rem + content.max(12.0 * rem) + HELP * rem + button + 0.8 * rem;
        let inner = kit.modal_box(screen, vec2(34.0 * rem, height), "Options", None, opened);
        let rows_area = Rect::from_min_max(
            inner.min,
            pos2(inner.right(), inner.bottom() - button - 0.8 * rem),
        );
        self.settings_rows(kit, rows_area, MATCH_OPTIONS, |shell, kit, rows| {
            rows.kicker(kit, "Sound");
            shell.settings_audio(kit, rows);
            rows.kicker(kit, "Battle view");
            shell.settings_world_zoom(kit, rows);
            let mut next = shell.comfort_draft();
            comfort_rows(kit, rows, &mut next, &COMFORT);
            shell.settings_comfort_choice(next);
            rows.kicker(kit, "Screen and chat");
            shell.settings_fullscreen(kit, rows);
            shell.settings_censor(kit, rows);
        });
        let done = Rect::from_min_size(
            pos2(inner.left(), inner.bottom() - button),
            vec2(inner.width(), button),
        );
        kit.button(
            Id::new(DONE),
            done,
            "Back to match menu",
            ButtonStyle::Primary,
            true,
        )
        .activated
    }
}
