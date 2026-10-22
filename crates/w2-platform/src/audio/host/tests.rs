mod runtime_stream_tests;

use super::*;
use std::io::Cursor;

pub(super) fn wav(channels: u16, rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    bytes.extend_from_slice(&(channels * 2).to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}
fn input(bytes: Vec<u8>) -> AudioInput {
    let length = bytes.len() as u64;
    AudioInput::new(Cursor::new(bytes), length, AudioFormat::Wav).unwrap()
}

#[test]
fn synthetic_pcm_wav_streams_without_device_and_retains_first_sample() {
    let mut source = decode(
        AudioChannel::Effects,
        input(wav(1, 8000, &[0, 16384, -16384])),
    )
    .unwrap();
    assert_eq!(source.channels().get(), 1);
    assert_eq!(source.sample_rate().get(), 8000);
    let samples: Vec<_> = source.by_ref().collect(); // Three synthetic samples only.
    assert_eq!(samples.len(), 3);
    assert_eq!(samples[0], 0.0);
    assert!((samples[1] - 0.5).abs() < 0.001);
    assert!((samples[2] + 0.5).abs() < 0.001);
    assert!(flag_error(&source.fault).is_none());
}

#[test]
fn malformed_declared_lengths_codecs_and_metadata_fail_before_activation() {
    let bytes = wav(1, 8000, &[1]);
    let wrong = AudioInput::new(
        Cursor::new(bytes.clone()),
        bytes.len() as u64 + 1,
        AudioFormat::Wav,
    )
    .unwrap();
    assert!(matches!(
        decode(AudioChannel::Music, wrong),
        Err(BackendError::InputLengthMismatch)
    ));
    for bytes in [b"RIFF".to_vec(), b"not audio".to_vec(), b"OggS".to_vec()] {
        assert!(decode(AudioChannel::Music, input(bytes)).is_err());
    }
    assert!(
        decode(
            AudioChannel::Effects,
            input(wav(1, MAX_SAMPLE_RATE + 1, &[1]))
        )
        .is_err()
    );
    assert!(
        decode(
            AudioChannel::Effects,
            input(wav(MAX_CHANNELS + 1, 8000, &[1; 9]))
        )
        .is_err()
    );
    assert!(decode(AudioChannel::Effects, input(wav(1, 8000, &[]))).is_err());
}

#[test]
fn finite_sample_caps_stop_without_whole_stream_expansion() {
    let mut source = decode(AudioChannel::Effects, input(wav(1, 8000, &[1, 2, 3]))).unwrap();
    source.remaining = 1;
    assert!(source.next().is_some());
    assert!(source.next().is_none());
    assert_eq!(flag_error(&source.fault), Some(BackendError::DurationLimit));
}

#[test]
fn reader_short_eof_and_operation_budgets_report_bounded_faults() {
    let fault = Arc::new(AtomicU8::new(0));
    let mut reader = BoundedReader {
        inner: Box::new(Cursor::new(vec![1])),
        length: 2,
        position: 0,
        read_remaining: 4,
        operations_remaining: 3,
        fault: Arc::clone(&fault),
    };
    assert_eq!(reader.read(&mut [0; 2]).unwrap(), 1);
    assert!(reader.read(&mut [0; 2]).is_err());
    assert_eq!(flag_error(&fault), Some(BackendError::InputRead));
    reader.operations_remaining = 0;
    assert!(reader.seek(SeekFrom::Start(0)).is_err());
    assert_eq!(flag_error(&fault), Some(BackendError::InputBudget));
}

#[test]
fn interrupted_once_read_retries_without_a_sticky_failure() {
    struct InterruptedOnce {
        bytes: Cursor<Vec<u8>>,
        interrupted: bool,
    }
    impl Read for InterruptedOnce {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                Err(io::Error::from(io::ErrorKind::Interrupted))
            } else {
                self.bytes.read(output)
            }
        }
    }
    impl Seek for InterruptedOnce {
        fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
            self.bytes.seek(from)
        }
    }
    let fault = Arc::new(AtomicU8::new(0));
    let mut reader = BoundedReader {
        inner: Box::new(InterruptedOnce {
            bytes: Cursor::new(vec![7, 9]),
            interrupted: false,
        }),
        length: 2,
        position: 0,
        read_remaining: 2,
        operations_remaining: 3,
        fault: Arc::clone(&fault),
    };
    let mut bytes = [0; 2];
    reader.read_exact(&mut bytes).unwrap();
    assert_eq!(bytes, [7, 9]);
    assert_eq!(reader.operations_remaining, 1);
    assert_eq!(reader.read_remaining, 0);
    assert!(flag_error(&fault).is_none());
}

