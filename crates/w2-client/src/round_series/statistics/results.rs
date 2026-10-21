//! Results-only observations taken during the same accepted actor visits.
//! No observation influences gameplay, RNG, commands or canonical replay words.
use super::MatchStatistics;
use crate::hotseat_match::CheckedHotseatSetup;
use w2_app::round_series::results::{RoundReport, Statistics, WormStatistics};
use w2_sim::worm_movement::{MovementRequest, PreparedControl};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Progress {
    pub seconds: [i32; 48],
    pub marks: [i32; 48],
    pub acknowledgements: [i32; 48],
    pub rope: [i32; 48],
}
impl Default for Progress {
    fn default() -> Self {
        Self {
            seconds: [0; 48],
            marks: [0; 48],
            acknowledgements: [0; 48],
            rope: [0; 48],
        }
    }
}
impl Progress {
    ///41d3c0's guarded415f40 precedes provider/health work and controller274.
    pub(crate) fn visit(
        &mut self,
        slot: usize,
        actor: &PreparedControl,
        team_flags: u32,
        elapsed: u32,
    ) {
        if actor.health().is_some_and(|health| health.current != 0) && team_flags == 0 {
            self.seconds[slot] = (elapsed as i32) / 1000;
        }
        self.rope[slot] = actor.tools().roster_f80 as i32;
    }
    pub(crate) fn observe(&mut self, slot: usize, requests: &[Option<MovementRequest>]) {
        for request in requests.iter().flatten() {
            match request.tag {
                27 => self.marks[slot] = self.marks[slot].wrapping_add(request.words[2] as i32),
                28 => {
                    self.acknowledgements[slot] =
                        self.acknowledgements[slot].wrapping_add(request.words[2] as i32)
                }
                _ => {}
            }
        }
    }
}
impl MatchStatistics {
    pub(crate) fn result_report(
        &self,
        setup: &CheckedHotseatSetup,
        actors: &[Option<PreparedControl>; 48],
        collected: &[u32; 48],
        utility: &[u32; 48],
        elapsed_seconds: Option<i32>,
    ) -> Option<RoundReport> {
        if self.error.is_some() {
            return None;
        }
        let mut worms = Vec::new();
        for team in &setup.teams {
            let physical = usize::from(team.raw_team.checked_sub(1)?);
            for worm in 1..=*self.counts.get(physical)? {
                let slot = physical * 8 + usize::from(worm - 1);
                let counts = self.rows[slot];
                let record = self.turn_records[slot];
                let actor = actors[slot].as_ref();
                let raw = [
                    actor
                        .and_then(|actor| actor.health())
                        .map_or(0, |health| health.pending),
                    self.initial_health[slot],
                    actor
                        .and_then(|actor| actor.health())
                        .map_or(0, |health| health.current),
                    counts.received,
                    counts.other_team_zero_health,
                    counts.other_team_removed,
                    counts.same_team_zero_health,
                    counts.same_team_removed,
                    actor.map_or(self.results.rope[slot], |actor| {
                        actor.tools().roster_f80 as i32
                    }),
                    record.attacks,
                    record.missed_attacks,
                    collected[slot] as i32,
                    self.results.acknowledgements[slot],
                    self.results.marks[slot].wrapping_add(utility[slot] as i32),
                    self.results.seconds[slot],
                    record.greatest_kills,
                    record.greatest_damage,
                ];
                worms.push(WormStatistics {
                    team: team.app_id,
                    worm,
                    name: crate::team_library::display_narrow(&team.worms[usize::from(worm - 1)]),
                    values: Statistics::from_raw(raw.map(Some)),
                });
            }
        }
        Some(RoundReport {
            elapsed_seconds,
            worms,
        })
    }
}
