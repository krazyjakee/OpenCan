//! Success-qualified mission progress consumes accepted normal Results only.
//! Modern storage uses the shared atomic content owner outside installation
//! data; it does not emulate an original registry layout.
use super::{MISSION_COUNT, MissionId, MissionTrack};
use crate::profile_store::ContentStore;
use std::path::PathBuf;
use w2_app::{
    ReportId, SessionId, TeamId,
    round_series::{CompletedRound, RoundOutcome},
};

const COMPLETED_MASK: u64 = (1_u64 << MISSION_COUNT) - 1;
const FILE: &str = "missions-v1.w2progress";
const BYTES: usize = 112;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionProgress {
    completed: u64,
    resume: MissionId,
    generation: u64,
    last_credit: Option<CreditStamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CreditStamp {
    mission: MissionId,
    bundle: [u8; 32],
    session: SessionId,
    report: ReportId,
}

impl Default for MissionProgress {
    fn default() -> Self {
        Self {
            completed: 0,
            resume: MissionId::new(1).expect("first original mission"),
            generation: 0,
            last_credit: None,
        }
    }
}

impl MissionProgress {
    pub fn completed(&self, mission: MissionId) -> bool {
        self.completed & (1_u64 << (mission.value() - 1)) != 0
    }
    pub fn completed_count(&self) -> u32 {
        self.completed.count_ones()
    }
    pub fn resume(&self) -> MissionId {
        self.resume
    }
    /// Whether the mission can be started: the first of each track, any
    /// mission already won, the one after a win, and the saved resume point.
    /// Saved progress is the only unlock; there are no passwords.
    pub fn unlocked(&self, mission: MissionId) -> bool {
        MissionTrack::ALL
            .iter()
            .any(|track| track.first() == mission)
            || self.completed(mission)
            || MissionId::new(mission.value().wrapping_sub(1))
                .is_ok_and(|previous| self.completed(previous))
            || self.resume == mission
    }

    fn encode(&self) -> [u8; BYTES] {
        let mut bytes = [0; BYTES];
        bytes[..8].copy_from_slice(b"W2MIS001");
        bytes[8..16].copy_from_slice(&self.completed.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.generation.to_le_bytes());
        bytes[24] = self.resume.value();
        if let Some(last) = self.last_credit {
            bytes[25] = 1;
            bytes[26] = last.mission.value();
            bytes[32..64].copy_from_slice(&last.bundle);
            bytes[64..72].copy_from_slice(&last.session.0.to_le_bytes());
            bytes[72..80].copy_from_slice(&last.report.0.to_le_bytes());
        }
        // This checksum detects truncated/corrupt modern state; legacy mission
        // gzip compatibility is exclusively the existing MissionLev reader.
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(&bytes[..80]);
        bytes[80..].copy_from_slice(&digest);
        bytes
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        use sha2::{Digest, Sha256};
        if bytes.len() != BYTES
            || &bytes[..8] != b"W2MIS001"
            || Sha256::digest(&bytes[..80])[..] != bytes[80..]
            || bytes[27..32].iter().any(|&byte| byte != 0)
        {
            return Err(
                "Saved mission progress is incomplete or corrupt; previous selection retained."
                    .to_owned(),
            );
        }
        let completed = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        let generation = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
        if completed & !COMPLETED_MASK != 0 || bytes[25] > 1 {
            return Err("Saved mission progress has unsupported fields.".to_owned());
        }
        let resume = MissionId::new(bytes[24])?;
        let last_credit = if bytes[25] == 0 {
            if bytes[26..80].iter().any(|&byte| byte != 0) || generation != 0 || completed != 0 {
                return Err("Saved mission progress is missing its terminal receipt.".to_owned());
            }
            None
        } else {
            let mission = MissionId::new(bytes[26])?;
            if generation == 0 || completed & (1_u64 << (mission.value() - 1)) == 0 {
                return Err(
                    "Saved mission progress disagrees with its terminal receipt.".to_owned(),
                );
            }
            Some(CreditStamp {
                mission,
                bundle: bytes[32..64].try_into().unwrap(),
                session: SessionId(u64::from_le_bytes(bytes[64..72].try_into().unwrap())),
                report: ReportId(u64::from_le_bytes(bytes[72..80].try_into().unwrap())),
            })
        };
        Ok(Self {
            completed,
            resume,
            generation,
            last_credit,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MissionResolution {
    /// A loss, Draw or abandoned match never advances the mission cursor.
    Retry(MissionId),
    Won {
        mission: MissionId,
        next: Option<MissionId>,
        credit: MissionCredit,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionCredit {
    before: MissionProgress,
    after: MissionProgress,
}

impl MissionCredit {
    pub fn progress(&self) -> &MissionProgress {
        &self.after
    }
    /// A fresh campaign's credit for winning `mission`.
    #[cfg(test)]
    pub(crate) fn fresh_win(mission: MissionId) -> Self {
        let before = MissionProgress::default();
        let mut after = before.clone();
        after.generation = 1;
        after.completed = 1 << (mission.value() - 1);
        after.resume = MissionId::new(mission.value() + 1).unwrap();
        after.last_credit = Some(CreditStamp {
            mission,
            bundle: [0; 32],
            session: SessionId(1),
            report: ReportId(1),
        });
        Self { before, after }
    }
}

#[derive(Clone, Debug)]
pub struct MissionAttempt {
    mission: MissionId,
    bundle: [u8; 32],
    human: TeamId,
    session: SessionId,
    observed: Option<ReportId>,
}

impl MissionAttempt {
    /// The desktop binds this after actual normal Factory and frozen-session
    /// admission, using the retained human TeamId rather than a shuffled slot.
    pub fn started(
        mission: MissionId,
        bundle: [u8; 32],
        human: TeamId,
        session: SessionId,
    ) -> Self {
        Self {
            mission,
            bundle,
            human,
            session,
            observed: None,
        }
    }

    pub fn observe(
        &mut self,
        round: &CompletedRound,
        progress: &MissionProgress,
    ) -> Result<Option<MissionResolution>, String> {
        if round.session().id() != self.session {
            return Err("The terminal result belongs to a different mission attempt.".to_owned());
        }
        if let Some(report) = self.observed {
            return if report == round.result().report {
                Ok(None)
            } else {
                Err("The mission attempt already retained another result.".to_owned())
            };
        }
        if !round
            .session()
            .draft()
            .teams
            .iter()
            .any(|team| team.team == self.human)
            || round.team_health().is_none()
            || round.outcome_health().is_none()
        {
            return Err(
                "The mission result lacks its actual selected-team/health observation.".to_owned(),
            );
        }
        let resolution = match round.outcome() {
            RoundOutcome::Unavailable => {
                return Err("Report-only results cannot grant mission progress.".to_owned());
            }
            RoundOutcome::Winner(team) if team == self.human => {
                let next = (self.mission.value() < MISSION_COUNT).then(|| {
                    MissionId::new(self.mission.value() + 1).expect("bounded next mission")
                });
                let mut after = progress.clone();
                after.generation = after.generation.checked_add(1).ok_or(
                    "Mission progress generation is exhausted; previous progress retained.",
                )?;
                after.completed |= 1_u64 << (self.mission.value() - 1);
                // 47545f..4754ad finishes at45 and resets the original cursor0.
                // The UI retains final Results; a new campaign resumes at1.
                after.resume = next.unwrap_or(MissionId::new(1).unwrap());
                after.last_credit = Some(CreditStamp {
                    mission: self.mission,
                    bundle: self.bundle,
                    session: self.session,
                    report: round.result().report,
                });
                MissionResolution::Won {
                    mission: self.mission,
                    next,
                    credit: MissionCredit {
                        before: progress.clone(),
                        after,
                    },
                }
            }
            RoundOutcome::Winner(_) | RoundOutcome::Draw => MissionResolution::Retry(self.mission),
        };
        self.observed = Some(round.result().report);
        Ok(Some(resolution))
    }
}

#[derive(Clone, Debug)]
pub struct MissionProgressStore {
    content: ContentStore,
}

impl MissionProgressStore {
    pub fn new(directory: PathBuf, original_roots: Vec<PathBuf>) -> Result<Self, String> {
        ContentStore::new(directory, original_roots, FILE, BYTES).map(|content| Self { content })
    }
    /// Forget every win: the saved record returns to a fresh campaign.
    pub fn reset(&self) -> Result<MissionProgress, String> {
        let fresh = MissionProgress::default();
        self.content.save(&fresh.encode())?;
        Ok(fresh)
    }
    pub fn load(&self) -> Result<MissionProgress, String> {
        self.content.load()?.map_or_else(
            || Ok(MissionProgress::default()),
            |bytes| MissionProgress::decode(&bytes),
        )
    }
    /// Compare-and-commit against the saved generation. Repeated callbacks,
    /// redraws and retry after an interrupted caller cannot write twice.
    #[cfg(test)]
    pub fn commit(&self, credit: &MissionCredit) -> Result<bool, String> {
        self.commit_checked(credit, || Ok(()))
    }
    pub(crate) fn commit_checked(
        &self,
        credit: &MissionCredit,
        checkpoint: impl FnMut() -> Result<(), String>,
    ) -> Result<bool, String> {
        let current = self.load()?;
        if current == credit.after {
            return Ok(false);
        }
        if current != credit.before {
            return Err(
                "Mission progress changed since this result; reload before saving.".to_owned(),
            );
        }
        let bytes = credit.after.encode();
        MissionProgress::decode(&bytes)?;
        self.content.save_checked(&bytes, checkpoint)?;
        Ok(true)
    }
}

#[cfg(test)]
mod unlock_tests {
    use super::*;

    fn progress(won: &[u8], resume: u8) -> MissionProgress {
        let mut progress = MissionProgress {
            resume: MissionId::new(resume).unwrap(),
            ..MissionProgress::default()
        };
        for &mission in won {
            progress.completed |= 1 << (mission - 1);
        }
        progress
    }
    fn id(value: u8) -> MissionId {
        MissionId::new(value).unwrap()
    }

    #[test]
    fn track_firsts_wins_and_the_resume_point_unlock_missions() {
        let fresh = progress(&[], 1);
        for first in [1, 16, 31] {
            assert!(fresh.unlocked(id(first)));
        }
        assert!(!fresh.unlocked(id(2)));
        assert!(!fresh.unlocked(id(17)));
        assert!(progress(&[], 7).unlocked(id(7)));
        // A win unlocks itself and the mission after it, not the one after that.
        let won = progress(&[4], 1);
        assert!(won.unlocked(id(4)));
        assert!(won.unlocked(id(5)));
        assert!(!won.unlocked(id(6)));
    }

    #[test]
    fn reset_saves_a_fresh_campaign() {
        let directory = crate::test_support::TestDirectory::new("w2-mission-reset");
        let store = MissionProgressStore::new(directory.to_path_buf(), Vec::new()).unwrap();
        let saved = MissionProgress {
            generation: 1,
            last_credit: Some(CreditStamp {
                mission: id(2),
                bundle: [0; 32],
                session: SessionId(1),
                report: ReportId(1),
            }),
            ..progress(&[1, 2], 3)
        };
        store.content.save(&saved.encode()).unwrap();
        assert_eq!(store.load().unwrap(), saved);
        assert_eq!(store.reset().unwrap(), MissionProgress::default());
        assert_eq!(store.load().unwrap(), MissionProgress::default());
    }

    #[test]
    fn full_three_track_progression_unlocks_persists_and_resets_cursor_after_45() {
        use w2_app::{
            AppState, HomeAction, MatchDraft, MatchResult, ResolvedSeed, SeedProvenance,
            TeamSelection, ValidationAcceptance, ValidationProfileId,
            round_series::{TeamRoundHealth, TerminalRoundObservation},
        };

        let directory = crate::test_support::TestDirectory::new("w2-mission-full-tracks");
        let store = MissionProgressStore::new(directory.to_path_buf(), Vec::new()).unwrap();
        let mut current = store.load().unwrap();
        assert_eq!(current.completed_count(), 0);
        assert_eq!(current.resume(), id(1));
        for track in MissionTrack::ALL {
            assert!(current.unlocked(track.first()));
            assert_eq!(track.completed_count(&current), 0);
        }

        let human = TeamId(1);
        let opponent = TeamId(2);
        let draft = MatchDraft {
            teams: vec![
                TeamSelection {
                    team: human,
                    sound_bank: None,
                },
                TeamSelection {
                    team: opponent,
                    sound_bank: None,
                },
            ],
            ..MatchDraft::default()
        };
        let mut app = AppState::new(draft).unwrap();
        app.activate_home(HomeAction::LocalHotseat).unwrap();

        let health = [
            TeamRoundHealth {
                team: human,
                remaining: 100,
            },
            TeamRoundHealth {
                team: opponent,
                remaining: 0,
            },
        ];
        let mut earlier_credit: Option<MissionCredit> = None;

        for number in 1..=MISSION_COUNT {
            let mission = id(number);
            assert!(
                current.unlocked(mission),
                "mission {number} should be unlocked"
            );
            if number < MISSION_COUNT
                && !MissionTrack::ALL
                    .iter()
                    .any(|track| track.first() == id(number + 1))
            {
                assert!(
                    !current.unlocked(id(number + 1)),
                    "mission {} should stay locked before winning {number}",
                    number + 1
                );
            }

            let session = app
                .start_match(ValidationAcceptance {
                    seed: ResolvedSeed {
                        value: u32::from(number),
                        provenance: SeedProvenance::CallerResolved,
                    },
                    profile: ValidationProfileId(1),
                })
                .unwrap()
                .id();
            let result = MatchResult {
                report: ReportId(u64::from(number)),
            };
            app.finish_round_observed(
                session,
                result,
                RoundOutcome::Winner(human),
                TerminalRoundObservation {
                    health: &health,
                    statistics: None,
                    series_rules: None,
                    inventories: None,
                    outcome_health: Some(&health),
                    forced_draw: false,
                },
            )
            .unwrap();
            let round = app.round_series().unwrap().rounds().last().unwrap();
            let mut attempt = MissionAttempt::started(mission, [number; 32], human, session);
            let resolution = attempt
                .observe(round, &current)
                .unwrap()
                .expect("first observation yields resolution");
            // Duplicate observation of the same report is a no-op.
            assert_eq!(attempt.observe(round, &current), Ok(None));

            let MissionResolution::Won {
                mission: won_id,
                next,
                credit,
            } = resolution
            else {
                panic!("expected win for mission {number}");
            };
            assert_eq!(won_id, mission);
            assert_eq!(next, (number < MISSION_COUNT).then(|| id(number + 1)));

            // Commit to disk, verify idempotent replay, and verify stale credits cannot overwrite.
            assert_eq!(store.commit(&credit), Ok(true));
            assert_eq!(store.commit(&credit), Ok(false));
            if let Some(stale) = &earlier_credit {
                assert!(store.commit(stale).is_err());
            }
            earlier_credit = Some(credit);

            // Simulate a restart by reloading from disk.
            current = store.load().unwrap();
            assert!(current.completed(mission));
            assert_eq!(current.completed_count(), u32::from(number));
            let expected_resume = if number < MISSION_COUNT {
                id(number + 1)
            } else {
                id(1)
            };
            assert_eq!(current.resume(), expected_resume);

            app.back().unwrap();
        }

        for track in MissionTrack::ALL {
            assert_eq!(track.completed_count(&current), 15);
        }
        assert_eq!(current.completed_count(), u32::from(MISSION_COUNT));
        assert_eq!(current.resume(), id(1));
    }
}
