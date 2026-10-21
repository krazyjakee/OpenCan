//! Explicit state for original game random leaves and percentage variation.
//!
//! Original leaves 0x45ca10, 0x45ca40 and 0x45ca70 use the same wrapping
//! update on distinct engine words. Routing preserves their field identities;
//! authoritative/presentation roles and the complete draw schedule remain open.

const MULTIPLIER: u32 = 0x0019_660d;
const INCREMENT: u32 = 0x3c6e_f35f;

/// One owned original game random state, initialized explicitly by its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameRandom {
    state: u32,
}

impl GameRandom {
    pub const fn new(state: u32) -> Self {
        Self { state }
    }

    pub const fn state(&self) -> u32 {
        self.state
    }

    /// Advance one draw and return the complete updated 32-bit state word.
    pub fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT);
        self.state
    }
}

/// Original engine field identities, without assigning unverified stream roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameRandomStream {
    /// Original leaf 0x45ca10 updates engine +0x30c8.
    State30c8,
    /// Original leaf 0x45ca40 updates engine +0x113c.
    State113c,
    /// Original leaf 0x45ca70 and variation 0x45c9b0 update engine +0x1138.
    State1138,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameRandomStates {
    pub state_30c8: u32,
    pub state_113c: u32,
    pub state_1138: u32,
}

/// Three independent original engine words with explicit initialization.
///
/// This state contains no clock, entropy source, default seed or implicit draw
/// schedule. Every operation uses fixed storage and bounded integer work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameRandomStreams {
    state_30c8: GameRandom,
    state_113c: GameRandom,
    state_1138: GameRandom,
}

impl GameRandomStreams {
    /// Seed all three words equally, modeling the observed seed assignments.
    /// Other original constructor code may draw between those assignments.
    pub const fn new(seed: u32) -> Self {
        Self::from_states(GameRandomStates {
            state_30c8: seed,
            state_113c: seed,
            state_1138: seed,
        })
    }

    /// Restore independently advanced state words without drawing or reseeding.
    pub const fn from_states(states: GameRandomStates) -> Self {
        Self {
            state_30c8: GameRandom::new(states.state_30c8),
            state_113c: GameRandom::new(states.state_113c),
            state_1138: GameRandom::new(states.state_1138),
        }
    }

    pub const fn states(&self) -> GameRandomStates {
        GameRandomStates {
            state_30c8: self.state_30c8.state(),
            state_113c: self.state_113c.state(),
            state_1138: self.state_1138.state(),
        }
    }

    pub fn next_u32(&mut self, stream: GameRandomStream) -> u32 {
        match stream {
            GameRandomStream::State30c8 => self.state_30c8.next_u32(),
            GameRandomStream::State113c => self.state_113c.next_u32(),
            GameRandomStream::State1138 => self.state_1138.next_u32(),
        }
    }

