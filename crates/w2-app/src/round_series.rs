//! Retained round transactions and the verified original two-win default.
//!
//! Outcomes come from the authoritative match owner. Report-only adapters do
//! not admit series rules merely by supplying a history entry or a STAT word.

pub mod results;
use crate::{FrozenSession, MatchDraft, MatchResult, RematchSeed, SessionId, TeamId};
use std::fmt;

mod inventory;
pub use inventory::{TeamRoundInventory, physical_inventory_baseline};

/// Application storage bound, not an original rule or a winning threshold.
pub const MAX_RETAINED_ROUNDS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundOutcome {
    Winner(TeamId),
    Draw,
    /// The legacy report-only API supplies no authoritative outcome.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundSeedPolicy {
    Initial,
    Continue(RematchSeed),
}

/// Immutable terminal observation from the same authoritative match owner.
/// Remaining health is not a score or a kill count. The admitted original
/// series profile checks it against the authoritative settled round outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamRoundHealth {
    pub team: TeamId,
    pub remaining: i32,
}

/// Per-worm accounting from committed removed-health notifications. These are
/// observations of the recovered4157d0 branches, not requested weapon damage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WormDamageCounts {
    /// Actual removed-health amount accumulated for the victim, not healing.
    pub received: i32,
    pub other_team_removed: i32,
    pub same_team_removed: i32,
    pub other_team_zero_health: i32,
    pub same_team_zero_health: i32,
}

