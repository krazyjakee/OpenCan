//! Network Victories Required series (#33): rounds scored across rematches.
//!
//! The host owns the target ([`w2_net::lobby::RoomPolicy::victories`]); the
//! lockstep offer repeats it and every peer's own round series freezes it
//! (`OriginalSeriesRules::normal`), exactly as a local series does. Round
//! wins are never sent: each peer credits the outcome of the match it
//! simulated itself, so every peer that played the same rounds holds the
//! same tally and the same winner. The first team to reach the target wins,
//! as `RoundSeries::scoring` decides a local series.
//!
//! The host's roster says only whether the next round continues a series in
//! progress. A peer that missed part of a series (it joined between rounds,
//! or could not credit a round) cannot know the earlier results, so its
//! tally is unavailable until the next series starts; it never adopts the
//! host's counts. A decided series is shown until the next round starts a
//! fresh series. Teams leaving keep the wins they earned (they count again
//! if the same team returns); the series continues among the teams still in
//! the Setup. A player leaving during a match ends the session, and with it
//! the series, without a winner.
use w2_app::round_series::OriginalVictoryTarget;

/// One team's round wins in the current series, keyed by its exact ST1
/// record so a reordered roster cannot credit another team.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SeriesRow {
    record: Vec<u8>,
    wins: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkSeries {
    target: Option<OriginalVictoryTarget>,
    /// Rounds completed in this series, credited or not.
    rounds: u16,
    rows: Vec<SeriesRow>,
    winner: Option<Vec<u8>>,
    /// This peer did not see (or could not credit) every round.
    partial: bool,
}

impl NetworkSeries {
    /// A round is starting from the frozen lobby. `continues` is the host's
    /// word that it continues the series in progress; otherwise every peer
    /// starts a fresh series with this target.
    pub fn begin_round(&mut self, victories: u8, continues: bool) {
        let target = OriginalVictoryTarget::new(victories);
        if !continues {
            *self = Self {
                target,
                partial: target.is_none(),
                ..Self::default()
            };
            return;
        }
        // A peer that has no series in progress, or a different target,
        // missed the start of this one.
        if !self.continues() || self.target != target || target.is_none() {
            self.partial = true;
            self.target = target;
        }
    }

    /// Credit this peer's own completed round. `target` is the round's
    /// frozen series target; `winner` is the winning team's record, `None`
    /// for a draw.
    pub fn credit(&mut self, target: Option<OriginalVictoryTarget>, winner: Option<&[u8]>) {
        self.rounds = self.rounds.saturating_add(1);
        if target.is_none() || target != self.target || self.winner.is_some() {
            self.partial = true;
        }
        let Some(record) = winner else {
            return;
        };
        let index = match self.rows.iter().position(|row| row.record == record) {
            Some(index) => index,
            None => {
                self.rows.push(SeriesRow {
                    record: record.to_vec(),
                    wins: 0,
                });
                self.rows.len() - 1
            }
        };
        let row = &mut self.rows[index];
        row.wins = row.wins.saturating_add(1);
        if self.winner.is_none()
            && let Some(target) = self.target
            && row.wins >= target.get()
        {
            self.winner = Some(row.record.clone());
        }
    }

    /// A round completed without a result this peer could credit.
    pub fn missed_round(&mut self) {
        self.rounds = self.rounds.saturating_add(1);
        self.partial = true;
    }

    /// The host's flag for the next round: a complete series has a round
    /// behind it and no winner yet. A partial or decided series does not
    /// continue, so the next round starts a fresh one on every peer.
    pub fn continues(&self) -> bool {
        !self.partial && self.rounds > 0 && self.winner.is_none()
    }

    pub fn target(&self) -> Option<OriginalVictoryTarget> {
        self.target
    }

    /// Rounds completed in this series.
    pub fn rounds(&self) -> u16 {
        self.rounds
    }

    /// This peer cannot show the series' tally or winner.
    pub fn partial(&self) -> bool {
        self.partial
    }

    /// A team's wins in this series; `None` when this peer missed rounds.
    pub fn wins(&self, record: &[u8]) -> Option<u8> {
        (!self.partial).then(|| {
            self.rows
                .iter()
                .find(|row| row.record == record)
                .map_or(0, |row| row.wins)
        })
    }

