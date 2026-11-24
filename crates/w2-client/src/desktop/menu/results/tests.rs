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
        page_for(View::Results, round, false, false),
        Some(Page::Round(owner(7)))
    );
    // A mission's result replaces the ordinary report.
    assert_eq!(
        page_for(View::Results, round, true, false),
        Some(Page::Mission)
    );
    // A faulted round has no report to show.
    assert_eq!(page_for(View::Results, None, false, false), None);
    assert_eq!(
        page_for(View::Multiplayer, None, false, true),
        Some(Page::Rounds)
    );
    assert_eq!(page_for(View::Multiplayer, None, false, false), None);
    assert_eq!(page_for(View::Match, round, true, true), None);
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
