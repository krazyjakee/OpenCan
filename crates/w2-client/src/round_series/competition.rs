//!The ordinary41f3c9 ->42e490 ->41f51b/41f11b series boundary.
//!Caller supplies accepted rounds and the SAME runtime's per-worm health.
//!No HUD total, remaining team health, winner label or requested damage can
//!substitute for these observed words. Presentation never calls the observer.
use w2_app::round_series::{RoundSeries, SeriesScoring, WormRoundDamage};
use w2_app::{SessionId, TeamId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WormCompetitionHealth {
    pub team: TeamId,
    pub worm: u8,
    pub remaining: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TeamCompetitionCredit {
    pub team: TeamId,
    pub kills: i32,
    pub killed: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SeriesCompetitionCredit {
    pub winner: TeamId,
    pub teams: Vec<TeamCompetitionCredit>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CompetitionSeries {
    rounds: Vec<(SessionId, Vec<WormCompetitionHealth>, Vec<WormRoundDamage>)>,
    aggregate_health: Vec<WormCompetitionHealth>,
    killed: Vec<(TeamId, i32)>,
    credit: Option<SeriesCompetitionCredit>,
}

impl CompetitionSeries {
    pub(crate) fn observe(
        &mut self,
        series: &RoundSeries,
        health: &[WormCompetitionHealth],
    ) -> Result<Option<&SeriesCompetitionCredit>, String> {
        let round = series
            .rounds()
            .last()
            .ok_or("No accepted round supplies competition statistics.")?;
        let rows = round
            .damage_statistics()
            .ok_or("Competition statistics require the accepted runtime's per-worm accounting.")?;
        if let Some((_, old_health, old_rows)) = self
            .rounds
            .iter()
            .find(|(id, _, _)| *id == round.session().id())
        {
            if old_health != health || old_rows != rows {
                return Err("The completed round's competition observation changed.".to_owned());
            }
            return Ok(self.credit.as_ref());
        }
        if self.rounds.len() + 1 != series.rounds().len() || self.credit.is_some() {
            return Err("Competition rounds are missing, reordered or already decided.".to_owned());
        }
        let mut next = self.clone();
        if rows.is_empty()
            || rows.len() != health.len()
            || health.iter().enumerate().any(|(index, value)| {
                value.worm == 0
                    || value.worm > 8
                    || health[..index]
                        .iter()
                        .any(|old| old.team == value.team && old.worm == value.worm)
                    || !rows
                        .iter()
                        .any(|row| row.team == value.team && row.worm == value.worm)
            })
        {
            return Err(
                "Competition health does not match the accepted physical worm rows.".to_owned(),
            );
        }
        let team_health = round
            .team_health()
            .ok_or("Competition statistics require the same accepted health observation.")?;
        if team_health.iter().any(|team| {
            let mut matching = health
                .iter()
                .filter(|worm| worm.team == team.team)
                .peekable();
            matching.peek().is_none()
                || matching.fold(0_i32, |sum, worm| sum.wrapping_add(worm.remaining.max(0)))
                    != team.remaining
        }) || health
            .iter()
            .any(|worm| !team_health.iter().any(|team| team.team == worm.team))
        {
            return Err(
                "Competition per-worm health disagrees with the accepted team observation."
                    .to_owned(),
            );
        }
        if next.aggregate_health.is_empty() {
            next.aggregate_health = health.to_vec();
            for row in health {
                if !next.killed.iter().any(|(team, _)| *team == row.team) {
                    next.killed.push((row.team, 0));
                }
            }
        } else {
            if next.aggregate_health.len() != health.len() {
                return Err("The competition worm roster changed.".to_owned());
            }
            for total in &mut next.aggregate_health {
                let row = health
                    .iter()
                    .find(|row| row.team == total.team && row.worm == total.worm)
                    .ok_or("The competition physical worm roster changed.")?;
                //48404b/48b02d adds health30 as an ordinary wrapping word.
                //41f51b then counts ZERO aggregate health, not each round's
                //deaths and not the persistent opposing-kill counter.
                total.remaining = total.remaining.wrapping_add(row.remaining);
            }
        }
        for (team, killed) in &mut next.killed {
            let count = next
                .aggregate_health
                .iter()
                .filter(|row| row.team == *team && row.remaining == 0)
                .count() as i32;
            *killed = killed.wrapping_add(count);
        }
        next.rounds
            .push((round.session().id(), health.to_vec(), rows.to_vec()));
        match series.scoring() {
            SeriesScoring::OriginalDefaultTwoWins {
                winner: Some(winner),
            }
            | SeriesScoring::OriginalLocalWins {
                winner: Some(winner),
                ..
            } => {
                let totals = series
                    .observed_damage_totals()
                    .ok_or("The completed series has no complete accounting aggregate.")?;
                let teams = next
                    .killed
                    .iter()
                    .map(|&(team, killed)| {
                        let kills = totals
                            .iter()
                            .filter(|row| row.team == team)
                            .fold(0_i32, |total, row| {
                                total.wrapping_add(row.counts.other_team_zero_health)
                            });
                        TeamCompetitionCredit {
                            team,
                            kills,
                            killed,
                        }
                    })
                    .collect();
                next.credit = Some(SeriesCompetitionCredit { winner, teams });
            }
            SeriesScoring::OriginalDefaultTwoWins { winner: None }
            | SeriesScoring::OriginalLocalWins { winner: None, .. } => {}
            SeriesScoring::OriginalMissionOneWin { .. } => {
                return Err(
                    "Temporary mission teams do not grant ordinary competition credit.".to_owned(),
                );
            }
            SeriesScoring::Unavailable => {
                return Err(
                    "This series has no admitted original competition threshold.".to_owned(),
                );
            }
        }
        *self = next;
        Ok(self.credit.as_ref())
    }
}
