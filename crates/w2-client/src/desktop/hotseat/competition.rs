//!Success-qualified normal Results observer. Rendering only offers retry.
use super::*;
use crate::round_series::competition::{
    CompetitionSeries, SeriesCompetitionCredit, WormCompetitionHealth,
};
use crate::team_library::CompetitionBinding;

#[derive(Default)]
pub(super) struct CompetitionUi {
    next_serial: u64,
    binding: Option<CompetitionBinding>,
    series: CompetitionSeries,
    pending: Option<SeriesCompetitionCredit>,
    message: String,
}

impl DesktopShell {
    pub(super) fn begin_competition(&mut self) {
        let serial = self.hotseat.competition.next_serial;
        let binding = self.capture_competition_binding(serial);
        self.hotseat.competition = CompetitionUi {
            next_serial: serial,
            ..CompetitionUi::default()
        };
        match binding {
            Ok(binding) => {
                //The returned binding may advance beyond a counter loaded by
                //another run. This next value is only a caller receipt ID;
                //it never enters gameplay RNG or canonical match state.
                self.hotseat.competition.next_serial = binding.following_id();
                self.hotseat.competition.binding = Some(binding);
            }
            Err(error) => self.hotseat.competition.message = format!("Team statistics: {error}"),
        }
    }
    pub(super) fn observe_competition(&mut self, health: Option<Vec<WormCompetitionHealth>>) {
        if self.hotseat.competition.binding.is_none() {
            return;
        }
        let result = health
            .ok_or_else(|| "The completed runtime has no per-worm health observation.".to_owned())
            .and_then(|health| {
                let series = self
                    .shell
                    .app()
                    .round_series()
                    .ok_or("The accepted round series is unavailable.")?;
                self.hotseat
                    .competition
                    .series
                    .observe(series, &health)
                    .map(|credit| credit.cloned())
            });
        match result {
            Ok(Some(credit)) => {
                self.hotseat.competition.pending = Some(credit);
                self.retry_competition_save();
            }
            Ok(None) => {
                self.hotseat.competition.message =
                    "Team statistics are retained until the series has a winner.".to_owned()
            }
            Err(error) => {
                self.hotseat.competition.message =
                    format!("Team statistics were not saved: {error}")
            }
        }
    }
    /// The team-statistics save notice, and whether a failed save can be
    /// retried (the modern Full report).
    pub(in crate::desktop) fn competition_save_status(&self) -> (String, bool) {
        (
            self.hotseat.competition.message.clone(),
            self.hotseat.competition.pending.is_some(),
        )
    }
    pub(in crate::desktop) fn retry_competition_save(&mut self) {
        let Some(binding) = self.hotseat.competition.binding.clone() else {
            return;
        };
        let Some(credit) = self.hotseat.competition.pending.clone() else {
            return;
        };
        match self.save_competition_credit(&binding, &credit) {
            Ok(()) => {
                self.hotseat.competition.pending = None;
                self.hotseat.competition.message = "Team competition statistics saved.".to_owned();
            }
            Err(error) => {
                self.hotseat.competition.message =
                    format!("Team statistics were not saved: {error}")
            }
        }
    }
    pub(super) fn competition_results_status(&mut self, ui: &mut ui::Ui) {
        if !self.hotseat.competition.message.is_empty() {
            let status = ui.label(&self.hotseat.competition.message);
            ui.ctx().accesskit_node_builder(status.id, |node| {
                node.set_live(ui::accesskit::Live::Polite);
                node.set_live_atomic();
            });
        }
        if self.hotseat.competition.pending.is_some()
            && ui
                .add_enabled(
                    !self.worker.busy(),
                    ui::Button::new("Retry saving team statistics"),
                )
                .clicked()
        {
            self.retry_competition_save();
        }
    }
}
