//! Selected406cd0/417ea0 initialization and402a90/402b20 placement consumption.

use crate::ground_step::GroundPosition;
use crate::random::{GameRandomStream, GameRandomStreams};

pub const MAX_PLACEMENT_KEYS: usize = 128;
pub const WORMS_PER_TEAM: usize = 8;
pub const MAX_TEAMS: usize = 6;
/// Physical team/worm slots retain the original eight-worm stride.
pub const MATCH_WORMS: usize = MAX_TEAMS * WORMS_PER_TEAM;
pub const MAX_ACTIVE_WORMS: usize = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementError {
    TooManyKeys,
    DuplicateKey(u32),
    Empty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacementPool {
    keys: [u32; MAX_PLACEMENT_KEYS],
    len: usize,
}

impl PlacementPool {
    pub fn new(keys: &[u32]) -> Result<Self, PlacementError> {
        if keys.len() > MAX_PLACEMENT_KEYS {
            return Err(PlacementError::TooManyKeys);
        }
        for (index, key) in keys.iter().enumerate() {
            if keys[..index].contains(key) {
                return Err(PlacementError::DuplicateKey(*key));
            }
        }
        let mut retained = [0; MAX_PLACEMENT_KEYS];
        retained[..keys.len()].copy_from_slice(keys);
        Ok(Self {
            keys: retained,
            len: keys.len(),
        })
    }

    pub fn remaining(&self) -> &[u32] {
        &self.keys[..self.len]
    }

    /// Each retained LND unique key has weight1. Select by the original
    /// cumulative16.16 thresholds, then replace its entry with the last key.
    /// The already shifted random argument is masked, never reduced moduloN.
    pub fn take(&mut self, random_argument: u32) -> Result<u32, PlacementError> {
        if self.len == 0 {
            return Err(PlacementError::Empty);
        }
        let draw = random_argument & 0xffff;
        let index = (0..self.len)
            .find(|index| draw < (((index + 1) * 65536) / self.len) as u32)
            .expect("final original threshold is65536");
        let key = self.keys[index];
        self.len -= 1;
        self.keys[index] = self.keys[self.len];
        Ok(key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RosterInput<const N: usize = 2> {
    /// Explicit selected profile, independent of name-array length.
    pub counts: [u8; N],
    pub health: [[u16; WORMS_PER_TEAM]; N],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RosterError {
    InvalidTeamCount(usize),
    TooManyWorms(usize),
    InvalidCount { team: u8, count: u8 },
    InvalidHealth { team: u8, worm: u8, health: u16 },
    MissingPlacements,
    Placement(PlacementError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchWorm {
    /// Original densely constructed1-based team/worm identities.
    pub team: u8,
    pub worm: u8,
    pub position: GroundPosition,
    pub health: i32,
    pub pending_damage: i32,
    pub facing: i32,
    pub removed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roster {
    worms: [Option<MatchWorm>; MATCH_WORMS],
    counts: [u8; MAX_TEAMS],
}

impl Roster {
    /// Ephemeral controller observation of the sole movement/health owner.
    /// The match rebuilds this view after commit; it retains no second pose or
    /// mutable health table beside the actual actors.
    pub fn observe<const A: usize, const N: usize>(
        actors: &[Option<crate::worm_movement::PreparedControl>; A],
        counts: [u8; N],
    ) -> Self {
        Self {
            counts: core::array::from_fn(|team| counts.get(team).copied().unwrap_or(0)),
            worms: core::array::from_fn(|slot| {
                actors.get(slot).and_then(Option::as_ref).map(|actor| {
                    let words = actor.words();
                    let entry = words.body.contact.landing.entry;
                    let health = actor.health().expect("match actors have bound health");
                    MatchWorm {
                        team: entry.word_134 as u8,
                        worm: entry.word_138 as u8,
                        position: words.body.contact.landing.position,
                        health: health.current,
                        pending_damage: health.pending,
                        facing: words.body.contact.word_1a0 as i32,
                        removed: false,
                    }
                })
            }),
        }
    }
    /// Construct registered teams in ascending order, consuming one original30c8
    /// draw per actual417ea0 placement. Insufficient inputs reject before any
    /// caller-owned RNG/pool mutation. Facing points toward the1920px midpoint.
    pub fn initialize<const N: usize>(
        input: RosterInput<N>,
        pool: &mut PlacementPool,
        random: &mut GameRandomStreams,
    ) -> Result<Self, RosterError> {
        let team_count = input
            .counts
            .iter()
            .position(|count| *count == 0)
            .unwrap_or(N);
        if N > MAX_TEAMS || !(2..=MAX_TEAMS).contains(&team_count) {
            return Err(RosterError::InvalidTeamCount(team_count));
        }
        let limit = [0, 0, 8, 6, 4, 3, 3][team_count];
        let total = input
            .counts
            .iter()
            .map(|count| usize::from(*count))
            .sum::<usize>();
        if total > MAX_ACTIVE_WORMS {
            return Err(RosterError::TooManyWorms(total));
        }
        for (team, count) in input.counts.iter().copied().enumerate() {
            if (team < team_count && count > limit) || (team >= team_count && count != 0) {
                return Err(RosterError::InvalidCount {
                    team: team as u8 + 1,
                    count,
                });
            }
            for worm in 0..usize::from(count) {
                let health = input.health[team][worm];
                if health == 0 || health > 200 {
                    return Err(RosterError::InvalidHealth {
                        team: team as u8 + 1,
                        worm: worm as u8 + 1,
                        health,
                    });
                }
            }
        }
        if input
            .counts
            .iter()
            .map(|value| usize::from(*value))
            .sum::<usize>()
            > pool.len
        {
            return Err(RosterError::MissingPlacements);
        }
        let mut roster = Self {
            worms: [None; MATCH_WORMS],
            counts: core::array::from_fn(|team| input.counts.get(team).copied().unwrap_or(0)),
        };
        for team in 0..team_count {
            for worm in 0..usize::from(input.counts[team]) {
                let draw = random.next_u32(GameRandomStream::State30c8);
                let key = pool.take(draw >> 8).map_err(RosterError::Placement)?;
                let x = (key & 0xffff_0000) as i32;
                let y = key.wrapping_shl(16) as i32;
                roster.worms[team * WORMS_PER_TEAM + worm] = Some(MatchWorm {
                    team: team as u8 + 1,
                    worm: worm as u8 + 1,
                    position: GroundPosition { x, y },
                    health: i32::from(input.health[team][worm]),
                    pending_damage: 0,
                    facing: if x > 0x3bf_ffff { -1 } else { 1 },
                    removed: false,
                });
            }
        }
        Ok(roster)
    }

    pub fn worms(&self) -> &[Option<MatchWorm>; MATCH_WORMS] {
        &self.worms
    }
    pub fn worms_mut(&mut self) -> &mut [Option<MatchWorm>; MATCH_WORMS] {
        &mut self.worms
    }
    pub fn counts(&self) -> [u8; MAX_TEAMS] {
        self.counts
    }

    pub fn team_count(&self) -> usize {
        self.counts.iter().take_while(|count| **count != 0).count()
    }

    pub fn team_health(&self, team: u8) -> i32 {
        self.worms
            .iter()
            .flatten()
            .filter(|worm| worm.team == team && !worm.removed)
            .map(|worm| worm.health.max(0))
            .sum()
    }

    pub fn next_living_worm(&self, team: u8, previous: u8) -> Option<u8> {
        let count = *self.counts.get(usize::from(team.checked_sub(1)?))?;
        if count == 0 || previous > count {
            return None;
        }
        for advance in 1..=count {
            let candidate = (previous + advance - 1) % count + 1;
            let index = usize::from(team - 1) * WORMS_PER_TEAM + usize::from(candidate - 1);
            if self.worms[index].is_some_and(|worm| worm.health > 0 && !worm.removed) {
                return Some(candidate);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_uses_threshold_partition_and_last_entry_removal() {
        let mut pool = PlacementPool::new(&[10, 20, 30]).unwrap();
        assert_eq!(pool.take(21844), Ok(10));
        assert_eq!(pool.remaining(), &[30, 20]);
        assert_eq!(pool.take(32768), Ok(20));
        assert_eq!(pool.take(u32::MAX), Ok(30));
        assert_eq!(pool.take(0), Err(PlacementError::Empty));
    }

    #[test]
    fn initialization_preserves_raw_ordinal_holes_rng_order_and_initial_facing() {
        let keys = [0x0010_0020, 0x0500_0030, 0x0600_0040, 0x0300_0050];
        let input = RosterInput {
            counts: [2, 1],
            health: [[100; 8], [90; 8]],
        };
        let mut random = GameRandomStreams::new(123);
        let mut replay_random = random;
        let mut expected_pool = PlacementPool::new(&keys).unwrap();
        let expected = core::array::from_fn::<_, 3, _>(|_| {
            let draw = replay_random.next_u32(GameRandomStream::State30c8);
            expected_pool.take(draw >> 8).unwrap()
        });
        let mut pool = PlacementPool::new(&keys).unwrap();
        let roster = Roster::initialize(input, &mut pool, &mut random).unwrap();
        assert_eq!(random, replay_random);
        assert_eq!(pool, expected_pool);
        for (index, key) in [0, 1, 8].into_iter().zip(expected) {
            let worm = roster.worms[index].unwrap();
            assert_eq!(
                worm.position,
                GroundPosition::new((key & 0xffff_0000) as i32, key.wrapping_shl(16) as i32)
            );
            assert_eq!(worm.facing, if (key >> 16) < 960 { 1 } else { -1 });
        }
        assert!(roster.worms[2..8].iter().all(Option::is_none));
        assert_eq!(roster.team_health(1), 200);
        assert_eq!(roster.team_health(2), 90);
    }

    #[test]
    fn rejected_initialization_retains_complete_rng_and_pool() {
        let mut pool = PlacementPool::new(&[1]).unwrap();
        let mut random = GameRandomStreams::new(0xfeed);
        let before = (pool.clone(), random);
        assert_eq!(
            Roster::initialize(
                RosterInput {
                    counts: [1, 1],
                    health: [[100; 8]; 2]
                },
                &mut pool,
                &mut random
            ),
            Err(RosterError::MissingPlacements)
        );
        assert_eq!((pool, random), before);
    }
}

#[cfg(test)]
mod capacity_tests;
