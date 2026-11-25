//! Welcome: the first screen while no game data is chosen. The player points
//! OpenCan at their Worms 2 folder through the same locate and index steps
//! as Settings → Game data; once the data loads, the Title screen follows.

use super::*;
use theme::TextStyle;
use widgets::ButtonStyle;

const LOCATE: &str = "menu-welcome-locate";
const CHECKLIST_OK: Color32 = Color32::from_rgb(0x1f, 0x6f, 0x32);

fn welcome_checklist_rows(
    busy: bool,
    health: Option<&crate::data_health::DataHealth>,
) -> [(&'static str, &'static str, Color32); 3] {
    crate::data_health::REQUIRED_FILES.map(|path| {
        if busy {
            (path, "Checking…", theme::INK_SOFT)
        } else if let Some(health) = health {
            match health.problem_for(path) {
                None => (path, "OK", CHECKLIST_OK),
                Some(problem) => (path, problem.short_label(), theme::CRIMSON_DEEP),
            }
        } else {
            (path, "Required", theme::INK_SOFT)
        }
    })
}

impl DesktopShell {
    pub(super) fn menu_welcome(&mut self, kit: &mut Kit, screen: Rect) {
        let rem = kit.rem;
        let busy = self.worker.busy();
        let idle = !busy && !self.game_pick_pending;
        let show_checklist = busy
            || self
                .data_health
                .as_ref()
                .is_some_and(crate::data_health::DataHealth::has_problems);
        let target_height = if show_checklist { 32.5 } else { 27.0 };
        let size = vec2(
            (40.0 * rem).min(screen.width() * 0.9),
            (target_height * rem).min(screen.height() * 0.88),
        );
        let entrance = theme::ease_pop(self.menu.entrance(0.6));
        let panel = Rect::from_center_size(
            screen.center() + vec2(0.0, (1.0 - entrance) * 3.0 * rem),
            size,
        );
        kit.paper(panel, 1.3 * rem, 5);
        let inner = panel.shrink2(vec2(2.2 * rem, 1.8 * rem));
        let painter = kit.painter().with_clip_rect(panel);
        let mut y = inner.top();
        kit.kicker(
            pos2(inner.left(), y),
            "First things first",
            theme::CRIMSON_DEEP,
        );
        y += 1.3 * rem;
        let title = "Welcome to OpenCan";
        let title_size = theme::fit_size(
            painter.ctx(),
            title,
            2.6 * rem,
            inner.width(),
            TextStyle::Title,
        );
        theme::text(
            &painter,
            pos2(inner.left(), y),
            title,
            title_size,
            TextStyle::Title,
        );
        y += title_size * 1.25 + 0.4 * rem;
        let intro = "OpenCan plays using your own copy of Worms 2. Choose your Worms 2 folder \
                     to supply the game data. No original executable is required or run.";
        let intro_height = painter
            .layout(
                intro.to_owned(),
                theme::body(1.0 * rem),
                theme::INK,
                inner.width(),
            )
            .size()
            .y;
        theme::paragraph(
            &painter,
            pos2(inner.left(), y),
            inner.width(),
            intro,
            1.0 * rem,
            theme::INK_SOFT,
        );
        y += intro_height + 1.2 * rem;

        kit.nav.prefer(Id::new(LOCATE));
        let locate = kit.button(
            Id::new(LOCATE),
            Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 3.2 * rem)),
            "Locate game…",
            ButtonStyle::Wide,
            idle,
        );
        if locate.activated && idle {
            kit.cue(Cue::Confirm);
            let ctx = kit.ui.ctx().clone();
            self.locate_game(&ctx);
        }
        y += 3.2 * rem + 1.0 * rem;

        // Or type the folder.
        kit.kicker(pos2(inner.left(), y), "Or type the folder", theme::INK_SOFT);
        y += 1.2 * rem;
        let inspect_width = 9.0 * rem;
        let field = Rect::from_min_size(
            pos2(inner.left(), y),
            vec2(inner.width() - inspect_width - 0.6 * rem, 2.6 * rem),
        );
        let typing = (!busy || self.discovery_inflight) && !self.game_pick_pending;
        let before = self.root_text.clone();
        let response = kit.text_field(
            Id::new("menu-welcome-folder"),
            field,
            &mut self.root_text,
            "Type a folder path",
            MAX_PATH_CHARS,
            false,
        );
        if !typing {
            self.root_text = before;
        } else if response.changed() || response.gained_focus() {
            self.invalidate_data_discovery(true);
        }
        let inspect = kit.button(
            Id::new("menu-welcome-inspect"),
            Rect::from_min_size(
                pos2(field.right() + 0.6 * rem, y),
                vec2(inspect_width, 2.6 * rem),
            ),
            "Inspect",
            ButtonStyle::Primary,
            idle && !self.root_text.trim().is_empty(),
        );
        if inspect.activated && idle {
            kit.cue(Cue::Confirm);
            self.index_root();
        }
        y += 2.6 * rem + 0.9 * rem;

        if show_checklist {
            kit.kicker(
                pos2(inner.left(), y),
                "Required game files",
                theme::INK_SOFT,
            );
            y += 1.15 * rem;
            let row_height = 1.25 * rem;
            for (path, status, colour) in welcome_checklist_rows(busy, self.data_health.as_ref()) {
                let path_galley =
                    painter.layout_no_wrap(path.to_owned(), theme::body(0.85 * rem), theme::INK);
                let status_galley =
                    painter.layout_no_wrap(status.to_owned(), theme::body(0.85 * rem), colour);
                let status_x = (inner.right() - status_galley.size().x).max(inner.left());
                painter.galley(pos2(inner.left(), y), path_galley, theme::INK);
                painter.galley(pos2(status_x, y), status_galley, colour);
                y += row_height;
            }
            y += 0.5 * rem;
        }

        // Progress, with Cancel while the folder is read.
        let footer = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 2.6 * rem), inner.max);
        let status = Rect::from_min_max(pos2(inner.left(), y), pos2(inner.right(), footer.top()));
        let message = if busy && self.data_message.is_empty() {
            "Reading the folder…".to_owned()
        } else {
            self.data_message.clone()
        };
        theme::paragraph(
            &painter.with_clip_rect(status),
            status.min,
            status.width(),
            &message,
            0.85 * rem,
            theme::INK_SOFT,
        );
        if busy {
            let cancel = kit.button(
                Id::new("menu-welcome-cancel"),
                Rect::from_min_size(footer.min, vec2(10.0 * rem, footer.height())),
                "Cancel",
                ButtonStyle::Ghost,
                true,
            );
            if cancel.activated {
                kit.cue(Cue::Back);
                self.invalidate_data_discovery(false);
                self.worker.cancel();
                self.data_message =
                    "Cancellation requested. Waiting for the filesystem operation to finish."
                        .to_owned();
            }
            kit.ui.ctx().request_repaint();
        }
        let quit = kit.button(
            Id::new("menu-welcome-quit"),
            Rect::from_min_max(pos2(footer.right() - 8.0 * rem, footer.top()), footer.max),
            "Quit",
            ButtonStyle::Ghost,
            true,
        );
        if quit.activated || (kit.nav.actions.back && self.menu.dialog.is_none()) {
            kit.nav.actions.back = false;
            self.menu.request(Request::Open(Dialog::Quit));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_health::{DataHealth, FileProblem, GRAPHICS, LANDSCAPE, WEAPONS};

    #[test]
    fn checklist_rows_reflect_busy_and_problem_states() {
        let busy_rows = welcome_checklist_rows(true, None);
        assert_eq!(
            busy_rows.map(|(path, status, _)| (path, status)),
            [
                (GRAPHICS, "Checking…"),
                (LANDSCAPE, "Checking…"),
                (WEAPONS, "Checking…"),
            ]
        );

        let health = DataHealth {
            problems: vec![
                (LANDSCAPE, FileProblem::Missing),
                (WEAPONS, FileProblem::Unreadable("denied".to_owned())),
            ],
            recognised_edition: true,
        };
        let rows = welcome_checklist_rows(false, Some(&health));
        assert_eq!(
            rows.map(|(path, status, _)| (path, status)),
            [
                (GRAPHICS, "OK"),
                (LANDSCAPE, "Missing"),
                (WEAPONS, "Unreadable"),
            ]
        );
    }
}