    /// The team record that won the series, once decided.
    pub fn winner(&self) -> Option<&[u8]> {
        self.winner.as_deref().filter(|_| !self.partial)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANN: &[u8] = b"ann team record";
    const BOB: &[u8] = b"bob team record";

    fn target(value: u8) -> Option<OriginalVictoryTarget> {
        OriginalVictoryTarget::new(value)
    }

    /// One round: begin it with the host's continuation flag, then credit
    /// `winner` (`None` for a draw).
    fn play(
        series: &mut NetworkSeries,
        host: &NetworkSeries,
        victories: u8,
        winner: Option<&[u8]>,
    ) {
        series.begin_round(victories, host.continues());
        series.credit(target(victories), winner);
    }

    #[test]
    fn every_peer_reaches_the_same_winner_from_its_own_rounds() {
        let rounds: [Option<&[u8]>; 5] = [Some(ANN), Some(BOB), None, Some(BOB), Some(ANN)];
        let mut host = NetworkSeries::default();
        let mut joiner = NetworkSeries::default();
        for (index, winner) in rounds.into_iter().enumerate() {
            let continues = host.continues();
            joiner.begin_round(3, continues);
            host.begin_round(3, continues);
            joiner.credit(target(3), winner);
            host.credit(target(3), winner);
            assert_eq!(host, joiner, "round {}", index + 1);
            if index < 4 {
                assert_eq!(host.winner(), None);
                assert!(host.continues());
            }
        }
        // Ann: rounds 1 and 5; Bob: rounds 2 and 4; nobody reached three.
        assert_eq!(host.wins(ANN), Some(2));
        assert_eq!(host.wins(BOB), Some(2));
        assert_eq!(host.winner(), None);
        let before = host.clone();
        play(&mut joiner, &before, 3, Some(BOB));
        play(&mut host, &before, 3, Some(BOB));
        assert_eq!(host.winner(), Some(BOB));
        assert_eq!(joiner.winner(), Some(BOB));
        assert_eq!(host.rounds(), 6);
        assert!(!host.continues(), "a decided series ends");
    }

    #[test]
    fn a_decided_series_is_followed_by_a_fresh_one() {
        let mut host = NetworkSeries::default();
        play(&mut host, &NetworkSeries::default(), 1, Some(ANN));
        assert_eq!(host.winner(), Some(ANN));
        assert_eq!(host.wins(ANN), Some(1));
        // The next round starts a new series, even with a new target.
        host.begin_round(2, host.continues());
        assert_eq!(host.winner(), None);
        assert_eq!(host.wins(ANN), Some(0));
        assert_eq!(host.target(), target(2));
        host.credit(target(2), Some(BOB));
        assert_eq!(host.wins(BOB), Some(1));
        assert!(host.continues());
    }

    #[test]
    fn a_peer_that_missed_rounds_shows_no_tally_until_the_next_series() {
        let mut host = NetworkSeries::default();
        play(&mut host, &NetworkSeries::default(), 2, Some(ANN));
        // A player joining between rounds sees only the host's flag.
        let mut late = NetworkSeries::default();
        late.begin_round(2, host.continues());
        host.begin_round(2, host.continues());
        late.credit(target(2), Some(BOB));
        host.credit(target(2), Some(BOB));
        assert!(late.partial());
        assert_eq!(late.wins(BOB), None);
        assert_eq!(late.winner(), None);
        // The host's own series decides; the late peer never adopts it.
        host.begin_round(2, host.continues());
        late.begin_round(2, true);
        host.credit(target(2), Some(ANN));
        late.credit(target(2), Some(ANN));
        assert_eq!(host.winner(), Some(ANN));
        assert_eq!(late.winner(), None);
        // The next series is fresh for both.
        let continues = host.continues();
        assert!(!continues);
        late.begin_round(2, continues);
        host.begin_round(2, continues);
        assert_eq!(late, host);
        assert!(!late.partial());
    }

    #[test]
    fn a_changed_target_or_uncredited_round_makes_the_tally_unavailable() {
        let mut series = NetworkSeries::default();
        play(&mut series, &NetworkSeries::default(), 3, Some(ANN));
        series.begin_round(4, true);
        assert!(series.partial(), "the target is fixed for the series");
        let mut series = NetworkSeries::default();
        play(&mut series, &NetworkSeries::default(), 3, Some(ANN));
        series.missed_round();
        assert_eq!(series.wins(ANN), None);
        assert!(!series.continues(), "a partial host series starts afresh");
        let mut series = NetworkSeries::default();
        series.begin_round(3, false);
        series.credit(target(2), Some(ANN));
        assert!(series.partial(), "a round scored against another target");
        let mut series = NetworkSeries::default();
        series.begin_round(0, false);
        assert!(series.partial(), "an invalid target is never scored");
    }
}
