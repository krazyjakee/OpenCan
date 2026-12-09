use super::*;
mod asynchronous;
mod frontend_samples;
use crate::audio_settings::ChannelSettings;
use crate::test_audio::{FakeBackend, FakeVoice, State};
use std::cell::RefCell;
use std::io::Cursor;
use std::rc::Rc;

fn input(valid: bool) -> AudioInput {
    AudioInput::new(
        Cursor::new(if valid { *b"yes" } else { *b"bad" }),
        3,
        AudioFormat::Wav,
    )
    .unwrap()
}
fn service() -> (AudioService<FakeBackend>, Rc<RefCell<State>>) {
    let state = Rc::new(RefCell::new(State::default()));
    (
        AudioService::new(FakeBackend(Rc::clone(&state)), AudioSettings::default()),
        state,
    )
}

#[test]
fn rejected_music_replacement_preserves_last_valid_voice_and_settings() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    audio.play(AudioChannel::Music, input(true)).unwrap();
    assert_eq!(
        audio.play(AudioChannel::Music, input(false)),
        Err(AudioError::Backend(BackendError::InvalidStream))
    );
    assert_eq!(audio.status().active_voices, [1, 0, 0]);
    assert!(!state.borrow().voices[0].borrow().stopped);
    audio.play(AudioChannel::Music, input(true)).unwrap();
    assert!(state.borrow().voices[0].borrow().stopped);
    assert!(!state.borrow().voices[1].borrow().paused);
    assert_eq!(audio.settings(), AudioSettings::default());
}

#[test]
fn exclusive_speech_prepares_before_replacement_and_preserves_other_channels() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    let settings = AudioSettings::default().with_channel(
        AudioChannel::Speech,
        ChannelSettings::new(37, true).unwrap(),
    );
    audio.apply_settings(settings);
    audio.play(AudioChannel::Music, input(true)).unwrap();
    audio.play(AudioChannel::Effects, input(true)).unwrap();
    for _ in 0..MAX_SPEECH_VOICES {
        audio.play(AudioChannel::Speech, input(true)).unwrap();
    }
    assert_eq!(
        audio.replace(AudioChannel::Speech, input(false)),
        Err(AudioError::Backend(BackendError::InvalidStream))
    );
    assert_eq!(audio.status().active_voices, [1, 1, MAX_SPEECH_VOICES]);
    assert!(
        state
            .borrow()
            .voices
            .iter()
            .all(|voice| !voice.borrow().stopped)
    );
    audio.replace(AudioChannel::Speech, input(true)).unwrap();
    assert_eq!(audio.status().active_voices, [1, 1, 1]);
    let state = state.borrow();
    assert!(
        state.voices[2..2 + MAX_SPEECH_VOICES]
            .iter()
            .all(|voice| voice.borrow().stopped)
    );
    assert!(!state.voices[0].borrow().stopped);
    assert!(!state.voices[1].borrow().stopped);
    let replacement = state.voices.last().unwrap().borrow();
    assert!(!replacement.paused);
    assert_eq!(replacement.gain, 0.0);
    assert_eq!(audio.settings(), settings);
}

#[test]
fn replacement_byte_rejection_and_suspension_keep_previous_cue_until_success() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    audio.play(AudioChannel::Speech, input(true)).unwrap();
    audio.suspend();
    let oversized = AudioInput::new(Cursor::new([1]), MAX_CUE_BYTES + 1, AudioFormat::Wav).unwrap();
    assert_eq!(
        audio.replace(AudioChannel::Speech, oversized),
        Err(AudioError::InputLimit)
    );
    assert_eq!(state.borrow().preparations, 1);
    assert!(!state.borrow().voices[0].borrow().stopped);
    audio.replace(AudioChannel::Speech, input(true)).unwrap();
    assert!(state.borrow().voices[0].borrow().stopped);
    assert!(state.borrow().voices[1].borrow().paused);
    assert_eq!(audio.status().device, DeviceStatus::Suspended);
    audio.resume();
    assert!(!state.borrow().voices[1].borrow().paused);
    assert_eq!(state.borrow().open_calls, 1);
}

#[test]
fn channel_gains_and_mutes_are_isolated_for_existing_and_future_voices() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    for channel in AudioChannel::ALL {
        audio.play(channel, input(true)).unwrap();
    }
    let settings = AudioSettings::default()
        .with_channel(
            AudioChannel::Music,
            ChannelSettings::new(25, false).unwrap(),
        )
        .with_channel(
            AudioChannel::Speech,
            ChannelSettings::new(80, true).unwrap(),
        );
    audio.apply_settings(settings);
    {
        let state = state.borrow();
        assert_eq!(
            state.voices[0].borrow().gain,
            settings.channel(AudioChannel::Music).gain()
        );
        assert_eq!(state.voices[1].borrow().gain, 1.0);
        assert_eq!(state.voices[2].borrow().gain, 0.0);
    }
    audio.play(AudioChannel::Speech, input(true)).unwrap();
    assert_eq!(state.borrow().voices[3].borrow().gain, 0.0);
    assert_eq!(audio.settings(), settings);
}

