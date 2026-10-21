//!Exactly-once native library transaction for a decided ordinary series.
use super::super::{TeamLibrary, TeamStore};
use crate::round_series::competition::SeriesCompetitionCredit;
use sha2::{Digest, Sha256};
use w2_app::TeamId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompetitionBinding {
    baseline: TeamLibrary,
    serial: u64,
    selected: Vec<(TeamId, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompetitionCommit {
    pub library: TeamLibrary,
    pub already_credited: bool,
}

impl CompetitionBinding {
    pub(crate) fn new(
        library: &TeamLibrary,
        selected: &[(TeamId, u64)],
        serial: u64,
    ) -> Result<Self, String> {
        if serial < library.next_competition_id
            || serial == u64::MAX
            || !(2..=6).contains(&selected.len())
        {
            return Err(
                "The competition identity or selected library roster is invalid.".to_owned(),
            );
        }
        for (index, &(team, native)) in selected.iter().enumerate() {
            library.team(native)?;
            if selected[..index]
                .iter()
                .any(|&(other_team, other_native)| other_team == team || other_native == native)
            {
                return Err(
                    "Competition teams must have distinct app and saved library identities."
                        .to_owned(),
                );
            }
        }
        Ok(Self {
            baseline: library.clone(),
            serial,
            selected: selected.to_vec(),
        })
    }
    pub(crate) fn following_id(&self) -> u64 {
        self.serial + 1
    }
    pub(crate) fn next_id(library: &TeamLibrary) -> u64 {
        library.next_competition_id
    }

    fn digest(&self, credit: &SeriesCompetitionCredit) -> Result<[u8; 32], String> {
        if credit.teams.len() != self.selected.len()
            || !self.selected.iter().any(|&(team, _)| team == credit.winner)
        {
            return Err(
                "The decided competition does not match its captured library roster.".to_owned(),
            );
        }
        let mut bytes = b"w2-ordinary-series-credit-v1".to_vec();
        bytes.extend_from_slice(&self.serial.to_le_bytes());
        bytes.extend_from_slice(&credit.winner.0.to_le_bytes());
        for &(team, native) in &self.selected {
            let mut matches = credit.teams.iter().filter(|row| row.team == team);
            let row = matches
                .next()
                .ok_or("A saved competition team has no observed statistics.")?;
            if matches.next().is_some() {
                return Err("Repeated competition statistics team.".to_owned());
            }
            bytes.extend_from_slice(&team.0.to_le_bytes());
            bytes.extend_from_slice(&native.to_le_bytes());
            bytes.extend_from_slice(&row.kills.to_le_bytes());
            bytes.extend_from_slice(&row.killed.to_le_bytes());
        }
        Ok(Sha256::digest(bytes).into())
    }

    pub(crate) fn stage(
        &self,
        library: &TeamLibrary,
        credit: &SeriesCompetitionCredit,
    ) -> Result<CompetitionCommit, String> {
        let digest = self.digest(credit)?;
        if library.next_competition_id == self.serial + 1
            && library.last_competition_digest == digest
        {
            return Ok(CompetitionCommit {
                library: library.clone(),
                already_credited: true,
            });
        }
        if library != &self.baseline {
            return Err("The saved team library changed after this series began. Existing teams and statistics are retained.".to_owned());
        }
        let mut next = library.clone();
        for &(team, native) in &self.selected {
            let row = credit
                .teams
                .iter()
                .find(|row| row.team == team)
                .expect("validated roster");
            let record = &mut next
                .teams
                .iter_mut()
                .find(|record| record.id == native)
                .expect("captured native identity")
                .bytes;
            //Both41f51b and41f11b skip inactive original pool records.
            if u32::from_le_bytes(record[0x188..0x18c].try_into().expect("ST1 word")) == 0 {
                continue;
            }
            let get =
                |at: usize| i32::from_le_bytes(record[at..at + 4].try_into().expect("ST1 word"));
            let lost = get(0x168).wrapping_add(i32::from(team != credit.winner));
            let won = get(0x16c).wrapping_add(i32::from(team == credit.winner));
            let kills = get(0x178).wrapping_add(row.kills);
            let killed = get(0x17c).wrapping_add(row.killed);
            let played = get(0x194).wrapping_add(1);
            let difference = kills.wrapping_sub(killed);
            let points = won
                .wrapping_mul(15)
                .wrapping_sub(lost.wrapping_mul(10))
                .wrapping_add(kills.wrapping_mul(5))
                .wrapping_sub(killed.wrapping_mul(3));
            for (at, value) in [
                (0x168, lost),
                (0x16c, won),
                (0x178, kills),
                (0x17c, killed),
                (0x190, difference),
                (0x194, played),
                (0x198, points),
            ] {
                record[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        next.next_competition_id = self.serial + 1;
        next.last_competition_digest = digest;
        Ok(CompetitionCommit {
            library: next,
            already_credited: false,
        })
    }
}

impl TeamStore {
    pub(crate) fn commit_competition(
        &self,
        binding: &CompetitionBinding,
        credit: &SeriesCompetitionCredit,
    ) -> Result<CompetitionCommit, String> {
        self.commit_competition_checked(binding, credit, || Ok(()))
    }
    pub(crate) fn commit_competition_checked(
        &self,
        binding: &CompetitionBinding,
        credit: &SeriesCompetitionCredit,
        mut checkpoint: impl FnMut() -> Result<(), String>,
    ) -> Result<CompetitionCommit, String> {
        let before = self
            .load()?
            .ok_or("The saved team library is absent. Competition statistics were not written.")?;
        let commit = binding.stage(&before, credit)?;
        if !commit.already_credited {
            let bytes = commit.library.encode();
            TeamLibrary::decode(&bytes)?;
            self.content().save_checked(&bytes, || {
                checkpoint()?;
                if self.load()?.as_ref() != Some(&before) {
                    return Err(
                        "The team library changed during competition save. Existing file retained."
                            .to_owned(),
                    );
                }
                Ok(())
            })?;
        }
        Ok(commit)
    }
}
