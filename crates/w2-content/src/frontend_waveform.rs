//! Selected random waveform branches of original frontend dispatcher `0x41f99f`.
//!
//! Only complete event words 0x14 and 0x1c are modeled. The caller supplies the
//! current frontend stream and the retained path string's raw header +4 word.
//! This path-length gate is not an audio configuration or mute setting.
//! Filename construction, other dispatch branches and playback remain separate.

use crate::frontend_random::FrontendRandom;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantKind {
    Speech,
    Effects,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaveformVariant {
    pub kind: VariantKind,
    pub ordinal: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrontendWaveformStep {
    pub random: FrontendRandom,
    pub selection: Option<WaveformVariant>,
    /// Selected branch has a nonzero caller-supplied path header +4 word.
    /// This is a submission decision, not a playback success result.
    pub submit: bool,
}

/// Select one verified random ordinal before checking the retained path word.
///
/// Event 0x14 consumes exactly one next_u15 draw and selects draw&3. Its ordinal
/// order is Speech [ohdear, laugh, byebye, nooo]. Event 0x1c consumes exactly one
/// draw and selects draw%5, with Effects [shotgunreload, shotgunfire, ricochet,
/// firepunchimpact, explosion3]. These are the observed selected-name orders,
/// not a filename/path lookup or a complete event catalogue.
///
/// The selected draw occurs even when path_length_word is zero. Original gate
/// 0x421fe0 reports one when the retained string header +4 equals zero, and only
/// gate zero reaches the selected PlaySound request. Thus any complete nonzero
/// supplied path_length_word permits submit for a selected branch. No length
/// normalization, settings interpretation or validity range is inferred here.
///
/// All other complete event words return selection=None and submit=false with
/// the supplied stream unchanged: their original fixed/default paths are outside
/// this selected profile. The caller owns filename construction and the original
/// asynchronous file request (flags 0x20001, module word zero), or its separate
/// presentation backend. No host, TLS, seed default or playback operation occurs.
pub fn random_waveform_variant(
    event_word: u32,
    path_length_word: u32,
    mut random: FrontendRandom,
) -> FrontendWaveformStep {
    let selection = match event_word {
        0x14 => Some(WaveformVariant {
            kind: VariantKind::Speech,
            ordinal: (random.next_u15() & 3) as u8,
        }),
        0x1c => Some(WaveformVariant {
            kind: VariantKind::Effects,
            ordinal: (random.next_u15() % 5) as u8,
        }),
        _ => None,
    };
    FrontendWaveformStep {
        random,
        selection,
        submit: selection.is_some() && path_length_word != 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_full_events_and_low_bit_aliases_do_not_draw_or_submit() {
        for seed in [0, u32::MAX, 0x8000_0000] {
            let random = FrontendRandom::new(seed);
            for event_word in [
                0,
                0x0e,
                0x1d,
                u32::MAX,
                0x0001_0014,
                0x8000_0014,
                0x0001_001c,
                0x8000_001c,
            ] {
                for path_length_word in [0, u32::MAX] {
                    assert_eq!(
                        random_waveform_variant(event_word, path_length_word, random),
                        FrontendWaveformStep {
                            random,
                            selection: None,
                            submit: false,
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn exact_seed_zero_branches_select_distinct_finite_ordinals_and_advance_one_draw() {
        for (event_word, kind, ordinal) in [
            (0x14, VariantKind::Speech, 2),
            (0x1c, VariantKind::Effects, 3),
        ] {
            assert_eq!(
                random_waveform_variant(event_word, 1, FrontendRandom::new(0)),
                FrontendWaveformStep {
                    random: FrontendRandom::new(2531011),
                    selection: Some(WaveformVariant { kind, ordinal }),
                    submit: true,
                }
            );
        }
    }

    #[test]
    fn zero_path_length_blocks_submission_after_the_full_seed_draw() {
        for (seed, advanced, speech, effects) in
            [(u32::MAX, 2316998, 3, 0), (0x8000_0000, 2150014659, 2, 3)]
        {
            for (event_word, kind, ordinal) in [
                (0x14, VariantKind::Speech, speech),
                (0x1c, VariantKind::Effects, effects),
            ] {
                let random = FrontendRandom::new(seed);
                assert_eq!(
                    random_waveform_variant(event_word, 0, random),
                    FrontendWaveformStep {
                        random: FrontendRandom::new(advanced),
                        selection: Some(WaveformVariant { kind, ordinal }),
                        submit: false,
                    }
                );
                assert_eq!(random.state(), seed);
            }
        }
    }

    #[test]
    fn every_complete_nonzero_path_length_permits_the_same_selected_request() {
        for path_length_word in [1, 2, 0x100, 0x10000, 0x8000_0000, u32::MAX] {
            for event_word in [0x14, 0x1c] {
                let allowed =
                    random_waveform_variant(event_word, path_length_word, FrontendRandom::new(0));
                let blocked = random_waveform_variant(event_word, 0, FrontendRandom::new(0));
                assert!(allowed.submit);
                assert!(!blocked.submit);
                assert_eq!(allowed.random, blocked.random);
                assert_eq!(allowed.selection, blocked.selection);
            }
        }
    }

    #[test]
    fn explicit_seeds_cover_every_speech_ordinal_with_full_advanced_states() {
        for (seed, advanced, ordinal) in [
            (3, 3173050, 0),
            (1, 2745024, 1),
            (0, 2531011, 2),
            (4, 3387063, 3),
        ] {
            let actual = random_waveform_variant(0x14, 1, FrontendRandom::new(seed));
            assert_eq!(
                actual.selection,
                Some(WaveformVariant {
                    kind: VariantKind::Speech,
                    ordinal
                })
            );
            assert_eq!(actual.random.state(), advanced);
            assert!(actual.submit);
        }
    }

    #[test]
    fn explicit_seeds_cover_every_effects_ordinal_with_full_advanced_states() {
        for (seed, advanced, ordinal) in [
            (2, 2959037, 0),
            (1, 2745024, 1),
            (12, 5099167, 2),
            (0, 2531011, 3),
            (5, 3601076, 4),
        ] {
            let actual = random_waveform_variant(0x1c, 1, FrontendRandom::new(seed));
            assert_eq!(
                actual.selection,
                Some(WaveformVariant {
                    kind: VariantKind::Effects,
                    ordinal
                })
            );
            assert_eq!(actual.random.state(), advanced);
            assert!(actual.submit);
        }
    }

    #[test]
    fn returned_stream_resumes_across_selected_and_unsupported_branches() {
        let first = random_waveform_variant(0x14, 1, FrontendRandom::new(0));
        let second = random_waveform_variant(0x1c, 1, first.random);
        assert_eq!(second.random.state(), 505908858);
        assert_eq!(
            second.selection,
            Some(WaveformVariant {
                kind: VariantKind::Effects,
                ordinal: 4
            })
        );
        let unchanged = random_waveform_variant(0x0e, 1, second.random);
        assert_eq!(unchanged.random, second.random);
        assert_eq!(unchanged.selection, None);
        assert!(!unchanged.submit);
        let third = random_waveform_variant(0x14, 0, unchanged.random);
        assert_eq!(third.random.state(), 3539360597);
        assert_eq!(
            third.selection,
            Some(WaveformVariant {
                kind: VariantKind::Speech,
                ordinal: 2
            })
        );
        assert!(!third.submit);
    }
}
