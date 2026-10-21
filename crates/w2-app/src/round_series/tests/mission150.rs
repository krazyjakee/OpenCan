//! Transaction-only threshold regression; this does not claim a mission win trace.
use super::*;

#[test]
fn mission_one_win_is_decided_by_the_same_accepted_terminal_and_refuses_an_ordinary_continuation() {
    for outcome in [RoundOutcome::Winner(TeamId(11)), RoundOutcome::Draw] {
        let mut app = started();
        let session = app.session().unwrap().id();
        let won = if outcome == RoundOutcome::Draw { 0 } else { 57 };
        let health = health_rows([(11, won), (22, 0)]);
        app.finish_round_observed(
            session,
            match_result(500),
            outcome,
            TerminalRoundObservation {
                health: &health,
                statistics: None,
                series_rules: Some(OriginalSeriesRules::MissionOneWin),
                inventories: None,
                outcome_health: Some(&health),
                forced_draw: false,
            },
        )
        .unwrap();
        let series = app.round_series().unwrap().clone();
        assert_eq!(series.rounds().len(), 1);
        let winner = if outcome == RoundOutcome::Draw {
            None
        } else {
            Some(TeamId(11))
        };
        assert_eq!(
            series.scoring(),
            SeriesScoring::OriginalMissionOneWin { winner }
        );
        if winner.is_some() {
            assert_eq!(
                series.continuation_allowed(),
                Err(RoundSeriesError::SeriesComplete(TeamId(11)))
            );
            assert!(
                app.continue_round(
                    RematchSeed::ReuseResolved,
                    next(&app, RematchSeed::ReuseResolved)
                )
                .is_err()
            );
            assert_eq!(app.round_series(), Some(&series));
        } else {
            assert_eq!(
                series
                    .progress()
                    .unwrap()
                    .iter()
                    .map(|row| row.wins)
                    .collect::<Vec<_>>(),
                [0, 0]
            );
            assert!(series.continuation_allowed().is_ok());
        }
    }
}
