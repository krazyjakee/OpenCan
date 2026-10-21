use super::*;

fn draft() -> MatchDraft {
    MatchDraft {
        teams: vec![TeamSelection {
            team: TeamId(1),
            sound_bank: Some(ResourceId(3)),
        }],
        options: Some(ProfileId(4)),
        weapons: Some(ProfileId(5)),
        terrain: Some(ResourceId(6)),
        seed: None,
    }
}

// Synthetic caller acceptance only: this is not an original game validator or RNG.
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
        profile: ValidationProfileId(8),
    }
}

fn setup() -> AppState {
    let mut app = AppState::new(draft()).unwrap();
    app.activate_home(HomeAction::LocalHotseat).unwrap();
    app
}

#[test]
fn multiplayer_is_reachable_and_distinct() {
    let original = draft();
    let mut app = AppState::new(original.clone()).unwrap();
    app.activate_home(HomeAction::Multiplayer).unwrap();
    assert_eq!(app.screen(), Screen::Multiplayer);
    assert_eq!(
        app.focus(),
        FocusTarget::Multiplayer(MultiplayerAction::Host)
    );
    app.back().unwrap();
    assert_eq!(app.screen(), Screen::Home);
    assert_eq!(app.focus(), FocusTarget::Home(HomeAction::Multiplayer));
    assert_eq!(app.draft(), &original);
    app.activate_home(HomeAction::LocalHotseat).unwrap();
    assert_eq!(app.screen(), Screen::Setup);
    let mut app = AppState::new(MatchDraft::default()).unwrap();
    app.activate_home(HomeAction::Multiplayer).unwrap();
    assert_eq!(app.screen(), Screen::Multiplayer); // No executable/asset gate.
}

#[test]
fn editor_cancel_retains_previous_draft_and_commit_applies_explicit_changes() {
    let mut app = setup();
    let original = app.draft().clone();
    app.open_editor(EditorKind::Terrain).unwrap();
    let mut edited = app.editor_draft().unwrap().clone();
    edited.terrain = Some(ResourceId(99));
    app.replace_editor_draft(edited.clone()).unwrap();
    assert_eq!(app.draft(), &original);
    app.back().unwrap();
    assert_eq!(app.draft(), &original);
    app.open_editor(EditorKind::Terrain).unwrap();
    app.replace_editor_draft(edited.clone()).unwrap();
    app.commit_editor().unwrap();
    assert_eq!(app.draft(), &edited);
    assert_eq!(app.screen(), Screen::Setup);
}

#[test]
fn nested_bank_editor_returns_to_unsaved_teams_and_parent_cancel_rolls_back() {
    let mut app = setup();
    let original = app.draft().clone();
    for commit_parent in [false, true] {
        app.open_editor(EditorKind::Teams).unwrap();
        app.open_editor(EditorKind::SoundBanks).unwrap();
        let mut edited = app.editor_draft().unwrap().clone();
        edited.teams[0].sound_bank = Some(ResourceId(90));
        app.replace_editor_draft(edited.clone()).unwrap();
        app.commit_editor().unwrap();
        assert_eq!(app.screen(), Screen::Editor(EditorKind::Teams));
        assert_eq!(app.editor_draft(), Some(&edited));
        assert_eq!(app.draft(), &original);
        if commit_parent {
            app.commit_editor().unwrap();
            assert_eq!(app.draft(), &edited);
        } else {
            app.back().unwrap();
            assert_eq!(app.draft(), &original);
        }
    }
}

#[test]
fn freeze_is_immutable_and_results_return_preserves_editable_seed_intent() {
    let mut original = draft();
    let mut app = AppState::new(original.clone()).unwrap();
    app.activate_home(HomeAction::LocalHotseat).unwrap();
    let frozen = app.start_match(accept(app.draft())).unwrap().clone();
    original.terrain = Some(ResourceId(999));
    assert_eq!(frozen.draft().terrain, Some(ResourceId(6)));
    assert_eq!(frozen.seed().value, 7);
    assert_eq!(frozen.validation_profile(), ValidationProfileId(8));
    assert!(matches!(
        app.replace_draft(original),
        Err(AppError::InvalidTransition { .. })
    ));
    assert!(
        app.finish_match(
            SessionId(frozen.id().0 + 1),
            MatchResult {
                report: ReportId(9)
            }
        )
        .is_err()
    );
    app.finish_match(
        frozen.id(),
        MatchResult {
            report: ReportId(9),
        },
    )
    .unwrap();
    assert_eq!(app.screen(), Screen::Results(frozen.id()));
    assert_eq!(
        app.result(),
        Some(MatchResult {
            report: ReportId(9)
        })
    );
    let effect = app.back().unwrap();
    assert_eq!(effect.stopped_session, Some(frozen.id()));
    assert_eq!(app.screen(), Screen::Setup);
    assert_eq!(app.draft(), &draft());
    assert_eq!(app.draft().seed, None); // No implicit copy of resolved seed.
    assert!(app.session().is_none());
}

#[test]
fn validator_cannot_silently_replace_an_explicit_session_seed() {
    let mut app = setup();
    let mut requested = app.draft().clone();
    requested.seed = Some(3);
    app.replace_draft(requested.clone()).unwrap();
    let wrong = ValidationAcceptance {
        seed: ResolvedSeed {
            value: 2,
            provenance: SeedProvenance::CallerResolved,
        },
        profile: ValidationProfileId(1),
    };
    assert!(matches!(
        app.start_match(wrong),
        Err(AppError::Validation(_))
    ));
    assert_eq!(app.focus(), FocusTarget::Seed);
    assert_eq!(app.draft(), &requested);
    assert_eq!(app.screen(), Screen::Setup);
}

#[test]
fn draft_budgets_and_duplicate_ids_are_structural_not_original_team_rules() {
    let mut duplicate = draft();
    duplicate.teams.push(duplicate.teams[0].clone());
    assert!(matches!(
        AppState::new(duplicate),
        Err(AppError::DuplicateTeam(TeamId(1)))
    ));
    let mut excessive = draft();
    excessive.teams = (0..=MAX_DRAFT_TEAMS)
        .map(|index| TeamSelection {
            team: TeamId(index as u64),
            sound_bank: None,
        })
        .collect();
    assert!(matches!(
        AppState::new(excessive),
        Err(AppError::DraftTooLarge)
    ));
    let issue = ValidationIssue::new(FocusTarget::General, &"x".repeat(MAX_MESSAGE_CHARS + 1));
    assert_eq!(issue.message().len(), MAX_MESSAGE_CHARS);
}
