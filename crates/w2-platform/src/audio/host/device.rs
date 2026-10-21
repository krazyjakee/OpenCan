//! Keep a possibly non-Send native device on its opening/closing thread.
use crate::audio::BackendError;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
pub(super) struct OutputJob<M> {
    receiver: mpsc::Receiver<Result<M, BackendError>>,
    stop: mpsc::SyncSender<()>,
    finished: Arc<AtomicBool>,
}
struct Finished(Arc<AtomicBool>);
impl Drop for Finished {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
impl<M: Send + 'static> OutputJob<M> {
    /// KeepAlive is constructed inside this thread and need not be Send.
    pub(super) fn start<K: 'static>(
        open: impl FnOnce() -> Result<(M, K), BackendError> + Send + 'static,
    ) -> Result<Self, BackendError> {
        let (sender, receiver) = mpsc::sync_channel(1);
        let (stop, commands) = mpsc::sync_channel(1);
        let finished = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&finished);
        std::thread::Builder::new()
            .name("w2-audio-output".into())
            .spawn(move || {
                let _finished = Finished(done);
                match open() {
                    Ok((mixer, keep_alive)) => {
                        if matches!(commands.try_recv(), Err(mpsc::TryRecvError::Empty))
                            && sender.send(Ok(mixer)).is_ok()
                        {
                            let _ = commands.recv();
                        }
                        drop(keep_alive);
                    }
                    Err(error) => {
                        let _ = sender.send(Err(error));
                    }
                }
                drop(sender);
            })
            .map_err(|_| BackendError::DeviceUnavailable)?;
        Ok(Self {
            receiver,
            stop,
            finished,
        })
    }
    pub(super) fn poll(&self) -> Option<Result<M, BackendError>> {
        match self.receiver.try_recv() {
            Ok(value) => Some(value),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(BackendError::DeviceUnavailable)),
        }
    }
}
impl<M> OutputJob<M> {
    pub(super) fn stop(&self) {
        let _ = self.stop.try_send(());
    }
    pub(super) fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
}
impl<M> Drop for OutputJob<M> {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        rc::Rc,
        time::{Duration, Instant},
    };
    struct Device {
        dropped: Arc<AtomicBool>,
        _non_send: Rc<()>,
    }
    impl Drop for Device {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::Release);
        }
    }
    fn wait(done: &AtomicBool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    #[test]
    fn cancellation_drops_a_late_non_send_device_on_its_worker_without_joining_the_caller() {
        let dropped = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&dropped);
        let (entered_tx, entered_rx) = mpsc::sync_channel(1);
        let (release_tx, release_rx) = mpsc::sync_channel(1);
        let job = OutputJob::start(move || {
            entered_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            Ok((
                42u32,
                Device {
                    dropped: observed,
                    _non_send: Rc::new(()),
                },
            ))
        })
        .unwrap();
        entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(job.poll().is_none());
        let finished = Arc::clone(&job.finished);
        drop(job);
        assert!(!finished.load(Ordering::Acquire));
        release_tx.send(()).unwrap();
        wait(&finished);
        assert!(dropped.load(Ordering::Acquire));
    }
    #[test]
    fn successful_handoff_retains_the_device_until_explicit_nonblocking_stop() {
        let dropped = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&dropped);
        let job = OutputJob::start(move || {
            Ok((
                17u32,
                Device {
                    dropped: observed,
                    _non_send: Rc::new(()),
                },
            ))
        })
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let value = loop {
            if let Some(value) = job.poll() {
                break value.unwrap();
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(value, 17);
        assert!(!dropped.load(Ordering::Acquire));
        assert!(!job.finished());
        job.stop();
        job.stop();
        wait(&job.finished);
        assert!(dropped.load(Ordering::Acquire));
    }
}
