//! The frontend's twelve-pair selected-team shuffle, distinct from byte shuffle.

use core::fmt;

use crate::FrontendRandom;

/// The original selected-team constructor has six entries.
pub const MAX_ROSTER_TEAMS: usize = 6;
/// A playable ordinary match has at least two teams.
pub const MIN_ROSTER_TEAMS: usize = 2;
/// Selected-team preparation always attempts twelve swaps.
pub const ROSTER_SWAP_PAIRS: usize = 12;

/// Reseed and shuffle complete selected-team values in original preparation order.
///
/// Each of the twelve iterations consumes two successive draws modulo the team
/// count, including self-swaps. The stream finishes exactly twenty-four draws
/// after `seed`, independently of the accepted count or preceding stream state.
/// This differs from [`FrontendRandom::shuffle_bytes`], which iterates by count.
///
/// A value must include its source identity and all team-owned state. Swapping
/// separate name, stock or colour arrays would lose that original relationship.
/// Counts outside the normal client's two-to-six-team domain fail before either
/// the supplied stream or the roster changes.
pub fn shuffle_roster<T>(
    random: &mut FrontendRandom,
    seed: u32,
    teams: &mut [T],
) -> Result<(), RosterCountError> {
    let count = teams.len();
    if !(MIN_ROSTER_TEAMS..=MAX_ROSTER_TEAMS).contains(&count) {
        return Err(RosterCountError { actual: count });
    }
    random.reseed(seed);
    for _ in 0..ROSTER_SWAP_PAIRS {
        let first = usize::from(random.next_u15()) % count;
        let second = usize::from(random.next_u15()) % count;
        if first != second {
            teams.swap(first, second);
        }
    }
    Ok(())
}

/// A roster outside the checked ordinary-match preparation domain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RosterCountError {
    pub actual: usize,
}

impl fmt::Display for RosterCountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "roster has {} teams; expected {MIN_ROSTER_TEAMS} through {MAX_ROSTER_TEAMS}",
            self.actual
        )
    }
}

impl core::error::Error for RosterCountError {}

#[cfg(test)]
mod tests {
    use super::{RosterCountError, shuffle_roster};
    use crate::FrontendRandom;

    #[test]
    fn twelve_pair_vectors_cover_every_normal_roster_count() {
        // Static composition of original 42bf6c's twelve-pair loop and the
        // already captured 496b00 recurrence. These are not a claim that the
        // complete original shuffle or frontend session was executed.
        let cases: &[(u32, &[usize], u32, u16)] = &[
            (0, &[1, 0], 0xe532_ab58, 18_457),
            (0, &[1, 2, 0], 0xe532_ab58, 18_457),
            (0, &[3, 2, 0, 1], 0xe532_ab58, 18_457),
            (0, &[1, 4, 2, 0, 3], 0xe532_ab58, 18_457),
            (0, &[4, 2, 5, 0, 1, 3], 0xe532_ab58, 18_457),
            (1, &[1, 0], 0x0099_4439, 292),
            (1, &[2, 0, 1], 0x0099_4439, 292),
            (1, &[0, 1, 2, 3], 0x0099_4439, 292),
            (1, &[2, 1, 3, 0, 4], 0x0099_4439, 292),
            (1, &[0, 5, 1, 4, 2, 3], 0x0099_4439, 292),
            (u32::MAX, &[2, 4, 3, 1, 0, 5], 0xc9cc_1277, 3_855),
            (0xdead_beef, &[3, 2, 4, 1, 0, 5], 0x0d7f_6367, 22_596),
        ];
        for &(seed, expected, state, next) in cases {
            let mut teams = [0, 1, 2, 3, 4, 5];
            let mut random = FrontendRandom::new(0x0123_4567);
            shuffle_roster(&mut random, seed, &mut teams[..expected.len()]).unwrap();
            assert_eq!(&teams[..expected.len()], expected);
            assert_eq!(random.state(), state);
            assert_eq!(random.next_u15(), next);
        }
    }

