//! Pure lookup plan for original gain setter `0x43dac0`.
//!
//! Requests name indices into the original signed i16 table at `0x479b88`,
//! whose selected values were passed to buffer virtual +0x3c. This module
//! contains neither that table nor a playback API. The caller owns table/domain
//! validation, buffer identity and applying any selected value.

const MAX_GAIN: i32 = 0x1_0000;
const SKIP_FLAG: u32 = 0x2_0000;

/// The shared original fixed-product and wrapping table-index conversion.
/// Per-handle coefficient changes use the same conversion as a master update.
pub(crate) fn coefficient_index(stored_gain: i32, scale: i32) -> i32 {
    let scaled = ((i64::from(stored_gain) * i64::from(scale)) >> 16) as i32;
    scaled.wrapping_shl(6) >> 16
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GainVoiceWords {
    pub buffer_present: bool,
    pub flags: u32,
    pub scale: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GainLookupRequest {
    pub slot: usize,
    /// Signed index from the narrowed fixed product, wrapping SHL6 and SAR16.
    /// This is not a volume value or proof that a caller's table contains it.
    pub table_index: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GainPlan {
    pub stored_gain: i32,
    /// Eight original slots in order; absent requests retain their slot holes.
    pub requests: [Option<GainLookupRequest>; 8],
}

/// Plan the exact bounded gain change without table reads or host calls.
///
/// Clamp requested to the signed range 0..=65536 and compare that result with
/// the complete previous_stored word. Equality yields no requests. Otherwise
/// the new stored_gain applies before the eight slots are considered, including
/// when every slot is skipped. Skip absent buffers and flags containing 0x20000;
/// other flag bits do not alter this profile.
///
/// For each retained slot, fixed-multiply stored_gain by its raw scale: shift
/// the signed i64 product right sixteen and retain its low i32 word. Then wrap
/// a left shift by six and arithmetic-shift right sixteen for the signed table
/// index. No index saturation, playback gain conversion or table lookup occurs.
pub fn plan(previous_stored: i32, requested: i32, voices: [GainVoiceWords; 8]) -> GainPlan {
    let stored_gain = requested.clamp(0, MAX_GAIN);
    let mut requests = [None; 8];
    if stored_gain != previous_stored {
        for (slot, voice) in voices.iter().enumerate() {
            if voice.buffer_present && voice.flags & SKIP_FLAG == 0 {
                requests[slot] = Some(GainLookupRequest {
                    slot,
                    table_index: coefficient_index(stored_gain, voice.scale),
                });
            }
        }
    }
    GainPlan {
        stored_gain,
        requests,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voices(scale: i32) -> [GainVoiceWords; 8] {
        [GainVoiceWords {
            buffer_present: true,
            flags: 0,
            scale,
        }; 8]
    }

    fn requests(table_index: i32) -> [Option<GainLookupRequest>; 8] {
        core::array::from_fn(|slot| Some(GainLookupRequest { slot, table_index }))
    }

    #[test]
    fn requested_gain_clamps_to_65536_including_full_signed_extremes() {
        for (requested, stored_gain, table_index) in [
            (i32::MIN, 0, 0),
            (-1, 0, 0),
            (0, 0, 0),
            (1, 1, 0),
            (10000, 10000, 9),
            (10001, 10001, 9),
            (65535, 65535, 63),
            (65536, 65536, 64),
            (65537, 65536, 64),
            (i32::MAX, 65536, 64),
        ] {
            assert_eq!(
                plan(-1, requested, voices(MAX_GAIN)),
                GainPlan {
                    stored_gain,
                    requests: requests(table_index),
                }
            );
        }
    }

    #[test]
    fn unchanged_clamped_gain_has_no_requests_regardless_of_voice_words() {
        let raw = core::array::from_fn(|slot| GainVoiceWords {
            buffer_present: true,
            flags: if slot % 2 == 0 { 0 } else { u32::MAX },
            scale: if slot % 2 == 0 { i32::MIN } else { i32::MAX },
        });
        for (previous, requested) in [(0, i32::MIN), (0, 0), (1234, 1234), (65536, i32::MAX)] {
            assert_eq!(
                plan(previous, requested, raw),
                GainPlan {
                    stored_gain: previous,
                    requests: [None; 8],
                }
            );
        }
    }

    #[test]
    fn previous_stored_word_is_compared_in_full_without_clamping_it() {
        for (previous, requested, stored_gain, table_index) in [
            (-1, -1, 0, 0),
            (i32::MIN, i32::MIN, 0, 0),
            (65537, 65537, 65536, 64),
            (i32::MAX, i32::MAX, 65536, 64),
        ] {
            assert_eq!(
                plan(previous, requested, voices(MAX_GAIN)),
                GainPlan {
                    stored_gain,
                    requests: requests(table_index),
                }
            );
        }
    }

    #[test]
    fn ordered_slots_skip_only_absent_buffers_or_the_exact_mask_bit() {
        let supplied = [
            GainVoiceWords {
                buffer_present: true,
                flags: 0,
                scale: MAX_GAIN,
            },
            GainVoiceWords {
                buffer_present: false,
                flags: 0,
                scale: MAX_GAIN,
            },
            GainVoiceWords {
                buffer_present: true,
                flags: 0x20000,
                scale: MAX_GAIN,
            },
            GainVoiceWords {
                buffer_present: true,
                flags: 0x8000_0000,
                scale: 0x8000,
            },
            GainVoiceWords {
                buffer_present: true,
                flags: 0x10000,
                scale: -MAX_GAIN,
            },
            GainVoiceWords {
                buffer_present: false,
                flags: u32::MAX,
                scale: i32::MIN,
            },
            GainVoiceWords {
                buffer_present: true,
                flags: 0x20001,
                scale: MAX_GAIN,
            },
            GainVoiceWords {
                buffer_present: true,
                flags: 0x8000_0001,
                scale: 65535,
            },
        ];
        assert_eq!(
            plan(0, MAX_GAIN, supplied),
            GainPlan {
                stored_gain: MAX_GAIN,
                requests: [
                    Some(GainLookupRequest {
                        slot: 0,
                        table_index: 64
                    }),
                    None,
                    None,
                    Some(GainLookupRequest {
                        slot: 3,
                        table_index: 32
                    }),
                    Some(GainLookupRequest {
                        slot: 4,
                        table_index: -64
                    }),
                    None,
                    None,
                    Some(GainLookupRequest {
                        slot: 7,
                        table_index: 63
                    }),
                ],
            }
        );
    }

    #[test]
    fn left_shift_wraps_before_signed_right_shift_and_indices_are_not_saturated() {
        let scales = [
            i32::MAX,
            i32::MIN,
            0x0200_0000,
            0x01ff_ffff,
            0x0400_0000,
            -0x0200_0000,
            -1,
            MAX_GAIN,
        ];
        let expected = [-1, 0, -32768, 32767, 0, -32768, -1, 64];
        let supplied = scales.map(|scale| GainVoiceWords {
            buffer_present: true,
            flags: 0,
            scale,
        });
        assert_eq!(
            plan(0, MAX_GAIN, supplied).requests,
            core::array::from_fn(|slot| Some(GainLookupRequest {
                slot,
                table_index: expected[slot]
            }))
        );
    }

    #[test]
    fn negative_fractional_fixed_products_and_final_shift_round_down() {
        for (requested, scale, table_index) in [
            (1, -1, -1),
            (1, 1, 0),
            (1, -32768, -1),
            (1, 32768, 0),
            (65535, -65536, -64),
            (65535, 65536, 63),
            (65536, -1023, -1),
            (65536, 1023, 0),
        ] {
            assert_eq!(
                plan(-1, requested, voices(scale)),
                GainPlan {
                    stored_gain: requested,
                    requests: requests(table_index),
                }
            );
        }
    }

    #[test]
    fn changed_zero_gain_still_requests_every_present_unflagged_slot() {
        let supplied = core::array::from_fn(|slot| GainVoiceWords {
            buffer_present: true,
            flags: 0,
            scale: if slot % 2 == 0 { i32::MAX } else { i32::MIN },
        });
        assert_eq!(
            plan(MAX_GAIN, 0, supplied),
            GainPlan {
                stored_gain: 0,
                requests: requests(0),
            }
        );
    }

    #[test]
    fn changed_stored_gain_survives_when_all_eight_slots_are_skipped() {
        let supplied = core::array::from_fn(|slot| GainVoiceWords {
            buffer_present: slot % 2 == 0,
            flags: if slot % 2 == 0 { SKIP_FLAG } else { 0 },
            scale: i32::MAX,
        });
        assert_eq!(
            plan(17, 20, supplied),
            GainPlan {
                stored_gain: 20,
                requests: [None; 8],
            }
        );
    }
}
