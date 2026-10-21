use super::*;
use crate::{
    AppError, AppState, FocusTarget, HomeAction, ProfileId, ReportId, ResolvedSeed, ResourceId,
    Screen, SeedProvenance, TeamSelection, ValidationAcceptance, ValidationProfileId,
};

mod mission150;
mod verified_series;

/// The caller's acceptance of a draft: its requested seed, or 7.
fn accept(draft: &MatchDraft) -> ValidationAcceptance {
    ValidationAcceptance {
        seed: ResolvedSeed {
            value: draft.seed.unwrap_or(7),
            provenance: if draft.seed.is_some() {
                SeedProvenance::ExplicitRequest
            } else {
                SeedProvenance::CallerResolved
            },
        },
        profile: ValidationProfileId(9),
    }
}

/// The caller's acceptance of continuing with `choice`.
fn next(app: &AppState, choice: RematchSeed) -> ValidationAcceptance {
    let seed = match choice {
        RematchSeed::ReuseResolved => app.session().unwrap().seed().value,
        RematchSeed::Explicit(seed) => seed,
    };
    accept(&MatchDraft {
        seed: Some(seed),
        ..app.draft().clone()
    })
}

/// Start a two-team match whose teams use sound banks 40 and 41.
pub(super) fn started_with(teams: [u64; 2], seed: Option<u32>) -> AppState {
    let mut app = AppState::new(MatchDraft {
        teams: teams
            .iter()
            .zip(40..)
            .map(|(&team, bank)| TeamSelection {
                team: TeamId(team),
                sound_bank: Some(ResourceId(bank)),
            })
            .collect(),
        options: Some(ProfileId(12)),
        weapons: Some(ProfileId(13)),
        terrain: Some(ResourceId(14)),
        seed,
    })
    .unwrap();
    app.activate_home(HomeAction::LocalHotseat).unwrap();
    app.start_match(accept(app.draft())).unwrap();
    app
}

fn with_statistics<'a>(
    health: &'a [TeamRoundHealth],
    statistics: &'a [WormRoundDamage],
) -> TerminalRoundObservation<'a> {
    TerminalRoundObservation {
        health,
        statistics: Some(statistics),
        series_rules: None,
        inventories: None,
        outcome_health: None,
        forced_draw: false,
    }
}

fn started() -> AppState {
    started_with([11, 22], None)
}

pub(super) fn health_rows<const N: usize>(rows: [(u64, i32); N]) -> [TeamRoundHealth; N] {
    rows.map(|(team, remaining)| TeamRoundHealth {
        team: TeamId(team),
        remaining,
    })
}

pub(super) fn match_result(report: u64) -> MatchResult {
    MatchResult {
        report: ReportId(report),
    }
}

fn finish(app: &mut AppState, outcome: RoundOutcome) {
    let id = app.session().unwrap().id();
    // Reports are per-round tick identities and may legitimately repeat.
    app.finish_round(id, match_result(500), outcome).unwrap();
}

type Retained = (
    Screen,
    FocusTarget,
    MatchDraft,
    FrozenSession,
    MatchResult,
    RoundSeries,
    u64,
);

fn retained(app: &AppState) -> Retained {
    (
        app.screen(),
        app.focus(),
        app.draft().clone(),
        app.session().unwrap().clone(),
        app.result().unwrap(),
        app.round_series().unwrap().clone(),
        app.next_id,
    )
}

