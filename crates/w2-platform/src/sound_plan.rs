//! Pure request boundary of original sound wrapper `0x43d7f0`.
//!
//! The original wrapper retains its receiver and forwards five complete stack
//! words to `0x43d620`, clearing only bit `0x10000` of the first word. It returns
//! one for a nonnegative signed allocator result and zero for a negative result.
//! Voice allocation, playback, device policy and parameter meanings belong to
//! the caller and the separate service, not this request boundary.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundRequestWords {
    /// Complete original first argument containing raw ID/flag bits.
    /// No ID range or meaning for the cleared bit is inferred here.
    pub flags_and_id: u32,
    /// Complete uninterpreted second original argument.
    pub word_2: u32,
    /// Complete uninterpreted third original argument.
    pub word_3: u32,
    /// Complete uninterpreted fourth original argument.
    pub word_4: u32,
    /// Complete uninterpreted fifth original argument.
    pub word_5: u32,
}

/// Produce the five forwarded words, clearing only first-argument bit 16.
///
/// Zero, unknown IDs and other complete flag bits remain valid raw requests at
/// this boundary. This does not allocate a voice or supply parameter defaults.
pub const fn sound_play_request(mut words: SoundRequestWords) -> SoundRequestWords {
    words.flags_and_id &= 0xfffe_ffff;
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(flags_and_id: u32) -> SoundRequestWords {
        SoundRequestWords {
            flags_and_id,
            word_2: 0x0001_0000,
            word_3: u32::MAX,
            word_4: 0x8000_0000,
            word_5: 0x1234_5678,
        }
    }

    #[test]
    fn clears_only_the_first_words_single_bit_with_no_id_or_flag_aliases() {
        for (supplied, forwarded) in [
            (0, 0),
            (0x0000_ffff, 0x0000_ffff),
            (0x0001_0000, 0),
            (0x0001_0135, 0x0000_0135),
            (0x0002_0135, 0x0002_0135),
            (0x1000_0135, 0x1000_0135),
            (0x7fff_ffff, 0x7ffe_ffff),
            (0x8000_0000, 0x8000_0000),
            (0x8001_0000, 0x8000_0000),
            (u32::MAX, 0xfffe_ffff),
        ] {
            let input = words(supplied);
            assert_eq!(
                sound_play_request(input),
                SoundRequestWords {
                    flags_and_id: forwarded,
                    ..input
                },
                "first word {supplied:#010x}"
            );
            assert_eq!(input, words(supplied));
        }
    }

    #[test]
    fn following_words_retain_the_cleared_bit_signed_extremes_and_raw_payloads() {
        for payload in [
            [0, 1, 2, 3],
            [0x0001_0000; 4],
            [u32::MAX, 0x8000_0000, 0x7fff_ffff, 0x8001_0000],
            [0xa5a5_5a5a, 0x0123_4567, 0x89ab_cdef, 0xfeed_cafe],
        ] {
            let input = SoundRequestWords {
                flags_and_id: 0x0001_0000,
                word_2: payload[0],
                word_3: payload[1],
                word_4: payload[2],
                word_5: payload[3],
            };
            assert_eq!(
                sound_play_request(input),
                SoundRequestWords {
                    flags_and_id: 0,
                    ..input
                }
            );
        }
    }
}
