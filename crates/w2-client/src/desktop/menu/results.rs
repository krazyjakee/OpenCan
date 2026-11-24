//! After a battle: the Results report, a mission's result and the network
//! between-rounds lobby, in the modern layout.
//!
//! Presentation only. Rematch, seed and Back go through the original
//! report's guarded request state (`match_ui::results`) and the hotseat's own
//! dispatch; missions through the mission owner (`missions/menu_bridge.rs`);
//! the between-rounds lobby through the multiplayer actions the Online screen
//! uses. With the modern menu off, the original pages draw as before.

use super::*;
use crate::desktop::hotseat::{HotseatHud, HotseatOutcome, HotseatResult, HudTeam};
use crate::desktop::match_ui::{self, ResultsCommand, ResultsOwner, ResultsView};
use crate::desktop::multiplayer::modern::MpPhase;
use theme::{Fill, TextStyle};
use w2_app::RematchSeed;
use w2_app::round_series::{RoundSeries, SeriesTeamProgress};
use widgets::ButtonStyle;

mod between_rounds;
mod mission;
mod report;
mod round_view;
#[cfg(test)]
mod tests;

/// Which page the Results screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// A local (or network) battle's Results report.
    Round(ResultsOwner),
    /// A mission's result.
    Mission,
    /// The network lobby between rounds.
    Rounds,
}

#[derive(Default)]
pub(in crate::desktop) struct ResultsState {
    /// The page drawn last; a new one starts with its first action focused.
    page: Option<Page>,
    /// The Full report, while it is open over a round's Results.
    report: report::FullReport,
    /// The between-rounds Leave confirmation: when it opened.
    leave: Option<f64>,
}

/// The page for the shell's view, given what the owners report.
fn page_for(
    view: View,
    round: Option<ResultsOwner>,
    mission: bool,
    between_rounds: bool,
) -> Option<Page> {
    match view {
        View::Results if mission => Some(Page::Mission),
        View::Results => round.map(Page::Round),
        View::Multiplayer if between_rounds => Some(Page::Rounds),
        _ => None,
    }
}

/// One team's line in the Results report.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Standing {
    name: String,
    health: i32,
    /// Round victories, when the series keeps them.
    wins: Option<i32>,
    winner: bool,
}

fn standings(
    teams: &[HudTeam],
    outcome: HotseatOutcome,
    progress: Option<&[SeriesTeamProgress]>,
) -> Vec<Standing> {
    teams
        .iter()
        .map(|team| Standing {
            name: team.name.clone(),
            health: team.health,
            wins: progress
                .and_then(|rows| rows.iter().find(|row| row.team == team.id))
                .map(|row| row.wins),
            winner: outcome == HotseatOutcome::Winner(team.id),
        })
        .collect()
}

fn headline(teams: &[HudTeam], outcome: HotseatOutcome) -> String {
    match outcome {
        HotseatOutcome::Winner(id) => teams.iter().find(|team| team.id == id).map_or_else(
            || "Victory!".to_owned(),
            |team| format!("{} wins!", team.name),
        ),
        HotseatOutcome::Draw => "It's a draw".to_owned(),
    }
}

fn series_line(series: &RoundSeries, teams: &[HudTeam]) -> Option<String> {
    let scoring = series.scoring();
    if let Some(winner) = scoring.winner() {
        let name = teams
            .iter()
            .find(|team| team.id == winner)
            .map_or("A team", |team| team.name.as_str());
        return Some(format!("{name} wins the series"));
    }
    scoring.normal_target().map(|target| match target.get() {
        1 => "First to 1 win takes the series".to_owned(),
        n => format!("First to {n} wins takes the series"),
    })
}

/// Enter pressed while a text field has the keyboard.
fn typed_enter(kit: &Kit) -> bool {
    kit.nav.typing()
        && kit.ui.input(|input| {
            input.raw.events.iter().any(|event| {
                matches!(
                    event,
                    ui::Event::Key {
                        key: ui::Key::Enter,
                        pressed: true,
                        ..
                    }
                )
            })
        })
}

/// A disabled control was activated: say why.
fn refused(kit: &mut Kit, state: &focus::ItemState, title: &str, reason: Option<&str>) {
    let clicked = state.click_at.is_some();
    if !state.enabled && state.focused && (kit.nav.actions.activate || clicked) {
        if clicked {
            kit.cue(Cue::Denied);
        }
        kit.toast(title, reason.unwrap_or(""));
    }
}

/// Height of wrapped body text.
fn text_height(painter: &ui::Painter, text: &str, size: f32, width: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    painter
        .layout(text.to_owned(), theme::body(size), theme::INK, width)
        .size()
        .y
}

/// A title on one line, shrunk to fit.
fn title_line(painter: &ui::Painter, rect: Rect, align: f32, text: &str, size: f32) {
    let size = theme::fit_size(painter.ctx(), text, size, rect.width(), TextStyle::Title);
    theme::text_in(
        painter,
        rect,
        vec2(align, 0.5),
        text,
        size,
        TextStyle::Title,
    );
}

