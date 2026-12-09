use super::*;
use crate::audio::{AudioFormat, BackendError, DeviceStatus};
use crate::audio_settings::{AudioSettings, ChannelSettings};
use std::{cell::RefCell, io::Cursor, rc::Rc};
mod environment;

#[derive(Default)]
struct Row {
    gain: f32,
    frequency: i32,
    paused: bool,
    stopped: bool,
    finished: bool,
    looping: bool,
}
#[derive(Default)]
struct State {
    rows: Vec<Row>,
    events: Vec<(&'static str, usize)>,
    lost: bool,
    reject: bool,
}
struct Backend(Rc<RefCell<State>>);
struct Voice {
    state: Rc<RefCell<State>>,
    index: usize,
}
impl AudioVoice for Voice {
    fn set_gain(&mut self, gain: f32) {
        self.state.borrow_mut().rows[self.index].gain = gain;
    }
    fn pause(&mut self) {
        self.state.borrow_mut().rows[self.index].paused = true;
    }
    fn resume(&mut self) {
        self.state.borrow_mut().rows[self.index].paused = false;
    }
    fn stop(&mut self) {
        let mut state = self.state.borrow_mut();
        state.rows[self.index].stopped = true;
        state.events.push(("stop", self.index));
    }
    fn finished(&self) -> bool {
        self.state.borrow().rows[self.index].finished
    }
    fn failure(&self) -> Option<BackendError> {
        None
    }
    fn sample_rate(&self) -> Option<u32> {
        Some(8000)
    }
    fn set_frequency(&mut self, frequency: i32) -> Result<(), BackendError> {
        self.state.borrow_mut().rows[self.index].frequency = frequency;
        Ok(())
    }
}
impl Backend {
    fn prepare_cue(&mut self, looping: bool) -> Result<Voice, BackendError> {
        let mut state = self.0.borrow_mut();
        let index = state.rows.len();
        state.events.push(("prepare", index));
        if state.reject {
            return Err(BackendError::InvalidStream);
        }
        state.rows.push(Row {
            paused: true,
            looping,
            ..Row::default()
        });
        Ok(Voice {
            state: Rc::clone(&self.0),
            index,
        })
    }
}
impl AudioBackend for Backend {
    type Voice = Voice;
    fn open(&mut self) -> Result<(), BackendError> {
        self.0.borrow_mut().lost = false;
        Ok(())
    }
    fn close(&mut self) {}
    fn device_lost(&self) -> bool {
        self.0.borrow().lost
    }
    fn prepare(&mut self, _: AudioChannel, _: AudioInput) -> Result<Voice, BackendError> {
        self.prepare_cue(false)
    }
    fn prepare_looped(&mut self, _: AudioChannel, _: AudioInput) -> Result<Voice, BackendError> {
        self.prepare_cue(true)
    }
}
fn fixture() -> (AudioService<Backend>, OriginalAudio, Rc<RefCell<State>>) {
    let state = Rc::new(RefCell::new(State::default()));
    let mut audio = AudioService::new(Backend(Rc::clone(&state)), AudioSettings::default());
    audio.retry().unwrap();
    (audio, OriginalAudio::default(), state)
}
fn words() -> SoundRequestWords {
    SoundRequestWords {
        flags_and_id: 31,
        word_2: 3,
        word_3: 65536,
        word_4: 65536,
        word_5: 0,
    }
}
fn cue(channel: AudioChannel) -> RegisteredCue {
    RegisteredCue {
        sample: 31,
        channel,
        input: AudioInput::new(Cursor::new(vec![1]), 1, AudioFormat::Wav).unwrap(),
    }
}

#[test]
fn effects_and_speech_share_eight_slots_and_failed_steal_cannot_restore_previous_buffer() {
    let (mut audio, mut original, state) = fixture();
    let mut handles = [0; 8];
    for (slot, handle) in handles.iter_mut().enumerate() {
        *handle = original
            .play_handle(
                &mut audio,
                words(),
                cue(if slot % 2 == 0 {
                    AudioChannel::Effects
                } else {
                    AudioChannel::Speech
                }),
            )
            .unwrap();
        assert_eq!(original.voices()[slot].handle, Some(31 - slot as u8));
    }
    assert_eq!(audio.status().active_voices, [0, 4, 4]);
    let before = state.borrow().events.len();
    assert_eq!(
        original.play(
            &mut audio,
            SoundRequestWords {
                word_2: 2,
                ..words()
            },
            cue(AudioChannel::Effects)
        ),
        Err(OriginalAudioError::NoVoice)
    );
    assert_eq!(state.borrow().events.len(), before);
    state.borrow_mut().reject = true;
    assert_eq!(
        original.play(&mut audio, words(), cue(AudioChannel::Effects)),
        Err(OriginalAudioError::Audio(AudioError::Backend(
            BackendError::InvalidStream
        )))
    );
    assert_eq!(
        &state.borrow().events[before..],
        &[("stop", 7), ("prepare", 8)]
    );
    assert!(!original.voices()[7].present);
    assert!(original.finished(&mut audio, handles[7]).unwrap());
    assert_eq!(original.available_handles(), 24); // stolen handle awaits explicit release
}

#[test]
fn slot_zero_succeeds_and_finished_handled_buffers_retain_priority_until_release() {
    let (mut audio, mut original, state) = fixture();
    assert_eq!(
        original
            .play(&mut audio, words(), cue(AudioChannel::Effects))
            .unwrap(),
        0
    );
    let handle = original
        .play_handle(&mut audio, words(), cue(AudioChannel::Speech))
        .unwrap();
    assert_eq!(handle, 32);
    state.borrow_mut().rows[0].finished = true;
    state.borrow_mut().rows[1].finished = true;
    original.update(&mut audio);
    assert!(!original.voices()[0].present);
    assert_eq!(
        (
            original.voices()[0].priority,
            original.voices()[0].coefficient
        ),
        (-1, 0)
    );
    assert!(original.voices()[1].present);
    assert_eq!(original.voices()[1].priority, 3);
    assert!(original.finished(&mut audio, handle).unwrap());
    original.release(&mut audio, handle).unwrap();
    assert_eq!(original.available_handles(), 32);
    assert!(state.borrow().rows[1].stopped);
    assert_eq!(
        original.release(&mut audio, handle),
        Err(OriginalAudioError::InvalidHandle(32))
    );
}

#[test]
fn original_gain_and_channel_controls_compose_without_overwriting_each_other() {
    let (mut audio, mut original, state) = fixture();
    original
        .play(&mut audio, words(), cue(AudioChannel::Effects))
        .unwrap();
    original
        .play(
            &mut audio,
            SoundRequestWords {
                flags_and_id: 0x2001f,
                ..words()
            },
            cue(AudioChannel::Speech),
        )
        .unwrap();
    let base = voice_gain::linear_gain(-415);
    let settings = AudioSettings::default()
        .with_channel(
            AudioChannel::Effects,
            ChannelSettings::new(40, false).unwrap(),
        )
        .with_channel(
            AudioChannel::Speech,
            ChannelSettings::new(70, true).unwrap(),
        );
    let effects_gain = settings.channel(AudioChannel::Effects).gain();
    let speech_gain = ChannelSettings::new(70, false).unwrap().gain();
    audio.apply_settings(settings);
    assert!((state.borrow().rows[0].gain - base * effects_gain).abs() < 0.00001);
    assert_eq!(state.borrow().rows[1].gain, 0.0);
    original.set_gain(&mut audio, 0).unwrap();
    assert_eq!(state.borrow().rows[0].gain, 0.0);
    audio.apply_settings(settings.with_channel(
        AudioChannel::Speech,
        ChannelSettings::new(70, false).unwrap(),
    ));
    assert_eq!(state.borrow().rows[0].gain, 0.0);
    assert!((state.borrow().rows[1].gain - base * speech_gain).abs() < 0.00001);
    original.set_gain(&mut audio, 65536).unwrap();
    assert!((state.borrow().rows[0].gain - base * effects_gain).abs() < 0.00001);
}

#[test]
fn handle_capacity_precedes_allocator_and_each_released_handle_returns_once() {
    let (mut audio, mut original, state) = fixture();
    for expected in (1..=32).rev() {
        assert_eq!(
            original
                .play_handle(&mut audio, words(), cue(AudioChannel::Speech))
                .unwrap(),
            expected
        );
    }
    let before = state.borrow().events.len();
    assert_eq!(
        original.play_handle(&mut audio, words(), cue(AudioChannel::Effects)),
        Err(OriginalAudioError::NoHandle)
    );
    assert_eq!(state.borrow().events.len(), before);
    for handle in 1..=32 {
        original.release(&mut audio, handle).unwrap();
    }
    assert_eq!(original.available_handles(), 32);
    assert!(original.voices().iter().all(|voice| !voice.present));
    assert_eq!(
        original.release(&mut audio, 33),
        Err(OriginalAudioError::InvalidHandle(33))
    );
}

#[test]
fn suspend_device_loss_retry_and_stop_keep_settings_and_handle_failures_presentation_owned() {
    let (mut audio, mut original, state) = fixture();
    let settings = AudioSettings::default().with_channel(
        AudioChannel::Effects,
        ChannelSettings::new(37, true).unwrap(),
    );
    audio.apply_settings(settings);
    audio.suspend();
    let handle = original
        .play_handle(&mut audio, words(), cue(AudioChannel::Effects))
        .unwrap();
    assert!(state.borrow().rows[0].paused);
    assert_eq!(audio.settings(), settings);
    audio.resume();
    assert!(!state.borrow().rows[0].paused);
    state.borrow_mut().lost = true;
    original.update(&mut audio);
    assert_eq!(audio.status().device, DeviceStatus::Lost);
    assert_eq!(audio.settings(), settings);
    assert!(original.finished(&mut audio, handle).unwrap());
    original.release(&mut audio, handle).unwrap();
    audio.retry().unwrap();
    original
        .play(&mut audio, words(), cue(AudioChannel::Speech))
        .unwrap();
    original.stop_all(&mut audio);
    assert_eq!(audio.settings(), settings);
    assert_eq!(audio.status().active_voices, [0, 0, 0]);
}

#[test]
fn loop_bit_one_shot_mask_and_frequency_reach_backend_without_guessing_pan_word() {
    let (mut audio, mut original, state) = fixture();
    let looped = SoundRequestWords {
        flags_and_id: 0x1001f,
        word_3: 32768,
        word_5: u32::MAX,
        ..words()
    };
    original
        .play_handle(&mut audio, looped, cue(AudioChannel::Effects))
        .unwrap();
    original
        .play_handle(
            &mut audio,
            crate::sound_plan::sound_play_request(looped),
            cue(AudioChannel::Speech),
        )
        .unwrap();
    assert!(state.borrow().rows[0].looping);
    assert!(!state.borrow().rows[1].looping);
    assert_eq!(state.borrow().rows[0].frequency, 4000);
}
