//! Synchronous composition of the real checked decoder and audio service.
//! Synthetic PCM only; no output device, mixer thread, sleeps or original assets.
use super::*;
use crate::audio_settings::ChannelSettings;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, AtomicUsize};

const PCM: [i16; 3] = [0, 16384, -16384];
const SAMPLE_COUNT: usize = 128 * 1024;
const READ_CHUNK: usize = 64;

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
enum LateFault {
    ReadError = 1,
    ShortEof = 2,
    Interrupted = 3,
}

struct ReadGate {
    mode: AtomicU8,
    reads: AtomicUsize,
    triggered: AtomicUsize,
    trigger_read: AtomicUsize,
    trigger_position: AtomicU64,
    position: AtomicU64,
    length: u64,
}

impl ReadGate {
    fn new(length: u64) -> Self {
        Self {
            mode: AtomicU8::new(0),
            reads: AtomicUsize::new(0),
            triggered: AtomicUsize::new(0),
            trigger_read: AtomicUsize::new(0),
            trigger_position: AtomicU64::new(0),
            position: AtomicU64::new(0),
            length,
        }
    }

    fn arm_after_play(&self, mode: LateFault) -> usize {
        assert_eq!(self.triggered.load(Ordering::Relaxed), 0);
        let reads = self.reads.load(Ordering::Relaxed);
        assert!(reads > 0, "preparation must have read the real PCM source");
        assert!(
            self.position.load(Ordering::Relaxed) < self.length,
            "fixture must leave underlying bytes beyond decoder prefetch"
        );
        assert_eq!(self.mode.swap(mode as u8, Ordering::Relaxed), 0);
        reads
    }

    fn assert_late_trigger(&self, prepared_reads: usize) {
        assert_eq!(self.triggered.load(Ordering::Relaxed), 1);
        assert!(self.trigger_read.load(Ordering::Relaxed) > prepared_reads);
        assert!(self.trigger_position.load(Ordering::Relaxed) < self.length);
        assert_eq!(self.mode.load(Ordering::Relaxed), 0);
    }
}

struct GatedReader {
    bytes: Cursor<Vec<u8>>,
    gate: Arc<ReadGate>,
}

impl Read for GatedReader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        let read = self.gate.reads.fetch_add(1, Ordering::Relaxed) + 1;
        let mode = self.gate.mode.swap(0, Ordering::Relaxed);
        if mode != 0 {
            let position = self.bytes.position();
            assert!(position < self.gate.length);
            self.gate.triggered.fetch_add(1, Ordering::Relaxed);
            self.gate.trigger_read.store(read, Ordering::Relaxed);
            self.gate
                .trigger_position
                .store(position, Ordering::Relaxed);
            return match mode {
                1 => Err(io::Error::other("Synthetic late read failure")),
                2 => Ok(0),
                3 => Err(io::Error::from(io::ErrorKind::Interrupted)),
                _ => unreachable!("only explicit synthetic fault modes are armed"),
            };
        }
        let count = output.len().min(READ_CHUNK);
        let read = self.bytes.read(&mut output[..count])?;
        self.gate
            .position
            .store(self.bytes.position(), Ordering::Relaxed);
        Ok(read)
    }
}

impl Seek for GatedReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let position = self.bytes.seek(from)?;
        self.gate.position.store(position, Ordering::Relaxed);
        Ok(position)
    }
}

fn gated_pcm() -> (AudioInput, Arc<ReadGate>) {
    let samples: Vec<_> = (0..SAMPLE_COUNT)
        .map(|index| PCM[index % PCM.len()])
        .collect();
    let bytes = wav(1, 8000, &samples);
    assert_eq!(bytes.len(), SAMPLE_COUNT * 2 + 44);
    let length = bytes.len() as u64;
    let gate = Arc::new(ReadGate::new(length));
    let reader = GatedReader {
        bytes: Cursor::new(bytes),
        gate: Arc::clone(&gate),
    };
    (
        AudioInput::new(reader, length, AudioFormat::Wav).unwrap(),
        gate,
    )
}

