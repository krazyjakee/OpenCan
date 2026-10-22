//! After a battle: the Results report, a mission's result and the network
//! between-rounds lobby, in the modern layout.
//!
//! Presentation only. Rematch, seed and Back go through the original
//! report's guarded request state (`match_ui::results`) and the hotseat's own
//! dispatch; missions through the mission owner (`missions/menu_bridge.rs`);
//! the between-rounds lobby through the multiplayer actions the Online screen
//! uses. With the modern menu off, the original pages draw as before.

use super::*;
use crate::desktop::hotseat::{HotseatOutcome, HudTeam};
use crate::desktop::match_ui::{self, ResultsCommand, ResultsOwner, ResultsView};
use crate::desktop::missions::MissionResult;
use crate::desktop::multiplayer::modern::{MpField, MpLobby, MpPhase};
use crate::missions::{MissionId, MissionTrack};
use chrome::scoped;
use theme::{Fill, TextStyle};
use w2_app::RematchSeed;
use w2_app::round_series::{RoundSeries, SeriesTeamProgress};
use widgets::ButtonStyle;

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
    /// The report whose original page the player asked for (Full report).
    classic: Option<ResultsOwner>,
    /// The between-rounds Leave confirmation: when it opened.
    leave: Option<f64>,
}

/// The page for the shell's view, given what the owners report. The original
/// pages keep a report the player opened in full.
fn page_for(
    view: View,
    round: Option<ResultsOwner>,
    mission: bool,
    classic: Option<ResultsOwner>,
    between_rounds: bool,
) -> Option<Page> {
    match view {
        View::Results if mission => Some(Page::Mission),
        View::Results => round
            .filter(|owner| classic != Some(*owner))
            .map(Page::Round),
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
            self.menu.results.classic,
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
            self.menu.results.classic = None;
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
        round_report(
            kit,
            report,
            &kicker,
            &headline(&hud.teams, result.outcome),
            &result.summary,
            &rows,
            series_text.as_deref(),
        );

        // Actions: continue the series, rematch, or go back.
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
            // Statistics, replays and history stay on the original page.
            kit.cue(Cue::Confirm);
            self.menu.results.classic = Some(owner);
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

    fn results_mission_page(&mut self, kit: &mut Kit, area: Rect) {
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
        let (heading, body, code) = match &result {
            None => (
                "Mission over",
                "Waiting for the mission's result…".to_owned(),
                None,
            ),
            Some(MissionResult { won: false, .. }) => (
                "Mission failed",
                "Progress is unchanged. Try the mission again from Missions.".to_owned(),
                None,
            ),
            Some(MissionResult {
                next: Some(_),
                password,
                ..
            }) => (
                "Mission complete!",
                if password.is_some() {
                    "The password for the next mission is".to_owned()
                } else {
                    "Import original frontend resources to reveal the next password.".to_owned()
                },
                password.clone(),
            ),
            Some(MissionResult { final_code, .. }) => (
                "Final mission complete!",
                final_code.clone().unwrap_or_else(|| {
                    "Import original frontend resources to reveal the final code.".to_owned()
                }),
                None,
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
            + code.as_ref().map_or(0.0, |_| 3.6 * rem + gap)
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
        if let Some(code) = &code {
            let boxed = Rect::from_center_size(
                pos2(inner.center().x, y + 1.8 * rem),
                vec2(inner_width.min(20.0 * rem), 3.6 * rem),
            );
            theme::rounded(&painter, boxed, 0.6 * rem, Fill::Solid(theme::WHITE));
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(boxed, 0.6 * rem),
                2.0,
                theme::INPUT_BORDER,
            );
            let size = theme::fit_size(
                painter.ctx(),
                code,
                2.0 * rem,
                boxed.width() - rem,
                TextStyle::DisplayPlain(theme::CRIMSON),
            );
            theme::text_in(
                &painter,
                boxed,
                vec2(0.5, 0.5),
                code,
                size,
                TextStyle::DisplayPlain(theme::CRIMSON),
            );
            kit.describe(
                Id::new("menu-results-password"),
                boxed,
                ui::WidgetType::Label,
                &format!("Next mission password: {code}"),
                true,
            );
            y += 3.6 * rem + gap;
        }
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

    fn results_between_rounds(&mut self, kit: &mut Kit, area: Rect) {
        let Some(lobby) = self.mp_lobby() else {
            return;
        };
        let mut wins = self.mp_round_wins(lobby.setup.as_ref());
        // Most victories first, as the original list sorts by its header.
        wins.sort_by(|(a, a_wins), (b, b_wins)| b_wins.cmp(a_wins).then_with(|| a.cmp(b)));
        let rem = kit.rem;
        let gap = 0.9 * rem;
        let footer_height = 4.6 * rem;
        let body = Rect::from_min_max(
            area.min,
            pos2(area.right(), area.bottom() - footer_height - gap),
        );
        let split = body.left() + (body.width() - gap) * 0.42;
        let scores = Rect::from_min_max(body.min, pos2(split, body.bottom()));
        let chat = Rect::from_min_max(pos2(split + gap, body.top()), body.max);
        let footer = Rect::from_min_max(pos2(area.left(), body.bottom() + gap), area.max);
        let modal = self.menu.results.leave;

        let mut acts = Vec::new();
        let screen = kit.ui.ctx().content_rect();
        // The page's items sit below the Leave confirmation while it is open.
        let series = self.mp_series();
        round_scores(kit, scores, &wins, series.as_ref());
        self.between_rounds_chat(kit, chat, &lobby, &mut acts);
        self.between_rounds_footer(kit, footer, &lobby, &mut acts);
        if let Some(opened) = modal {
            scoped(kit, |kit| leave_modal(kit, screen, opened, &mut acts));
        }
        if kit.nav.actions.back && self.menu.dialog.is_none() {
            kit.nav.actions.back = false;
            if modal.is_some() {
                acts.push(Act::Stay);
            } else if lobby.starting {
                // Back cancels the start, as in the lobby.
                acts.push(Act::Leave);
            } else {
                acts.push(Act::AskLeave);
            }
        }
        self.menu.prompts = Some(if modal.is_some() {
            vec![(Action::Confirm, "Select"), (Action::Back, "Stay")]
        } else {
            vec![(Action::Confirm, "Select"), (Action::Back, "Leave")]
        });
        for act in acts {
            match act {
                Act::Ready(ready) => self.mp_set_ready(ready),
                Act::Say => self.mp_say(),
                Act::Go => {
                    kit.cue(Cue::Start);
                    self.mp_go();
                }
                Act::Apply => self.mp_apply(),
                Act::SaveReplay => self.mp_save_replay(),
                Act::AskLeave => {
                    kit.cue(Cue::Open);
                    self.menu.results.leave = Some(kit.anim.time);
                }
                Act::Stay => {
                    kit.cue(Cue::Back);
                    self.menu.results.leave = None;
                }
                Act::Leave => {
                    kit.cue(Cue::Back);
                    self.menu.results.leave = None;
                    self.mp_leave();
                }
            }
        }
    }

    fn between_rounds_chat(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        let content = kit.panel(rect, Some("Chat"), 67);
        let row = 2.6 * rem;
        let entry = Rect::from_min_max(pos2(content.left(), content.bottom() - row), content.max);
        let log = Rect::from_min_max(content.min, pos2(content.right(), entry.top() - 0.5 * rem));
        let painter = kit.painter();
        theme::rounded(
            &painter,
            log,
            0.3 * rem,
            Fill::Solid(Color32::from_rgba_unmultiplied(255, 250, 240, 110)),
        );
        let inner = log.shrink2(vec2(0.5 * rem, 0.35 * rem));
        if lobby.chat.is_empty() {
            theme::text_in(
                &painter,
                inner,
                vec2(0.5, 0.5),
                "Good game! Say something to the other players.",
                0.8 * rem,
                TextStyle::Plain(theme::with_alpha(theme::INK_SOFT, 0.7)),
            );
        } else {
            // Newest at the bottom; older lines scroll off the top.
            let clipped = painter.with_clip_rect(inner);
            let mut y = inner.bottom();
            for line in lobby.chat.iter().rev() {
                let ink = if line.own {
                    theme::INK_SOFT
                } else {
                    theme::INK
                };
                let galley = clipped.layout(
                    line.lobby.clone(),
                    theme::body(0.8 * rem),
                    ink,
                    inner.width(),
                );
                y -= galley.size().y + 0.15 * rem;
                clipped.galley(pos2(inner.left(), y), galley, ink);
                if y < inner.top() {
                    break;
                }
            }
        }
        let send_width = 5.0 * rem;
        let field = Rect::from_min_max(
            entry.min,
            pos2(entry.right() - send_width - 0.4 * rem, entry.bottom()),
        );
        let entered = typed_enter(kit);
        kit.text_field(
            Id::new("menu-rounds-chat"),
            field,
            self.mp_field(MpField::LobbyChat),
            "Message the game…",
            99,
            false,
        );
        let send = kit.button(
            Id::new("menu-rounds-send"),
            Rect::from_min_max(pos2(field.right() + 0.4 * rem, entry.top()), entry.max),
            "Send",
            ButtonStyle::Small,
            !lobby.starting,
        );
        if send.activated || (entered && !lobby.starting) {
            acts.push(Act::Say);
        }
    }

    fn between_rounds_footer(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        lobby: &MpLobby,
        acts: &mut Vec<Act>,
    ) {
        let rem = kit.rem;
        kit.paper(rect, 1.0 * rem, 71);
        let row = rect.shrink2(vec2(1.2 * rem, 0.0));
        let height = 2.6 * rem;
        let mut right = row.right();
        let mut slot = |width: f32| {
            let r = Rect::from_min_size(
                pos2(right - width, row.center().y - height / 2.0),
                vec2(width, height),
            );
            right = r.left() - 0.5 * rem;
            r
        };
        let enabled = !lobby.starting;
        if kit
            .button(
                Id::new("menu-rounds-leave"),
                slot(5.4 * rem),
                "Leave",
                ButtonStyle::Ghost,
                true,
            )
            .activated
        {
            acts.push(if lobby.starting {
                Act::Leave
            } else {
                Act::AskLeave
            });
        }
        let go_id = Id::new("menu-rounds-go");
        let ready_id = Id::new("menu-rounds-ready");
        if lobby.host {
            let go = kit.button(
                go_id,
                slot(5.0 * rem),
                "Go!",
                ButtonStyle::Primary,
                enabled && lobby.blocker.is_none() && !lobby.pending,
            );
            if lobby.pending {
                refused(
                    kit,
                    &go,
                    "Apply your changes first",
                    Some("Everyone confirms them again"),
                );
            } else {
                refused(kit, &go, "Not ready to start", lobby.blocker.as_deref());
            }
            if go.activated {
                acts.push(Act::Go);
            }
            if lobby.pending
                && kit
                    .button(
                        Id::new("menu-rounds-apply"),
                        slot(5.4 * rem),
                        "Apply",
                        ButtonStyle::Primary,
                        enabled,
                    )
                    .activated
            {
                acts.push(Act::Apply);
            }
        }
        if lobby.replay
            && kit
                .button(
                    Id::new("menu-rounds-replay"),
                    slot(7.4 * rem),
                    "Save replay",
                    ButtonStyle::Ghost,
                    true,
                )
                .activated
        {
            acts.push(Act::SaveReplay);
        }
        let mut ready = lobby.ready;
        if kit.toggle(
            ready_id,
            slot(9.0 * rem),
            "Ready",
            &mut ready,
            enabled && lobby.can_ready,
        ) {
            acts.push(Act::Ready(ready));
        }
        kit.nav.prefer(if lobby.host { go_id } else { ready_id });
        // Status on the left: the latest message, else why the round can't
        // start yet, else whose move it is.
        let status = Rect::from_min_max(row.min, pos2(right, row.bottom()));
        let message = self.mp_message().to_owned();
        let text = if lobby.starting {
            "Starting the next round…".to_owned()
        } else if !message.is_empty() {
            message
        } else if let Some(note) = &lobby.note {
            note.clone()
        } else if lobby.host {
            "Press Go! for the next round.".to_owned()
        } else {
            "Waiting for the host to start the next round.".to_owned()
        };
        let painter = kit.painter().with_clip_rect(status);
        let galley = painter.layout(text, theme::body(0.8 * rem), theme::INK, status.width());
        let top = (status.center().y - galley.size().y / 2.0).max(status.top());
        painter.galley(pos2(status.left(), top), galley, theme::INK);
    }
}

/// What the between-rounds page asked for this frame.
enum Act {
    Ready(bool),
    Say,
    Go,
    Apply,
    SaveReplay,
    AskLeave,
    Stay,
    Leave,
}

/// The battle's report: outcome, summary and each team's standing.
fn round_report(
    kit: &mut Kit,
    rect: Rect,
    kicker: &str,
    heading: &str,
    summary: &str,
    rows: &[Standing],
    series: Option<&str>,
) {
    let rem = kit.rem;
    let painter = kit.painter();
    let pad = vec2(1.6 * rem, 1.4 * rem);
    let inner_width = rect.width() - 2.0 * pad.x;
    let gap = 0.6 * rem;
    let row_height = 2.4 * rem;
    let summary_height = text_height(&painter, summary, 0.9 * rem, inner_width);
    let height = 2.0 * pad.y
        + 1.1 * rem
        + gap
        + 3.0 * rem
        + gap
        + summary_height
        + gap
        + 1.2 * rem
        + row_height * rows.len() as f32
        + series.map_or(0.0, |_| gap + 1.6 * rem);
    let panel = Rect::from_min_size(rect.min, vec2(rect.width(), height.min(rect.height())));
    kit.paper(panel, 1.2 * rem, 47);
    let inner = panel.shrink2(pad);
    let painter = painter.with_clip_rect(panel);
    let mut y = inner.top();
    kit.kicker(pos2(inner.left(), y), kicker, theme::CRIMSON_DEEP);
    y += 1.1 * rem + gap;
    let heading_rect = Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 3.0 * rem));
    title_line(&painter, heading_rect, 0.0, heading, 2.6 * rem);
    kit.describe(
        Id::new("menu-results-outcome"),
        heading_rect,
        ui::WidgetType::Label,
        heading,
        true,
    );
    y += 3.0 * rem + gap;
    if !summary.is_empty() {
        theme::paragraph(
            &painter,
            pos2(inner.left(), y),
            inner_width,
            summary,
            0.9 * rem,
            theme::INK_SOFT,
        );
    }
    y += summary_height + gap;

    // Team | Health | Wins.
    let has_wins = rows.iter().any(|row| row.wins.is_some());
    let wins_right = inner.right();
    let health_right = if has_wins {
        inner.right() - 5.5 * rem
    } else {
        inner.right()
    };
    let name_left = inner.left() + 1.4 * rem;
    // Right-aligned column captions, measured as `kicker` spaces them.
    let header = |text: &str, right: f32| {
        let spaced: String = text
            .to_uppercase()
            .chars()
            .flat_map(|c| [c, '\u{200a}'])
            .collect();
        let size = theme::measure(
            painter.ctx(),
            &spaced,
            0.72 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        pos2(right - size.x - 0.4 * rem, y)
    };
    kit.kicker(pos2(name_left, y), "Team", theme::INK_SOFT);
    kit.kicker(header("Health", health_right), "Health", theme::INK_SOFT);
    if has_wins {
        kit.kicker(header("Wins", wins_right), "Wins", theme::INK_SOFT);
    }
    y += 1.2 * rem;
    for (index, row) in rows.iter().enumerate() {
        let bounds = Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, row_height));
        if row.winner {
            theme::rounded(
                &painter,
                bounds.shrink2(vec2(0.0, 0.15 * rem)),
                0.5 * rem,
                Fill::Solid(theme::with_alpha(theme::GOLD, 0.45)),
            );
        } else if index % 2 == 1 {
            theme::rounded(
                &painter,
                bounds.shrink2(vec2(0.0, 0.15 * rem)),
                0.5 * rem,
                Fill::Solid(theme::with_alpha(theme::PAPER_DEEP, 0.35)),
            );
        }
        let chip = Rect::from_center_size(
            pos2(inner.left() + 0.6 * rem, bounds.center().y),
            vec2(0.5 * rem, 1.4 * rem),
        );
        theme::rounded(
            &painter,
            chip,
            0.25 * rem,
            Fill::Solid(theme::TEAM_COLOURS[index % theme::TEAM_COLOURS.len()]),
        );
        let name = if row.winner {
            format!("{}  ★", row.name)
        } else {
            row.name.clone()
        };
        theme::text_in(
            &painter.with_clip_rect(Rect::from_min_max(
                pos2(name_left, bounds.top()),
                pos2(health_right - 4.5 * rem, bounds.bottom()),
            )),
            Rect::from_min_max(pos2(name_left, bounds.top()), bounds.max),
            vec2(0.0, 0.5),
            &name,
            1.05 * rem,
            TextStyle::DisplayPlain(theme::INK),
        );
        let cell = |right: f32| {
            Rect::from_min_max(
                pos2(right - 4.5 * rem, bounds.top()),
                pos2(right - 0.4 * rem, bounds.bottom()),
            )
        };
        theme::text_in(
            &painter,
            cell(health_right),
            vec2(1.0, 0.5),
            &row.health.to_string(),
            1.0 * rem,
            TextStyle::Plain(theme::INK),
        );
        if has_wins {
            theme::text_in(
                &painter,
                cell(wins_right),
                vec2(1.0, 0.5),
                &row.wins
                    .map_or_else(|| "—".to_owned(), |wins| wins.to_string()),
                1.15 * rem,
                TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
            );
        }
        let mut label = format!("{}, health {}", row.name, row.health);
        if let Some(wins) = row.wins {
            label.push_str(&format!(", {wins} round wins"));
        }
        if row.winner {
            label.push_str(", winner");
        }
        kit.describe(
            Id::new(("menu-results-team", index)),
            bounds,
            ui::WidgetType::Label,
            &label,
            true,
        );
        y += row_height;
    }
    if let Some(series) = series {
        y += gap;
        theme::text_in(
            &painter,
            Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 1.6 * rem)),
            vec2(0.0, 0.5),
            series,
            1.0 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );
    }
}

