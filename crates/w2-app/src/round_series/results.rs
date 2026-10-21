//! Immutable original Results numeric rows. Arithmetic is the recovered
//! frontend48b0b4/48b02d arithmetic, never a gameplay or series scoring rule.
use super::{RoundSeries, RoundSeriesError};
use crate::{MatchDraft, TeamId};
use core::cmp::Ordering;

/// Frontend numeric DWORDs28..94. Missing producer observations propagate;
/// compatibility callers cannot turn an unavailable report into zero scores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Statistics(pub [Option<i32>; 28]);

impl Statistics {
    pub fn from_raw(raw: [Option<i32>; 17]) -> Self {
        let mut words = [None; 28];
        words[..17].copy_from_slice(&raw);
        let div = raw[9].map(|value| if value == 0 { 10 } else { value });
        let quotient = raw[5]
            .zip(raw[7])
            .zip(div)
            .and_then(|((other, same), divisor)| other.wrapping_sub(same).checked_div(divisor));
        words[17] = quotient
            .zip(raw[4])
            .zip(div)
            .map(|((q, kills), d)| q.wrapping_mul(kills).wrapping_mul(d));
        words[18] = raw[15]
            .zip(raw[16])
            .map(|(kills, damage)| kills.wrapping_mul(kills).wrapping_mul(damage));
        words[19] = raw[13].zip(raw[10]).map(|(a, b)| a.wrapping_add(b));
        words[20] = raw[5]
            .zip(raw[7])
            .zip(raw[4])
            .zip(words[19])
            .map(|(((a, b), kills), c)| {
                a.wrapping_add(b)
                    .wrapping_mul(kills)
                    .wrapping_sub(c.wrapping_mul(10))
            });
        words[21] = raw[11];
        words[22] = raw[12];
        words[23] = raw[14];
        words[24] = raw[5].zip(div).and_then(|(a, d)| a.checked_div(d));
        words[25] = raw[7];
        words[26] = raw[14];
        words[27] = raw[5]
            .zip(raw[4])
            .zip(raw[11])
            .zip(words[19])
            .map(|(((a, kills), c), d)| a.wrapping_mul(kills).wrapping_mul(c).wrapping_sub(d));
        Self(words)
    }

    ///48b02d adds every cell except the coupled best-shot pair. A new pair
    ///replaces the old pair only when BOTH incoming signed values are greater.
    pub fn merge(&mut self, other: Self) {
        let pair = self.0[15].zip(self.0[16]).zip(other.0[15].zip(other.0[16]));
        for (index, (total, value)) in self.0.iter_mut().zip(other.0).enumerate() {
            if index != 15 && index != 16 {
                *total = total.zip(value).map(|(a, b)| a.wrapping_add(b));
            }
        }
        match pair {
            Some(((a, b), (c, d))) if c > a && d > b => {
                self.0[15] = Some(c);
                self.0[16] = Some(d);
            }
            None => {
                self.0[15] = None;
                self.0[16] = None;
            }
            _ => {}
        }
    }

    ///48af27/48af9e compare the full signed remaining-health word30 only.
    ///Missing observations are not zero, and kills/damage never break a tie.
    pub fn health_cmp(self, other: Self) -> Option<Ordering> {
        Some(self.0[2]?.cmp(&other.0[2]?))
    }

    /// Original48af4b compares opposing zero-health outcomes then damage.
    pub fn rank_key(self) -> Option<(i32, i32)> {
        self.0[4].zip(self.0[5])
    }
}

