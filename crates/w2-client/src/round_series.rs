//! Normal Results adapter and read-only retained round labels.
//!
//! Labels never infer a winner, credit a team, choose a seed or advance the
//! fixed-step owner. The competition child accepts explicit terminal words;
//! the separate native library owns their decided-series storage transaction.

use crate::shell::Shell;
use w2_app::round_series::{
    RoundOutcome, RoundSeedPolicy, RoundSeries, TeamRoundHealth, WormRoundDamage,
};
use w2_app::{AppError, MatchResult, SessionId, TeamId};

pub(crate) mod competition;
mod report;
pub(crate) mod statistics;
pub mod stockpiling;
pub use competition::WormCompetitionHealth;

pub const SERIES_SCORING_NOTICE: &str =
    "Round history is retained. Series scoring is unavailable for this profile.";
pub const MAX_RESULT_NAME_CHARS: usize = 128;

pub fn accept_terminal_observed(
    shell: &mut Shell,
    session: SessionId,
    result: MatchResult,
    outcome: RoundOutcome,
    observation: w2_app::round_series::TerminalRoundObservation<'_>,
) -> Result<(), AppError> {
    shell.finish_round_observed(session, result, outcome, observation)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundHistoryLine {
    pub round: usize,
    pub outcome: String,
    pub resolved_seed: u32,
    pub seed_policy: RoundSeedPolicy,
    pub team_health: Option<Vec<TeamRoundHealth>>,
    pub damage_statistics: Option<Vec<WormRoundDamage>>,
}

/// Labels borrow current retained team identities; display names never select
/// a winner or change the series. Unavailable legacy report outcomes stay explicit.
pub fn history_lines(series: &RoundSeries, names: &[(TeamId, &str)]) -> Vec<RoundHistoryLine> {
    series
        .rounds()
        .iter()
        .enumerate()
        .map(|(index, round)| {
            let outcome = match round.outcome() {
                RoundOutcome::Winner(team) => {
                    let name = names
                        .iter()
                        .find(|(id, _)| *id == team)
                        .map(|(_, name)| {
                            name.chars().take(MAX_RESULT_NAME_CHARS).collect::<String>()
                        })
                        .unwrap_or_else(|| format!("Team {}", team.0));
                    format!("Winner: {name}")
                }
                RoundOutcome::Draw => "Draw".to_owned(),
                RoundOutcome::Unavailable => "Round complete · outcome unavailable".to_owned(),
            };
            RoundHistoryLine {
                round: index + 1,
                outcome,
                resolved_seed: round.session().seed().value,
                seed_policy: round.seed_policy(),
                team_health: round.team_health().map(<[_]>::to_vec),
                damage_statistics: round.damage_statistics().map(<[_]>::to_vec),
            }
        })
        .collect()
}

pub(crate) fn draw_history(ui: &mut w2_ui::Ui, series: &RoundSeries, names: &[(TeamId, &str)]) {
    draw_series_progress(ui, series, names);
    if let Some(totals) = series.observed_damage_totals() {
        ui.label("Accumulated observed health accounting");
        report::draw(ui, report::Scope::Accumulated, &totals, names);
    } else if !series.rounds().is_empty() {
        ui.label("Accumulated observed health accounting is unavailable for this history.");
    }
    ui.label(format!("Completed rounds: {}", series.rounds().len()));
    for line in history_lines(series, names) {
        ui.label(format!(
            "Round {}: {} · Seed {}",
            line.round, line.outcome, line.resolved_seed
        ));
        if let Some(health) = line.team_health {
            for row in health {
                let name = names
                    .iter()
                    .find(|(id, _)| *id == row.team)
                    .map(|(_, name)| name.chars().take(MAX_RESULT_NAME_CHARS).collect::<String>())
                    .unwrap_or_else(|| format!("Team {}", row.team.0));
                ui.label(format!("{name} · Remaining health: {}", row.remaining));
            }
        }
        if let Some(statistics) = line.damage_statistics {
            report::draw(ui, report::Scope::Round(line.round), &statistics, names);
        }
    }
}

fn draw_series_progress(ui: &mut w2_ui::Ui, series: &RoundSeries, names: &[(TeamId, &str)]) {
    match series.scoring() {
        w2_app::round_series::SeriesScoring::Unavailable => {
            ui.label(SERIES_SCORING_NOTICE);
        }
        w2_app::round_series::SeriesScoring::OriginalDefaultTwoWins { winner }
        | w2_app::round_series::SeriesScoring::OriginalMissionOneWin { winner }
        | w2_app::round_series::SeriesScoring::OriginalLocalWins { winner, .. } => {
            let scoring = series.scoring();
            let normal_label = scoring.normal_target().map(|required| {
                format!(
                    "Series: first to {} {}",
                    required.get(),
                    if required.get() == 1 { "win" } else { "wins" }
                )
            });
            ui.label(
                if matches!(
                    series.scoring(),
                    w2_app::round_series::SeriesScoring::OriginalMissionOneWin { .. }
                ) {
                    "Mission: one completed win"
                } else {
                    normal_label
                        .as_deref()
                        .unwrap_or("Series scoring unavailable")
                },
            );
            for row in series.progress().unwrap_or_default() {
                let name = names
                    .iter()
                    .find(|(id, _)| *id == row.team)
                    .map(|(_, name)| name.chars().take(MAX_RESULT_NAME_CHARS).collect::<String>())
                    .unwrap_or_else(|| format!("Team {}", row.team.0));
                ui.label(format!("{name} · Series wins: {}", row.wins));
            }
            if let Some(winner) = winner {
                let name = names
                    .iter()
                    .find(|(id, _)| *id == winner)
                    .map(|(_, name)| name.chars().take(MAX_RESULT_NAME_CHARS).collect::<String>())
                    .unwrap_or_else(|| format!("Team {}", winner.0));
                let response = ui.heading(format!("Series winner: {name}"));
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_live(w2_ui::accesskit::Live::Polite);
                    node.set_live_atomic();
                });
            }
        }
    }
}