#[test]
fn terminal_round_is_retained_once_with_identity_options_seed_and_authoritative_outcome() {
    let mut app = started();
    let frozen = app.session().unwrap().clone();
    finish(&mut app, RoundOutcome::Winner(TeamId(22)));
    let before = retained(&app);
    assert_eq!(app.screen(), Screen::Results(frozen.id()));
    assert_eq!(app.focus(), FocusTarget::Results);
    let rounds = app.round_series().unwrap().rounds();
    assert_eq!(rounds.len(), 1);
    assert_eq!(rounds[0].session(), &frozen);
    assert_eq!(rounds[0].outcome(), RoundOutcome::Winner(TeamId(22)));
    assert_eq!(rounds[0].seed_policy(), RoundSeedPolicy::Initial);
    assert_eq!(rounds[0].result().report, ReportId(500));
    let repeated = (rounds[0].result(), rounds[0].outcome());
    assert!(
        app.finish_round(frozen.id(), repeated.0, repeated.1)
            .is_err()
    );
    assert_eq!(retained(&app), before);
}

#[test]
fn wrong_session_or_unselected_winner_cannot_install_results_or_mutate_the_series() {
    let mut app = started();
    let session = app.session().unwrap().clone();
    let before = app.round_series().unwrap().clone();
    let result = match_result(1);
    assert!(
        app.finish_round(SessionId(999), result, RoundOutcome::Draw)
            .is_err()
    );
    assert_eq!(
        app.finish_round(session.id(), result, RoundOutcome::Winner(TeamId(999))),
        Err(AppError::RoundSeries(RoundSeriesError::UnknownWinner(
            TeamId(999)
        )))
    );
    assert_eq!(app.screen(), Screen::Match(session.id()));
    assert_eq!(app.session(), Some(&session));
    assert_eq!(app.round_series(), Some(&before));
    assert_eq!(app.result(), None);
}

#[test]
fn multiple_rounds_retain_draws_and_explicit_seed_policies_without_invented_scores() {
    let mut app = started();
    let initial = app.session().unwrap().clone();
    finish(&mut app, RoundOutcome::Winner(TeamId(11)));
    let second = app
        .continue_round(
            RematchSeed::ReuseResolved,
            next(&app, RematchSeed::ReuseResolved),
        )
        .unwrap()
        .clone();
    assert_ne!(second.id(), initial.id());
    assert_eq!(second.seed().value, 7);
    finish(&mut app, RoundOutcome::Draw);
    let third = app
        .continue_round(
            RematchSeed::Explicit(0),
            next(&app, RematchSeed::Explicit(0)),
        )
        .unwrap()
        .clone();
    assert_eq!(third.seed().value, 0);
    finish(&mut app, RoundOutcome::Winner(TeamId(22)));
    let series = app.round_series().unwrap();
    assert_eq!(series.initial_session(), &initial);
    assert_eq!(series.scoring(), SeriesScoring::Unavailable);
    assert_eq!(
        series
            .rounds()
            .iter()
            .map(CompletedRound::outcome)
            .collect::<Vec<_>>(),
        [
            RoundOutcome::Winner(TeamId(11)),
            RoundOutcome::Draw,
            RoundOutcome::Winner(TeamId(22))
        ]
    );
    assert_eq!(
        series.rounds()[1].seed_policy(),
        RoundSeedPolicy::Continue(RematchSeed::ReuseResolved)
    );
    assert_eq!(
        series.rounds()[2].seed_policy(),
        RoundSeedPolicy::Continue(RematchSeed::Explicit(0))
    );
    for round in series.rounds() {
        assert_eq!(round.session().draft().teams, initial.draft().teams);
        assert_eq!(round.session().draft().options, initial.draft().options);
        assert_eq!(round.session().draft().weapons, initial.draft().weapons);
        assert_eq!(round.session().draft().terrain, initial.draft().terrain);
        assert_eq!(round.result().report, ReportId(500));
    }
}

/// Acceptance for an explicit seed-77 continuation that resolved another seed.
fn changed_seed(app: &AppState) -> ValidationAcceptance {
    let mut accepted = next(app, RematchSeed::Explicit(77));
    accepted.seed.value ^= 1;
    accepted
}

/// A rejected explicit-seed continuation leaves all retained Results state.
fn rejected_continuation_retains(app: &mut AppState) -> Retained {
    let before = retained(app);
    assert!(
        app.continue_round(RematchSeed::Explicit(77), changed_seed(app))
            .is_err()
    );
    assert_eq!(retained(app), before);
    before
}

