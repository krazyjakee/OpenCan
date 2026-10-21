//! The original frontend's 32-bit random helper and byte swap-shuffle consumer.
//!
//! This is not a gameplay RNG selection.

use core::fmt;

/// Maximum byte count accepted by the recovered frontend consumer.
pub const MAX_SHUFFLE_BYTES: usize = 255;

/// Explicitly seeded state for the original frontend's 15-bit random helper.
///
/// State retains all 32 bits, including bits omitted from each returned draw.
/// No implicit initialization, clock access, or automatic reseeding occurs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrontendRandom {
    state: u32,
}

impl FrontendRandom {
    /// Create an independent stream with the full supplied 32-bit seed.
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    /// Replace the full stream state without consuming a draw.
    pub const fn reseed(&mut self, seed: u32) {
        self.state = seed;
    }

    /// Return the full current state for capture or explicit restoration.
    pub const fn state(&self) -> u32 {
        self.state
    }

    /// Advance the wrapping 32-bit recurrence and return bits 16 through 30.
    pub const fn next_u15(&mut self) -> u16 {
        self.state = self.state.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        ((self.state >> 16) & 0x7fff) as u16
    }

    /// Perform the recovered frontend byte swap-shuffle.
    ///
    /// For a nonempty slice of length `n`, this consumes exactly `2 * n`
    /// draws: each iteration selects two indices by reducing successive draws
    /// modulo `n` and swaps them if different. Self-swaps still consume both
    /// draws. This does not guarantee a uniform permutation.
    ///
    /// Empty slices consume no draws. Lengths above [`MAX_SHUFFLE_BYTES`] are
    /// rejected before changing the stream or any byte in the slice.
    pub fn shuffle_bytes(&mut self, values: &mut [u8]) -> Result<(), ShuffleError> {
        let count = values.len();
        if count > MAX_SHUFFLE_BYTES {
            return Err(ShuffleError::TooLong { actual: count });
        }
        if count == 0 {
            return Ok(());
        }
        for _ in 0..count {
            let first = usize::from(self.next_u15()) % count;
            let second = usize::from(self.next_u15()) % count;
            if first != second {
                values.swap(first, second);
            }
        }
        Ok(())
    }
}

/// An input outside the recovered frontend swap-shuffle's byte-count domain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShuffleError {
    TooLong { actual: usize },
}

impl fmt::Display for ShuffleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong { actual } => write!(
                f,
                "frontend byte shuffle length {actual} exceeds {MAX_SHUFFLE_BYTES}"
            ),
        }
    }
}

impl core::error::Error for ShuffleError {}

#[cfg(test)]
mod tests {
    use super::{FrontendRandom, MAX_SHUFFLE_BYTES, ShuffleError};

    #[test]
    fn matches_explicit_seed_vectors_and_full_state() {
        // Numerical expectations from the isolated original helper. The seed
        // values are synthetic; no original assets are included in fixtures.
        let cases: &[(u32, &[(u16, u32)])] = &[
            (
                0,
                &[
                    (38, 2_531_011),
                    (7_719, 505_908_858),
                    (21_238, 3_539_360_597),
                    (2_437, 159_719_620),
                ],
            ),
            (
                1,
                &[
                    (41, 2_745_024),
                    (18_467, 3_357_800_067),
                    (6_334, 415_139_642),
                    (26_500, 3_884_216_597),
                ],
            ),
            (
                u32::MAX,
                &[
                    (35, 2_316_998),
                    (29_739, 1_948_984_945),
                    (3_374, 2_368_614_256),
                    (11_141, 730_189_939),
                ],
            ),
            (
                0x8000_0000,
                &[
                    (38, 2_150_014_659),
                    (7_719, 2_653_392_506),
                    (21_238, 1_391_876_949),
                    (2_437, 2_307_203_268),
                ],
            ),
            (
                0xdead_beef,
                &[
                    (18_337, 3_349_274_102),
                    (16_920, 1_108_892_897),
                    (18_732, 3_375_123_488),
                    (19_770, 1_295_661_667),
                ],
            ),
        ];
        for &(seed, expected) in cases {
            let mut random = FrontendRandom::new(seed);
            assert_eq!(random.state(), seed);
            for &(output, state) in expected {
                assert_eq!(random.next_u15(), output, "seed {seed:#x}");
                assert_eq!(random.state(), state, "seed {seed:#x}");
            }
        }
    }

