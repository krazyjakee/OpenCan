//! Documented mission groups, without a gameplay skill override.
//! The retained frontend captions name the first, second and last fifteen.
//! Actual4750b5 continues globally and ends only after mission45. Selecting a
//! group therefore chooses its first existing bundle; it changes no CPU word.
use super::{MissionId, MissionProgress};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionTrack {
    Beginner,
    Medium,
    Expert,
}

impl MissionTrack {
    pub const ALL: [Self; 3] = [Self::Beginner, Self::Medium, Self::Expert];

    pub fn name(self) -> &'static str {
        match self {
            Self::Beginner => "Beginner",
            Self::Medium => "Medium",
            Self::Expert => "Expert",
        }
    }

    pub fn first(self) -> MissionId {
        MissionId::new(match self {
            Self::Beginner => 1,
            Self::Medium => 16,
            Self::Expert => 31,
        })
        .expect("documented fifteen-mission groups")
    }

    pub fn last(self) -> MissionId {
        MissionId::new(self.first().value() + 14).expect("three groups cover45 missions")
    }

    pub fn containing(mission: MissionId) -> Self {
        match mission.value() {
            1..=15 => Self::Beginner,
            16..=30 => Self::Medium,
            _ => Self::Expert,
        }
    }

    pub fn completed_count(self, progress: &MissionProgress) -> u32 {
        (self.first().value()..=self.last().value())
            .filter(|&value| progress.completed(MissionId::new(value).expect("bounded group")))
            .count() as u32
    }
}