#[test]
fn failed_next_round_keeps_results_focus_history_seed_and_session_identity() {
    let mut app = started();
    finish(&mut app, RoundOutcome::Draw);
    let before = rejected_continuation_retains(&mut app);
    assert_eq!(app.issue.as_ref().unwrap().field, FocusTarget::Seed);
    assert_eq!(
        app.issue.as_ref().unwrap().message(),
        "Resolved seed differs from the requested seed."
    );
    let next = app
        .continue_round(
            RematchSeed::Explicit(77),
            next(&app, RematchSeed::Explicit(77)),
        )
        .unwrap();
    assert_eq!(next.seed().value, 77);
    assert_eq!(next.id().0, before.6);
    assert_eq!(app.issue, None);
    assert_eq!(app.focus(), FocusTarget::Match);
}

#[test]
fn changed_resolved_seed_profile_and_exhausted_ids_all_preserve_completed_rounds() {
    let mut app = started();
    finish(&mut app, RoundOutcome::Winner(TeamId(11)));
    let before = retained(&app);
    let mut profile = next(&app, RematchSeed::Explicit(77));
    profile.profile = ValidationProfileId(999);
    for accepted in [changed_seed(&app), profile] {
        assert!(
            app.continue_round(RematchSeed::Explicit(77), accepted)
                .is_err()
        );
        assert_eq!(retained(&app), before);
    }
    app.next_id = u64::MAX;
    let exhausted = retained(&app);
    assert_eq!(
        app.continue_round(
            RematchSeed::ReuseResolved,
            next(&app, RematchSeed::ReuseResolved)
        ),
        Err(AppError::IdExhausted)
    );
    assert_eq!(retained(&app), exhausted);
}

#[test]
fn history_capacity_rejects_next_round_without_truncation_or_partial_navigation() {
    let mut app = started();
    for ordinal in 0..MAX_RETAINED_ROUNDS {
        if ordinal != 0 {
            app.continue_round(
                RematchSeed::ReuseResolved,
                next(&app, RematchSeed::ReuseResolved),
            )
            .unwrap();
        }
        finish(&mut app, RoundOutcome::Draw);
    }
    let before = retained(&app);
    assert_eq!(
        app.continue_round(
            RematchSeed::Explicit(99),
            next(&app, RematchSeed::Explicit(99))
        ),
        Err(AppError::RoundSeries(RoundSeriesError::HistoryFull))
    );
    assert_eq!(retained(&app), before);
    assert_eq!(
        app.round_series().unwrap().rounds().len(),
        MAX_RETAINED_ROUNDS
    );
}

#[test]
fn returning_to_setup_and_failed_new_start_retain_previous_completed_rounds() {
    let mut app = started();
    finish(&mut app, RoundOutcome::Draw);
    let history = app.round_series().unwrap().clone();
    app.back().unwrap();
    assert_eq!(app.screen(), Screen::Setup);
    assert_eq!(app.round_series(), Some(&history));
    let mut draft = app.draft().clone();
    draft.seed = Some(77);
    app.replace_draft(draft).unwrap();
    let mut changed = accept(app.draft());
    changed.seed.value ^= 1;
    assert!(app.start_match(changed).is_err());
    assert_eq!(app.round_series(), Some(&history));
    app.start_match(accept(app.draft())).unwrap();
    assert!(app.round_series().unwrap().rounds().is_empty());
    assert_eq!(
        app.round_series().unwrap().initial_session().seed().value,
        77
    );
}

