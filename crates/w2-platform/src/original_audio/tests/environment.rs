use super::*;

#[test]
fn one_handle_gain_preserves_other_effects_speech_frequency_and_master_and_survives_master_updates()
{
    let (mut audio, mut original, state) = fixture();
    let first = original
        .play_handle(
            &mut audio,
            SoundRequestWords {
                flags_and_id: 0x1001f,
                ..words()
            },
            cue(AudioChannel::Effects),
        )
        .unwrap();
    let second = original
        .play_handle(
            &mut audio,
            SoundRequestWords {
                flags_and_id: 0x1001f,
                ..words()
            },
            cue(AudioChannel::Effects),
        )
        .unwrap();
    let speech = original
        .play_handle(&mut audio, words(), cue(AudioChannel::Speech))
        .unwrap();
    let before = *original.voices();
    let gains: Vec<_> = state.borrow().rows.iter().map(|row| row.gain).collect();
    original
        .set_handle_coefficient(&mut audio, first, 0x8000)
        .unwrap();
    assert_eq!(original.voices()[0].coefficient, 0x8000);
    assert_eq!(original.voices()[1..], before[1..]);
    assert_eq!(original.stored_gain(), 65536);
    assert!(state.borrow().rows[0].gain < gains[0]);
    assert_eq!(state.borrow().rows[1].gain, gains[1]);
    assert_eq!(state.borrow().rows[2].gain, gains[2]);
    assert_eq!(state.borrow().rows[0].frequency, 8000);
    original.set_gain(&mut audio, 0x8000).unwrap();
    original
        .set_handle_coefficient(&mut audio, first, 0x4000)
        .unwrap();
    assert_eq!(original.voices()[0].coefficient, 0x4000);
    assert_eq!(original.voices()[1].coefficient, before[1].coefficient);
    assert_eq!(original.voices()[2].coefficient, before[2].coefficient);
    assert_eq!(original.stored_gain(), 0x8000);
    let before = *original.voices();
    assert!(
        original
            .set_handle_coefficient(&mut audio, 0, 65536)
            .is_err()
    );
    assert!(
        original
            .set_handle_coefficient(&mut audio, first, -1)
            .is_err()
    );
    assert_eq!(*original.voices(), before);
    original.release(&mut audio, first).unwrap();
    original.release(&mut audio, second).unwrap();
    assert_eq!(original.available_handles(), 31);
    assert!(!original.finished(&mut audio, speech).unwrap());
}

#[test]
fn a_stolen_handle_gain_update_never_allocates_another_voice_or_changes_the_replacement() {
    let (mut audio, mut original, state) = fixture();
    let first = original
        .play_handle(&mut audio, words(), cue(AudioChannel::Effects))
        .unwrap();
    for priority in 4..12 {
        original
            .play(
                &mut audio,
                SoundRequestWords {
                    word_2: priority,
                    ..words()
                },
                cue(AudioChannel::Effects),
            )
            .unwrap();
    }
    assert!(original.finished(&mut audio, first).unwrap());
    let before = *original.voices();
    let rows = state.borrow().rows.len();
    original
        .set_handle_coefficient(&mut audio, first, 0)
        .unwrap();
    assert_eq!(*original.voices(), before);
    assert_eq!(state.borrow().rows.len(), rows);
    original.release(&mut audio, first).unwrap();
    assert_eq!(original.available_handles(), 32);
}
