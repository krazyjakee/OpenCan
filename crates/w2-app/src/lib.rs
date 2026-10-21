//! Platform-independent application navigation and retained match selections.
//!
//! No filesystem, process, networking, rendering, threads or clock APIs are used.
//! Actual imported content, rule validation and service execution belong to callers.

use std::fmt;

mod navigation;
pub mod round_series;

pub use navigation::{
    EditorKind, FocusTarget, HomeAction, MultiplayerAction, Screen, ValidationIssue,
};

pub const MAX_DRAFT_TEAMS: usize = 128;
pub const MAX_MESSAGE_CHARS: usize = 512;

macro_rules! opaque_id {
    ($($name:ident),* $(,)?) => { $(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u64);
    )* };
}

opaque_id!(
    TeamId,
    ResourceId,
    ProfileId,
    ValidationProfileId,
    SessionId,
    ReportId
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamSelection {
    pub team: TeamId,
    pub sound_bank: Option<ResourceId>,
}

/// Imported references and explicit seed intent; no decoded game rules are implied.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchDraft {
    pub teams: Vec<TeamSelection>,
    pub options: Option<ProfileId>,
    pub weapons: Option<ProfileId>,
    pub terrain: Option<ResourceId>,
    /// None asks the caller's validator to resolve a seed, without an app RNG.
    pub seed: Option<u32>,
}