#[test]
fn repeated_interruptions_exhaust_the_operation_budget_without_reading_bytes() {
    use std::sync::atomic::AtomicUsize;

    struct InterruptedReader(Arc<AtomicUsize>);
    impl Read for InterruptedReader {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Err(io::Error::from(io::ErrorKind::Interrupted))
        }
    }
    impl Seek for InterruptedReader {
        fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
            Ok(0)
        }
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let fault = Arc::new(AtomicU8::new(0));
    let mut reader = BoundedReader {
        inner: Box::new(InterruptedReader(Arc::clone(&calls))),
        length: 2,
        position: 0,
        read_remaining: 2,
        operations_remaining: 3,
        fault: Arc::clone(&fault),
    };
    assert!(reader.read(&mut [0; 2]).is_err());
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    assert_eq!(reader.operations_remaining, 0);
    assert_eq!(reader.position, 0);
    assert_eq!(reader.read_remaining, 2);
    assert_eq!(flag_error(&fault), Some(BackendError::InputBudget));
}

#[test]
fn mixer_queue_admission_stays_bounded_until_registered_source_drop() {
    struct EmptySource;
    impl Iterator for EmptySource {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            None
        }
    }
    impl Source for EmptySource {
        fn current_span_len(&self) -> Option<usize> {
            Some(0)
        }
        fn channels(&self) -> rodio::ChannelCount {
            rodio::ChannelCount::new(1).unwrap()
        }
        fn sample_rate(&self) -> rodio::SampleRate {
            rodio::SampleRate::new(8000).unwrap()
        }
        fn total_duration(&self) -> Option<Duration> {
            Some(Duration::ZERO)
        }
    }
    let mut tracker = SourceTracker::default();
    let mut registered = Vec::new();
    for _ in 0..MAX_OUTSTANDING_SOURCES {
        registered.push(TrackedSource {
            inner: EmptySource,
            _lease: tracker.admit().unwrap(),
        });
    }
    // EOF/empty queue alone does not release its mixer registration.
    assert!(registered[0].next().is_none());
    assert!(matches!(tracker.admit(), Err(BackendError::RequestLimit)));
    drop(registered.pop());
    let replacement = tracker.admit().unwrap();
    assert_eq!(tracker.outstanding.len(), MAX_OUTSTANDING_SOURCES);
    assert!(matches!(tracker.admit(), Err(BackendError::RequestLimit)));
    drop(replacement);
    drop(registered);
    let recovered = tracker.admit().unwrap();
    assert_eq!(tracker.outstanding.len(), 1);
    drop(recovered);
    tracker.clear();
    assert!(tracker.outstanding.is_empty());
}

#[test]
fn send_only_reader_is_supported_without_a_sync_bound() {
    struct SendOnly {
        bytes: Cursor<Vec<u8>>,
        reads: std::cell::Cell<usize>,
    }
    impl Read for SendOnly {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            self.reads.set(self.reads.get() + 1);
            self.bytes.read(output)
        }
    }
    impl Seek for SendOnly {
        fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
            self.bytes.seek(from)
        }
    }
    fn sync<T: Send + Sync>() {}
    sync::<SendReader>();
    let bytes = wav(1, 8000, &[1]);
    let length = bytes.len() as u64;
    let input = AudioInput::new(
        SendOnly {
            bytes: Cursor::new(bytes),
            reads: std::cell::Cell::new(0),
        },
        length,
        AudioFormat::Wav,
    )
    .unwrap();
    assert!(decode(AudioChannel::Music, input).unwrap().next().is_some());
}

#[test]
fn a_recovered_underrun_keeps_the_stream_but_other_errors_end_it() {
    use rodio::cpal::{BackendSpecificError, StreamError};
    assert!(!stream_lost(&StreamError::BufferUnderrun));
    assert!(stream_lost(&StreamError::DeviceNotAvailable));
    assert!(stream_lost(&StreamError::StreamInvalidated));
    assert!(stream_lost(&StreamError::BackendSpecific {
        err: BackendSpecificError {
            description: "poll failed".to_owned(),
        },
    }));
}
