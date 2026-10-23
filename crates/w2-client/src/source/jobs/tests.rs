use super::*;
use std::fs;
use std::time::{Duration, Instant};

struct Fixture(crate::test_support::TestDirectory);
impl Fixture {
    fn new() -> Self {
        let path = crate::test_support::TestDirectory::new("w2-jobs");
        Self(path)
    }
}

fn image(width: u16, height: u16, byte: u8) -> Vec<u8> {
    let payload = usize::from(width).div_ceil(8) * usize::from(height);
    let mut bytes = b"IMG\x1a".to_vec();
    bytes.extend_from_slice(&((payload + 15) as u32).to_le_bytes());
    bytes.push(0);
    for word in [1, width, height] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(payload + 15, byte);
    bytes
}
fn wait(worker: &mut SourceWorker) -> WorkerPoll {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let result = worker.poll();
        if !matches!(result, WorkerPoll::Pending) {
            return result;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
}

struct BlockingRead {
    source: NativeDirectory,
    started: mpsc::SyncSender<()>,
    release: mpsc::Receiver<()>,
}
impl AssetSource for BlockingRead {
    fn read(&self, path: &str) -> Result<w2_assets::AssetData, w2_assets::AssetError> {
        let bytes = self.source.read(path)?;
        self.started.send(()).unwrap();
        self.release.recv_timeout(Duration::from_secs(5)).unwrap();
        Ok(bytes)
    }
}

#[test]
fn cancel_after_native_read_started_aborts_decode_and_backpressure_retains_one_worker() {
    let fixture = Fixture::new();
    let bytes = image(8, 1, 0x81);
    fs::write(fixture.0.join("bits.img"), &bytes).unwrap();
    let (started, signal) = mpsc::sync_channel(1);
    let (release, blocked) = mpsc::sync_channel(1);
    let source = BlockingRead {
        source: NativeDirectory::open(&fixture.0).unwrap(),
        started,
        release: blocked,
    };
    let mut worker = SourceWorker::default();
    worker
        .start_context(move |job| preview(job, &source, "bits.img", None, 0))
        .unwrap();
    signal.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.cancel();
    assert!(worker.busy());
    assert!(worker.index(fixture.0.clone()).is_err());
    release.send(()).unwrap();
    assert!(matches!(wait(&mut worker), WorkerPoll::Cancelled));
    assert_eq!(worker.preview_cache_usage(), (0, 0));
    assert_eq!(fs::read(fixture.0.join("bits.img")).unwrap(), bytes);
}

#[test]
fn completion_from_changed_owner_is_discarded_before_installation_and_next_job_recovers() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("bits.img"), image(8, 1, 0x81)).unwrap();
    let source = Arc::new(NativeDirectory::open(&fixture.0).unwrap());
    let mut worker = SourceWorker::default();
    worker
        .preview(Arc::clone(&source), "bits.img".to_owned(), None, 0)
        .unwrap();
    worker.bind_owner([1; 32]);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match worker.poll_owned([2; 32]) {
            WorkerPoll::Pending => {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            WorkerPoll::Cancelled => break,
            _ => panic!("stale owner installed"),
        }
    }
    worker
        .preview(source, "bits.img".to_owned(), None, 0)
        .unwrap();
    assert!(matches!(
        wait(&mut worker),
        WorkerPoll::Finished(Ok(Inspection::Preview { .. }))
    ));
}
