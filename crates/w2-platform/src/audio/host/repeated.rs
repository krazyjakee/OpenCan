//! Seek/redecode one bounded cue per repetition, without repeat_infinite's cache.
use super::*;

#[derive(Clone)]
pub(super) struct SharedReader(pub(super) Arc<Mutex<Box<dyn AudioReader>>>);
impl Read for SharedReader {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("Audio reader poisoned"))?
            .read(bytes)
    }
}
impl Seek for SharedReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("Audio reader poisoned"))?
            .seek(position)
    }
}

pub(super) struct RepeatedSource {
    source: CheckedSource,
    reader: SharedReader,
    length: u64,
    format: AudioFormat,
    channel: AudioChannel,
    fault: Arc<AtomicU8>,
}
impl RepeatedSource {
    pub(super) fn new(channel: AudioChannel, input: AudioInput) -> Result<Self, BackendError> {
        let (reader, length, format) = input.into_parts();
        let reader = SharedReader(Arc::new(Mutex::new(reader)));
        let input =
            AudioInput::new(reader.clone(), length, format).map_err(|_| BackendError::InputRead)?;
        let source = decode(channel, input)?;
        let fault = Arc::clone(&source.fault);
        Ok(Self {
            source,
            reader,
            length,
            format,
            channel,
            fault,
        })
    }
    pub(super) fn fault(&self) -> Arc<AtomicU8> {
        Arc::clone(&self.fault)
    }
    fn fail(&self, error: BackendError) {
        let flag = match error {
            BackendError::InputBudget => BUDGET_FAULT,
            BackendError::ChangedFormat
            | BackendError::InvalidChannels
            | BackendError::InvalidSampleRate => FORMAT_FAULT,
            BackendError::DurationLimit => DURATION_FAULT,
            BackendError::NonFiniteSample => SAMPLE_FAULT,
            _ => READ_FAULT,
        };
        self.fault.store(flag, Ordering::Relaxed);
    }
}
impl Iterator for RepeatedSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if flag_error(&self.fault).is_some() {
            return None;
        }
        if let Some(sample) = self.source.next() {
            return Some(sample);
        }
        if let Some(error) = flag_error(&self.source.fault) {
            self.fail(error);
            return None;
        }
        let input = AudioInput::new(self.reader.clone(), self.length, self.format).ok()?;
        // Metadata/first sample/file length and per-cycle byte/operation/duration
        // limits are rechecked on the same retained reader, not a reopened path.
        let next = match decode(self.channel, input) {
            Ok(next) => next,
            Err(error) => {
                self.fail(error);
                return None;
            }
        };
        if next.channels != self.source.channels || next.rate != self.source.rate {
            self.fail(BackendError::ChangedFormat);
            return None;
        }
        self.source = next;
        self.source.next()
    }
}
impl Source for RepeatedSource {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.source.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn repeated_pcm_seeks_retained_reader_preserves_first_sample_and_stops_on_fault() {
        let bytes = super::super::tests::wav(1, 8000, &[16384, -16384]);
        let input = AudioInput::new(
            Cursor::new(bytes.clone()),
            bytes.len() as u64,
            AudioFormat::Wav,
        )
        .unwrap();
        let mut source = RepeatedSource::new(AudioChannel::Effects, input).unwrap();
        for index in 0..1000 {
            assert!(
                (source.next().unwrap() - if index % 2 == 0 { 0.5 } else { -0.5 }).abs() < 0.001
            );
        }
        assert!(flag_error(&source.fault).is_none());
        assert!(source.total_duration().is_none());
        source.source.fault.store(READ_FAULT, Ordering::Relaxed);
        assert!(source.next().is_none());
        assert!(source.next().is_none());
        assert_eq!(flag_error(&source.fault), Some(BackendError::InputRead));
    }
}
