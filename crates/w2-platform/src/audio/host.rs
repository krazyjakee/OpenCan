mod device;
mod repeated;
use super::*;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::io::{self, BufReader, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const STREAM_BUFFER_BYTES: usize = 32 * 1024;
pub const MAX_IO_OPERATIONS: u64 = 1_000_000;
const READ_BUDGET_CAP: u64 = 512 * 1024 * 1024;
const READ_FAULT: u8 = 1;
const BUDGET_FAULT: u8 = 2;
const FORMAT_FAULT: u8 = 3;
const DURATION_FAULT: u8 = 4;
const SAMPLE_FAULT: u8 = 5;

pub(super) fn validate_input(
    channel: AudioChannel,
    input: AudioInput,
) -> Result<AudioInput, BackendError> {
    let (reader, length, format) = input.into_parts();
    let reader = repeated::SharedReader(Arc::new(Mutex::new(reader)));
    let initial =
        AudioInput::new(reader.clone(), length, format).map_err(|_| BackendError::InputRead)?;
    drop(decode(channel, initial)?);
    AudioInput::new(reader, length, format).map_err(|_| BackendError::InputRead)
}

fn flag_error(flag: &AtomicU8) -> Option<BackendError> {
    match flag.load(Ordering::Relaxed) {
        0 => None,
        READ_FAULT => Some(BackendError::InputRead),
        BUDGET_FAULT => Some(BackendError::InputBudget),
        FORMAT_FAULT => Some(BackendError::ChangedFormat),
        DURATION_FAULT => Some(BackendError::DurationLimit),
        _ => Some(BackendError::NonFiniteSample),
    }
}

struct BoundedReader {
    inner: Box<dyn AudioReader>,
    length: u64,
    position: u64,
    read_remaining: u64,
    operations_remaining: u64,
    fault: Arc<AtomicU8>,
}

impl BoundedReader {
    fn operation(&mut self) -> io::Result<()> {
        if self.operations_remaining == 0 {
            self.fault.store(BUDGET_FAULT, Ordering::Relaxed);
            return Err(io::Error::other("Audio input operation budget exhausted"));
        }
        self.operations_remaining -= 1;
        Ok(())
    }
}

impl Read for BoundedReader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        // Retry transient reads here: the decoder may treat Interrupted as EOF.
        // Each attempt consumes the existing operation budget.
        loop {
            self.operation()?;
            let available = (self.length - self.position).min(self.read_remaining);
            let count = usize::try_from(available.min(output.len() as u64)).unwrap_or(output.len());
            if count == 0 {
                if self.position < self.length && !output.is_empty() {
                    self.fault.store(BUDGET_FAULT, Ordering::Relaxed);
                    return Err(io::Error::other("Audio input read budget exhausted"));
                }
                return Ok(0);
            }
            return match self.inner.read(&mut output[..count]) {
                Ok(0) => {
                    self.fault.store(READ_FAULT, Ordering::Relaxed);
                    Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "Audio source ended before declared length",
                    ))
                }
                Ok(read) if read <= count => {
                    self.position += read as u64;
                    self.read_remaining -= read as u64;
                    Ok(read)
                }
                Ok(_) => {
                    self.fault.store(READ_FAULT, Ordering::Relaxed);
                    Err(io::Error::other(
                        "Audio reader exceeded requested byte count",
                    ))
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    self.fault.store(READ_FAULT, Ordering::Relaxed);
                    Err(error)
                }
            };
        }
    }
}

impl Seek for BoundedReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.operation()?;
        let target = match from {
            SeekFrom::Start(value) => i128::from(value),
            SeekFrom::End(value) => i128::from(self.length) + i128::from(value),
            SeekFrom::Current(value) => i128::from(self.position) + i128::from(value),
        };
        if target < 0 || target > i128::from(self.length) {
            self.fault.store(READ_FAULT, Ordering::Relaxed);
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Audio seek exceeds declared source",
            ));
        }
        match self.inner.seek(SeekFrom::Start(target as u64)) {
            Ok(position) if position == target as u64 => {
                self.position = position;
                Ok(position)
            }
            _ => {
                self.fault.store(READ_FAULT, Ordering::Relaxed);
                Err(io::Error::other("Audio source seek failed"))
            }
        }
    }
}