///Explicit read-only Results ordering; neither choice changes series scores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatisticsRanking {
    Health,
    KillsThenDamage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WormStatistics {
    pub team: TeamId,
    pub worm: u8,
    pub name: String,
    pub values: Statistics,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundReport {
    /// Signed seconds, as serialized from shared270/1000, never wall time.
    pub elapsed_seconds: Option<i32>,
    pub worms: Vec<WormStatistics>,
}

impl RoundReport {
    pub(super) fn freeze(&self, draft: &MatchDraft) -> Result<Self, RoundSeriesError> {
        if self.worms.len() > draft.teams.len() * 8
            || self.worms.iter().enumerate().any(|(i, row)| {
                !(1..=8).contains(&row.worm)
                    || row.name.len() > 1024
                    || !draft.teams.iter().any(|team| team.team == row.team)
                    || self.worms[..i]
                        .iter()
                        .any(|other| other.team == row.team && other.worm == row.worm)
            })
        {
            return Err(RoundSeriesError::StatisticsRosterMismatch);
        }
        let mut report = self.clone();
        report.worms.sort_by_key(|row| {
            (
                draft
                    .teams
                    .iter()
                    .position(|team| team.team == row.team)
                    .expect("checked report team"),
                row.worm,
            )
        });
        Ok(report)
    }

    pub fn team_totals(&self, team: TeamId) -> Option<Statistics> {
        let mut rows = self.worms.iter().filter(|row| row.team == team);
        let first = rows.next()?;
        let mut total = Statistics([Some(0); 28]);
        total.merge(first.values);
        for row in rows {
            total.merge(row.values);
        }
        Some(total)
    }

    ///42dedc/42f26e reset the ranked destination before42f136 inserts each
    ///team. Its strict483edd comparator orders signed wins, then aggregate
    ///opposing kills/damage. Equal keys retain their original team order.
    ///Portable rows replace native copy/swap slots; no native layout is used.
    pub fn ranked_teams(&self, teams: &[(TeamId, i32)]) -> Option<Vec<(TeamId, Statistics)>> {
        if teams.len() > 6
            || teams
                .iter()
                .enumerate()
                .any(|(index, (team, _))| teams[..index].iter().any(|(other, _)| other == team))
        {
            return None;
        }
        let mut ranked = Vec::with_capacity(teams.len());
        for &(team, wins) in teams {
            self.team_rows(team)?;
            let values = self.team_totals(team)?;
            let (kills, damage) = values.rank_key()?;
            let key = (wins, kills, damage);
            let at = ranked
                .iter()
                .position(|(_, existing)| key > *existing)
                .unwrap_or(ranked.len());
            ranked.insert(at, ((team, values), key));
        }
        Some(ranked.into_iter().map(|(row, _)| row).collect())
    }

    ///Rank borrowed physical worm rows without copying or mutating history.
    ///Health uses48af27/48af9e's signed word30; the alternative is48af4b.
    ///Strict insertion preserves first-equal identity, including duplicate names.
    pub fn ranked_worms(
        &self,
        teams: &[TeamId],
        ranking: StatisticsRanking,
    ) -> Option<Vec<&WormStatistics>> {
        if teams.len() > 6
            || teams
                .iter()
                .enumerate()
                .any(|(index, team)| teams[..index].contains(team))
        {
            return None;
        }
        let mut ranked = Vec::with_capacity(teams.len() * 8);
        for &team in teams {
            for row in self.team_rows(team)? {
                let key = match ranking {
                    StatisticsRanking::Health => (row.values.0[2]?, 0),
                    StatisticsRanking::KillsThenDamage => row.values.rank_key()?,
                };
                let at = ranked
                    .iter()
                    .position(|(existing, existing_key): &(&WormStatistics, (i32, i32))| {
                        match ranking {
                            StatisticsRanking::Health => {
                                row.values.health_cmp(existing.values) == Some(Ordering::Greater)
                            }
                            StatisticsRanking::KillsThenDamage => key > *existing_key,
                        }
                    })
                    .unwrap_or(ranked.len());
                ranked.insert(at, (row, key));
            }
        }
        Some(ranked.into_iter().map(|(row, _)| row).collect())
    }

    ///48461c/484727 select a worm for the chosen statistic, seeded from the
    ///first actual team row. Strict comparison retains its first equal worm.
    ///This is not a zero-seeded cross-team award or a sorted-name lookup.
    pub fn selected_worm(
        &self,
        team: TeamId,
        column: usize,
        minimum: bool,
    ) -> Option<&WormStatistics> {
        if column >= 28 {
            return None;
        }
        let rows = self.team_rows(team)?;
        let mut selected = *rows.first()?;
        let mut value = selected.values.0[column]?;
        for &row in &rows[1..] {
            let candidate = row.values.0[column]?;
            if (minimum && candidate < value) || (!minimum && candidate > value) {
                selected = row;
                value = candidate;
            }
        }
        Some(selected)
    }

    fn team_rows(&self, team: TeamId) -> Option<Vec<&WormStatistics>> {
        let rows: Vec<_> = self
            .worms
            .iter()
            .filter(|row| row.team == team)
            .take(9)
            .collect();
        if rows.is_empty()
            || rows.len() > 8
            || rows.iter().enumerate().any(|(index, row)| {
                !(1..=8).contains(&row.worm)
                    || rows[..index].iter().any(|other| other.worm == row.worm)
            })
        {
            return None;
        }
        Some(rows)
    }

    ///48461c seeds from the first worm and replaces only on a strict greater
    ///value.42eaa7 then retains the last equal team candidate, reporting ties.
    pub fn award(&self, column: usize, team_award: bool, teams: &[TeamId]) -> Option<Award> {
        if column >= 28 {
            return None;
        }
        let mut best = 0;
        let mut leader = None;
        let mut unique = false;
        for &team in teams {
            let (worm, value) = if team_award {
                (None, self.team_totals(team)?.0[column]?)
            } else {
                let row = self.selected_worm(team, column, false)?;
                (Some(row.worm), row.values.0[column]?)
            };
            if value >= best {
                unique = value > best;
                best = value;
                leader = Some((team, worm));
            }
        }
        leader.map(|(team, worm)| Award {
            team,
            worm,
            value: best,
            unique,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Award {
    pub team: TeamId,
    pub worm: Option<u8>,
    pub value: i32,
    pub unique: bool,
}

impl RoundSeries {
    pub fn accumulated_report(&self) -> Option<RoundReport> {
        let mut report = self.rounds.first()?.report.as_ref()?.clone();
        report.elapsed_seconds = Some(0);
        for worm in &mut report.worms {
            worm.values = Statistics([Some(0); 28]);
        }
        for round in &self.rounds {
            let next = round.report.as_ref()?;
            if report.worms.len() != next.worms.len()
                || report
                    .worms
                    .iter()
                    .zip(&next.worms)
                    .any(|(a, b)| a.team != b.team || a.worm != b.worm)
            {
                return None;
            }
            report.elapsed_seconds = report
                .elapsed_seconds
                .zip(next.elapsed_seconds)
                .map(|(a, b)| a.wrapping_add(b));
            for (total, row) in report.worms.iter_mut().zip(&next.worms) {
                total.values.merge(row.values);
            }
        }
        Some(report)
    }
}

///42e28f/42e38e use signed truncation and the literal %2d:%02d:%02d.
pub fn format_time(seconds: i32) -> String {
    format!(
        "{:2}:{:02}:{:02}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_division_wraps_products_but_preserves_x86_divide_fault_as_unavailable() {
        let mut raw = [Some(0); 17];
        raw[5] = Some(101);
        raw[7] = Some(1);
        raw[9] = Some(3);
        raw[4] = Some(2);
        let row = Statistics::from_raw(raw);
        assert_eq!(row.0[17], Some(33 * 2 * 3));
        assert_eq!(row.0[24], Some(33));
        raw[5] = Some(i32::MIN);
        raw[7] = Some(0);
        raw[9] = Some(-1);
        assert_eq!(Statistics::from_raw(raw).0[17], None);
        assert_eq!(format_time(3661), " 1:01:01");
    }
    #[test]
    fn distinct_raw_inputs_bind_every_derived_destination_to_the_correct_field() {
        let raw = [0, 100, 75, 25, 2, 90, 1, 10, 3, 3, 1, 7, 5, 4, 61, 1, 40];
        let row = Statistics::from_raw(raw.map(Some));
        assert_eq!(
            &row.0[17..],
            &[156, 40, 5, 150, 7, 5, 61, 30, 10, 61, 1255].map(Some)
        );
        let mut team = Statistics([Some(0); 28]);
        let mut no_kill = Statistics([Some(0); 28]);
        no_kill.0[16] = Some(100);
        team.merge(no_kill);
        assert_eq!(
            (team.0[15], team.0[16]),
            (Some(0), Some(0)),
            "the original best-shot pair is coupled even when one value is zero"
        );
    }
    #[test]
    fn merge_keeps_coupled_best_shot_and_folds_derived_values_without_rederiving() {
        let mut a = Statistics([Some(0); 28]);
        a.0[15] = Some(2);
        a.0[16] = Some(50);
        a.0[17] = Some(i32::MAX);
        let mut b = a;
        b.0[15] = Some(3);
        b.0[16] = Some(40);
        b.0[17] = Some(1);
        a.merge(b);
        assert_eq!((a.0[15], a.0[16]), (Some(2), Some(50)));
        assert_eq!(a.0[17], Some(i32::MIN));
        b.0[16] = Some(60);
        a.merge(b);
        assert_eq!((a.0[15], a.0[16]), (Some(3), Some(60)));
    }
    #[test]
    fn first_equal_worm_last_equal_team_and_non_unique_zero_follow_original_selection() {
        let make = |team, worm| WormStatistics {
            team: TeamId(team),
            worm,
            name: "Synthetic".into(),
            values: Statistics([Some(0); 28]),
        };
        let report = RoundReport {
            elapsed_seconds: Some(0),
            worms: vec![make(1, 1), make(1, 2), make(2, 1)],
        };
        assert_eq!(
            report.award(5, false, &[TeamId(1), TeamId(2)]),
            Some(Award {
                team: TeamId(2),
                worm: Some(1),
                value: 0,
                unique: false
            })
        );
    }

    fn recorded_worm(team: u64, worm: u8, health: i32, kills: i32, damage: i32) -> WormStatistics {
        let mut values = Statistics([Some(0); 28]);
        values.0[2] = Some(health);
        values.0[4] = Some(kills);
        values.0[5] = Some(damage);
        WormStatistics {
            team: TeamId(team),
            worm,
            name: "Same".into(),
            values,
        }
    }

    #[test]
    fn health_comparators_use_full_signed_word_only_and_missing_is_not_equal_zero() {
        let mut a = recorded_worm(1, 1, i32::MIN, i32::MAX, i32::MAX).values;
        let b = recorded_worm(1, 2, i32::MAX, -7, -9).values;
        assert_eq!(a.health_cmp(b), Some(Ordering::Less));
        assert_eq!(b.health_cmp(a), Some(Ordering::Greater));
        a.0[2] = b.0[2];
        assert_eq!(
            a.health_cmp(b),
            Some(Ordering::Equal),
            "kills/damage do not break48af9e health equality"
        );
        a.0[2] = None;
        assert_eq!(a.health_cmp(b), None);
        assert_eq!(b.health_cmp(a), None);
    }

    #[test]
    fn ranked_worms_choose_health_or_opposing_kill_damage_and_keep_equal_physical_rows() {
        let report = RoundReport {
            elapsed_seconds: Some(9),
            worms: vec![
                recorded_worm(1, 1, 10, 9, 1),
                recorded_worm(1, 2, 100, 1, 50),
                recorded_worm(2, 1, 100, 9, 1),
                recorded_worm(2, 2, -1, 9, 2),
            ],
        };
        let before = report.clone();
        let teams = [TeamId(2), TeamId(1)];
        let health = report
            .ranked_worms(&teams, StatisticsRanking::Health)
            .unwrap();
        assert_eq!(
            health
                .iter()
                .map(|row| (row.team, row.worm))
                .collect::<Vec<_>>(),
            vec![
                (TeamId(2), 1),
                (TeamId(1), 2),
                (TeamId(1), 1),
                (TeamId(2), 2)
            ]
        );
        assert!(std::ptr::eq(health[0], &report.worms[2]));
        let combat = report
            .ranked_worms(&teams, StatisticsRanking::KillsThenDamage)
            .unwrap();
        assert_eq!(
            combat
                .iter()
                .map(|row| (row.team, row.worm))
                .collect::<Vec<_>>(),
            vec![
                (TeamId(2), 2),
                (TeamId(2), 1),
                (TeamId(1), 1),
                (TeamId(1), 2)
            ]
        );
        assert_eq!(
            report, before,
            "view ordering never swaps accepted history rows"
        );
        assert_eq!(
            report.ranked_worms(&[], StatisticsRanking::Health),
            Some(Vec::new()),
            "rank reset has no stale rows"
        );
    }

    #[test]
    fn team_ranked_insertion_preserves_equal_order_and_uses_wins_before_signed_combat_totals() {
        let report = RoundReport {
            elapsed_seconds: None,
            worms: vec![
                recorded_worm(1, 1, 1, 2, 70),
                recorded_worm(1, 2, 1, 3, 30),
                recorded_worm(2, 1, 9, 5, 100),
                recorded_worm(3, 1, 9, i32::MAX, i32::MAX),
                recorded_worm(4, 1, 9, i32::MIN, -20),
            ],
        };
        let before = report.clone();
        let ranked = report
            .ranked_teams(&[
                (TeamId(2), 1),
                (TeamId(1), 1),
                (TeamId(3), -1),
                (TeamId(4), 2),
            ])
            .unwrap();
        assert_eq!(
            ranked.iter().map(|(team, _)| *team).collect::<Vec<_>>(),
            vec![TeamId(4), TeamId(2), TeamId(1), TeamId(3)]
        );
        assert_eq!(ranked[2].1.0[4..=5], [Some(5), Some(100)]);
        assert_eq!(report, before);
        assert_eq!(report.ranked_teams(&[]), Some(Vec::new()));
        let reranked = report
            .ranked_teams(&[(TeamId(1), 1), (TeamId(2), 1)])
            .unwrap();
        assert_eq!(
            reranked.iter().map(|(team, _)| *team).collect::<Vec<_>>(),
            vec![TeamId(1), TeamId(2)],
            "a previous ranking cannot leak retained insertion state"
        );
    }

    #[test]
    fn chosen_statistic_minimum_keeps_first_equal_negative_worm_and_differs_from_award_zero_seed() {
        let mut report = RoundReport {
            elapsed_seconds: Some(0),
            worms: vec![
                recorded_worm(1, 1, 100, 1, -7),
                recorded_worm(1, 2, 100, 2, i32::MIN),
                recorded_worm(1, 3, 100, 3, i32::MIN),
            ],
        };
        assert_eq!(report.selected_worm(TeamId(1), 5, true).unwrap().worm, 2);
        assert_eq!(report.selected_worm(TeamId(1), 5, false).unwrap().worm, 1);
        assert_eq!(
            report.award(5, false, &[TeamId(1)]),
            None,
            "selected maximum is real even when the separate award zero seed rejects it"
        );
        report.worms[2].values.0[5] = None;
        assert_eq!(report.selected_worm(TeamId(1), 5, true), None);
        assert_eq!(report.selected_worm(TeamId(1), 5, false), None);
        assert_eq!(report.selected_worm(TeamId(1), 28, true), None);
        assert_eq!(report.selected_worm(TeamId(7), 5, true), None);
    }

    #[test]
    fn ranked_unavailable_observations_propagate_without_dropping_rows_or_inventing_zero_keys() {
        let mut report = RoundReport {
            elapsed_seconds: None,
            worms: vec![recorded_worm(1, 1, 0, 1, 100), recorded_worm(2, 1, 9, 0, 0)],
        };
        let teams = [TeamId(1), TeamId(2)];
        report.worms[0].values.0[2] = None;
        assert!(
            report
                .ranked_worms(&teams, StatisticsRanking::Health)
                .is_none()
        );
        assert!(
            report
                .ranked_worms(&teams, StatisticsRanking::KillsThenDamage)
                .is_some()
        );
        report.worms[0].values.0[2] = Some(0);
        report.worms[0].values.0[5] = None;
        assert!(
            report
                .ranked_worms(&teams, StatisticsRanking::Health)
                .is_some()
        );
        assert!(
            report
                .ranked_worms(&teams, StatisticsRanking::KillsThenDamage)
                .is_none()
        );
        assert!(
            report
                .ranked_teams(&[(TeamId(1), 100), (TeamId(2), 0)])
                .is_none()
        );
        assert!(
            report
                .ranked_worms(&[TeamId(1), TeamId(1)], StatisticsRanking::Health)
                .is_none()
        );
        assert!(
            report
                .ranked_teams(&[(TeamId(1), 0), (TeamId(1), 1)])
                .is_none()
        );
        assert!(
            report
                .ranked_worms(
                    &[
                        TeamId(1),
                        TeamId(2),
                        TeamId(3),
                        TeamId(4),
                        TeamId(5),
                        TeamId(6),
                        TeamId(7)
                    ],
                    StatisticsRanking::Health
                )
                .is_none()
        );
        report.worms.push(recorded_worm(2, 1, 3, 3, 3));
        assert!(
            report
                .ranked_worms(&teams, StatisticsRanking::Health)
                .is_none(),
            "a repeated physical row cannot become two rank entries"
        );
        let too_many = RoundReport {
            elapsed_seconds: None,
            worms: (1..=9)
                .map(|worm| recorded_worm(1, worm, 1, 0, 0))
                .collect(),
        };
        assert!(
            too_many
                .ranked_worms(&[TeamId(1)], StatisticsRanking::Health)
                .is_none()
        );
        assert!(too_many.selected_worm(TeamId(1), 2, true).is_none());
    }
}
