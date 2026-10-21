use super::*;

fn observed<'a>(
    health: &'a [TeamRoundHealth],
    statistics: Option<&'a [WormRoundDamage]>,
    rules: OriginalSeriesRules,
) -> TerminalRoundObservation<'a> {
    TerminalRoundObservation {
        health,
        statistics,
        series_rules: Some(rules),
        inventories: None,
        outcome_health: None,
        forced_draw: false,
    }
}

/// Every navigation, draft, session, result, series and identity field.
fn snapshot(app: &AppState) -> impl PartialEq + std::fmt::Debug + use<> {
    (
        app.screen(),
        app.focus(),
        app.draft().clone(),
        app.session().cloned(),
        app.result(),
        app.round_series().cloned(),
        app.next_id,
    )
}

fn finish_verified(app: &mut AppState, outcome: RoundOutcome) {
    finish_profile(app, outcome, OriginalSeriesRules::DefaultTwoWins);
}
fn finish_profile(app: &mut AppState, outcome: RoundOutcome, rules: OriginalSeriesRules) {
    let won = |team| i32::from(outcome == RoundOutcome::Winner(TeamId(team)));
    let health = health_rows([(11, 57 * won(11)), (22, 31 * won(22))]);
    app.finish_round_observed(
        app.session().unwrap().id(),
        match_result(500),
        outcome,
        observed(&health, None, rules),
    )
    .unwrap();
}

#[test]
fn two_wins_decide_the_series_and_draws_change_no_counter_with_both_seed_policies() {
    let mut app = started();
    let initial = app.session().unwrap().clone();
    for (index, (outcome, expected)) in [
        (RoundOutcome::Winner(TeamId(11)), [1, 0]),
        (RoundOutcome::Draw, [1, 0]),
        (RoundOutcome::Winner(TeamId(22)), [1, 1]),
        (RoundOutcome::Winner(TeamId(11)), [2, 1]),
    ]
    .into_iter()
    .enumerate()
    {
        if index != 0 {
            let choice = if index % 2 == 0 {
                RematchSeed::Explicit(0)
            } else {
                RematchSeed::ReuseResolved
            };
            app.continue_round(choice, next(&app, choice)).unwrap();
        }
        finish_verified(&mut app, outcome);
        let series = app.round_series().unwrap();
        assert_eq!(
            series.progress().unwrap(),
            [
                SeriesTeamProgress {
                    team: TeamId(11),
                    wins: expected[0]
                },
                SeriesTeamProgress {
                    team: TeamId(22),
                    wins: expected[1]
                },
            ]
        );
        assert_eq!(series.rounds().len(), index + 1);
        assert_eq!(
            series.scoring(),
            SeriesScoring::OriginalDefaultTwoWins {
                winner: (index == 3).then_some(TeamId(11)),
            }
        );
        assert_eq!(series.initial_session(), &initial);
        assert_eq!(series.rounds()[index].outcome(), outcome);
        assert_eq!(
            series.rounds()[index].session().draft().teams,
            initial.draft().teams
        );
    }
    let series = app.round_series().unwrap();
    assert_eq!(
        series.rounds()[1].seed_policy(),
        RoundSeedPolicy::Continue(RematchSeed::ReuseResolved)
    );
    assert_eq!(
        series.rounds()[2].seed_policy(),
        RoundSeedPolicy::Continue(RematchSeed::Explicit(0))
    );
    assert_eq!(series.rounds()[3].session().seed().value, 0);

    let completed = retained(&app);
    for choice in [RematchSeed::ReuseResolved, RematchSeed::Explicit(u32::MAX)] {
        assert_eq!(
            app.continue_round(choice, next(&app, choice)),
            Err(AppError::RoundSeries(RoundSeriesError::SeriesComplete(
                TeamId(11)
            )))
        );
        assert_eq!(retained(&app), completed);
    }
    app.back().unwrap();
    assert_eq!(app.round_series(), Some(&completed.5));
    app.start_match(accept(app.draft())).unwrap();
    assert!(app.round_series().unwrap().rounds().is_empty());
    assert_eq!(
        app.round_series().unwrap().scoring(),
        SeriesScoring::Unavailable
    );
}