// Mutex supplies Sync for a Send-only owned reader. Decoder read/seek has
// exclusive &mut access, so get_mut avoids locking even on the audio thread.
struct SendReader(Mutex<BoundedReader>);
impl Read for SendReader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        self.0
            .get_mut()
            .map_err(|_| io::Error::other("Audio reader poisoned"))?
            .read(output)
    }
}
impl Seek for SendReader {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.0
            .get_mut()
            .map_err(|_| io::Error::other("Audio reader poisoned"))?
            .seek(from)
    }
}

struct CheckedSource {
    decoder: Decoder<BufReader<SendReader>>,
    first: Option<f32>,
    remaining: u64,
    channels: rodio::ChannelCount,
    rate: rodio::SampleRate,
    fault: Arc<AtomicU8>,
}
impl Iterator for CheckedSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if flag_error(&self.fault).is_some() {
            return None;
        }
        if self.decoder.channels() != self.channels || self.decoder.sample_rate() != self.rate {
            self.fault.store(FORMAT_FAULT, Ordering::Relaxed);
            return None;
        }
        let sample = self.first.take().or_else(|| self.decoder.next())?;
        // A packet boundary can change metadata during next(), including
        // chained streams. Reject before emitting that changed sample.
        if self.decoder.channels() != self.channels || self.decoder.sample_rate() != self.rate {
            self.fault.store(FORMAT_FAULT, Ordering::Relaxed);
            return None;
        }
        if flag_error(&self.fault).is_some() {
            return None;
        }
        if self.remaining == 0 {
            self.fault.store(DURATION_FAULT, Ordering::Relaxed);
            return None;
        }
        if !sample.is_finite() {
            self.fault.store(SAMPLE_FAULT, Ordering::Relaxed);
            return None;
        }
        self.remaining -= 1;
        Some(sample)
    }
}
impl Source for CheckedSource {
    fn current_span_len(&self) -> Option<usize> {
        self.decoder
            .current_span_len()
            .map(|length| length.saturating_add(usize::from(self.first.is_some())))
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.channels
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.decoder.total_duration()
    }
}

fn decode(channel: AudioChannel, mut input: AudioInput) -> Result<CheckedSource, BackendError> {
    let length = input
        .reader
        .seek(SeekFrom::End(0))
        .map_err(|_| BackendError::InputRead)?;
    if length != input.declared_bytes {
        return Err(BackendError::InputLengthMismatch);
    }
    if input
        .reader
        .seek(SeekFrom::Start(0))
        .map_err(|_| BackendError::InputRead)?
        != 0
    {
        return Err(BackendError::InputRead);
    }
    let fault = Arc::new(AtomicU8::new(0));
    let reader = SendReader(Mutex::new(BoundedReader {
        inner: input.reader,
        length,
        position: 0,
        read_remaining: length
            .saturating_mul(4)
            .saturating_add(STREAM_BUFFER_BYTES as u64)
            .min(READ_BUDGET_CAP),
        operations_remaining: MAX_IO_OPERATIONS,
        fault: Arc::clone(&fault),
    }));
    let hint = match input.format {
        AudioFormat::Wav => "wav",
        AudioFormat::Vorbis => "ogg",
        AudioFormat::Flac => "flac",
    };
    let mut decoder = Decoder::builder()
        .with_data(BufReader::with_capacity(STREAM_BUFFER_BYTES, reader))
        .with_byte_len(length)
        .with_hint(hint)
        .build()
        .map_err(|_| flag_error(&fault).unwrap_or(BackendError::InvalidStream))?;
    let channels = decoder.channels();
    let rate = decoder.sample_rate();
    if channels.get() > MAX_CHANNELS {
        return Err(BackendError::InvalidChannels);
    }
    if rate.get() > MAX_SAMPLE_RATE {
        return Err(BackendError::InvalidSampleRate);
    }
    let seconds = if channel == AudioChannel::Music {
        MAX_MUSIC_SECONDS
    } else {
        MAX_CUE_SECONDS
    };
    if decoder
        .total_duration()
        .is_some_and(|duration| duration > Duration::from_secs(seconds))
    {
        return Err(BackendError::DurationLimit);
    }
    let first = decoder
        .next()
        .ok_or_else(|| flag_error(&fault).unwrap_or(BackendError::EmptyStream))?;
    if !first.is_finite() {
        return Err(BackendError::NonFiniteSample);
    }
    if let Some(error) = flag_error(&fault) {
        return Err(error);
    }
    Ok(CheckedSource {
        decoder,
        first: Some(first),
        remaining: seconds * u64::from(rate.get()) * u64::from(channels.get()),
        channels,
        rate,
        fault,
    })
}