    #[test]
    fn fifteen_captured_original_rosters_retain_complete_entries_parallel_ids_tails_and_next_state()
    {
        // Selected original 42bf6c capture: 15 cases, two through six teams,
        // seeds1/123/ffffffff. RUN.json SHA256:
        // 6fd7999d96c49a3c5e2911da865ee65448503ef450931666e3bab698394968de.
        // Only synthetic entry bytes/source IDs are reproduced here. This is
        // not a complete frontend, profile-storage or turn-engine capture.
        let cases: &[(u32, &[usize], u32, u16, u32)] = &[
            (1, &[1, 0], 0x00994439, 292, 0x8124f618),
            (123, &[0, 1], 0x0f7e1f73, 12_383, 0xb05fcc6a),
            (u32::MAX, &[0, 1], 0xc9cc1277, 3_855, 0x0f0f035e),
            (1, &[2, 0, 1], 0x00994439, 292, 0x8124f618),
            (123, &[2, 0, 1], 0x0f7e1f73, 12_383, 0xb05fcc6a),
            (u32::MAX, &[1, 2, 0], 0xc9cc1277, 3_855, 0x0f0f035e),
            (1, &[0, 1, 2, 3], 0x00994439, 292, 0x8124f618),
            (123, &[0, 2, 1, 3], 0x0f7e1f73, 12_383, 0xb05fcc6a),
            (u32::MAX, &[2, 3, 0, 1], 0xc9cc1277, 3_855, 0x0f0f035e),
            (1, &[2, 1, 3, 0, 4], 0x00994439, 292, 0x8124f618),
            (123, &[2, 3, 0, 4, 1], 0x0f7e1f73, 12_383, 0xb05fcc6a),
            (u32::MAX, &[0, 3, 4, 2, 1], 0xc9cc1277, 3_855, 0x0f0f035e),
            (1, &[0, 5, 1, 4, 2, 3], 0x00994439, 292, 0x8124f618),
            (123, &[3, 0, 1, 2, 5, 4], 0x0f7e1f73, 12_383, 0xb05fcc6a),
            (u32::MAX, &[2, 4, 3, 1, 0, 5], 0xc9cc1277, 3_855, 0x0f0f035e),
        ];
        let original: [([u8; 0x108], u32); 6] = core::array::from_fn(|ordinal| {
            (
                core::array::from_fn(|offset| (ordinal * 37 + offset * 13) as u8),
                0xabc000 + ordinal as u32,
            )
        });
        for &(seed, expected, post24, next_draw, next_state) in cases {
            let mut entries = original;
            let mut random = FrontendRandom::new(0x13579bdf);
            shuffle_roster(&mut random, seed, &mut entries[..expected.len()]).unwrap();
            for (runtime, &constructor) in expected.iter().enumerate() {
                assert_eq!(
                    entries[runtime], original[constructor],
                    "whole entry/source seed{seed} team{runtime}"
                );
            }
            assert_eq!(
                &entries[expected.len()..],
                &original[expected.len()..],
                "unselected tail seed{seed}"
            );
            assert_eq!(random.state(), post24, "post24 state seed{seed}");
            assert_eq!(random.next_u15(), next_draw, "next draw seed{seed}");
            assert_eq!(random.state(), next_state, "next state seed{seed}");
        }
    }

    #[test]
    fn source_identity_and_owned_fields_move_as_complete_values() {
        // Constructor order, selected slot, library identity and stock are
        // intentionally different so independent array shuffles cannot pass.
        let mut teams = [
            (0, 5, 900, [3, 8], "First"),
            (1, 1, 700, [4, 9], "Second"),
            (2, 4, 800, [5, 10], "Third"),
        ];
        shuffle_roster(&mut FrontendRandom::new(99), 1, &mut teams).unwrap();
        assert_eq!(
            teams,
            [
                (2, 4, 800, [5, 10], "Third"),
                (0, 5, 900, [3, 8], "First"),
                (1, 1, 700, [4, 9], "Second"),
            ]
        );
    }

    #[test]
    fn prior_frontend_draws_do_not_change_explicitly_seeded_roster_order() {
        let mut before = FrontendRandom::new(1);
        before.next_u15();
        let mut pristine = FrontendRandom::new(0);
        let mut first = [0, 1, 2, 3, 4, 5];
        let mut second = first;
        shuffle_roster(&mut before, 0xdead_beef, &mut first).unwrap();
        shuffle_roster(&mut pristine, 0xdead_beef, &mut second).unwrap();
        assert_eq!(first, second);
        assert_eq!(before, pristine);
    }

    #[test]
    fn unplayable_or_oversized_rosters_preserve_values_and_random_state() {
        for count in [0, 1, 7, 8] {
            let mut teams = [9; 8];
            let mut random = FrontendRandom::new(0xdead_beef);
            assert_eq!(
                shuffle_roster(&mut random, 1, &mut teams[..count]),
                Err(RosterCountError { actual: count })
            );
            assert_eq!(teams, [9; 8]);
            assert_eq!(random.state(), 0xdead_beef);
        }
    }
}