/// Round victories in a network series, most first, under the series line
/// (#33): its target and rounds played, or the decided winner.
fn round_scores(
    kit: &mut Kit,
    rect: Rect,
    wins: &[(String, Option<u8>)],
    series: Option<&crate::desktop::multiplayer::MpSeries>,
) {
    let rem = kit.rem;
    let mut content = kit.panel(rect, Some("Round victories"), 59);
    let painter = kit.painter().with_clip_rect(content);
    let row_height = 2.4 * rem;
    if let Some(series) = series {
        let decided = series.winner.is_some();
        let mut line = crate::desktop::multiplayer::series_text(series);
        if decided {
            line.push_str(". The next round starts a new series.");
        } else if series.rounds > 0 {
            line.push_str(&format!(
                " · {} {} played",
                series.rounds,
                if series.rounds == 1 {
                    "round"
                } else {
                    "rounds"
                }
            ));
        }
        let bounds = Rect::from_min_size(content.min, vec2(content.width(), 2.0 * rem));
        theme::text_in(
            &painter,
            bounds.shrink2(vec2(0.6 * rem, 0.0)),
            vec2(0.0, 0.5),
            &line,
            if decided { 1.05 * rem } else { 0.85 * rem },
            if decided {
                TextStyle::DisplayPlain(theme::CRIMSON_DEEP)
            } else {
                TextStyle::Plain(theme::INK_SOFT)
            },
        );
        kit.describe(
            Id::new("menu-rounds-series"),
            bounds,
            ui::WidgetType::Label,
            &line,
            true,
        );
        content.min.y += 2.2 * rem;
    }
    if wins.is_empty() {
        theme::text_in(
            &painter,
            content,
            vec2(0.5, 0.2),
            "The teams appear once the host's Setup arrives.",
            0.85 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        return;
    }
    let best = wins.iter().filter_map(|(_, wins)| *wins).max().unwrap_or(0);
    let mut y = content.top();
    for (index, (name, count)) in wins.iter().enumerate() {
        let bounds =
            Rect::from_min_size(pos2(content.left(), y), vec2(content.width(), row_height));
        if best > 0 && *count == Some(best) {
            theme::rounded(
                &painter,
                bounds.shrink2(vec2(0.0, 0.15 * rem)),
                0.5 * rem,
                Fill::Solid(theme::with_alpha(theme::GOLD, 0.45)),
            );
        }
        theme::text_in(
            &painter,
            bounds.shrink2(vec2(0.6 * rem, 0.0)),
            vec2(0.0, 0.5),
            name,
            1.05 * rem,
            TextStyle::DisplayPlain(theme::INK),
        );
        let value = count.map_or_else(|| "—".to_owned(), |count| count.to_string());
        theme::text_in(
            &painter,
            bounds.shrink2(vec2(0.6 * rem, 0.0)),
            vec2(1.0, 0.5),
            &value,
            1.15 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );
        kit.describe(
            Id::new(("menu-rounds-team", index)),
            bounds,
            ui::WidgetType::Label,
            &format!("{name}: {value} round wins"),
            true,
        );
        y += row_height;
        if y > content.bottom() {
            break;
        }
    }
}

fn leave_modal(kit: &mut Kit, screen: Rect, opened: f64, acts: &mut Vec<Act>) {
    let rem = kit.rem;
    let inner = kit.modal_box(
        screen,
        vec2(30.0 * rem, 12.0 * rem),
        "Leave the game?",
        None,
        opened,
    );
    let painter = kit.painter();
    theme::text_in(
        &painter,
        Rect::from_min_size(inner.min, vec2(inner.width(), 1.6 * rem)),
        vec2(0.5, 0.5),
        "You return to the Online menu; the others play on.",
        0.95 * rem,
        TextStyle::Plain(theme::INK_SOFT),
    );
    let width = (inner.width() - 0.8 * rem) / 2.0;
    let top = inner.bottom() - 3.0 * rem;
    let stay_id = Id::new("menu-rounds-stay");
    kit.nav.prefer(stay_id);
    if kit
        .button(
            stay_id,
            Rect::from_min_size(pos2(inner.left(), top), vec2(width, 3.0 * rem)),
            "Stay",
            ButtonStyle::Ghost,
            true,
        )
        .activated
    {
        acts.push(Act::Stay);
    }
    if kit
        .button(
            Id::new("menu-rounds-confirm-leave"),
            Rect::from_min_size(pos2(inner.right() - width, top), vec2(width, 3.0 * rem)),
            "Leave",
            ButtonStyle::Danger,
            true,
        )
        .activated
    {
        acts.push(Act::Leave);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use w2_app::{ReportId, SessionId, TeamId};

    fn owner(report: u64) -> ResultsOwner {
        ResultsOwner {
            session: SessionId(1),
            report: ReportId(report),
        }
    }

    #[test]
    fn modern_pages_cover_results_missions_and_between_rounds_only() {
        let round = Some(owner(7));
        assert_eq!(
            page_for(View::Results, round, false, None, false),
            Some(Page::Round(owner(7)))
        );
        // A mission's result replaces the ordinary report.
        assert_eq!(
            page_for(View::Results, round, true, None, false),
            Some(Page::Mission)
        );
        // Full report keeps the original page for that report only.
        assert_eq!(page_for(View::Results, round, false, round, false), None);
        assert_eq!(
            page_for(View::Results, Some(owner(8)), false, round, false),
            Some(Page::Round(owner(8)))
        );
        // A faulted round has no report to show.
        assert_eq!(page_for(View::Results, None, false, None, false), None);
        assert_eq!(
            page_for(View::Multiplayer, None, false, None, true),
            Some(Page::Rounds)
        );
        assert_eq!(page_for(View::Multiplayer, None, false, None, false), None);
        assert_eq!(page_for(View::Match, round, true, None, true), None);
    }

    #[test]
    fn standings_follow_the_engine_outcome_and_series_wins() {
        let teams = [
            HudTeam {
                id: TeamId(1),
                name: "Reds".into(),
                health: 0,
            },
            HudTeam {
                id: TeamId(2),
                name: "Blues".into(),
                health: 120,
            },
        ];
        let progress = [SeriesTeamProgress {
            team: TeamId(1),
            wins: 1,
        }];
        // The report names the engine's winner, never the healthiest team.
        let rows = standings(
            &teams,
            HotseatOutcome::Winner(TeamId(1)),
            Some(&progress[..]),
        );
        assert!(rows[0].winner && !rows[1].winner);
        assert_eq!(rows[0].wins, Some(1));
        assert_eq!(rows[1].wins, None);
        assert_eq!(
            headline(&teams, HotseatOutcome::Winner(TeamId(1))),
            "Reds wins!"
        );
        let draw = standings(&teams, HotseatOutcome::Draw, None);
        assert!(draw.iter().all(|row| !row.winner && row.wins.is_none()));
    }
}
