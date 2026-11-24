//! Network Victories Required series tracking and round-credit projection (#33).
use super::*;

pub(super) struct RoundCredit {
    pub(super) target: Option<w2_app::round_series::OriginalVictoryTarget>,
    pub(super) winner: Option<Vec<u8>>,
    pub(super) teams: Vec<(w2_app::TeamId, Vec<u8>)>,
}

/// The series line shown on Results and between rounds.
pub(in crate::desktop) fn series_text(series: &MpSeries) -> String {
    match series {
        MpSeries {
            winner: Some(name), ..
        } => format!("{name} wins the series"),
        MpSeries { partial: true, .. } => {
            "Series victories are unavailable here: you missed some of its rounds".to_owned()
        }
        MpSeries { target: 1, .. } => "First to 1 win takes the series".to_owned(),
        MpSeries { target, .. } => format!("First to {target} wins takes the series"),
    }
}

/// The network Victories Required series as one peer scored it (#33).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct MpSeries {
    pub target: u8,
    pub rounds: u16,
    pub winner: Option<String>,
    /// This peer missed rounds, so it shows no tally or winner.
    pub partial: bool,
}

impl DesktopShell {
    /// Round victories for the modern between-rounds page: each selected
    /// team's name and wins, kept current with the shared Setup as the
    /// original 245/246 page keeps them.
    pub(in crate::desktop) fn mp_round_wins(
        &mut self,
        setup: Option<&NetworkSetup>,
    ) -> Vec<(String, Option<u8>)> {
        let Some(state) = self.multiplayer.between_round.as_mut() else {
            return Vec::new();
        };
        if let Some(setup) = setup {
            state.observe(setup, &self.multiplayer.series);
        }
        state
            .teams
            .iter()
            .map(|team| (team.name.clone(), team.wins))
            .collect()
    }

    fn phase_setup(&self) -> Option<&NetworkSetup> {
        match &self.multiplayer.phase {
            Phase::Lobby(Lobby::Host(host))
            | Phase::Starting {
                lobby: Lobby::Host(host),
                ..
            }
            | Phase::Match {
                lobby: Lobby::Host(host),
                ..
            } => host.setup(),
            Phase::Lobby(Lobby::Guest(guest))
            | Phase::Starting {
                lobby: Lobby::Guest(guest),
                ..
            }
            | Phase::Match {
                lobby: Lobby::Guest(guest),
                ..
            } => guest.setup(),
            Phase::Menu => None,
        }
    }

    fn series_view(
        series: &crate::network_lobby::NetworkSeries,
        setup: Option<&NetworkSetup>,
    ) -> Option<MpSeries> {
        let target = series.target()?.get();
        let winner = series.winner().map(|record| {
            setup
                .and_then(room::selected_teams)
                .and_then(|teams| teams.into_iter().find(|team| team.record == record))
                .map_or_else(|| "A team that left".to_owned(), |team| team.name)
        });
        Some(MpSeries {
            target,
            rounds: series.rounds(),
            winner,
            partial: series.partial(),
        })
    }

    /// The Victories Required series as this peer scored it (#33).
    pub(in crate::desktop) fn mp_series(&self) -> Option<MpSeries> {
        Self::series_view(&self.multiplayer.series, self.phase_setup())
    }

    pub(super) fn round_credit(&self, setup: &NetworkSetup) -> Option<RoundCredit> {
        // 435b04/43b46c enter original 245/246 alongside Results after a
        // successful game return. Credit only the actual completed normal
        // round, before restoring this peer's unrelated local Setup shell.
        if self.shell.view() != View::Results {
            return None;
        }
        let series = self.shell.app().round_series()?;
        let round = series.rounds().last()?;
        // The frozen import and selection must agree with the authenticated
        // offer before TeamId can be projected into selected-record order.
        let same_import = self.shell.imported_teams().map(|teams| teams.raw_bytes())
            == setup.teams.as_deref()
            && self.shell.team_selectors() == setup.selectors;
        let selected = room::selected_teams(setup).filter(|_| same_import)?;
        let frozen = &round.session().draft().teams;
        if frozen.len() != selected.len() {
            return None;
        }
        let teams: Vec<(w2_app::TeamId, Vec<u8>)> = frozen
            .iter()
            .zip(selected)
            .map(|(selection, team)| (selection.team, team.record))
            .collect();
        let winner = match round.outcome() {
            w2_app::round_series::RoundOutcome::Winner(winner) => Some(
                teams
                    .iter()
                    .find(|(team, _)| *team == winner)
                    .map(|(_, record)| record.clone())?,
            ),
            w2_app::round_series::RoundOutcome::Draw => None,
            w2_app::round_series::RoundOutcome::Unavailable => return None,
        };
        Some(RoundCredit {
            target: series.scoring().normal_target(),
            winner,
            teams,
        })
    }

    /// Network Results: the series including the round shown, and each
    /// team's wins in it, before the round is credited on Back.
    pub(in crate::desktop) fn mp_results_series(
        &self,
    ) -> Option<(MpSeries, Vec<w2_app::round_series::SeriesTeamProgress>)> {
        let setup = self.phase_setup()?;
        let credit = self.round_credit(setup)?;
        let mut series = self.multiplayer.series.clone();
        series.credit(credit.target, credit.winner.as_deref());
        let progress = credit
            .teams
            .iter()
            .filter_map(|(team, record)| {
                series
                    .wins(record)
                    .map(|wins| w2_app::round_series::SeriesTeamProgress {
                        team: *team,
                        wins: i32::from(wins),
                    })
            })
            .collect();
        Some((Self::series_view(&series, Some(setup))?, progress))
    }

    pub(super) fn series_message(&self, host: bool) -> String {
        let next = if host {
            "Start again for the next round."
        } else {
            "Waiting for the host."
        };
        match self.mp_series() {
            Some(MpSeries {
                winner: Some(name), ..
            }) => format!("{name} wins the series! The next round starts a new series."),
            Some(MpSeries { partial: true, .. }) => format!(
                "Back in the lobby. This series' victories are unavailable here because \
                 you missed some of its rounds. {next}"
            ),
            Some(MpSeries { target, .. }) => format!(
                "Back in the lobby. First to {target} {} takes the series. {next}",
                if target == 1 { "win" } else { "wins" }
            ),
            None if host => "Back in the lobby. Start again for a rematch.".to_owned(),
            None => "Back in the lobby. Waiting for the host.".to_owned(),
        }
    }
}
