use super::*;
use crate::round_series::tests::{health_rows, match_result, started_with};
use crate::round_series::{
    OriginalSeriesRules, RoundOutcome, TerminalRoundObservation, WormDamageCounts, WormRoundDamage,
};
use crate::{AppError, AppState, Screen};

fn started() -> AppState {
    started_with([900, 3], Some(123))
}

#[test]
fn physical_slot_identity_and_unselected_baselines_survive_reordering_and_failed_observations() {
    let original = core::array::from_fn(|slot| [slot as u8; 49]);
    let first = TeamId(900);
    let other = TeamId(3);
    let selected = [(first, 5), (other, 1)];
    let completed = [
        TeamRoundInventory {
            team: other,
            bytes: [128; 49],
        },
        TeamRoundInventory {
            team: first,
            bytes: [132; 49],
        },
    ];
    let output = physical_inventory_baseline(&original, &selected, &completed).unwrap();
    assert_eq!(output[5], [132; 49]);
    assert_eq!(output[1], [128; 49]);
    for slot in [0, 2, 3, 4] {
        assert_eq!(output[slot], original[slot]);
    }
    assert_eq!(original, core::array::from_fn(|slot| [slot as u8; 49]));
    for bad in [
        vec![],
        vec![TeamRoundInventory {
            team: first,
            bytes: [7; 49],
        }],
        vec![
            TeamRoundInventory {
                team: first,
                bytes: [7; 49],
            },
            TeamRoundInventory {
                team: first,
                bytes: [8; 49],
            },
        ],
        vec![
            TeamRoundInventory {
                team: first,
                bytes: [7; 49],
            },
            TeamRoundInventory {
                team: TeamId(8),
                bytes: [8; 49],
            },
        ],
    ] {
        assert!(physical_inventory_baseline(&original, &selected, &bad).is_err());
    }
    for bad in [
        vec![(first, 6), (other, 1)],
        vec![(first, 1), (other, 1)],
        vec![(first, 5), (first, 1)],
    ] {
        assert!(physical_inventory_baseline(&original, &bad, &completed).is_err());
    }
    assert_eq!(
        physical_inventory_baseline(&original, &[], &[]).unwrap(),
        original
    );
}

#[test]
fn accepted_surrender_query_and_inventory_freeze_with_real_living_health_and_unchanged_scoring() {
    let mut app = started();
    let session = app.session().unwrap().clone();
    let health = health_rows([(900, 100), (3, 75)]);
    let queries = health_rows([(3, 75), (900, 0)]);
    let mut inventories = [
        TeamRoundInventory {
            team: TeamId(3),
            bytes: [128; 49],
        },
        TeamRoundInventory {
            team: TeamId(900),
            bytes: [132; 49],
        },
    ];
    let statistics = [WormRoundDamage {
        team: TeamId(900),
        worm: 1,
        counts: WormDamageCounts::default(),
    }];
    let result = match_result(5);
    app.finish_round_observed(
        session.id(),
        result,
        RoundOutcome::Winner(TeamId(3)),
        TerminalRoundObservation {
            health: &health,
            statistics: Some(&statistics),
            series_rules: Some(OriginalSeriesRules::DefaultTwoWins),
            inventories: Some(&inventories),
            outcome_health: Some(&queries),
            forced_draw: false,
        },
    )
    .unwrap();
    inventories[0].bytes.fill(0);
    inventories[1].bytes.fill(0);
    let series = app.round_series().unwrap();
    let round = &series.rounds()[0];
    assert_eq!(round.team_health(), Some(health.as_slice()));
    assert_eq!(round.damage_statistics(), Some(statistics.as_slice()));
    assert_eq!(
        round.outcome_health().unwrap(),
        health_rows([(900, 0), (3, 75)])
    );
    assert_eq!(
        round.inventories().unwrap(),
        [
            TeamRoundInventory {
                team: TeamId(900),
                bytes: [132; 49]
            },
            TeamRoundInventory {
                team: TeamId(3),
                bytes: [128; 49]
            }
        ]
    );
    assert_eq!(series.progress().unwrap()[0].wins, 0);
    assert_eq!(series.progress().unwrap()[1].wins, 1);
    assert_eq!(app.screen(), Screen::Results(session.id()));
    let before = series.clone();
    assert!(
        app.finish_round_observed(
            session.id(),
            result,
            RoundOutcome::Winner(TeamId(3)),
            TerminalRoundObservation {
                health: &health,
                statistics: None,
                series_rules: Some(OriginalSeriesRules::DefaultTwoWins),
                inventories: Some(&inventories),
                outcome_health: Some(&queries),
                forced_draw: false,
            }
        )
        .is_err()
    );
    assert_eq!(app.round_series(), Some(&before));
}