impl MatchDraft {
    fn check_structure(&self) -> Result<(), AppError> {
        if self.teams.len() > MAX_DRAFT_TEAMS {
            return Err(AppError::DraftTooLarge);
        }
        for (index, selection) in self.teams.iter().enumerate() {
            if self.teams[..index]
                .iter()
                .any(|other| other.team == selection.team)
            {
                return Err(AppError::DuplicateTeam(selection.team));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedProvenance {
    ExplicitRequest,
    ImportedRecord,
    CallerResolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedSeed {
    pub value: u32,
    pub provenance: SeedProvenance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidationAcceptance {
    pub seed: ResolvedSeed,
    pub profile: ValidationProfileId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrozenSession {
    id: SessionId,
    draft: MatchDraft,
    seed: ResolvedSeed,
    validation_profile: ValidationProfileId,
}

impl FrozenSession {
    pub fn id(&self) -> SessionId {
        self.id
    }
    pub fn draft(&self) -> &MatchDraft {
        &self.draft
    }
    pub fn seed(&self) -> ResolvedSeed {
        self.seed
    }
    pub fn validation_profile(&self) -> ValidationProfileId {
        self.validation_profile
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RematchSeed {
    ReuseResolved,
    Explicit(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchResult {
    pub report: ReportId,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NavigationEffect {
    pub stopped_session: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    InvalidTransition {
        screen: Screen,
        operation: &'static str,
    },
    DraftTooLarge,
    DuplicateTeam(TeamId),
    IdExhausted,
    Validation(ValidationIssue),
    RoundSeries(round_series::RoundSeriesError),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(issue) => write!(f, "Session validation failed: {}", issue.message()),
            Self::RoundSeries(reason) => fmt::Display::fmt(reason, f),
            _ => write!(f, "Application state error: {self:?}"),
        }
    }
}

impl std::error::Error for AppError {}

#[derive(Debug, Clone)]
struct Editor {
    kind: EditorKind,
    draft: MatchDraft,
}

#[derive(Debug, Clone)]
pub struct AppState {
    screen: Screen,
    focus: FocusTarget,
    draft: MatchDraft,
    editors: Vec<Editor>,
    session: Option<FrozenSession>,
    result: Option<MatchResult>,
    round_series: Option<round_series::RoundSeries>,
    issue: Option<ValidationIssue>,
    next_id: u64,
}

impl AppState {
    pub fn new(draft: MatchDraft) -> Result<Self, AppError> {
        draft.check_structure()?;
        Ok(Self {
            screen: Screen::Home,
            focus: FocusTarget::Home(HomeAction::LocalHotseat),
            draft,
            editors: Vec::new(),
            session: None,
            result: None,
            round_series: None,
            issue: None,
            next_id: 1,
        })
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }
    pub fn focus(&self) -> FocusTarget {
        self.focus
    }
    pub fn draft(&self) -> &MatchDraft {
        &self.draft
    }
    pub fn session(&self) -> Option<&FrozenSession> {
        self.session.as_ref()
    }
    pub fn result(&self) -> Option<MatchResult> {
        self.result
    }
    pub fn round_series(&self) -> Option<&round_series::RoundSeries> {
        self.round_series.as_ref()
    }
    fn invalid(&self, operation: &'static str) -> AppError {
        AppError::InvalidTransition {
            screen: self.screen,
            operation,
        }
    }

    fn id(&mut self) -> Result<u64, AppError> {
        let next = self.next_id.checked_add(1).ok_or(AppError::IdExhausted)?;
        let value = self.next_id;
        self.next_id = next;
        Ok(value)
    }

    pub fn activate_home(&mut self, action: HomeAction) -> Result<(), AppError> {
        if self.screen != Screen::Home {
            return Err(self.invalid("home action"));
        }
        self.issue = None;
        match action {
            HomeAction::LocalHotseat => {
                self.screen = Screen::Setup;
                self.focus = FocusTarget::Teams;
            }
            HomeAction::Multiplayer => {
                self.screen = Screen::Multiplayer;
                self.focus = FocusTarget::Multiplayer(MultiplayerAction::Host);
            }
        }
        Ok(())
    }

    pub fn replace_draft(&mut self, draft: MatchDraft) -> Result<(), AppError> {
        if self.screen != Screen::Setup {
            return Err(self.invalid("edit setup draft"));
        }
        draft.check_structure()?;
        self.draft = draft;
        self.issue = None;
        Ok(())
    }

    /// Restore Home state after a temporary uncredited demonstration. The
    /// current allocator survives, including IDs consumed by completed games.
    pub fn restore_frontend_snapshot(&mut self, snapshot: &Self) -> Result<(), AppError> {
        if self.screen != Screen::Setup
            || snapshot.screen != Screen::Home
            || self.session.is_some()
            || snapshot.session.is_some()
        {
            return Err(self.invalid("restore frontend snapshot"));
        }
        let next_id = self.next_id.max(snapshot.next_id);
        *self = snapshot.clone();
        self.next_id = next_id;
        Ok(())
    }

    pub fn open_editor(&mut self, kind: EditorKind) -> Result<(), AppError> {
        let working = match self.screen {
            Screen::Setup => self.draft.clone(),
            Screen::Editor(EditorKind::Teams) if kind == EditorKind::SoundBanks => {
                self.editors.last().unwrap().draft.clone()
            }
            _ => return Err(self.invalid("open editor")),
        };
        // Editors still consume one identity so later session IDs are unchanged.
        self.id()?;
        self.issue = None;
        self.editors.push(Editor {
            kind,
            draft: working,
        });
        self.screen = Screen::Editor(kind);
        self.focus = FocusTarget::Editor(kind);
        Ok(())
    }

    pub fn editor_draft(&self) -> Option<&MatchDraft> {
        self.editors.last().map(|editor| &editor.draft)
    }

    pub fn replace_editor_draft(&mut self, draft: MatchDraft) -> Result<(), AppError> {
        draft.check_structure()?;
        let Some(editor) = self.editors.last_mut() else {
            return Err(self.invalid("edit editor draft"));
        };
        editor.draft = draft;
        self.issue = None;
        Ok(())
    }

    fn close_editor(&mut self, commit: bool) -> Result<NavigationEffect, AppError> {
        if self.editors.is_empty() {
            return Err(self.invalid("close editor"));
        }
        let editor = self.editors.pop().unwrap();
        if commit {
            if let Some(parent) = self.editors.last_mut() {
                parent.draft = editor.draft;
            } else {
                self.draft = editor.draft;
            }
        }
        self.issue = None;
        if let Some(parent) = self.editors.last() {
            self.screen = Screen::Editor(parent.kind);
            self.focus = FocusTarget::Editor(parent.kind);
        } else {
            self.screen = Screen::Setup;
            self.focus = FocusTarget::Editor(editor.kind);
        }
        Ok(NavigationEffect::default())
    }

    pub fn commit_editor(&mut self) -> Result<NavigationEffect, AppError> {
        self.close_editor(true)
    }

    fn validation_failure(&mut self, issue: ValidationIssue) -> AppError {
        self.focus = issue.field;
        self.issue = Some(issue.clone());
        AppError::Validation(issue)
    }

    /// Freeze the draft the caller has already validated and prepared.
    pub fn start_match(
        &mut self,
        accepted: ValidationAcceptance,
    ) -> Result<&FrozenSession, AppError> {
        if self.screen != Screen::Setup {
            return Err(self.invalid("start match"));
        }
        if self
            .draft
            .seed
            .is_some_and(|seed| seed != accepted.seed.value)
        {
            return Err(self.validation_failure(ValidationIssue::new(
                FocusTarget::Seed,
                "Resolved seed differs from the requested seed.",
            )));
        }
        let id = SessionId(self.id()?);
        self.session = Some(FrozenSession {
            id,
            draft: self.draft.clone(),
            seed: accepted.seed,
            validation_profile: accepted.profile,
        });
        self.round_series = Some(round_series::RoundSeries::new(
            self.session.as_ref().unwrap(),
        ));
        self.result = None;
        self.issue = None;
        self.screen = Screen::Match(id);
        self.focus = FocusTarget::Match;
        Ok(self.session.as_ref().unwrap())
    }

    pub fn finish_match(&mut self, id: SessionId, result: MatchResult) -> Result<(), AppError> {
        self.finish_round(id, result, round_series::RoundOutcome::Unavailable)
    }

    /// Retain one authoritative terminal outcome before exposing Results.
    pub fn finish_round(
        &mut self,
        id: SessionId,
        result: MatchResult,
        outcome: round_series::RoundOutcome,
    ) -> Result<(), AppError> {
        self.finish_round_report_observation(id, result, outcome, None, None)
    }

    /// Freeze the real terminal health with the same once-only result commit.
    pub fn finish_round_health(
        &mut self,
        id: SessionId,
        result: MatchResult,
        outcome: round_series::RoundOutcome,
        health: &[round_series::TeamRoundHealth],
    ) -> Result<(), AppError> {
        self.finish_round_report_observation(
            id,
            result,
            outcome,
            Some(round_series::TerminalRoundObservation {
                health,
                statistics: None,
                series_rules: None,
                inventories: None,
                outcome_health: None,
                forced_draw: false,
            }),
            None,
        )
    }

    pub fn finish_round_observed(
        &mut self,
        id: SessionId,
        result: MatchResult,
        outcome: round_series::RoundOutcome,
        observation: round_series::TerminalRoundObservation<'_>,
    ) -> Result<(), AppError> {
        self.finish_round_report_observation(id, result, outcome, Some(observation), None)
    }

    pub fn finish_round_report(
        &mut self,
        id: SessionId,
        result: MatchResult,
        outcome: round_series::RoundOutcome,
        observation: round_series::TerminalRoundObservation<'_>,
        report: Option<&round_series::results::RoundReport>,
    ) -> Result<(), AppError> {
        self.finish_round_report_observation(id, result, outcome, Some(observation), report)
    }

    fn finish_round_report_observation(
        &mut self,
        id: SessionId,
        result: MatchResult,
        outcome: round_series::RoundOutcome,
        observation: Option<round_series::TerminalRoundObservation<'_>>,
        report: Option<&round_series::results::RoundReport>,
    ) -> Result<(), AppError> {
        if self.screen != Screen::Match(id) {
            return Err(self.invalid("finish match"));
        }
        let series = self.round_series.as_mut().ok_or(AppError::RoundSeries(
            round_series::RoundSeriesError::MissingSeries,
        ))?;
        let session = self.session.as_ref().ok_or(AppError::RoundSeries(
            round_series::RoundSeriesError::SessionMismatch,
        ))?;
        // Without a report, a health-only observation has always been retained
        // as a settled round: its forced-draw flag is not honoured.
        let observation = observation.map(|observation| {
            let health_only = report.is_none()
                && observation.statistics.is_none()
                && observation.series_rules.is_none()
                && observation.inventories.is_none()
                && observation.outcome_health.is_none();
            round_series::TerminalRoundObservation {
                forced_draw: observation.forced_draw && !health_only,
                ..observation
            }
        });
        series
            .accept_terminal(session, result, outcome, observation, report)
            .map_err(AppError::RoundSeries)?;
        self.result = Some(result);
        self.screen = Screen::Results(id);
        self.focus = FocusTarget::Results;
        Ok(())
    }

    /// Prepare/validate a continuation without destroying Results on any failure.
    /// Seed resolution is explicit; this application layer draws no random value.
    pub fn continue_round(
        &mut self,
        choice: RematchSeed,
        accepted: ValidationAcceptance,
    ) -> Result<&FrozenSession, AppError> {
        if !matches!(self.screen, Screen::Results(_)) {
            return Err(self.invalid("continue round"));
        }
        self.round_series
            .as_ref()
            .ok_or(AppError::RoundSeries(
                round_series::RoundSeriesError::MissingSeries,
            ))?
            .continuation_allowed()
            .map_err(AppError::RoundSeries)?;
        let current = self.session.as_ref().ok_or(AppError::RoundSeries(
            round_series::RoundSeriesError::SessionMismatch,
        ))?;
        let mut draft = current.draft.clone();
        let seed = match choice {
            RematchSeed::ReuseResolved => current.seed.value,
            RematchSeed::Explicit(seed) => seed,
        };
        draft.seed = Some(seed);
        if accepted.seed.value != seed {
            let issue = ValidationIssue::new(
                FocusTarget::Seed,
                "Resolved seed differs from the requested seed.",
            );
            self.issue = Some(issue.clone());
            return Err(AppError::Validation(issue));
        }
        let next_id = self.next_id.checked_add(1).ok_or(AppError::IdExhausted)?;
        let session = FrozenSession {
            id: SessionId(self.next_id),
            draft: draft.clone(),
            seed: accepted.seed,
            validation_profile: accepted.profile,
        };
        let series = self
            .round_series
            .as_ref()
            .ok_or(AppError::RoundSeries(
                round_series::RoundSeriesError::MissingSeries,
            ))?
            .continued(&session, choice)
            .map_err(AppError::RoundSeries)?;
        self.next_id = next_id;
        self.draft = draft;
        self.session = Some(session);
        self.round_series = Some(series);
        self.result = None;
        self.issue = None;
        self.screen = Screen::Match(self.session.as_ref().unwrap().id());
        self.focus = FocusTarget::Match;
        Ok(self.session.as_ref().unwrap())
    }

    pub fn back(&mut self) -> Result<NavigationEffect, AppError> {
        match self.screen {
            Screen::Editor(_) => return self.close_editor(false),
            Screen::Multiplayer => {
                self.screen = Screen::Home;
                self.focus = FocusTarget::Home(HomeAction::Multiplayer);
            }
            Screen::Setup => {
                self.screen = Screen::Home;
                self.focus = FocusTarget::Home(HomeAction::LocalHotseat);
            }
            Screen::Match(id) | Screen::Results(id) => {
                self.screen = Screen::Setup;
                self.focus = FocusTarget::Teams;
                self.session = None;
                self.result = None;
                self.issue = None;
                return Ok(NavigationEffect {
                    stopped_session: Some(id),
                });
            }
            Screen::Home => return Err(self.invalid("back")),
        }
        self.issue = None;
        Ok(NavigationEffect::default())
    }
}

#[cfg(test)]
mod tests;