#[test]
fn inconsistent_terminal_health_and_outcomes_reject_before_any_series_progress_commit() {
    let mut app = started();
    let session = app.session().unwrap().clone();
    let initial = app.round_series().unwrap().clone();
    let result = match_result(500);
    for (outcome, amounts) in [
        (RoundOutcome::Winner(TeamId(11)), [0, 0]),
        (RoundOutcome::Winner(TeamId(11)), [10, 1]),
        (RoundOutcome::Winner(TeamId(11)), [-1, 0]),
        (RoundOutcome::Winner(TeamId(11)), [0, 10]),
        (RoundOutcome::Draw, [10, 0]),
        (RoundOutcome::Unavailable, [0, 0]),
    ] {
        let health = health_rows([(11, amounts[0]), (22, amounts[1])]);
        assert_eq!(
            app.finish_round_observed(
                session.id(),
                result,
                outcome,
                observed(&health, None, OriginalSeriesRules::DefaultTwoWins)
            ),
            Err(AppError::RoundSeries(
                RoundSeriesError::SeriesOutcomeMismatch
            ))
        );
        assert_eq!(app.screen(), Screen::Match(session.id()));
        assert_eq!(app.session(), Some(&session));
        assert_eq!(app.result(), None);
        assert_eq!(app.round_series(), Some(&initial));
    }
    // A late statistics failure must not increment the already checked win.
    let health = health_rows([(11, 57), (22, 0)]);
    let invalid = [WormRoundDamage {
        team: TeamId(999),
        worm: 1,
        counts: WormDamageCounts::default(),
    }];
    assert_eq!(
        app.finish_round_observed(
            session.id(),
            result,
            RoundOutcome::Winner(TeamId(11)),
            observed(&health, Some(&invalid), OriginalSeriesRules::DefaultTwoWins)
        ),
        Err(AppError::RoundSeries(
            RoundSeriesError::StatisticsRosterMismatch
        ))
    );
    assert_eq!(app.round_series(), Some(&initial));
    finish_verified(&mut app, RoundOutcome::Winner(TeamId(11)));
    assert_eq!(app.round_series().unwrap().progress().unwrap()[0].wins, 1);
}

#[test]
fn verified_profile_cannot_be_silently_downgraded_or_admitted_after_report_only_rounds() {
    let mut verified = started();
    finish_verified(&mut verified, RoundOutcome::Draw);
    verified
        .continue_round(
            RematchSeed::ReuseResolved,
            next(&verified, RematchSeed::ReuseResolved),
        )
        .unwrap();
    let before = verified.round_series().unwrap().clone();
    let id = verified.session().unwrap().id();
    assert_eq!(
        verified.finish_round(id, match_result(500), RoundOutcome::Draw),
        Err(AppError::RoundSeries(
            RoundSeriesError::SeriesProfileChanged
        ))
    );
    assert_eq!(verified.round_series(), Some(&before));
    assert_eq!(verified.screen(), Screen::Match(id));
    finish_verified(&mut verified, RoundOutcome::Draw);
    assert!(
        verified
            .round_series()
            .unwrap()
            .progress()
            .unwrap()
            .iter()
            .all(|row| row.wins == 0)
    );

    let mut legacy = started();
    finish(&mut legacy, RoundOutcome::Draw);
    legacy
        .continue_round(
            RematchSeed::ReuseResolved,
            next(&legacy, RematchSeed::ReuseResolved),
        )
        .unwrap();
    let before = legacy.round_series().unwrap().clone();
    let health = health_rows([(11, 0), (22, 0)]);
    assert_eq!(
        legacy.finish_round_observed(
            legacy.session().unwrap().id(),
            match_result(500),
            RoundOutcome::Draw,
            observed(&health, None, OriginalSeriesRules::DefaultTwoWins)
        ),
        Err(AppError::RoundSeries(
            RoundSeriesError::SeriesProfileChanged
        ))
    );
    assert_eq!(legacy.round_series(), Some(&before));
}