impl DesktopShell {
    fn results_page(&self) -> Option<Page> {
        // Action replay playback belongs to the original Results details.
        if self
            .action_replay_status()
            .is_some_and(|status| status.viewing)
        {
            return None;
        }
        let round =
            self.results_round()
                .zip(self.shell.app().session())
                .map(|((_, result), session)| ResultsOwner {
                    session: session.id(),
                    report: result.report,
                });
        page_for(
            self.shell.view(),
            round,
            self.mission_active(),
            self.mp_between_rounds()
                && matches!(self.mp_phase(), MpPhase::Lobby | MpPhase::Starting),
        )
    }

    /// Whether the modern menu draws Results or the between-rounds lobby.
    pub(super) fn menu_results_owns(&self) -> bool {
        self.results_page().is_some()
    }

    pub(super) fn menu_results(&mut self, kit: &mut Kit, area: Rect) {
        let Some(page) = self.results_page() else {
            return;
        };
        if self.menu.results.page != Some(page) {
            self.menu.results.page = Some(page);
            self.menu.results.leave = None;
            kit.nav.reset();
        }
        // A network rematch can repeat report numbers; Full report applies to
        // one report, and every network round passes between rounds.
        if !matches!(page, Page::Round(_)) {
            self.menu.results.report.close();
        }
        match page {
            Page::Round(owner) => self.results_round_page(kit, area, owner),
            Page::Mission => self.results_mission_page(kit, area),
            Page::Rounds => self.results_between_rounds(kit, area),
        }
    }