#[test]
fn unknown_duplicate_missing_inventory_or_outcome_rows_and_late_stats_error_leave_all_results_uncommitted()
 {
    let mut app = started();
    let session = app.session().unwrap().clone();
    let before = app.round_series().unwrap().clone();
    let health = health_rows([(900, 100), (3, 75)]);
    let queries = health_rows([(900, 0), (3, 75)]);
    let inventory = [
        TeamRoundInventory {
            team: TeamId(900),
            bytes: [132; 49],
        },
        TeamRoundInventory {
            team: TeamId(3),
            bytes: [128; 49],
        },
    ];
    let result = match_result(5);
    for bad in [
        vec![],
        vec![inventory[0].clone()],
        vec![inventory[0].clone(), inventory[0].clone()],
        vec![
            inventory[0].clone(),
            TeamRoundInventory {
                team: TeamId(999),
                bytes: [128; 49],
            },
        ],
    ] {
        assert_eq!(
            app.finish_round_observed(
                session.id(),
                result,
                RoundOutcome::Winner(TeamId(3)),
                TerminalRoundObservation {
                    health: &health,
                    statistics: None,
                    series_rules: Some(OriginalSeriesRules::DefaultTwoWins),
                    inventories: Some(&bad),
                    outcome_health: Some(&queries),
                    forced_draw: false,
                }
            ),
            Err(AppError::RoundSeries(
                RoundSeriesError::InventoryRosterMismatch
            ))
        );
        assert_eq!(app.round_series(), Some(&before));
        assert_eq!(app.result(), None);
        assert_eq!(app.screen(), Screen::Match(session.id()));
    }
    for bad in [
        vec![],
        vec![queries[0]],
        vec![queries[0], queries[0]],
        vec![
            queries[0],
            TeamRoundHealth {
                team: TeamId(999),
                remaining: 75,
            },
        ],
    ] {
        assert_eq!(
            app.finish_round_observed(
                session.id(),
                result,
                RoundOutcome::Winner(TeamId(3)),
                TerminalRoundObservation {
                    health: &health,
                    statistics: None,
                    series_rules: Some(OriginalSeriesRules::DefaultTwoWins),
                    inventories: Some(&inventory),
                    outcome_health: Some(&bad),
                    forced_draw: false,
                }
            ),
            Err(AppError::RoundSeries(
                RoundSeriesError::OutcomeHealthRosterMismatch
            ))
        );
        assert_eq!(app.round_series(), Some(&before));
        assert_eq!(app.result(), None);
    }
    let invalid_stats = [WormRoundDamage {
        team: TeamId(999),
        worm: 1,
        counts: WormDamageCounts::default(),
    }];
    assert_eq!(
        app.finish_round_observed(
            session.id(),
            result,
            RoundOutcome::Winner(TeamId(3)),
            TerminalRoundObservation {
                health: &health,
                statistics: Some(&invalid_stats),
                series_rules: Some(OriginalSeriesRules::DefaultTwoWins),
                inventories: Some(&inventory),
                outcome_health: Some(&queries),
                forced_draw: false,
            }
        ),
        Err(AppError::RoundSeries(
            RoundSeriesError::StatisticsRosterMismatch
        ))
    );
    assert_eq!(app.round_series(), Some(&before));
    assert_eq!(app.result(), None);
    assert_eq!(app.screen(), Screen::Match(session.id()));
}

#[test]
fn absent_query_retains_old_health_consistency_and_arbitrary_query_health_cannot_replace_real_values()
 {
    let mut app = started();
    let session = app.session().unwrap().clone();
    let health = health_rows([(900, 100), (3, 75)]);
    let bad = health_rows([(900, 0), (3, 76)]);
    let before = app.round_series().unwrap().clone();
    for outcome_health in [None, Some(bad.as_slice())] {
        assert_eq!(
            app.finish_round_observed(
                session.id(),
                match_result(5),
                RoundOutcome::Winner(TeamId(3)),
                TerminalRoundObservation {
                    health: &health,
                    statistics: None,
                    series_rules: Some(OriginalSeriesRules::DefaultTwoWins),
                    inventories: None,
                    outcome_health,
                    forced_draw: false,
                }
            ),
            Err(AppError::RoundSeries(
                RoundSeriesError::SeriesOutcomeMismatch
            ))
        );
        assert_eq!(app.round_series(), Some(&before));
        assert_eq!(app.result(), None);
    }
}