#[test]
fn failed_prepare_preserves_verified_progress_and_retry_adds_exactly_one_terminal_win() {
    let mut app = started();
    finish_verified(&mut app, RoundOutcome::Winner(TeamId(22)));
    let before = rejected_continuation_retains(&mut app);
    app.continue_round(
        RematchSeed::Explicit(77),
        next(&app, RematchSeed::Explicit(77)),
    )
    .unwrap();
    finish_verified(&mut app, RoundOutcome::Winner(TeamId(22)));
    let completed = retained(&app);
    let last = completed.5.rounds().last().unwrap();
    assert!(
        app.finish_round_observed(
            last.session().id(),
            last.result(),
            last.outcome(),
            observed(
                last.team_health().unwrap(),
                None,
                OriginalSeriesRules::DefaultTwoWins
            )
        )
        .is_err()
    );
    assert_eq!(retained(&app), completed);
    assert_eq!(
        app.round_series().unwrap().scoring(),
        SeriesScoring::OriginalDefaultTwoWins {
            winner: Some(TeamId(22))
        }
    );
    assert_eq!(
        app.round_series().unwrap().rounds()[0],
        before.5.rounds()[0]
    );
}

#[test]
fn retained_statistics_fold_each_proved_numeric_field_with_wrapping_and_no_missing_round_zeroes() {
    let mut app = started();
    let health = health_rows([(11, 0), (22, 0)]);
    let first = WormRoundDamage {
        team: TeamId(11),
        worm: 1,
        counts: WormDamageCounts {
            received: i32::MAX,
            other_team_removed: i32::MAX,
            same_team_removed: 31,
            other_team_zero_health: i32::MAX,
            same_team_zero_health: 1,
        },
    };
    let second = WormRoundDamage {
        counts: WormDamageCounts {
            received: 10,
            other_team_removed: 20,
            same_team_removed: -32,
            other_team_zero_health: 1,
            same_team_zero_health: i32::MAX,
        },
        ..first
    };
    assert_eq!(app.round_series().unwrap().observed_damage_totals(), None);
    for (ordinal, row) in [first, second].into_iter().enumerate() {
        if ordinal != 0 {
            app.continue_round(
                RematchSeed::ReuseResolved,
                next(&app, RematchSeed::ReuseResolved),
            )
            .unwrap();
        }
        app.finish_round_observed(
            app.session().unwrap().id(),
            match_result(500),
            RoundOutcome::Draw,
            observed(&health, Some(&[row]), OriginalSeriesRules::DefaultTwoWins),
        )
        .unwrap();
    }
    let before = app.round_series().unwrap().clone();
    assert_eq!(
        before.observed_damage_totals(),
        Some(vec![WormRoundDamage {
            counts: WormDamageCounts {
                received: i32::MAX.wrapping_add(10),
                other_team_removed: i32::MAX.wrapping_add(20),
                same_team_removed: -1,
                other_team_zero_health: i32::MIN,
                same_team_zero_health: i32::MIN,
            },
            ..first
        }])
    );
    assert_eq!(
        before.rounds()[0].damage_statistics(),
        Some([first].as_slice())
    );
    assert_eq!(
        before.rounds()[1].damage_statistics(),
        Some([second].as_slice())
    );
    assert_eq!(rejected_continuation_retains(&mut app).5, before);
    app.continue_round(
        RematchSeed::ReuseResolved,
        next(&app, RematchSeed::ReuseResolved),
    )
    .unwrap();
    finish_verified(&mut app, RoundOutcome::Draw); // Actual absence, not zeroes.
    assert_eq!(app.round_series().unwrap().observed_damage_totals(), None);
    assert_eq!(app.round_series().unwrap().rounds()[0], before.rounds()[0]);
}

