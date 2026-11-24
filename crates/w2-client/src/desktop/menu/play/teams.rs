//! Local setup team roster panel.

use super::*;
use crate::desktop::frontend_ui::setup::modern::SetupTeam;
use focus::Kind;
use theme::{Fill, TextStyle};

impl DesktopShell {
    /// Returns the pool index of the focused team row.
    pub(super) fn play_teams(&mut self, kit: &mut Kit, rect: Rect) -> Option<usize> {
        let rem = kit.rem;
        let inner = kit.panel(rect, Some("Teams"), 41);
        let painter = kit.painter();
        let roster = self.modern_setup_roster();
        let title_w = theme::measure(painter.ctx(), "Teams", 1.7 * rem, TextStyle::Title).x;
        theme::text(
            &painter,
            pos2(
                inner.left() + title_w + 0.6 * rem,
                inner.top() - 2.6 * rem + 0.75 * rem,
            ),
            &format!("{} / 6", roster.len()),
            0.85 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let gap = 0.55 * rem;
        let add_h = 3.2 * rem;
        let count = roster.len().max(1) as f32;
        let row_h = ((inner.height() - add_h - 0.7 * rem - gap * (count - 1.0)) / count)
            .clamp(2.6 * rem, 4.3 * rem);
        let busy = self.worker.busy();
        let mut y = inner.top();
        let mut focused = None;
        let mut edit = None;
        let mut remove = None;
        for (slot, (team, worms)) in roster.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(inner.left() + 0.3 * rem, y),
                vec2(inner.width() - 0.6 * rem, row_h),
            );
            y += row_h + gap;
            let id = team_id(team.index);
            let state = kit.item(id, r, Kind::Button, !busy);
            let skill = if team.cpu == 0 {
                "Human".to_owned()
            } else {
                format!("CPU · {}", team.cpu)
            };
            kit.describe(
                id,
                r,
                ui::WidgetType::Button,
                &format!(
                    "{}, {skill}, {worms} worms. Select to edit, X to remove.",
                    team.name
                ),
                !busy,
            );
            if state.focused {
                focused = Some(team.index);
            }
            if state.activated {
                edit = Some(team.index);
            }
            let pop = kit.anim.focus(id, state.focused);
            let shown = theme::scaled(r, 1.0 + 0.03 * pop);
            self.play_team_row(kit, shown, slot, team, *worms, state.focused);
            let badge_id = id.with("remove");
            let badge = Rect::from_center_size(
                pos2(shown.right() - 0.15 * rem, shown.top() + 0.15 * rem),
                vec2(1.5 * rem, 1.5 * rem),
            );
            let badge_state = kit.item(badge_id, badge, Kind::Button, !busy);
            kit.describe(
                badge_id,
                badge,
                ui::WidgetType::Button,
                &format!("Remove {}", team.name),
                !busy,
            );
            let hot = badge_state.focused || badge_state.hovered;
            let grow = kit.anim.focus(badge_id, hot);
            let painter = kit.painter();
            let centre = badge.center();
            let radius = 0.6 * rem * (1.0 + 0.15 * grow);
            painter.circle_filled(centre + vec2(0.0, 0.12 * rem), radius, theme::CRIMSON_LIP);
            painter.circle_filled(
                centre,
                radius,
                if hot {
                    theme::CRIMSON
                } else {
                    theme::CRIMSON_DEEP
                },
            );
            if hot {
                painter.circle_stroke(centre, radius + 1.5, ui::Stroke::new(2.0, theme::GOLD));
            }
            let arm = radius * 0.42;
            for (a, b) in [
                (vec2(-arm, -arm), vec2(arm, arm)),
                (vec2(-arm, arm), vec2(arm, -arm)),
            ] {
                painter.line_segment(
                    [centre + a, centre + b],
                    ui::Stroke::new(0.18 * rem, theme::WHITE),
                );
            }
            if badge_state.activated {
                remove = Some(team.index);
                if edit == Some(team.index) {
                    edit = None;
                }
            }
        }
        let add = Rect::from_min_size(
            pos2(inner.left() + 0.3 * rem, y + 0.15 * rem),
            vec2(inner.width() - 0.6 * rem, add_h),
        );
        let full = roster.len() >= 6;
        let state = kit.item(Id::new(ADD_TEAM), add, Kind::Button, !full && !busy);
        kit.describe(
            Id::new(ADD_TEAM),
            add,
            ui::WidgetType::Button,
            "Add team",
            !full,
        );
        let pop = kit.anim.focus(Id::new(ADD_TEAM), state.focused);
        let r = theme::scaled(add, 1.0 + 0.02 * pop);
        if state.focused {
            theme::rounded(
                &painter,
                r,
                0.8 * rem,
                Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 128)),
            );
        }
        dashed(
            &painter,
            r,
            0.8 * rem,
            0.55 * rem,
            3.0,
            if state.focused {
                theme::CRIMSON
            } else {
                theme::ink(0.4)
            },
        );
        let alpha = if full { 0.45 } else { 1.0 };
        let plus = theme::measure(
            painter.ctx(),
            "+",
            1.55 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON),
        );
        let label = theme::measure(
            painter.ctx(),
            "Add team",
            1.1 * rem,
            TextStyle::DisplayPlain(theme::INK_SOFT),
        );
        let x = r.center().x - (plus.x + 0.3 * rem + label.x) / 2.0;
        theme::text(
            &painter,
            pos2(x, r.center().y - plus.y / 2.0 - 0.05 * rem),
            "+",
            1.55 * rem,
            TextStyle::DisplayPlain(theme::with_alpha(theme::CRIMSON, alpha)),
        );
        theme::text(
            &painter,
            pos2(x + plus.x + 0.3 * rem, r.center().y - label.y / 2.0),
            "Add team",
            1.1 * rem,
            TextStyle::DisplayPlain(theme::with_alpha(theme::INK_SOFT, alpha)),
        );
        let clicked_blocked =
            full && state.hovered && kit.ui.input(|input| input.pointer.primary_clicked());
        if state.activated {
            self.play_open(kit, PlayModal::AddTeam);
        } else if full && ((state.focused && kit.nav.actions.activate) || clicked_blocked) {
            if clicked_blocked {
                kit.cue(Cue::Denied);
            }
            kit.toast("Six teams max", "Remove a team first");
        }
        if let Some(index) = remove {
            self.play_remove_team(kit, index);
        }
        if let Some(index) = edit {
            kit.cue(Cue::Open);
            self.menu_edit_setup_team(Some(index));
        }
        focused
    }

    fn play_team_row(
        &self,
        kit: &mut Kit,
        r: Rect,
        slot: usize,
        team: &SetupTeam,
        worms: u8,
        focused: bool,
    ) {
        let rem = kit.rem;
        let painter = kit.painter();
        let colour = theme::TEAM_COLOURS[slot % theme::TEAM_COLOURS.len()];
        let radius = 0.8 * rem;
        theme::rounded(
            &painter.with_clip_rect(Rect::from_min_max(
                r.min,
                pos2(r.left() + 0.45 * rem, r.bottom()),
            )),
            r,
            radius,
            Fill::Solid(colour),
        );
        theme::rounded(
            &painter.with_clip_rect(Rect::from_min_max(
                pos2(r.left() + 0.45 * rem, r.top() - 4.0),
                r.max + vec2(4.0, 4.0),
            )),
            r,
            radius,
            Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 128)),
        );
        if focused {
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(r.expand(2.0), radius + 2.0),
                2.0,
                theme::CRIMSON,
            );
        }
        let inner = r.shrink2(vec2(0.7 * rem, 0.4 * rem));
        let inner = Rect::from_min_max(pos2(inner.left() + 0.45 * rem, inner.top()), inner.max);
        let portrait_w = 4.4 * rem;
        let text_w = (inner.width() - portrait_w - 0.7 * rem).max(2.0 * rem);
        let name_size = theme::fit_size(
            painter.ctx(),
            &team.name,
            1.15 * rem,
            text_w,
            TextStyle::DisplayPlain(theme::INK),
        );
        let name_h = name_size * 1.15;
        let block = name_h + 0.2 * rem + 0.7 * rem + 0.15 * rem + 0.95 * rem;
        let mut y = inner.center().y - block / 2.0;
        theme::text(
            &painter,
            pos2(inner.left(), y),
            &team.name,
            name_size,
            TextStyle::DisplayPlain(theme::INK),
        );
        y += name_h + 0.2 * rem;
        for worm in 0..8u8 {
            let pip = Rect::from_min_size(
                pos2(inner.left() + f32::from(worm) * 0.65 * rem, y),
                vec2(0.5 * rem, 0.7 * rem),
            );
            let alpha = if worm < worms { 1.0 } else { 0.2 };
            theme::rounded(
                &painter,
                pip,
                0.22 * rem,
                Fill::Vertical(
                    theme::with_alpha(colour, alpha),
                    theme::with_alpha(theme::brightness(colour, 0.75), alpha),
                ),
            );
        }
        y += 0.85 * rem;
        theme::text(
            &painter,
            pos2(inner.left(), y),
            &if team.cpu == 0 {
                "Human".to_owned()
            } else {
                format!("CPU · {}", team.cpu)
            },
            0.7 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let portrait = Rect::from_min_max(
            pos2(inner.right() - portrait_w, inner.center().y - 1.15 * rem),
            pos2(inner.right(), inner.center().y + 1.15 * rem),
        );
        if team.cpu == 0 {
            kit.image("s272", portrait, 0.0, Color32::WHITE);
        } else {
            kit.image("s270", portrait, -4.0, Color32::WHITE);
        }
    }

    pub(super) fn play_remove_team(&mut self, kit: &mut Kit, index: usize) {
        let roster = self.modern_setup_roster();
        let at = roster.iter().position(|(team, _)| team.index == index);
        match self.modern_toggle_team(index) {
            Ok(()) => {
                kit.cue(Cue::Back);
                let next = at.and_then(|at| {
                    roster
                        .get(at + 1)
                        .or_else(|| at.checked_sub(1).and_then(|before| roster.get(before)))
                });
                kit.nav.set_focus(match next {
                    Some((team, _)) => team_id(team.index),
                    None => Id::new(ADD_TEAM),
                });
            }
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("Can't remove this team", &error);
            }
        }
    }
}
