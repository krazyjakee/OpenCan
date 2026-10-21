//! Explicit Landgen receiver RNG and the three-draw core prelude.
//!
//! Original `0x405720` updates receiver +8. This owned state is distinct from
//! frontend TLS and the original game's independently addressed random words.
//! It has no clock, implicit seed, complete generation algorithm or draw schedule
//! beyond the separately exposed bounded prelude.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationRandom {
    state: u32,
}

impl GenerationRandom {
    pub const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub const fn state(&self) -> u32 {
        self.state
    }

    /// Update the full receiver word with wrapping and return all 32 bits.
    pub fn next_u32(&mut self) -> u32 {
        self.state = self
            .state
            .wrapping_mul(0x0019_660d)
            .wrapping_add(0x3c6e_f35f);
        self.state
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationPrelude {
    /// State immediately after the third prelude draw, with no later reset.
    pub random: GenerationRandom,
    pub word_4248: i32,
    pub word_424c: i32,
    pub word_4250: u32,
    pub word_4254: u32,
    /// Third draw bits 16..18 plus initial seed bit 0 placed at bit 3.
    pub selector: u32,
}

/// Compute original core `0x406737..0x4067de` with three ordered draws.
///
/// The supplied seed is core argument 14. Preview mode 2 receives it from the
/// preview helper's argument 4, selected from the dispatcher's first numeric
/// input after argument reordering. The generate path passes 0x407640 argument
/// 6 through 0x4079b0 argument 3 to this core argument 14. These are raw argument
/// positions, not inferred shape or gameplay parameter meanings.
///
/// Core arguments 17 and 18 each wrap a left shift by sixteen, divide that
/// signed word by 50 toward zero, then wrapping-add 0x8000. The first draw
/// supplies low16+0x10000; the second supplies ((draw&0xfffe)>>1)+0x10000.
/// The selector uses the original seed's parity, never the advanced state's.
/// Three draws occur for every supplied coefficient, including zero/extremes.
///
/// This returns the state before later mode-dependent generation consumers.
/// Those consumers may draw again before original 0x40683d installs a secondary
/// seed. Neither their draws nor that later reset are folded into this prelude.
pub fn generation_prelude(seed: u32, word_17: i32, word_18: i32) -> GenerationPrelude {
    let word_4248 = coefficient_word(word_17);
    let word_424c = coefficient_word(word_18);
    let mut random = GenerationRandom::new(seed);
    let first = random.next_u32();
    let second = random.next_u32();
    let third = random.next_u32();
    GenerationPrelude {
        random,
        word_4248,
        word_424c,
        word_4250: (first & 0xffff) + 0x10000,
        word_4254: ((second & 0xfffe) >> 1) + 0x10000,
        selector: ((third & 0x70000) >> 16) | ((seed & 1) << 3),
    }
}

fn coefficient_word(value: i32) -> i32 {
    (value.wrapping_shl(16) / 50).wrapping_add(0x8000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend_random::FrontendRandom;

    #[test]
    fn scalar_rng_returns_full_wrapping_words_for_zero_max_and_high_bit_seeds() {
        for (seed, expected) in [
            (0, 0x3c6e_f35f),
            (1, 0x3c88_596c),
            (u32::MAX, 0x3c55_8d52),
            (0x8000_0000, 0xbc6e_f35f),
        ] {
            let mut random = GenerationRandom::new(seed);
            assert_eq!(random.state(), seed);
            assert_eq!(random.next_u32(), expected);
            assert_eq!(random.state(), expected);
        }
    }

    #[test]
    fn scalar_sequence_resumes_from_explicit_full_state() {
        let mut random = GenerationRandom::new(0);
        for expected in [1013904223, 1196435762, 3519870697] {
            assert_eq!(random.next_u32(), expected);
            assert_eq!(random.state(), expected);
        }
        let mut resumed = GenerationRandom::new(random.state());
        for expected in [2868466484, 1649599747] {
            assert_eq!(random.next_u32(), expected);
            assert_eq!(resumed.next_u32(), expected);
        }
    }

    #[test]
    fn owned_generation_instances_and_frontend_state_remain_independent() {
        let mut generation = GenerationRandom::new(0);
        let other = GenerationRandom::new(0);
        let mut frontend = FrontendRandom::new(0);
        assert_eq!(generation.next_u32(), 1013904223);
        assert_eq!(other.state(), 0);
        assert_eq!(frontend.state(), 0);
        assert_eq!(frontend.next_u15(), 38);
        assert_eq!(frontend.state(), 2531011);
        assert_eq!(generation.state(), 1013904223);
        assert_eq!(other.state(), 0);
    }

    #[test]
    fn seed_zero_prelude_retains_exact_three_draw_result_and_raw_parameter_order() {
        assert_eq!(
            generation_prelude(0, 0, 50),
            GenerationPrelude {
                random: GenerationRandom::new(0xd1cc_f6e9),
                word_4248: 0x8000,
                word_424c: 0x18000,
                word_4250: 0x1f35f,
                word_4254: 0x11499,
                selector: 4,
            }
        );
        let swapped_signs = generation_prelude(0, 1, -1);
        assert_eq!(
            (swapped_signs.word_4248, swapped_signs.word_424c),
            (34078, 31458)
        );
    }

    #[test]
    fn second_draw_drops_its_low_bit_without_trimming_full_random_state() {
        assert_eq!(
            generation_prelude(1, 0, 0),
            GenerationPrelude {
                random: GenerationRandom::new(0x8116_017e),
                word_4248: 0x8000,
                word_424c: 0x8000,
                word_4250: 0x1596c,
                word_4254: 0x142ed,
                selector: 14,
            }
        );
    }

    #[test]
    fn coefficients_shift_with_wrapping_then_divide_signed_toward_zero() {
        for (word, expected) in [
            (0, 32768),
            (1, 34078),
            (-1, 31458),
            (50, 98304),
            (-50, -32768),
            (32767, 42981130),
            (32768, -42916904),
            (-32768, -42916904),
            (-32769, 42981130),
            (65535, 31458),
            (65536, 32768),
            (i32::MAX, 31458),
            (i32::MIN, 32768),
        ] {
            let actual = generation_prelude(0, word, word);
            assert_eq!(
                (actual.word_4248, actual.word_424c),
                (expected, expected),
                "word {word}"
            );
            assert_eq!(actual.random.state(), 3519870697);
        }
    }

    #[test]
    fn selector_uses_initial_seed_parity_and_three_draws_for_every_raw_coefficient() {
        for seed in [0, 1, u32::MAX, 0x8000_0000, 0x1234_5678, 0xdead_beef] {
            let mut expected = GenerationRandom::new(seed);
            expected.next_u32();
            expected.next_u32();
            expected.next_u32();
            for (word_17, word_18) in [(0, 0), (i32::MIN, i32::MAX), (-1, 1)] {
                let actual = generation_prelude(seed, word_17, word_18);
                assert_eq!(actual.random, expected);
                assert_eq!((actual.selector >> 3) & 1, seed & 1);
                assert_ne!(actual.random.state() & 1, seed & 1);
                assert!((0x10000..=0x1ffff).contains(&actual.word_4250));
                assert!((0x10000..=0x17fff).contains(&actual.word_4254));
                assert!(actual.selector <= 15);
            }
        }
    }

    #[test]
    fn prelude_stream_is_left_for_the_caller_to_continue() {
        let prelude = generation_prelude(0, 0, 0);
        assert_eq!(prelude.random.state(), 3519870697);
        let mut continued = prelude.random;
        assert_eq!(continued.next_u32(), 2868466484);
        assert_eq!(prelude.random.state(), 3519870697);
    }
}