// Retain bounded release markers for registered/pending MIXER QUEUES,
// not just decoders. An empty/stopped queue can remain mixer-owned until
// the device drains it. Notifications require no callback lock or string.
#[derive(Default)]
struct SourceTracker {
    outstanding: Vec<Arc<AtomicBool>>,
}
struct SourceLease {
    released: Arc<AtomicBool>,
}
impl Drop for SourceLease {
    fn drop(&mut self) {
        self.released.store(true, Ordering::Release);
    }
}
impl SourceTracker {
    fn admit(&mut self) -> Result<SourceLease, BackendError> {
        self.outstanding
            .retain(|released| !released.load(Ordering::Acquire));
        if self.outstanding.len() >= MAX_OUTSTANDING_SOURCES {
            return Err(BackendError::RequestLimit);
        }
        let released = Arc::new(AtomicBool::new(false));
        self.outstanding.push(Arc::clone(&released));
        Ok(SourceLease { released })
    }
    fn clear(&mut self) {
        self.outstanding.clear();
    }
}
struct TrackedSource<S> {
    inner: S,
    _lease: SourceLease,
}
impl<S: Source> Iterator for TrackedSource<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.inner.next()
    }
}
impl<S: Source> Source for TrackedSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

#[derive(Default)]
pub struct RodioBackend {
    stream: Option<MixerDeviceSink>,
    output: Option<device::OutputJob<rodio::mixer::Mixer>>,
    retiring: Option<device::OutputJob<rodio::mixer::Mixer>>,
    mixer: Option<rodio::mixer::Mixer>,
    lost: Arc<AtomicBool>,
    sources: SourceTracker,
}
pub struct RodioVoice {
    player: Player,
    fault: Arc<AtomicU8>,
    sample_rate: u32,
}
impl AudioVoice for RodioVoice {
    fn set_gain(&mut self, gain: f32) {
        self.player.set_volume(gain);
    }
    fn pause(&mut self) {
        self.player.pause();
    }
    fn resume(&mut self) {
        self.player.play();
    }
    fn stop(&mut self) {
        self.player.stop();
    }
    fn finished(&self) -> bool {
        self.player.empty()
    }
    fn failure(&self) -> Option<BackendError> {
        flag_error(&self.fault)
    }
    fn sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate)
    }
    fn set_frequency(&mut self, frequency: i32) -> Result<(), BackendError> {
        let speed = if frequency == 0 {
            1.0
        } else {
            if !(100..=MAX_SAMPLE_RATE as i32).contains(&frequency) {
                return Err(BackendError::UnsupportedPlayback);
            }
            frequency as f32 / self.sample_rate as f32
        };
        self.player.set_speed(speed);
        Ok(())
    }
}
impl AudioBackend for RodioBackend {
    type Voice = RodioVoice;
    fn open(&mut self) -> Result<(), BackendError> {
        if self.mixer.is_some() && !self.device_lost() {
            return Ok(());
        }
        self.reap_output();
        if self.output.is_some() || self.retiring.is_some() {
            return Err(BackendError::RequestLimit);
        }
        if self.stream.is_some() && !self.device_lost() {
            return Ok(());
        }
        self.stream = None;
        self.sources.clear();
        // Old-device callbacks retain their own flag and cannot mark a
        // successfully reopened device as lost.
        self.lost = Arc::new(AtomicBool::new(false));
        let lost = Arc::clone(&self.lost);
        let stream = DeviceSinkBuilder::from_default_device()
            .map_err(|_| BackendError::DeviceUnavailable)?
            .with_error_callback(move |error| {
                if stream_lost(&error) {
                    lost.store(true, Ordering::Relaxed);
                }
            })
            .open_stream()
            .map_err(|_| BackendError::DeviceUnavailable)?;
        self.stream = Some(stream);
        Ok(())
    }
    fn begin_open(&mut self) -> Result<bool, BackendError> {
        self.reap_output();
        if self.retiring.is_some() {
            return Err(BackendError::RequestLimit);
        }
        if (self.stream.is_some() || self.mixer.is_some()) && !self.device_lost() {
            return Ok(false);
        }
        if self.output.is_some() {
            return Ok(true);
        }
        self.stream = None;
        self.sources.clear();
        self.lost = Arc::new(AtomicBool::new(false));
        let lost = Arc::clone(&self.lost);
        self.output = Some(device::OutputJob::start(move || {
            let stream = DeviceSinkBuilder::from_default_device()
                .map_err(|_| BackendError::DeviceUnavailable)?
                .with_error_callback(move |error| {
                    if stream_lost(&error) {
                        lost.store(true, Ordering::Relaxed);
                    }
                })
                .open_stream()
                .map_err(|_| BackendError::DeviceUnavailable)?;
            Ok((stream.mixer().clone(), stream))
        })?);
        Ok(true)
    }
    fn poll_open(&mut self) -> Option<Result<(), BackendError>> {
        match self.output.as_ref()?.poll()? {
            Ok(mixer) => {
                self.mixer = Some(mixer);
                Some(Ok(()))
            }
            Err(error) => Some(Err(error)),
        }
    }
    fn close(&mut self) {
        self.stream = None;
        self.mixer = None;
        if let Some(output) = self.output.take() {
            output.stop();
            self.retiring = Some(output);
        }
        self.reap_output();
        self.sources.clear();
    }
    fn device_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
            || (self.mixer.is_some()
                && self
                    .output
                    .as_ref()
                    .is_some_and(device::OutputJob::finished))
    }
    fn prepare(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<Self::Voice, BackendError> {
        self.prepare_with(channel, input, false)
    }
    fn prepare_looped(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
    ) -> Result<Self::Voice, BackendError> {
        self.prepare_with(channel, input, true)
    }
}
/// cpal reports a buffer under/overrun through the same callback as a lost
/// device, then recovers the stream itself. Only the other errors end it.
fn stream_lost(error: &rodio::cpal::StreamError) -> bool {
    !matches!(error, rodio::cpal::StreamError::BufferUnderrun)
}