    /// Original 0x45c9b0 percentage variation, including mixed signed divisions.
    ///
    /// Wrap the signed argument product, divide it by 100 toward zero, then
    /// consume one +0x1138 draw even if that amplitude is zero. Multiply the
    /// low draw byte by the amplitude with word wrapping and divide the unsigned
    /// product by 255. Final subtraction/addition also wrap. Negative/overflowing
    /// inputs deliberately retain these original arithmetic semantics.
    pub fn percentage_variation(&mut self, base: i32, percent: i32) -> i32 {
        let amplitude = base.wrapping_mul(percent) / 100;
        let draw = self.next_u32(GameRandomStream::State1138);
        let scaled = (draw & 0xff).wrapping_mul(amplitude as u32) / 255;
        scaled
            .wrapping_sub(amplitude as u32)
            .wrapping_add(base as u32) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_full_updated_words_for_zero_max_and_high_bit_states() {
        for (state, expected) in [
            (0, 0x3c6e_f35f),
            (u32::MAX, 0x3c55_8d52),
            (0x8000_0000, 0xbc6e_f35f),
        ] {
            let mut random = GameRandom::new(state);
            assert_eq!(random.state(), state);
            assert_eq!(random.next_u32(), expected);
            assert_eq!(random.state(), expected);
        }
    }

    #[test]
    fn retains_exact_sequence_and_can_resume_from_explicit_state() {
        let mut random = GameRandom::new(0);
        for expected in [
            1_013_904_223,
            1_196_435_762,
            3_519_870_697,
            2_868_466_484,
            1_649_599_747,
        ] {
            assert_eq!(random.next_u32(), expected);
            assert_eq!(random.state(), expected);
        }
        let mut resumed = GameRandom::new(random.state());
        for _ in 0..16 {
            assert_eq!(resumed.next_u32(), random.next_u32());
            assert_eq!(resumed.state(), random.state());
        }
    }

    #[test]
    fn common_seed_does_not_merge_independently_addressed_streams() {
        let mut streams = GameRandomStreams::new(0);
        assert_eq!(streams.next_u32(GameRandomStream::State113c), 1_013_904_223);
        assert_eq!(streams.next_u32(GameRandomStream::State113c), 1_196_435_762);
        assert_eq!(
            streams.states(),
            GameRandomStates {
                state_30c8: 0,
                state_113c: 1_196_435_762,
                state_1138: 0,
            }
        );
        assert_eq!(streams.next_u32(GameRandomStream::State30c8), 1_013_904_223);
        assert_eq!(streams.next_u32(GameRandomStream::State1138), 1_013_904_223);
    }

    #[test]
    fn restores_full_states_and_routes_each_leaf_to_only_its_word() {
        let initial = GameRandomStates {
            state_30c8: u32::MAX,
            state_113c: 0,
            state_1138: 0x8000_0000,
        };
        let streams = GameRandomStreams::from_states(initial);
        assert_eq!(streams.states(), initial);
        for (stream, expected) in [
            (GameRandomStream::State30c8, 0x3c55_8d52),
            (GameRandomStream::State113c, 0x3c6e_f35f),
            (GameRandomStream::State1138, 0xbc6e_f35f),
        ] {
            let mut selected = streams;
            assert_eq!(selected.next_u32(stream), expected);
            let state = selected.states();
            match stream {
                GameRandomStream::State30c8 => {
                    assert_eq!(state.state_30c8, expected);
                    assert_eq!(state.state_113c, initial.state_113c);
                    assert_eq!(state.state_1138, initial.state_1138);
                }
                GameRandomStream::State113c => {
                    assert_eq!(state.state_30c8, initial.state_30c8);
                    assert_eq!(state.state_113c, expected);
                    assert_eq!(state.state_1138, initial.state_1138);
                }
                GameRandomStream::State1138 => {
                    assert_eq!(state.state_30c8, initial.state_30c8);
                    assert_eq!(state.state_113c, initial.state_113c);
                    assert_eq!(state.state_1138, expected);
                }
            }
        }
    }

    #[test]
    fn variation_preserves_unsigned_second_division_and_word_overflows() {
        // Fixed mathematical vectors exercise signed first division, unsigned
        // second division, both products' low words and final signed conversion.
        for (seed, base, percent, expected) in [
            (0, 10, 50, 6),
            (0, -10, 50, 16_843_002),
            (0, 10, -50, 16_843_022),
            (0, -10, -50, -14),
            (0, i32::MAX, 2, i32::MAX),
            (0, i32::MIN, -1, -2_117_166_233),
            (32, i32::MAX, 1, 2_130_640_637),
            (0, i32::MAX, -1, -2_117_166_234),
        ] {
            let mut streams = GameRandomStreams::new(seed);
            assert_eq!(streams.percentage_variation(base, percent), expected);
            assert_eq!(streams.states().state_30c8, seed);
            assert_eq!(streams.states().state_113c, seed);
            assert_eq!(
                streams.states().state_1138,
                if seed == 0 {
                    1_013_904_223
                } else {
                    1_067_169_023
                }
            );
        }
    }

    #[test]
    fn zero_variation_still_consumes_exactly_one_shared_1138_draw() {
        let mut streams = GameRandomStreams::new(0);
        assert_eq!(streams.percentage_variation(123, 0), 123);
        assert_eq!(streams.states().state_1138, 1_013_904_223);
        assert_eq!(streams.next_u32(GameRandomStream::State1138), 1_196_435_762);
        assert_eq!(streams.percentage_variation(0, i32::MIN), 0);
        assert_eq!(streams.states().state_1138, 3_519_870_697);
        assert_eq!(streams.states().state_30c8, 0);
        assert_eq!(streams.states().state_113c, 0);
    }

    #[test]
    fn first_signed_division_truncates_negative_nonintegral_amplitude_toward_zero() {
        // This seed produces a zero low byte, isolating the first division.
        let mut streams = GameRandomStreams::new(229);
        assert_eq!(streams.percentage_variation(-11, 25), -9);
        assert_eq!(streams.states().state_1138, 1_395_080_448);
        assert_eq!(streams.states().state_30c8, 229);
        assert_eq!(streams.states().state_113c, 229);
    }
}

/// Original available/dealt ticket lists. A deal swap-removes one available
/// entry into the dealt list; an emptied available list is refilled from the
/// dealt list in deal order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DealDeck<T, const N: usize> {
    pub(crate) available: [T; N],
    pub(crate) available_len: u8,
    pub(crate) dealt: [T; N],
    pub(crate) dealt_len: u8,
}

impl<T: Copy, const N: usize> DealDeck<T, N> {
    pub(crate) const fn new(available: [T; N], available_len: u8, empty: T) -> Self {
        Self {
            available,
            available_len,
            dealt: [empty; N],
            dealt_len: 0,
        }
    }

    /// `selector` is the call site's 16-bit draw, reduced modulo the current
    /// available count. Callers reject an empty deck first.
    pub(crate) fn deal(&mut self, selector: u32) -> T {
        let index = selector as usize % usize::from(self.available_len);
        let value = self.available[index];
        self.dealt[usize::from(self.dealt_len)] = value;
        self.dealt_len += 1;
        self.available_len -= 1;
        self.available[index] = self.available[usize::from(self.available_len)];
        if self.available_len == 0 {
            self.available[..usize::from(self.dealt_len)]
                .copy_from_slice(&self.dealt[..usize::from(self.dealt_len)]);
            self.available_len = self.dealt_len;
            self.dealt_len = 0;
        }
        value
    }
}

impl<const N: usize> DealDeck<u32, N> {
    /// Canonical `[available; N], available_len, [dealt; N], dealt_len` words.
    pub(crate) fn write_words(&self, words: &mut [u32]) {
        words[..N].copy_from_slice(&self.available);
        words[N] = u32::from(self.available_len);
        words[N + 1..2 * N + 1].copy_from_slice(&self.dealt);
        words[2 * N + 1] = u32::from(self.dealt_len);
    }
}