    fn results_round_page(&mut self, kit: &mut Kit, area: Rect, owner: ResultsOwner) {
        let Some((hud, result)) = self
            .results_round()
            .map(|(hud, result)| (hud.clone(), result.clone()))
        else {
            return;
        };
        // A new terminal: focus its first action, renewing a finished state
        // as the original report does.
        let fresh = self.take_results_focus();
        if fresh {
            kit.nav.reset();
        }
        let network = self.multiplayer.in_match();
        let series = self.shell.app().round_series();
        let completed_seed = self
            .shell
            .app()
            .session()
            .map_or(0, |session| session.seed().value);
        let view = ResultsView {
            owner,
            continuation: None,
            hud: &hud,
            result: &result,
            series,
            completed_seed,
            factory_available: self.hotseat.factory.is_some() && !network,
            resource_busy: self.worker.busy() || self.hotseat.preparation.is_some(),
            message: &self.hotseat.message,
            restore_focus: fresh,
            captions: None,
        };
        let ctx = kit.ui.ctx().clone();
        let progress = match_ui::results_progress(&ctx, &view);
        // A network round belongs to the lobby's Victories Required series
        // (#33): its wins span rematches, so the round's own one-round series
        // supplies only the frozen target.
        let network_series = if network {
            self.mp_results_series()
        } else {
            None
        };
        let rows = standings(
            &hud.teams,
            result.outcome,
            match &network_series {
                Some((_, progress)) => Some(progress.as_slice()),
                None if network => None,
                None => series.and_then(RoundSeries::progress),
            },
        );
        let series_text = match &network_series {
            Some((summary, _)) => Some(crate::desktop::multiplayer::series_text(summary)),
            None if network => None,
            None => series.and_then(|series| series_line(series, &hud.teams)),
        };
        let round = match &network_series {
            Some((summary, _)) => usize::from(summary.rounds),
            None => series.map_or(0, |series| series.rounds().len()),
        };
        let message = self.hotseat.message.clone();
        if self.menu.results.report.showing(owner) {
            self.results_full_report(kit, area, &hud, &result, series_text);
            return;
        }

        let rem = kit.rem;
        let gap = area.width() * 0.025;
        let side = (area.width() * 0.36)
            .clamp(18.0 * rem, 26.0 * rem)
            .min(area.width() * 0.5);
        let report = Rect::from_min_max(area.min, pos2(area.right() - side - gap, area.bottom()));
        let column = Rect::from_min_max(pos2(report.right() + gap, area.top()), area.max);
        let kicker = if round > 0 {
            format!("Round {round}")
        } else {
            "Battle over".to_owned()
        };
        round_view::round_report(
            kit,
            report,
            &kicker,
            &headline(&hud.teams, result.outcome),
            &result.summary,
            &rows,
            series_text.as_deref(),
        );

        let can = progress.blocked.is_none() && !progress.busy && !network;
        let status = progress
            .failure
            .clone()
            .map(|failure| (failure, theme::CRIMSON_DEEP))
            .or_else(|| {
                progress
                    .blocked
                    .filter(|_| !network)
                    .map(|reason| (reason.to_owned(), theme::INK_SOFT))
            })
            .or_else(|| (!message.is_empty()).then(|| (message.clone(), theme::INK_SOFT)))
            .or_else(|| {
                network.then(|| {
                    (
                        "The host starts the next round from the lobby.".to_owned(),
                        theme::INK_SOFT,
                    )
                })
            });
        let painter = kit.painter();
        let pad = vec2(1.4 * rem, 1.3 * rem);
        let inner_width = column.width() - 2.0 * pad.x;
        let row_gap = 0.6 * rem;
        let status_height = status.as_ref().map_or(0.0, |(text, _)| {
            text_height(&painter, text, 0.8 * rem, inner_width) + row_gap
        });
        let continue_height = if network {
            0.0
        } else {
            3.4 * rem + 2.8 * rem + 1.1 * rem + 2.8 * rem + 1.3 * rem + 5.0 * row_gap
        };
        let height = 2.0 * pad.y
            + 1.1 * rem
            + row_gap
            + continue_height
            + 2.0 * (2.6 * rem + row_gap)
            + status_height;
        let panel = Rect::from_min_size(
            column.min,
            vec2(column.width(), height.min(column.height())),
        );
        kit.paper(panel, 1.2 * rem, 53);
        let inner = panel.shrink2(pad);
        let mut y = inner.top();
        kit.kicker(pos2(inner.left(), y), "What next?", theme::CRIMSON_DEEP);
        y += 1.1 * rem + row_gap;

        let next_id = Id::new("menu-results-next");
        let back_id = Id::new("menu-results-back");
        kit.nav.prefer(if can { next_id } else { back_id });
        let mut command = None;
        if !network {
            let next = kit.button(
                next_id,
                Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 3.4 * rem)),
                "Next round",
                ButtonStyle::Wide,
                can,
            );
            refused(kit, &next, "Can't continue", progress.blocked);
            if next.activated {
                command = Some(ResultsCommand::ContinueOriginal);
            }
            y += 3.4 * rem + row_gap;
            let same = kit.button(
                Id::new("menu-results-same"),
                Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 2.8 * rem)),
                "Rematch, same seed",
                ButtonStyle::Primary,
                can,
            );
            refused(kit, &same, "Can't continue", progress.blocked);
            if same.activated {
                command = Some(ResultsCommand::Continue(RematchSeed::ReuseResolved));
            }
            y += 2.8 * rem + row_gap;
            kit.kicker(
                pos2(inner.left(), y),
                "Rematch with a seed",
                theme::INK_SOFT,
            );
            y += 1.1 * rem + row_gap;
            let use_width = 6.0 * rem;
            let field = Rect::from_min_size(
                pos2(inner.left(), y),
                vec2(inner_width - use_width - 0.5 * rem, 2.8 * rem),
            );
            // Enter in the seed field uses it (the menu turns it into a move first).
            let entered = typed_enter(kit);
            kit.text_field(
                Id::new("menu-results-seed"),
                field,
                self.results_seed(),
                "Seed",
                10,
                false,
            );
            let use_seed = kit.button(
                Id::new("menu-results-use-seed"),
                Rect::from_min_size(
                    pos2(field.right() + 0.5 * rem, y),
                    vec2(use_width, 2.8 * rem),
                ),
                "Use seed",
                ButtonStyle::Small,
                can,
            );
            refused(kit, &use_seed, "Can't continue", progress.blocked);
            if use_seed.activated || (entered && can) {
                match match_ui::rematch_seed(self.results_seed()) {
                    Ok(seed) => {
                        command = Some(ResultsCommand::Continue(RematchSeed::Explicit(seed)))
                    }
                    Err(error) => {
                        kit.cue(Cue::Denied);
                        kit.toast("Seed not accepted", error);
                    }
                }
            }
            y += 2.8 * rem + 0.3 * rem;
            theme::text(
                &painter,
                pos2(inner.left(), y),
                &format!("This battle's seed: {completed_seed}"),
                0.75 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
            y += 1.0 * rem + row_gap;
        }
        let full = kit.button(
            Id::new("menu-results-report"),
            Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 2.6 * rem)),
            "Full report",
            ButtonStyle::Ghost,
            !progress.busy,
        );
        y += 2.6 * rem + row_gap;
        let back = kit.button(
            back_id,
            Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 2.6 * rem)),
            if network {
                "Back to lobby"
            } else {
                "Back to setup"
            },
            ButtonStyle::Ghost,
            !progress.busy,
        );
        y += 2.6 * rem + row_gap;
        if let Some((text, colour)) = &status {
            theme::paragraph(
                &painter.with_clip_rect(panel),
                pos2(inner.left(), y),
                inner_width,
                text,
                0.8 * rem,
                *colour,
            );
        }
        if full.activated {
            kit.cue(Cue::Open);
            self.menu.results.report.open(owner, kit.anim.time);
            kit.nav.reset();
        }
        if back.activated {
            command = Some(ResultsCommand::BackToSetup);
        }
        if kit.nav.actions.back && self.menu.dialog.is_none() {
            kit.nav.actions.back = false;
            command = Some(ResultsCommand::BackToSetup);
        }
        self.menu.prompts = Some(vec![
            (Action::Confirm, "Select"),
            (
                Action::Back,
                if network {
                    "Back to lobby"
                } else {
                    "Back to setup"
                },
            ),
        ]);
        if let Some(command) = command
            && let Some(request) = match_ui::request_results(&ctx, owner, command)
        {
            kit.cue(if command == ResultsCommand::BackToSetup {
                Cue::Back
            } else {
                Cue::Start
            });
            self.dispatch_results_request(&ctx, request);
        }
    }
}