impl RodioBackend {
    fn reap_output(&mut self) {
        if self
            .retiring
            .as_ref()
            .is_some_and(device::OutputJob::finished)
        {
            self.retiring = None;
        }
    }
    fn prepare_with(
        &mut self,
        channel: AudioChannel,
        input: AudioInput,
        looping: bool,
    ) -> Result<RodioVoice, BackendError> {
        if self.device_lost() {
            return Err(BackendError::DeviceLost);
        }
        let mixer = self
            .stream
            .as_ref()
            .map(MixerDeviceSink::mixer)
            .or(self.mixer.as_ref())
            .ok_or(BackendError::DeviceUnavailable)?;
        // Admission precedes decoder work and mixer registration. A failed
        // decode drops its lease, so the next request can reclaim it.
        let lease = self.sources.admit()?;
        let (player, queue) = Player::new();
        player.pause();
        let (fault, sample_rate) = if looping {
            let source = repeated::RepeatedSource::new(channel, input)?;
            let fault = source.fault();
            let sample_rate = source.sample_rate().get();
            player.append(source);
            (fault, sample_rate)
        } else {
            let source = decode(channel, input)?;
            let fault = Arc::clone(&source.fault);
            let sample_rate = source.sample_rate().get();
            player.append(source);
            (fault, sample_rate)
        };
        mixer.add(TrackedSource {
            inner: queue,
            _lease: lease,
        });
        Ok(RodioVoice {
            player,
            fault,
            sample_rate,
        })
    }
}

#[cfg(test)]
mod tests;