#[test]
fn report_only_compatibility_does_not_guess_a_winner_or_update_statistics() {
    let mut app = started();
    let id = app.session().unwrap().id();
    app.finish_match(id, match_result(90)).unwrap();
    assert_eq!(
        app.round_series().unwrap().rounds()[0].outcome(),
        RoundOutcome::Unavailable
    );
    assert_eq!(
        app.round_series().unwrap().scoring(),
        SeriesScoring::Unavailable
    );
    assert_eq!(app.round_series().unwrap().rounds()[0].team_health(), None);
    assert_eq!(
        app.round_series().unwrap().rounds()[0].damage_statistics(),
        None
    );
}

#[test]
fn terminal_health_is_frozen_in_selected_order_without_recomputing_the_outcome() {
    let mut app = started();
    let id = app.session().unwrap().id();
    let mut observed = health_rows([(22, 0), (11, 137)]);
    // The match owner supplies the outcome; health is an observation, not an
    // alternative winner or score calculation in the application.
    app.finish_round_health(id, match_result(12), RoundOutcome::Draw, &observed)
        .unwrap();
    observed[0].remaining = 999;
    let round = &app.round_series().unwrap().rounds()[0];
    assert_eq!(round.outcome(), RoundOutcome::Draw);
    assert_eq!(
        round.team_health(),
        Some(health_rows([(11, 137), (22, 0)]).as_slice())
    );
    assert_eq!(observed[0].remaining, 999);
    assert_eq!(
        app.round_series().unwrap().scoring(),
        SeriesScoring::Unavailable
    );
}

#[test]
fn invalid_terminal_health_rosters_reject_atomically_and_allow_a_valid_retry() {
    let mut app = started();
    let session = app.session().unwrap().clone();
    let series = app.round_series().unwrap().clone();
    let before = (app.screen(), app.focus(), app.draft().clone(), app.next_id);
    let missing = health_rows([(11, 100)]);
    let duplicate = [missing[0], missing[0]];
    let unknown = [
        missing[0],
        TeamRoundHealth {
            team: TeamId(999),
            remaining: 0,
        },
    ];
    for health in [&missing[..], &duplicate[..], &unknown[..]] {
        assert_eq!(
            app.finish_round_health(
                session.id(),
                match_result(12),
                RoundOutcome::Winner(TeamId(11)),
                health
            ),
            Err(AppError::RoundSeries(
                RoundSeriesError::HealthRosterMismatch
            ))
        );
        assert_eq!(
            (app.screen(), app.focus(), app.draft().clone(), app.next_id),
            before
        );
        assert_eq!(app.session(), Some(&session));
        assert_eq!(app.round_series(), Some(&series));
        assert_eq!(app.result(), None);
    }
    app.finish_round_health(
        session.id(),
        match_result(12),
        RoundOutcome::Winner(TeamId(11)),
        &[
            missing[0],
            TeamRoundHealth {
                team: TeamId(22),
                remaining: 0,
            },
        ],
    )
    .unwrap();
    assert_eq!(app.screen(), Screen::Results(session.id()));
    assert_eq!(app.round_series().unwrap().rounds().len(), 1);
}

#[test]
fn failed_preparation_and_later_rounds_preserve_each_terminal_health_snapshot() {
    let mut app = started();
    let id = app.session().unwrap().id();
    let first_health = health_rows([(11, 53), (22, 0)]);
    app.finish_round_health(
        id,
        match_result(5),
        RoundOutcome::Winner(TeamId(11)),
        &first_health,
    )
    .unwrap();
    let before = rejected_continuation_retains(&mut app);
    let second = app
        .continue_round(
            RematchSeed::Explicit(77),
            next(&app, RematchSeed::Explicit(77)),
        )
        .unwrap()
        .id();
    let second_health = health_rows([(11, 0), (22, 17)]);
    app.finish_round_health(
        second,
        match_result(5),
        RoundOutcome::Winner(TeamId(22)),
        &second_health,
    )
    .unwrap();
    let rounds = app.round_series().unwrap().rounds();
    assert_eq!(rounds[0].team_health(), Some(first_health.as_slice()));
    assert_eq!(rounds[1].team_health(), Some(second_health.as_slice()));
    assert_eq!(rounds[0], before.5.rounds()[0]);
}

