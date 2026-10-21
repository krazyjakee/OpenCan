//! #79 single-cue loop consumer of the retained service, not a new allocator.
use super::*;
use std::cell::Cell;

struct LoopBackend {
    inner: FakeBackend,
    modes: Rc<RefCell<Vec<bool>>>,
    lose_on_prepare: Rc<Cell<bool>>,
}
impl AudioBackend for LoopBackend {
    type Voice = FakeVoice;
    fn open(&mut self) -> Result<(), BackendError> {
        self.inner.open()
    }
    fn close(&mut self) {
        self.inner.close();
    }
    fn device_lost(&self) -> bool {
        self.inner.device_lost()
    }
    fn prepare(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<Self::Voice, BackendError> {
        self.modes.borrow_mut().push(false);
        self.inner.prepare(channel, input)
    }
    fn prepare_looped(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<Self::Voice, BackendError> {
        self.modes.borrow_mut().push(true);
        let voice = self.inner.prepare(channel, input)?;
        if self.lose_on_prepare.get() {
            self.inner.0.borrow_mut().lost = true;
        }
        Ok(voice)
    }
}

#[test]
fn loop_replacement_uses_existing_gain_suspend_and_failed_replacement_contracts() {
    let state = Rc::new(RefCell::new(State::default()));
    let modes = Rc::new(RefCell::new(Vec::new()));
    let lose = Rc::new(Cell::new(false));
    let settings = AudioSettings::default().with_channel(
        AudioChannel::Effects,
        ChannelSettings::new(37, false).unwrap(),
    );
    let mut audio = AudioService::new(
        LoopBackend {
            inner: FakeBackend(state.clone()),
            modes: modes.clone(),
            lose_on_prepare: lose.clone(),
        },
        settings,
    );
    audio.retry().unwrap();
    audio.play(AudioChannel::Music, input(true)).unwrap();
    audio.play(AudioChannel::Effects, input(true)).unwrap();
    let prior = state.borrow().voices[1].clone();
    assert!(
        audio
            .replace_looped(AudioChannel::Effects, input(false))
            .is_err()
    );
    assert!(!prior.borrow().stopped);
    assert_eq!(audio.status().active_voices, [1, 1, 0]);
    audio.suspend();
    audio
        .replace_looped(AudioChannel::Effects, input(true))
        .unwrap();
    let looped = state.borrow().voices.last().unwrap().clone();
    assert!(prior.borrow().stopped);
    assert!(looped.borrow().paused);
    assert_eq!(
        looped.borrow().gain,
        settings.channel(AudioChannel::Effects).gain()
    );
    let muted = settings.with_channel(
        AudioChannel::Effects,
        ChannelSettings::new(37, true).unwrap(),
    );
    audio.apply_settings(muted);
    assert_eq!(looped.borrow().gain, 0.0);
    audio.resume();
    assert!(!looped.borrow().paused);
    assert_eq!(audio.settings(), muted);
    assert!(!state.borrow().voices[0].borrow().stopped);
    audio.replace(AudioChannel::Effects, input(true)).unwrap();
    assert!(looped.borrow().stopped);
    assert_eq!(*modes.borrow(), [false, false, true, true, false]);
    lose.set(true);
    assert_eq!(
        audio.replace_looped(AudioChannel::Effects, input(true)),
        Err(AudioError::Backend(BackendError::DeviceLost))
    );
    assert!(state.borrow().voices.last().unwrap().borrow().stopped);
    assert_eq!(audio.status().active_voices, [0; 3]);
}

#[test]
fn unsupported_loop_and_over_limit_inputs_never_replace_or_decode_a_valid_preview() {
    let (mut audio, state) = service();
    audio.retry().unwrap();
    audio.replace(AudioChannel::Effects, input(true)).unwrap();
    let prior = state.borrow().voices[0].clone();
    let prepared = state.borrow().preparations;
    assert!(
        audio
            .replace_looped(AudioChannel::Effects, input(true))
            .is_err()
    );
    assert!(!prior.borrow().stopped);
    assert_eq!(state.borrow().preparations, prepared);
    let oversized =
        AudioInput::new(Cursor::new(*b"yes"), MAX_CUE_BYTES + 1, AudioFormat::Wav).unwrap();
    assert_eq!(
        audio.replace_looped(AudioChannel::Effects, oversized),
        Err(AudioError::InputLimit)
    );
    assert_eq!(state.borrow().preparations, prepared);
    assert!(!prior.borrow().stopped);
    assert_eq!(audio.status().active_voices, [0, 1, 0]);
}