#[test]
fn capacity_and_byte_limits_reject_before_decoder_work() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    for _ in 0..MAX_EFFECT_VOICES {
        audio.play(AudioChannel::Effects, input(true)).unwrap();
    }
    for _ in 0..MAX_SPEECH_VOICES {
        audio.play(AudioChannel::Speech, input(true)).unwrap();
    }
    audio.play(AudioChannel::Music, input(true)).unwrap();
    let preparations = state.borrow().preparations;
    assert_eq!(
        audio.play(AudioChannel::Effects, input(false)),
        Err(AudioError::VoiceLimit)
    );
    assert_eq!(
        audio.play(AudioChannel::Speech, input(false)),
        Err(AudioError::VoiceLimit)
    );
    let oversized = AudioInput::new(Cursor::new([1]), MAX_CUE_BYTES + 1, AudioFormat::Wav).unwrap();
    assert_eq!(
        audio.play(AudioChannel::Effects, oversized),
        Err(AudioError::InputLimit)
    );
    assert_eq!(state.borrow().preparations, preparations);
    assert_eq!(
        audio.status().active_voices.iter().sum::<usize>(),
        1 + MAX_EFFECT_VOICES + MAX_SPEECH_VOICES
    );
    assert!(AudioInput::new(Cursor::new([1]), 0, AudioFormat::Wav).is_err());
    assert!(AudioInput::new(Cursor::new([1]), MAX_INPUT_BYTES + 1, AudioFormat::Wav).is_err());
}

#[test]
fn unavailable_and_lost_devices_keep_settings_and_require_explicit_retry() {
    let (mut audio, state) = service();
    let settings = AudioSettings::default()
        .with_channel(AudioChannel::Music, ChannelSettings::new(43, true).unwrap());
    audio.apply_settings(settings);
    state.borrow_mut().fail_open = true;
    assert!(audio.retry().is_err());
    assert_eq!(
        audio.play(AudioChannel::Music, input(true)),
        Err(AudioError::DeviceUnavailable)
    );
    assert_eq!(state.borrow().preparations, 0);
    state.borrow_mut().fail_open = false;
    audio.retry().unwrap();
    audio.play(AudioChannel::Music, input(true)).unwrap();
    state.borrow_mut().lost = true;
    let status = audio.update();
    assert_eq!(status.device, DeviceStatus::Lost);
    assert_eq!(status.active_voices, [0, 0, 0]);
    assert!(state.borrow().voices[0].borrow().stopped);
    let opens = state.borrow().open_calls;
    audio.resume();
    assert_eq!(state.borrow().open_calls, opens);
    assert_eq!(audio.settings(), settings);
    audio.retry().unwrap();
    assert_eq!(audio.status().device, DeviceStatus::Ready);
    assert_eq!(audio.settings(), settings);
}

#[test]
fn suspend_pauses_existing_and_new_voices_and_resume_reuses_output() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    audio.play(AudioChannel::Music, input(true)).unwrap();
    audio.suspend();
    audio.play(AudioChannel::Speech, input(true)).unwrap();
    assert_eq!(audio.status().device, DeviceStatus::Suspended);
    assert!(
        state
            .borrow()
            .voices
            .iter()
            .all(|voice| voice.borrow().paused)
    );
    let opens = state.borrow().open_calls;
    audio.resume();
    assert_eq!(audio.status().device, DeviceStatus::Ready);
    assert!(
        state
            .borrow()
            .voices
            .iter()
            .all(|voice| !voice.borrow().paused)
    );
    assert_eq!(state.borrow().open_calls, opens);
}

#[test]
fn held_cues_pause_effects_and_speech_while_music_plays_through_resume() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    audio.play(AudioChannel::Music, input(true)).unwrap();
    audio.play(AudioChannel::Effects, input(true)).unwrap();
    audio.hold_cues();
    audio.play(AudioChannel::Speech, input(true)).unwrap();
    let paused = |state: &Rc<RefCell<State>>| {
        state
            .borrow()
            .voices
            .iter()
            .map(|voice| voice.borrow().paused)
            .collect::<Vec<_>>()
    };
    assert_eq!(paused(&state), [false, true, true]);
    assert_eq!(audio.status().device, DeviceStatus::Ready);
    audio.suspend();
    audio.resume();
    assert_eq!(paused(&state), [false, true, true]);
    audio.release_cues();
    assert_eq!(paused(&state), [false, false, false]);
}

#[test]
fn runtime_voice_failure_is_explicit_and_stop_is_channel_local() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    for channel in AudioChannel::ALL {
        audio.play(channel, input(true)).unwrap();
    }
    state.borrow().voices[1].borrow_mut().failure = Some(BackendError::InputRead);
    assert_eq!(
        audio.update().last_error,
        Some(AudioError::Backend(BackendError::InputRead))
    );
    assert_eq!(audio.status().active_voices, [1, 0, 1]);
    audio.stop(AudioChannel::Speech);
    assert_eq!(audio.status().active_voices, [1, 0, 0]);
    state.borrow().voices[0].borrow_mut().finished = true;
    assert_eq!(audio.update().active_voices, [0, 0, 0]);
}