#[test]
fn changed_observed_worm_set_cannot_be_folded_into_fabricated_series_statistics() {
    let mut app = started();
    let health = health_rows([(11, 0), (22, 0)]);
    for worm in [1, 2] {
        if worm != 1 {
            app.continue_round(
                RematchSeed::ReuseResolved,
                next(&app, RematchSeed::ReuseResolved),
            )
            .unwrap();
        }
        let row = WormRoundDamage {
            team: TeamId(11),
            worm,
            counts: WormDamageCounts {
                received: 7,
                ..WormDamageCounts::default()
            },
        };
        app.finish_round_observed(
            app.session().unwrap().id(),
            match_result(500),
            RoundOutcome::Draw,
            observed(&health, Some(&[row]), OriginalSeriesRules::DefaultTwoWins),
        )
        .unwrap();
    }
    assert_eq!(app.round_series().unwrap().rounds().len(), 2);
    assert_eq!(app.round_series().unwrap().observed_damage_totals(), None);
}

#[test]
fn confirmed_draw_retains_positive_health_inventory_and_statistics_without_awarding_a_win() {
    let mut app = started();
    finish_verified(&mut app, RoundOutcome::Winner(TeamId(11)));
    app.continue_round(
        RematchSeed::ReuseResolved,
        next(&app, RematchSeed::ReuseResolved),
    )
    .unwrap();
    let health = health_rows([(11, 57), (22, 31)]);
    let inventory = [
        TeamRoundInventory {
            team: TeamId(11),
            bytes: [17; 49],
        },
        TeamRoundInventory {
            team: TeamId(22),
            bytes: [255; 49],
        },
    ];
    let statistics = [WormRoundDamage {
        team: TeamId(22),
        worm: 3,
        counts: WormDamageCounts {
            received: 19,
            ..WormDamageCounts::default()
        },
    }];
    let observation = TerminalRoundObservation {
        health: &health,
        statistics: Some(&statistics),
        series_rules: Some(OriginalSeriesRules::DefaultTwoWins),
        inventories: Some(&inventory),
        outcome_health: Some(&health),
        forced_draw: true,
    };
    let session = app.session().unwrap().id();
    app.finish_round_observed(session, match_result(501), RoundOutcome::Draw, observation)
        .unwrap();
    let series = app.round_series().unwrap();
    assert_eq!(series.progress().unwrap()[0].wins, 1);
    assert_eq!(series.progress().unwrap()[1].wins, 0);
    assert_eq!(
        series.scoring(),
        SeriesScoring::OriginalDefaultTwoWins { winner: None }
    );
    let round = series.rounds().last().unwrap();
    assert_eq!(round.outcome(), RoundOutcome::Draw);
    assert_eq!(round.end_reason(), RoundEndReason::ForcedDraw);
    assert_eq!(round.team_health(), Some(health.as_slice()));
    assert_eq!(round.outcome_health(), Some(health.as_slice()));
    assert_eq!(round.inventories(), Some(inventory.as_slice()));
    assert_eq!(round.damage_statistics(), Some(statistics.as_slice()));
    let retained = round.clone();
    app.continue_round(
        RematchSeed::Explicit(77),
        next(&app, RematchSeed::Explicit(77)),
    )
    .unwrap();
    assert_eq!(app.round_series().unwrap().rounds().last(), Some(&retained));
    assert_eq!(app.session().unwrap().seed().value, 77);
}

#[test]
fn forced_draw_flag_cannot_override_a_winner_or_bypass_roster_validation() {
    let mut app = started();
    let health = health_rows([(11, 57), (22, 31)]);
    let before = snapshot(&app);
    let observation = TerminalRoundObservation {
        health: &health,
        statistics: None,
        series_rules: Some(OriginalSeriesRules::DefaultTwoWins),
        inventories: None,
        outcome_health: None,
        forced_draw: true,
    };
    for outcome in [RoundOutcome::Winner(TeamId(11)), RoundOutcome::Unavailable] {
        assert_eq!(
            app.finish_round_observed(
                app.session().unwrap().id(),
                match_result(501),
                outcome,
                observation
            ),
            Err(AppError::RoundSeries(
                RoundSeriesError::SeriesOutcomeMismatch
            ))
        );
        assert_eq!(snapshot(&app), before);
    }
    assert_eq!(
        app.finish_round_observed(
            app.session().unwrap().id(),
            match_result(501),
            RoundOutcome::Draw,
            TerminalRoundObservation {
                forced_draw: false,
                ..observation
            }
        ),
        Err(AppError::RoundSeries(
            RoundSeriesError::SeriesOutcomeMismatch
        ))
    );
    let invalid = [
        TeamRoundInventory {
            team: TeamId(11),
            bytes: [3; 49],
        },
        TeamRoundInventory {
            team: TeamId(11),
            bytes: [4; 49],
        },
    ];
    assert_eq!(
        app.finish_round_observed(
            app.session().unwrap().id(),
            match_result(501),
            RoundOutcome::Draw,
            TerminalRoundObservation {
                inventories: Some(&invalid),
                ..observation
            }
        ),
        Err(AppError::RoundSeries(
            RoundSeriesError::InventoryRosterMismatch
        ))
    );
    assert_eq!(snapshot(&app), before);
}

