//! Mission result page.

use super::*;
use crate::desktop::missions::MissionResult;
use crate::missions::{MissionId, MissionTrack};

impl DesktopShell {
    pub(super) fn results_mission_page(&mut self, kit: &mut Kit, area: Rect) {
        let rem = kit.rem;
        let result = self.menu_mission_result();
        let status = self.menu_mission_status().to_owned();
        let retry_save = self.menu_mission_saving();
        let busy = self.worker.busy();
        let painter = kit.painter();

        let kicker = result
            .as_ref()
            .and_then(|result| MissionId::new(result.mission).ok())
            .map(|mission| {
                format!(
                    "{} · Mission {}",
                    MissionTrack::containing(mission).name(),
                    mission.value()
                )
            })
            .unwrap_or_else(|| "Mission".to_owned());
        let (heading, body) = match &result {
            None => (
                "Mission over",
                "Waiting for the mission's result…".to_owned(),
            ),
            Some(MissionResult { won: false, .. }) => (
                "Mission failed",
                "Progress is unchanged. Try the mission again from Missions.".to_owned(),
            ),
            Some(MissionResult {
                next: Some(next), ..
            }) => (
                "Mission complete!",
                format!("Mission {next} is unlocked. Your progress is saved."),
            ),
            Some(MissionResult { .. }) => (
                "Final mission complete!",
                "You have won all 45 missions. Your progress is saved.".to_owned(),
            ),
        };
        let won = result.as_ref().is_some_and(|result| result.won);
        let next = result.as_ref().and_then(|result| result.next);

        let width = area.width().min(36.0 * rem);
        let pad = vec2(1.8 * rem, 1.4 * rem);
        let inner_width = width - 2.0 * pad.x;
        let gap = 0.7 * rem;
        let art = 5.6 * rem;
        let body_height = text_height(&painter, &body, 1.0 * rem, inner_width);
        let status_height = text_height(&painter, &status, 0.8 * rem, inner_width);
        let height = 2.0 * pad.y
            + art
            + gap
            + 1.1 * rem
            + gap
            + 2.8 * rem
            + gap
            + body_height
            + gap
            + if status.is_empty() {
                0.0
            } else {
                status_height + gap
            }
            + if retry_save { 2.6 * rem + gap } else { 0.0 }
            + 3.4 * rem
            + if next.is_some() { gap + 2.6 * rem } else { 0.0 };
        let panel = Rect::from_min_size(
            pos2(area.center().x - width / 2.0, area.top() + 2.0 * rem),
            vec2(width, height.min(area.height() - 2.0 * rem)),
        );
        kit.paper(panel, 1.3 * rem, 61);
        let inner = panel.shrink2(pad);
        let mut y = inner.top();
        kit.image(
            if won { "s262" } else { "s262grey" },
            Rect::from_center_size(pos2(inner.center().x, y + art / 2.0), vec2(art, art)),
            if won { -8.0 } else { 0.0 },
            Color32::WHITE,
        );
        y += art + gap;
        let line = |y: f32, height: f32| {
            Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, height))
        };
        theme::text_in(
            &painter,
            line(y, 1.1 * rem),
            vec2(0.5, 0.5),
            &kicker.to_uppercase(),
            0.72 * rem,
            TextStyle::Plain(theme::CRIMSON_DEEP),
        );
        y += 1.1 * rem + gap;
        title_line(&painter, line(y, 2.8 * rem), 0.5, heading, 2.4 * rem);
        y += 2.8 * rem + gap;
        let galley = painter.layout(
            body.clone(),
            theme::body(1.0 * rem),
            theme::INK,
            inner_width,
        );
        painter.galley(
            pos2(inner.center().x - galley.size().x / 2.0, y),
            galley,
            theme::INK,
        );
        y += body_height + gap;
        if !status.is_empty() {
            theme::paragraph(
                &painter,
                pos2(inner.left(), y),
                inner_width,
                &status,
                0.8 * rem,
                theme::INK_SOFT,
            );
            y += status_height + gap;
        }
        if retry_save {
            let retry = kit.button(
                Id::new("menu-results-retry-save"),
                line(y, 2.6 * rem),
                "Retry saving progress",
                ButtonStyle::Ghost,
                !busy,
            );
            if retry.activated {
                kit.cue(Cue::Confirm);
                self.menu_mission_retry_save();
            }
            y += 2.6 * rem + gap;
        }
        let primary_id = Id::new("menu-results-mission-continue");
        kit.nav.prefer(primary_id);
        let primary = kit.button(
            primary_id,
            line(y, 3.4 * rem),
            if next.is_some() {
                "Next mission"
            } else {
                "Back to missions"
            },
            ButtonStyle::Wide,
            true,
        );
        y += 3.4 * rem + gap;
        // The won mission stays selected; Next mission selects the next.
        let mut leave = false;
        if next.is_some()
            && kit
                .button(
                    Id::new("menu-results-mission-back"),
                    line(y, 2.6 * rem),
                    "Back to missions",
                    ButtonStyle::Ghost,
                    true,
                )
                .activated
        {
            leave = true;
        }
        if kit.nav.actions.back && self.menu.dialog.is_none() {
            kit.nav.actions.back = false;
            leave = true;
        }
        self.menu.prompts = Some(vec![
            (Action::Confirm, "Select"),
            (Action::Back, "Missions"),
        ]);
        if primary.activated {
            kit.cue(Cue::Confirm);
            self.menu_mission_continue();
        } else if leave {
            kit.cue(Cue::Back);
            self.mission_back();
        }
    }
}
