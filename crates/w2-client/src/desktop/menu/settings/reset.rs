//! Settings → Game data → Reset: mission progress, settings or everything,
//! each behind a confirmation that opens on its safe answer.
use super::*;
use crate::desktop::user_data::Reset;
use widgets::ButtonStyle;

/// The three resets: caption, button, help line, dialog title and message.
const RESETS: [(Reset, &str, &str, &str, &str, &str); 3] = [
    (
        Reset::Missions,
        "Mission progress",
        "Reset progress",
        "Forgets every mission win; each tier starts again from its first mission.",
        "Reset mission progress?",
        "Every mission win is forgotten, and each tier starts again from its first mission. This can't be undone.",
    ),
    (
        Reset::Settings,
        "Settings",
        "Reset settings",
        "Returns audio, music, display, controls, accessibility and menu choices to their defaults.",
        "Reset all settings?",
        "Audio, music, display, controls, accessibility and menu choices return to their defaults. Your teams, schemes, terrain and mission progress are kept. OpenCan closes; start it again to finish.",
    ),
    (
        Reset::Everything,
        "All saved data",
        "Erase everything",
        "Erases settings, mission progress and your saved teams, schemes, terrain and sound banks.",
        "Erase all saved data?",
        "Settings, mission progress and your saved teams, schemes, terrain, sound banks and battle setups are erased. Only your game-data folder choice is kept. This can't be undone. OpenCan closes; start it again to finish.",
    ),
];

impl DesktopShell {
    /// The Reset rows at the end of the Game data page.
    pub(super) fn settings_reset_rows(&mut self, kit: &mut Kit, rows: &mut Rows) {
        let rem = kit.rem;
        let idle = !self.worker.busy() && !self.has_active_hotseat();
        rows.kicker(kit, "Reset");
        for (reset, caption, button, help, _, _) in RESETS {
            let rect = rows.row(kit, ROW);
            let button_rect = Rect::from_min_size(
                pos2(rect.right() - 11.0 * rem, rect.top()),
                vec2(11.0 * rem, rect.height()),
            );
            let text = Rect::from_min_max(rect.min, pos2(button_rect.left() - rem, rect.bottom()));
            fitted(
                kit,
                text,
                caption,
                0.95 * rem,
                TextStyle::Plain(theme::INK),
                0.0,
            );
            let id = Id::new(("menu-settings-reset", caption));
            if kit
                .button(id, button_rect, button, ButtonStyle::Danger, idle)
                .activated
            {
                kit.cue(Cue::Open);
                self.menu.settings.reset = Some(reset);
            }
            rows.track(kit, id, button_rect, help);
        }
    }

    /// The open reset's confirmation, drawn over the Settings panel.
    pub(super) fn settings_reset_dialog(&mut self, kit: &mut Kit) {
        let Some(reset) = self.menu.settings.reset else {
            return;
        };
        let (_, _, button, _, title, message) = RESETS
            .into_iter()
            .find(|entry| entry.0 == reset)
            .expect("every reset has its texts");
        let answer = super::super::workshop::controls::confirm(
            kit,
            Id::new("menu-settings-reset-confirm"),
            title,
            message,
            &[
                (button, ButtonStyle::Danger),
                ("Keep it", ButtonStyle::Ghost),
            ],
            1,
        );
        let Some(answer) = answer else {
            return;
        };
        self.menu.settings.reset = None;
        if answer != 0 {
            kit.cue(Cue::Back);
            return;
        }
        match self.reset_user_data(reset) {
            Ok(message) => {
                kit.cue(Cue::Confirm);
                self.menu.settings.message = message;
                if reset.closes() {
                    self.worker.cancel();
                    kit.ui.ctx().send_viewport_cmd(ui::ViewportCommand::Close);
                }
            }
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("Not reset", &error);
            }
        }
    }
}