#[test]
fn terminal_statistics_validate_identity_and_commit_with_health_without_partial_results() {
    let mut app = started();
    let session = app.session().unwrap().clone();
    let initial = app.round_series().unwrap().clone();
    let health = health_rows([(11, 31), (22, 0)]);
    let observed = WormRoundDamage {
        team: TeamId(11),
        worm: 1,
        counts: WormDamageCounts {
            other_team_removed: 100,
            ..WormDamageCounts::default()
        },
    };
    let duplicate = [observed, observed];
    let unknown = [WormRoundDamage {
        team: TeamId(999),
        ..observed
    }];
    let invalid_worm = [WormRoundDamage {
        worm: 0,
        ..observed
    }];
    for statistics in [&duplicate[..], &unknown[..], &invalid_worm[..]] {
        assert_eq!(
            app.finish_round_observed(
                session.id(),
                match_result(8),
                RoundOutcome::Winner(TeamId(11)),
                with_statistics(&health, statistics)
            ),
            Err(AppError::RoundSeries(
                RoundSeriesError::StatisticsRosterMismatch
            ))
        );
        assert_eq!(app.screen(), Screen::Match(session.id()));
        assert_eq!(app.session(), Some(&session));
        assert_eq!(app.result(), None);
        assert_eq!(app.round_series(), Some(&initial));
    }
    let mut statistics = [
        WormRoundDamage {
            team: TeamId(22),
            worm: 1,
            counts: WormDamageCounts {
                received: 100,
                ..WormDamageCounts::default()
            },
        },
        observed,
    ];
    app.finish_round_observed(
        session.id(),
        match_result(8),
        RoundOutcome::Winner(TeamId(11)),
        with_statistics(&health, &statistics),
    )
    .unwrap();
    statistics[1].counts.other_team_removed = 999;
    let round = &app.round_series().unwrap().rounds()[0];
    assert_eq!(round.damage_statistics().unwrap()[0], observed);
    assert_eq!(round.damage_statistics().unwrap()[1].team, TeamId(22));
    assert_eq!(round.team_health(), Some(health.as_slice()));
    rejected_continuation_retains(&mut app);
    assert_eq!(statistics[1].counts.other_team_removed, 999);
}

#[test]
fn a_mismatched_detailed_report_rejects_navigation_and_history_atomically() {
    use super::results::{RoundReport, Statistics, WormStatistics};
    let mut app = started();
    let id = app.session().unwrap().id();
    let health = health_rows([(11, 0), (22, 10)]);
    let statistics = [WormRoundDamage {
        team: TeamId(11),
        worm: 1,
        counts: WormDamageCounts::default(),
    }];
    let mut raw = [Some(0); 17];
    raw[5] = Some(99);
    let mut report = RoundReport {
        elapsed_seconds: Some(61),
        worms: vec![WormStatistics {
            team: TeamId(11),
            worm: 1,
            name: "Synthetic".into(),
            values: Statistics::from_raw(raw),
        }],
    };
    let observation = with_statistics(&health, &statistics);
    let initial = app.round_series().unwrap().clone();
    assert!(
        app.finish_round_report(
            id,
            match_result(1),
            RoundOutcome::Winner(TeamId(22)),
            observation,
            Some(&report)
        )
        .is_err()
    );
    assert_eq!(app.screen(), Screen::Match(id));
    assert_eq!(app.round_series(), Some(&initial));
    raw[5] = Some(0);
    report.worms[0].values = Statistics::from_raw(raw);
    app.finish_round_report(
        id,
        match_result(1),
        RoundOutcome::Winner(TeamId(22)),
        observation,
        Some(&report),
    )
    .unwrap();
    assert_eq!(
        app.round_series().unwrap().rounds()[0].report(),
        Some(&report)
    );
}
