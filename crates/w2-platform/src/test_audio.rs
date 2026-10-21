//! Recording fake audio backend shared by the crate's unit tests.
use crate::audio::{AudioBackend, AudioInput, AudioVoice, BackendError};
use crate::audio_settings::AudioChannel;
use std::cell::RefCell;
use std::io::Read;
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct VoiceState {
    pub gain: f32,
    pub paused: bool,
    pub stopped: bool,
    pub finished: bool,
    pub failure: Option<BackendError>,
}

#[derive(Default)]
pub(crate) struct State {
    pub fail_open: bool,
    pub lost: bool,
    pub open_calls: usize,
    pub close_calls: usize,
    pub preparations: usize,
    /// When set, preparing a voice on any other channel fails the test.
    pub only_channel: Option<AudioChannel>,
    pub voices: Vec<Rc<RefCell<VoiceState>>>,
}

/// Opens unless `fail_open`; prepares paused voices only from `b"yes"` input.
pub(crate) struct FakeBackend(pub Rc<RefCell<State>>);
pub(crate) struct FakeVoice(pub Rc<RefCell<VoiceState>>);

impl AudioVoice for FakeVoice {
    fn set_gain(&mut self, gain: f32) {
        self.0.borrow_mut().gain = gain;
    }
    fn pause(&mut self) {
        self.0.borrow_mut().paused = true;
    }
    fn resume(&mut self) {
        self.0.borrow_mut().paused = false;
    }
    fn stop(&mut self) {
        self.0.borrow_mut().stopped = true;
    }
    fn finished(&self) -> bool {
        self.0.borrow().finished
    }
    fn failure(&self) -> Option<BackendError> {
        self.0.borrow().failure
    }
}

impl AudioBackend for FakeBackend {
    type Voice = FakeVoice;
    fn open(&mut self) -> Result<(), BackendError> {
        let mut state = self.0.borrow_mut();
        state.open_calls += 1;
        if state.fail_open {
            Err(BackendError::DeviceUnavailable)
        } else {
            state.lost = false;
            Ok(())
        }
    }
    fn close(&mut self) {
        self.0.borrow_mut().close_calls += 1;
    }
    fn device_lost(&self) -> bool {
        self.0.borrow().lost
    }
    fn prepare(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<Self::Voice, BackendError> {
        let only = self.0.borrow().only_channel;
        if let Some(only) = only {
            assert_eq!(channel, only);
        }
        self.0.borrow_mut().preparations += 1;
        let (mut reader, _, _) = input.into_parts();
        let mut bytes = [0; 3];
        reader
            .read_exact(&mut bytes)
            .map_err(|_| BackendError::InputRead)?;
        if &bytes != b"yes" {
            return Err(BackendError::InvalidStream);
        }
        let voice = Rc::new(RefCell::new(VoiceState {
            paused: true,
            ..VoiceState::default()
        }));
        self.0.borrow_mut().voices.push(Rc::clone(&voice));
        Ok(FakeVoice(voice))
    }
}
