//! Controlled completion exercises the service without an audio device.
use super::*;
use std::sync::mpsc;
type Reply = Result<(), BackendError>;
type Senders = Rc<RefCell<Vec<mpsc::Sender<Reply>>>>;
struct Deferred {
    inner: FakeBackend,
    senders: Senders,
    receiver: Option<mpsc::Receiver<Reply>>,
}
impl AudioBackend for Deferred {
    type Voice = FakeVoice;
    fn open(&mut self) -> Reply {
        self.inner.open()
    }
    fn begin_open(&mut self) -> Result<bool, BackendError> {
        let (tx, rx) = mpsc::channel();
        self.senders.borrow_mut().push(tx);
        self.receiver = Some(rx);
        Ok(true)
    }
    fn poll_open(&mut self) -> Option<Reply> {
        match self.receiver.as_ref()?.try_recv() {
            Ok(result) => {
                self.receiver = None;
                if result.is_ok() {
                    self.inner.0.borrow_mut().lost = false;
                }
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(BackendError::DeviceUnavailable)),
        }
    }
    fn close(&mut self) {
        self.receiver = None;
        self.inner.close();
    }
    fn device_lost(&self) -> bool {
        self.inner.device_lost()
    }
    fn prepare(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<FakeVoice, BackendError> {
        self.inner.prepare(channel, input)
    }
}
fn service() -> (AudioService<Deferred>, Rc<RefCell<State>>, Senders) {
    let state = Rc::new(RefCell::new(State::default()));
    let senders = Rc::new(RefCell::new(Vec::new()));
    (
        AudioService::new(
            Deferred {
                inner: FakeBackend(Rc::clone(&state)),
                senders: Rc::clone(&senders),
                receiver: None,
            },
            AudioSettings::default(),
        ),
        state,
        senders,
    )
}
#[test]
fn one_pending_retry_retains_changed_settings_and_pause_before_voice_admission() {
    let (mut audio, state, senders) = service();
    assert_eq!(audio.begin_retry(), Ok(true));
    for _ in 0..8 {
        assert_eq!(audio.begin_retry(), Ok(true));
        audio.update();
    }
    assert_eq!(senders.borrow().len(), 1);
    assert_eq!(state.borrow().open_calls, 0);
    let settings = AudioSettings::default().with_channel(
        AudioChannel::Effects,
        ChannelSettings::new(43, false).unwrap(),
    );
    audio.apply_settings(settings);
    audio.suspend();
    assert_eq!(
        audio.play(AudioChannel::Speech, input(true)),
        Err(AudioError::DeviceUnavailable)
    );
    senders.borrow()[0].send(Ok(())).unwrap();
    assert_eq!(audio.update().device, DeviceStatus::Suspended);
    assert!(!audio.opening());
    audio.play(AudioChannel::Effects, input(true)).unwrap();
    audio.play(AudioChannel::Speech, input(true)).unwrap();
    assert_eq!(audio.settings(), settings);
    assert_eq!(audio.status().active_voices, [0, 1, 1]);
    assert!(
        state
            .borrow()
            .voices
            .iter()
            .all(|voice| voice.borrow().paused)
    );
    assert_eq!(
        state.borrow().voices[0].borrow().gain,
        settings.channel(AudioChannel::Effects).gain()
    );
    audio.resume();
    assert_eq!(audio.status().device, DeviceStatus::Ready);
    assert!(
        state
            .borrow()
            .voices
            .iter()
            .all(|voice| !voice.borrow().paused)
    );
    assert_eq!(audio.begin_retry(), Ok(false));
    assert_eq!(senders.borrow().len(), 1);
}
#[test]
fn failed_or_lost_output_never_implicitly_retries_and_sync_retry_cannot_duplicate_a_pending_open() {
    let (mut audio, state, senders) = service();
    audio.begin_retry().unwrap();
    assert_eq!(
        audio.retry(),
        Err(AudioError::Backend(BackendError::RequestLimit))
    );
    senders.borrow()[0]
        .send(Err(BackendError::DeviceUnavailable))
        .unwrap();
    assert_eq!(audio.update().device, DeviceStatus::Unavailable);
    for _ in 0..8 {
        audio.update();
        audio.resume();
    }
    assert_eq!(senders.borrow().len(), 1);
    audio.begin_retry().unwrap();
    senders.borrow()[1].send(Ok(())).unwrap();
    audio.update();
    audio.play(AudioChannel::Effects, input(true)).unwrap();
    state.borrow_mut().lost = true;
    assert_eq!(audio.update().device, DeviceStatus::Lost);
    assert!(state.borrow().voices[0].borrow().stopped);
    audio.resume();
    assert_eq!(senders.borrow().len(), 2);
    audio.begin_retry().unwrap();
    senders.borrow()[2].send(Ok(())).unwrap();
    assert_eq!(audio.update().device, DeviceStatus::Ready);
}