#[test]
fn original_setup_targets_one_through_nine_decide_only_after_the_selected_number_of_real_wins() {
    use crate::round_series::OriginalVictoryTarget;
    for value in 0..=u8::MAX {
        assert_eq!(
            OriginalVictoryTarget::new(value).is_some(),
            (1..=9).contains(&value)
        );
    }
    assert_eq!(OriginalVictoryTarget::default().get(), 2);
    for required in 1..=9 {
        let target = OriginalVictoryTarget::new(required).unwrap();
        let rules = OriginalSeriesRules::normal(target);
        let mut app = started();
        let initial = app.session().unwrap().clone();
        finish_profile(&mut app, RoundOutcome::Draw, rules);
        assert_eq!(app.round_series().unwrap().progress().unwrap()[0].wins, 0);
        assert_eq!(
            app.round_series().unwrap().scoring().normal_target(),
            Some(target)
        );
        for wins in 1..=required {
            let seed = if wins % 2 == 0 {
                RematchSeed::Explicit(0)
            } else {
                RematchSeed::ReuseResolved
            };
            app.continue_round(seed, next(&app, seed)).unwrap();
            finish_profile(&mut app, RoundOutcome::Winner(TeamId(11)), rules);
            let series = app.round_series().unwrap();
            assert_eq!(series.progress().unwrap()[0].wins, i32::from(wins));
            assert_eq!(series.progress().unwrap()[1].wins, 0);
            assert_eq!(series.initial_session(), &initial);
            assert_eq!(series.scoring().normal_target(), Some(target));
            assert_eq!(
                series.scoring().winner(),
                (wins == required).then_some(TeamId(11))
            );
            assert_eq!(series.rounds().len(), usize::from(wins) + 1);
        }
        let before = retained(&app);
        assert!(matches!(
            app.continue_round(
                RematchSeed::ReuseResolved,
                next(&app, RematchSeed::ReuseResolved)
            ),
            Err(AppError::RoundSeries(RoundSeriesError::SeriesComplete(
                TeamId(11)
            )))
        ));
        assert_eq!(retained(&app), before);
    }
}

#[test]
fn changed_normal_victory_target_rejects_the_terminal_transaction_without_changing_history() {
    use crate::round_series::OriginalVictoryTarget;
    let mut app = started();
    finish_profile(
        &mut app,
        RoundOutcome::Winner(TeamId(11)),
        OriginalSeriesRules::normal(OriginalVictoryTarget::new(3).unwrap()),
    );
    app.continue_round(
        RematchSeed::ReuseResolved,
        next(&app, RematchSeed::ReuseResolved),
    )
    .unwrap();
    let before = snapshot(&app);
    let health = health_rows([(11, 57), (22, 0)]);
    let result = app.finish_round_observed(
        app.session().unwrap().id(),
        match_result(900),
        RoundOutcome::Winner(TeamId(11)),
        observed(
            &health,
            None,
            OriginalSeriesRules::normal(OriginalVictoryTarget::new(9).unwrap()),
        ),
    );
    assert_eq!(
        result,
        Err(AppError::RoundSeries(
            RoundSeriesError::SeriesProfileChanged
        ))
    );
    assert_eq!(snapshot(&app), before);
}