impl WormDamageCounts {
    fn wrapping_merge(self, other: Self) -> Self {
        Self {
            received: self.received.wrapping_add(other.received),
            other_team_removed: self
                .other_team_removed
                .wrapping_add(other.other_team_removed),
            same_team_removed: self.same_team_removed.wrapping_add(other.same_team_removed),
            other_team_zero_health: self
                .other_team_zero_health
                .wrapping_add(other.other_team_zero_health),
            same_team_zero_health: self
                .same_team_zero_health
                .wrapping_add(other.same_team_zero_health),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WormRoundDamage {
    pub team: TeamId,
    /// The checked one-based physical worm identity, not a displayed name.
    pub worm: u8,
    pub counts: WormDamageCounts,
}

/// Frontend149 slider1034 admits1..9;479683 copies it into GAME+c51.
/// This frontend series policy is separate from a round's simulation rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OriginalVictoryTarget(u8);

impl OriginalVictoryTarget {
    pub const DEFAULT: Self = Self(2);
    pub const fn new(value: u8) -> Option<Self> {
        if value >= 1 && value <= 9 {
            Some(Self(value))
        } else {
            None
        }
    }
    pub const fn get(self) -> u8 {
        self.0
    }
}
impl Default for OriginalVictoryTarget {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalSeriesRules {
    DefaultTwoWins,
    /// A checked ordinary local Setup value, retaining the original default
    /// profile's identity when the selected target is two.
    LocalWins(OriginalVictoryTarget),
    ///475108 writes GAMEc51=1 for the original mission launch.
    MissionOneWin,
}

impl OriginalSeriesRules {
    pub const fn normal(target: OriginalVictoryTarget) -> Self {
        if target.get() == 2 {
            Self::DefaultTwoWins
        } else {
            Self::LocalWins(target)
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TerminalRoundObservation<'a> {
    pub health: &'a [TeamRoundHealth],
    pub statistics: Option<&'a [WormRoundDamage]>,
    pub series_rules: Option<OriginalSeriesRules>,
    pub inventories: Option<&'a [TeamRoundInventory]>,
    ///Actual4159d0 controller queries; real health above remains unfiltered.
    pub outcome_health: Option<&'a [TeamRoundHealth]>,
    /// Confirmed original match-menu Draw ends a round with actual health
    /// intact. This explicit observation cannot turn a winner into a draw.
    pub forced_draw: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundEndReason {
    Settled,
    ForcedDraw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeriesTeamProgress {
    pub team: TeamId,
    /// Original row+4 is a wrapping signed32-bit counter, distinct from the
    /// selected GAME entry's independent8-bit update.
    pub wins: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedRound {
    session: FrozenSession,
    result: MatchResult,
    outcome: RoundOutcome,
    seed_policy: RoundSeedPolicy,
    team_health: Option<Vec<TeamRoundHealth>>,
    damage_statistics: Option<Vec<WormRoundDamage>>,
    inventories: Option<Vec<TeamRoundInventory>>,
    outcome_health: Option<Vec<TeamRoundHealth>>,
    end_reason: RoundEndReason,
    report: Option<results::RoundReport>,
}

impl CompletedRound {
    pub fn session(&self) -> &FrozenSession {
        &self.session
    }
    pub fn result(&self) -> MatchResult {
        self.result
    }
    pub fn outcome(&self) -> RoundOutcome {
        self.outcome
    }
    pub fn seed_policy(&self) -> RoundSeedPolicy {
        self.seed_policy
    }
    /// Report-only compatibility callers supply no health observation.
    pub fn team_health(&self) -> Option<&[TeamRoundHealth]> {
        self.team_health.as_deref()
    }
    pub fn damage_statistics(&self) -> Option<&[WormRoundDamage]> {
        self.damage_statistics.as_deref()
    }
    pub fn inventories(&self) -> Option<&[TeamRoundInventory]> {
        self.inventories.as_deref()
    }
    pub fn outcome_health(&self) -> Option<&[TeamRoundHealth]> {
        self.outcome_health.as_deref()
    }
    pub fn report(&self) -> Option<&results::RoundReport> {
        self.report.as_ref()
    }
    pub fn end_reason(&self) -> RoundEndReason {
        self.end_reason
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesScoring {
    /// This adapter has not supplied a verified series profile.
    Unavailable,
    OriginalDefaultTwoWins {
        winner: Option<TeamId>,
    },
    OriginalMissionOneWin {
        winner: Option<TeamId>,
    },
    OriginalLocalWins {
        required: OriginalVictoryTarget,
        winner: Option<TeamId>,
    },
}

impl SeriesScoring {
    pub fn winner(self) -> Option<TeamId> {
        match self {
            Self::Unavailable => None,
            Self::OriginalDefaultTwoWins { winner }
            | Self::OriginalMissionOneWin { winner }
            | Self::OriginalLocalWins { winner, .. } => winner,
        }
    }
    /// Ordinary local target only; missions retain their separate launch rule.
    pub fn normal_target(self) -> Option<OriginalVictoryTarget> {
        match self {
            Self::OriginalDefaultTwoWins { .. } => Some(OriginalVictoryTarget::DEFAULT),
            Self::OriginalLocalWins { required, .. } => Some(required),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoundSeriesError {
    MissingSeries,
    HistoryFull,
    NoCompletedRound,
    SessionMismatch,
    AlreadyCompleted(SessionId),
    SetupChanged,
    UnknownWinner(TeamId),
    HealthRosterMismatch,
    StatisticsRosterMismatch,
    InventoryRosterMismatch,
    OutcomeHealthRosterMismatch,
    SeriesProfileChanged,
    SeriesOutcomeMismatch,
    SeriesComplete(TeamId),
}

impl fmt::Display for RoundSeriesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingSeries => f.write_str("The retained round series is absent."),
            Self::HistoryFull => f.write_str("The retained round history is full. Return to setup to start a new series."),
            Self::NoCompletedRound => f.write_str("Complete the current round before continuing."),
            Self::SessionMismatch => f.write_str("The result belongs to a different round."),
            Self::AlreadyCompleted(_) => f.write_str("This round result has already been retained."),
            Self::SetupChanged => f.write_str("The next round changed the retained teams or match settings."),
            Self::UnknownWinner(_) => f.write_str("The round winner is not a selected team."),
            Self::HealthRosterMismatch => f.write_str("The completed health observations do not match the selected teams."),
            Self::StatisticsRosterMismatch => f.write_str("The completed statistics contain an unknown or repeated worm identity."),
            Self::InventoryRosterMismatch => f.write_str("The completed inventory does not match the selected teams."),
            Self::OutcomeHealthRosterMismatch => f.write_str("The completed eligibility queries do not match the selected teams."),
            Self::SeriesProfileChanged => f.write_str("The completed round changed the verified series rules."),
            Self::SeriesOutcomeMismatch => f.write_str("The completed outcome and health do not match the supported settled series profile."),
            Self::SeriesComplete(_) => f.write_str("The series winner is decided. Return to setup to start a new series."),
        }
    }
}

impl std::error::Error for RoundSeriesError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundSeries {
    initial: FrozenSession,
    current: SessionId,
    seed_policy: RoundSeedPolicy,
    rounds: Vec<CompletedRound>,
    rules: Option<OriginalSeriesRules>,
    progress: Vec<SeriesTeamProgress>,
}

fn same_setup(left: &MatchDraft, right: &MatchDraft) -> bool {
    left.teams == right.teams
        && left.options == right.options
        && left.weapons == right.weapons
        && left.terrain == right.terrain
}

impl RoundSeries {
    pub(crate) fn new(session: &FrozenSession) -> Self {
        Self {
            initial: session.clone(),
            current: session.id(),
            seed_policy: RoundSeedPolicy::Initial,
            rounds: Vec::new(),
            rules: None,
            progress: session
                .draft()
                .teams
                .iter()
                .map(|selection| SeriesTeamProgress {
                    team: selection.team,
                    wins: 0,
                })
                .collect(),
        }
    }

    pub fn initial_session(&self) -> &FrozenSession {
        &self.initial
    }
    pub fn current_session(&self) -> SessionId {
        self.current
    }
    pub fn rounds(&self) -> &[CompletedRound] {
        &self.rounds
    }
    pub fn scoring(&self) -> SeriesScoring {
        match self.rules {
            None => SeriesScoring::Unavailable,
            Some(OriginalSeriesRules::MissionOneWin) => SeriesScoring::OriginalMissionOneWin {
                winner: self
                    .progress
                    .iter()
                    .find(|row| row.wins >= 1)
                    .map(|row| row.team),
            },
            Some(OriginalSeriesRules::LocalWins(required)) => SeriesScoring::OriginalLocalWins {
                required,
                winner: self
                    .progress
                    .iter()
                    .find(|row| row.wins >= i32::from(required.get()))
                    .map(|row| row.team),
            },
            Some(OriginalSeriesRules::DefaultTwoWins) => SeriesScoring::OriginalDefaultTwoWins {
                winner: self
                    .progress
                    .iter()
                    .find(|row| row.wins >= 2)
                    .map(|row| row.team),
            },
        }
    }
    pub fn progress(&self) -> Option<&[SeriesTeamProgress]> {
        self.rules.map(|_| self.progress.as_slice())
    }

    /// Fold only the actually observed, identical per-worm row sets. The five
    /// recovered48b02d numeric fields use wrapping addition. A missing round or
    /// changed observation roster is unavailable, never implicit zero damage.
    pub fn observed_damage_totals(&self) -> Option<Vec<WormRoundDamage>> {
        let mut rounds = self.rounds.iter();
        let mut totals = rounds.next()?.damage_statistics()?.to_vec();
        for round in rounds {
            let observed = round.damage_statistics()?;
            if totals.len() != observed.len()
                || totals
                    .iter()
                    .zip(observed)
                    .any(|(total, row)| total.team != row.team || total.worm != row.worm)
            {
                return None;
            }
            for (total, row) in totals.iter_mut().zip(observed) {
                total.counts = total.counts.wrapping_merge(row.counts);
            }
        }
        Some(totals)
    }

    /// Reject a completed series before any next-runtime preparation or seed
    /// validation. This borrows retained results and consumes no session ID.
    pub fn continuation_allowed(&self) -> Result<(), RoundSeriesError> {
        if let Some(winner) = self.scoring().winner() {
            return Err(RoundSeriesError::SeriesComplete(winner));
        }
        if self.rounds.last().map(|round| round.session.id()) != Some(self.current) {
            return Err(RoundSeriesError::NoCompletedRound);
        }
        if self.rounds.len() == MAX_RETAINED_ROUNDS {
            return Err(RoundSeriesError::HistoryFull);
        }
        Ok(())
    }

    pub(crate) fn accept_terminal(
        &mut self,
        session: &FrozenSession,
        result: MatchResult,
        outcome: RoundOutcome,
        observation: Option<TerminalRoundObservation<'_>>,
        report: Option<&results::RoundReport>,
    ) -> Result<(), RoundSeriesError> {
        let report = report
            .map(|report| report.freeze(session.draft()))
            .transpose()?;
        if let Some(report) = &report
            && let Some(statistics) = observation.and_then(|observation| observation.statistics)
            && (report.worms.len() != statistics.len()
                || statistics.iter().any(|counts| {
                    report
                        .worms
                        .iter()
                        .find(|row| row.team == counts.team && row.worm == counts.worm)
                        .is_none_or(|row| {
                            let raw = row.values.0;
                            raw[3] != Some(counts.counts.received)
                                || raw[4] != Some(counts.counts.other_team_zero_health)
                                || raw[5] != Some(counts.counts.other_team_removed)
                                || raw[6] != Some(counts.counts.same_team_zero_health)
                                || raw[7] != Some(counts.counts.same_team_removed)
                        })
                }))
        {
            return Err(RoundSeriesError::StatisticsRosterMismatch);
        }
        let health = observation.map(|observation| observation.health);
        let statistics = observation.and_then(|observation| observation.statistics);
        let rules = observation.and_then(|observation| observation.series_rules);
        let forced_draw = observation.is_some_and(|observation| observation.forced_draw);
        if session.id() != self.current {
            return Err(RoundSeriesError::SessionMismatch);
        }
        if self
            .rounds
            .iter()
            .any(|round| round.session.id() == session.id())
        {
            return Err(RoundSeriesError::AlreadyCompleted(session.id()));
        }
        if !same_setup(session.draft(), self.initial.draft())
            || session.validation_profile() != self.initial.validation_profile()
        {
            return Err(RoundSeriesError::SetupChanged);
        }
        if let RoundOutcome::Winner(team) = outcome
            && !session
                .draft()
                .teams
                .iter()
                .any(|selection| selection.team == team)
        {
            return Err(RoundSeriesError::UnknownWinner(team));
        }
        if self.rounds.len() == MAX_RETAINED_ROUNDS {
            return Err(RoundSeriesError::HistoryFull);
        }
        // Check every identity before committing Results, and freeze in the
        // accepted setup order. Do not recalculate an outcome from these values.
        let team_health = if let Some(health) = health {
            if health.len() != session.draft().teams.len()
                || health
                    .iter()
                    .enumerate()
                    .any(|(index, row)| health[..index].iter().any(|prior| prior.team == row.team))
            {
                return Err(RoundSeriesError::HealthRosterMismatch);
            }
            Some(
                session
                    .draft()
                    .teams
                    .iter()
                    .map(|selection| {
                        health
                            .iter()
                            .find(|row| row.team == selection.team)
                            .copied()
                            .ok_or(RoundSeriesError::HealthRosterMismatch)
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            )
        } else {
            None
        };
        let inventories = inventory::freeze_inventories(
            session.draft(),
            observation.and_then(|observation| observation.inventories),
        )?;
        let outcome_health = inventory::freeze_outcome_health(
            session.draft(),
            team_health.as_deref(),
            observation.and_then(|observation| observation.outcome_health),
        )?;
        if forced_draw && (outcome != RoundOutcome::Draw || team_health.is_none()) {
            return Err(RoundSeriesError::SeriesOutcomeMismatch);
        }
        //The normal controller43b8f0/446a60 settles both win/draw into mode3.
        //Frontend42e1d4 chooses the first eligible nonzero-health team; a
        //normal all-dead draw therefore changes no counter. The modern match
        //remains outcome owner; reject mismatched observations atomically.
        if (!self.rounds.is_empty() || self.rules.is_some()) && self.rules != rules {
            return Err(RoundSeriesError::SeriesProfileChanged);
        }
        if rules.is_some() {
            let rows = outcome_health
                .as_ref()
                .or(team_health.as_ref())
                .ok_or(RoundSeriesError::SeriesOutcomeMismatch)?;
            let valid = match outcome {
                RoundOutcome::Winner(winner) => rows.iter().all(|row| {
                    if row.team == winner {
                        row.remaining > 0
                    } else {
                        row.remaining == 0
                    }
                }),
                RoundOutcome::Draw => forced_draw || rows.iter().all(|row| row.remaining == 0),
                RoundOutcome::Unavailable => false,
            };
            if !valid {
                return Err(RoundSeriesError::SeriesOutcomeMismatch);
            }
        }
        let damage_statistics = if let Some(statistics) = statistics {
            if statistics.len() > session.draft().teams.len() * 8
                || statistics.iter().enumerate().any(|(index, row)| {
                    !(1..=8).contains(&row.worm)
                        || !session
                            .draft()
                            .teams
                            .iter()
                            .any(|team| team.team == row.team)
                        || statistics[..index]
                            .iter()
                            .any(|prior| prior.team == row.team && prior.worm == row.worm)
                })
            {
                return Err(RoundSeriesError::StatisticsRosterMismatch);
            }
            let mut rows = statistics.to_vec();
            rows.sort_by_key(|row| {
                (
                    session
                        .draft()
                        .teams
                        .iter()
                        .position(|team| team.team == row.team)
                        .expect("checked selected team"),
                    row.worm,
                )
            });
            Some(rows)
        } else {
            None
        };
        let mut progress = self.progress.clone();
        if rules.is_some()
            && let RoundOutcome::Winner(winner) = outcome
        {
            let row = progress
                .iter_mut()
                .find(|row| row.team == winner)
                .ok_or(RoundSeriesError::UnknownWinner(winner))?;
            row.wins = row.wins.wrapping_add(1);
        }
        self.rounds.push(CompletedRound {
            session: session.clone(),
            result,
            outcome,
            seed_policy: self.seed_policy,
            team_health,
            damage_statistics,
            report,
            inventories,
            outcome_health,
            end_reason: if forced_draw {
                RoundEndReason::ForcedDraw
            } else {
                RoundEndReason::Settled
            },
        });
        self.rules = rules;
        self.progress = progress;
        Ok(())
    }

    /// Build before navigation commits. Failure preserves the complete old series.
    pub(crate) fn continued(
        &self,
        session: &FrozenSession,
        choice: RematchSeed,
    ) -> Result<Self, RoundSeriesError> {
        self.continuation_allowed()?;
        if session.id() == self.current
            || self
                .rounds
                .iter()
                .any(|round| round.session.id() == session.id())
        {
            return Err(RoundSeriesError::SessionMismatch);
        }
        if !same_setup(session.draft(), self.initial.draft())
            || session.validation_profile() != self.initial.validation_profile()
        {
            return Err(RoundSeriesError::SetupChanged);
        }
        let mut next = self.clone();
        next.current = session.id();
        next.seed_policy = RoundSeedPolicy::Continue(choice);
        Ok(next)
    }
}

#[cfg(test)]
mod tests;
