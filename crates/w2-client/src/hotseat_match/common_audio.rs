//! Source-qualified common audio emissions from a successful match transaction.
//! These values describe original calls; no playback result feeds simulation.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommonCueSource {
    Actor {
        team: u32,
        worm: u32,
    },
    Team(u32),
    /// Existing non-roster registry appearance; never a fabricated speaker.
    Entity {
        slot: usize,
        appearance: u64,
    },
    Environment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommonCueDelivery {
    /// Original45c000 five-word deferred queue. It has no actor-owned handle.
    Queued,
    /// Original45bf60 immediate playback, retaining a real actor's handle.
    Direct,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonCue {
    pub source: CommonCueSource,
    pub banked: bool,
    pub delivery: CommonCueDelivery,
    /// Bank ordinal or effect ID, priority, frequency, gain, final scalar.
    /// The resolver replaces only word0; all producer scalar words survive.
    pub words: [u32; 5],
}

impl CommonCue {
    /// Typed receipt construction checks identity without inventing a speaker.
    pub(crate) fn validate(self, counts: &[u8]) -> Result<(), &'static str> {
        let team = |team: u32| team != 0 && (team as usize) <= counts.len();
        if !(2..=w2_sim::hotseat_match::MAX_TEAMS).contains(&counts.len())
            || counts.iter().any(|count| {
                *count == 0 || usize::from(*count) > w2_sim::hotseat_match::WORMS_PER_TEAM
            })
            || counts
                .iter()
                .map(|count| usize::from(*count))
                .sum::<usize>()
                > w2_sim::hotseat_match::MAX_ACTIVE_WORMS
        {
            return Err("The common cue has no admitted roster.");
        }
        match self.source {
            CommonCueSource::Actor { team: raw, worm } => {
                if !team(raw) || worm == 0 || worm > u32::from(counts[raw as usize - 1]) {
                    return Err("The common cue actor identity is outside the roster.");
                }
            }
            CommonCueSource::Team(raw) => {
                if !team(raw) || self.delivery == CommonCueDelivery::Direct {
                    return Err("The common cue team has no direct actor handle.");
                }
            }
            CommonCueSource::Entity { slot, .. } => {
                if !super::engine::is_projectile_key(slot)
                    || self.banked
                    || self.delivery == CommonCueDelivery::Direct
                {
                    return Err("The common entity cue has no speech bank or direct actor handle.");
                }
            }
            CommonCueSource::Environment => {
                if self.banked || self.delivery == CommonCueDelivery::Direct {
                    return Err("The common environment cue has no speech bank or actor handle.");
                }
            }
        }
        Ok(())
    }
}