struct DrivenState {
    channel: AudioChannel,
    source: Option<CheckedSource>,
    // Survives dropping the decoder at EOF, exactly as a host voice's fault flag.
    fault: Arc<AtomicU8>,
    paused: bool,
    stopped: bool,
    completed: bool,
    gain: f32,
    emitted: usize,
    stop_calls: usize,
}

type VoiceState = Rc<RefCell<DrivenState>>;

struct DrivenVoice(VoiceState);

impl AudioVoice for DrivenVoice {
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
        let mut state = self.0.borrow_mut();
        state.stop_calls += 1;
        state.stopped = true;
        state.paused = true;
        state.source = None;
    }
    fn finished(&self) -> bool {
        let state = self.0.borrow();
        state.completed || state.stopped
    }
    fn failure(&self) -> Option<BackendError> {
        flag_error(&self.0.borrow().fault)
    }
}

#[derive(Default)]
struct BackendTrace {
    opened: bool,
    opens: usize,
    closes: usize,
    voices: Vec<VoiceState>,
}

struct DecoderBackend(Rc<RefCell<BackendTrace>>);

impl AudioBackend for DecoderBackend {
    type Voice = DrivenVoice;

    fn open(&mut self) -> Result<(), BackendError> {
        let mut trace = self.0.borrow_mut();
        trace.opened = true;
        trace.opens += 1;
        Ok(())
    }
    fn close(&mut self) {
        let mut trace = self.0.borrow_mut();
        trace.opened = false;
        trace.closes += 1;
    }
    fn device_lost(&self) -> bool {
        false
    }
    fn prepare(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<Self::Voice, BackendError> {
        assert!(self.0.borrow().opened);
        let source = decode(channel, input)?;
        let fault = Arc::clone(&source.fault);
        let state = Rc::new(RefCell::new(DrivenState {
            channel,
            source: Some(source),
            fault,
            paused: true,
            stopped: false,
            completed: false,
            gain: 0.0,
            emitted: 0,
            stop_calls: 0,
        }));
        self.0.borrow_mut().voices.push(Rc::clone(&state));
        Ok(DrivenVoice(state))
    }
}

fn service() -> (AudioService<DecoderBackend>, Rc<RefCell<BackendTrace>>) {
    let settings = AudioSettings::default()
        .with_channel(AudioChannel::Music, ChannelSettings::new(19, true).unwrap())
        .with_channel(
            AudioChannel::Effects,
            ChannelSettings::new(41, false).unwrap(),
        )
        .with_channel(
            AudioChannel::Speech,
            ChannelSettings::new(73, false).unwrap(),
        );
    let trace = Rc::new(RefCell::new(BackendTrace::default()));
    let mut service = AudioService::new(DecoderBackend(Rc::clone(&trace)), settings);
    service.retry().unwrap();
    (service, trace)
}

fn latest(trace: &Rc<RefCell<BackendTrace>>, channel: AudioChannel) -> VoiceState {
    Rc::clone(
        trace
            .borrow()
            .voices
            .iter()
            .rev()
            .find(|voice| voice.borrow().channel == channel)
            .unwrap(),
    )
}

/// Pump at most the known PCM sample count plus one EOF observation. Validate
/// every emitted sample without collecting the streamed decoder output.
fn pump_to_end(voice: &VoiceState, expected_samples: usize) -> usize {
    let mut state = voice.borrow_mut();
    assert!(!state.paused && !state.stopped && !state.completed);
    for index in 0..=expected_samples {
        let sample = state.source.as_mut().unwrap().next();
        if let Some(sample) = sample {
            assert!(
                index < expected_samples,
                "decoder emitted beyond the fixture"
            );
            let expected = f32::from(PCM[index % PCM.len()]) / 32768.0;
            assert!(
                (sample - expected).abs() < 0.001,
                "sample {index}: {sample}, expected {expected}"
            );
            state.emitted += 1;
        } else {
            state.completed = true;
            state.source = None;
            return state.emitted;
        }
    }
    unreachable!("known sample count plus one observation must reach EOF")
}

#[test]
fn corrupt_speech_replacement_keeps_valid_streams_and_pcm_retry_uses_retained_gain() {
    let (mut service, trace) = service();
    let settings = service.settings();
    for channel in [AudioChannel::Effects, AudioChannel::Speech] {
        service.play(channel, gated_pcm().0).unwrap();
    }
    let previous = latest(&trace, AudioChannel::Speech);
    let effects = latest(&trace, AudioChannel::Effects);
    let corrupt = AudioInput::new(Cursor::new(*b"not a WAV"), 9, AudioFormat::Wav).unwrap();
    assert_eq!(
        service.replace(AudioChannel::Speech, corrupt),
        Err(AudioError::Backend(BackendError::InvalidStream))
    );
    assert!(!previous.borrow().stopped);
    assert!(!effects.borrow().stopped);
    assert_eq!(service.status().active_voices, [0, 1, 1]);
    service
        .replace(AudioChannel::Speech, gated_pcm().0)
        .unwrap();
    assert!(previous.borrow().stopped);
    assert!(!effects.borrow().stopped);
    let replacement = latest(&trace, AudioChannel::Speech);
    assert_eq!(
        replacement.borrow().gain,
        settings.channel(AudioChannel::Speech).gain()
    );
    assert_eq!(pump_to_end(&replacement, SAMPLE_COUNT), SAMPLE_COUNT);
    assert_eq!(service.update().active_voices, [0, 1, 0]);
    assert_eq!(service.settings(), settings);
    assert_eq!(trace.borrow().opens, 1);
}

#[test]
fn complete_pcm_eof_removes_the_voice_without_an_error_or_stop() {
    let (mut service, trace) = service();
    let retained_settings = service.settings();
    let (input, gate) = gated_pcm();
    service.play(AudioChannel::Effects, input).unwrap();
    let voice = latest(&trace, AudioChannel::Effects);
    assert!(!voice.borrow().paused);
    assert_eq!(pump_to_end(&voice, SAMPLE_COUNT), SAMPLE_COUNT);
    assert_eq!(gate.triggered.load(Ordering::Relaxed), 0);
    assert!(flag_error(&voice.borrow().fault).is_none());
    let status = service.update();
    assert_eq!(status.device, DeviceStatus::Ready);
    assert_eq!(status.active_voices, [0; 3]);
    assert_eq!(status.last_error, None);
    assert_eq!(service.settings(), retained_settings);
    assert_eq!(voice.borrow().stop_calls, 0, "clean EOF is natural removal");
    assert_eq!(trace.borrow().opens, 1);
    assert_eq!(trace.borrow().closes, 0);
}

fn assert_late_input_failure(mode: LateFault) {
    let (mut service, trace) = service();
    let retained_settings = service.settings();
    service
        .play(AudioChannel::Speech, input(wav(1, 8000, &PCM.repeat(2))))
        .unwrap();
    let healthy = latest(&trace, AudioChannel::Speech);
    let healthy_gain = healthy.borrow().gain;
    let (input, gate) = gated_pcm();
    service.play(AudioChannel::Effects, input).unwrap();
    let failed = latest(&trace, AudioChannel::Effects);
    assert!(!failed.borrow().paused);
    assert!(failed.borrow().source.as_ref().unwrap().first.is_some());
    assert!(flag_error(&failed.borrow().fault).is_none());
    assert_eq!(
        service.status().active_voices[AudioChannel::Effects.index()],
        1
    );
    let prepared_reads = gate.arm_after_play(mode);
    let samples = pump_to_end(&failed, SAMPLE_COUNT);
    gate.assert_late_trigger(prepared_reads);
    assert!(
        (1..SAMPLE_COUNT).contains(&samples),
        "late failure must stop actual ongoing PCM"
    );
    assert_eq!(
        flag_error(&failed.borrow().fault),
        Some(BackendError::InputRead)
    );

    let status = service.update();
    assert_eq!(
        status.last_error,
        Some(AudioError::Backend(BackendError::InputRead))
    );
    assert_eq!(status.device, DeviceStatus::Ready);
    assert_eq!(status.active_voices[AudioChannel::Effects.index()], 0);
    assert_eq!(status.active_voices[AudioChannel::Speech.index()], 1);
    assert_eq!(service.settings(), retained_settings);
    assert_eq!(failed.borrow().stop_calls, 1);
    assert!(failed.borrow().stopped);
    assert_eq!(healthy.borrow().stop_calls, 0);
    assert!(!healthy.borrow().paused);
    assert_eq!(healthy.borrow().gain, healthy_gain);
    assert_eq!(healthy.borrow().emitted, 0);
    assert_eq!(trace.borrow().opens, 1);
    assert_eq!(trace.borrow().closes, 0);

    // Recovery supplies a new valid stream on the same ready device. No retry
    // or decoder rewind can pretend to revive the already failed stream.
    service
        .play(AudioChannel::Effects, super::input(wav(1, 8000, &PCM)))
        .unwrap();
    let recovered = latest(&trace, AudioChannel::Effects);
    assert!(!Rc::ptr_eq(&failed, &recovered));
    assert_eq!(service.status().last_error, None);
    assert_eq!(
        service.status().active_voices[AudioChannel::Speech.index()],
        1
    );
    assert_eq!(pump_to_end(&recovered, PCM.len()), PCM.len());
    assert_eq!(
        service.update().active_voices[AudioChannel::Speech.index()],
        1
    );
    assert_eq!(pump_to_end(&healthy, PCM.len() * 2), PCM.len() * 2);
    assert_eq!(service.update().active_voices, [0; 3]);
    assert_eq!(service.status().last_error, None);
    assert_eq!(service.settings(), retained_settings);
    assert_eq!(healthy.borrow().stop_calls, 0);
    assert_eq!(recovered.borrow().stop_calls, 0);
    assert_eq!(trace.borrow().opens, 1);
    assert_eq!(trace.borrow().closes, 0);
}

#[test]
fn fatal_read_after_preparation_reports_input_error_and_recovers_without_device_reset() {
    assert_late_input_failure(LateFault::ReadError);
}

#[test]
fn short_eof_after_preparation_is_an_input_error_while_declared_bytes_remain() {
    assert_late_input_failure(LateFault::ShortEof);
}

#[test]
fn interrupted_read_after_preparation_resumes_every_known_sample_without_sticky_fault() {
    let (mut service, trace) = service();
    let retained_settings = service.settings();
    let (input, gate) = gated_pcm();
    service.play(AudioChannel::Effects, input).unwrap();
    let voice = latest(&trace, AudioChannel::Effects);
    assert!(!voice.borrow().paused);
    assert!(voice.borrow().source.as_ref().unwrap().first.is_some());
    let prepared_reads = gate.arm_after_play(LateFault::Interrupted);
    let samples = pump_to_end(&voice, SAMPLE_COUNT);
    gate.assert_late_trigger(prepared_reads);
    assert_eq!(
        samples, SAMPLE_COUNT,
        "Interrupted must not masquerade as clean early EOF"
    );
    assert!(
        gate.reads.load(Ordering::Relaxed) > gate.trigger_read.load(Ordering::Relaxed),
        "the underlying reader must resume after the interrupted attempt"
    );
    assert!(flag_error(&voice.borrow().fault).is_none());
    let status = service.update();
    assert_eq!(status.last_error, None);
    assert_eq!(status.device, DeviceStatus::Ready);
    assert_eq!(status.active_voices, [0; 3]);
    assert_eq!(service.settings(), retained_settings);
    assert_eq!(voice.borrow().stop_calls, 0);
    assert_eq!(trace.borrow().opens, 1);
    assert_eq!(trace.borrow().closes, 0);
}