    #[test]
    fn reseed_replaces_full_state_without_a_draw() {
        let mut random = FrontendRandom::new(1);
        assert_eq!(random.next_u15(), 41);
        random.reseed(u32::MAX);
        assert_eq!(random.state(), u32::MAX);
        assert_eq!(random.next_u15(), 35);
        assert_eq!(random.state(), 2_316_998);
        random.reseed(1);
        assert_eq!(random.state(), 1);
        assert_eq!(random.next_u15(), 41);
    }

    #[test]
    fn empty_slice_does_not_consume_random_state() {
        let mut random = FrontendRandom::new(0xdead_beef);
        assert_eq!(random.shuffle_bytes(&mut []), Ok(()));
        assert_eq!(random.state(), 0xdead_beef);
    }

    #[test]
    fn single_byte_consumes_two_draws_even_for_a_self_swap() {
        let mut random = FrontendRandom::new(1);
        let mut values = [99];
        assert_eq!(random.shuffle_bytes(&mut values), Ok(()));
        assert_eq!(values, [99]);
        assert_eq!(random.state(), 3_357_800_067);
        assert_eq!(random.next_u15(), 6_334);
    }

    #[test]
    fn swap_shuffle_uses_two_draws_per_iteration_including_self_swaps() {
        let mut random = FrontendRandom::new(1);
        let mut values = [0, 1, 2, 3];
        // The original helper's first eight draws select (1,3), (2,0),
        // (1,0), (2,2). The fourth iteration consumes a self-swap.
        assert_eq!(random.shuffle_bytes(&mut values), Ok(()));
        assert_eq!(values, [3, 2, 0, 1]);
        assert_eq!(random.state(), 1_924_036_713);
        assert_eq!(random.next_u15(), 26_962);
    }

    #[test]
    fn equal_bytes_do_not_skip_draws() {
        let mut random = FrontendRandom::new(1);
        let mut values = [7; 4];
        assert_eq!(random.shuffle_bytes(&mut values), Ok(()));
        assert_eq!(values, [7; 4]);
        assert_eq!(random.state(), 1_924_036_713);
    }

    #[test]
    fn largest_supported_count_consumes_exactly_510_draws() {
        let mut random = FrontendRandom::new(0xdead_beef);
        let mut expected = random;
        let mut values = [0; MAX_SHUFFLE_BYTES];
        for (index, value) in values.iter_mut().enumerate() {
            *value = index as u8;
        }
        assert_eq!(random.shuffle_bytes(&mut values), Ok(()));
        for _ in 0..510 {
            expected.next_u15();
        }
        assert_eq!(random, expected);
        // Byte swaps preserve each supplied element, including at the bound.
        let mut seen = [false; MAX_SHUFFLE_BYTES];
        for value in values {
            assert!(!seen[usize::from(value)]);
            seen[usize::from(value)] = true;
        }
        assert!(seen.iter().all(|present| *present));
    }

    #[test]
    fn oversized_input_preserves_both_bytes_and_stream() {
        let mut random = FrontendRandom::new(1);
        random.next_u15();
        let before = random;
        let mut values = [42; MAX_SHUFFLE_BYTES + 1];
        values[0] = 3;
        values[MAX_SHUFFLE_BYTES] = 9;
        let original = values;
        assert_eq!(
            random.shuffle_bytes(&mut values),
            Err(ShuffleError::TooLong {
                actual: MAX_SHUFFLE_BYTES + 1,
            })
        );
        assert_eq!(random, before);
        assert_eq!(values, original);
    }
}
