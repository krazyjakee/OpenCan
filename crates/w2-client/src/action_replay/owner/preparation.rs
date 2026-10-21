//! One cancellable isolated origin/seek job; no event-thread join or live borrow.
use super::*;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};

pub(super) struct ReplayPreparation {
    receiver: mpsc::Receiver<Result<Playback, String>>,
    cancelled: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    progress: Arc<AtomicU64>,
}
struct Finished(Arc<AtomicBool>);
impl Drop for Finished {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
impl ReplayPreparation {
    pub(super) fn spawn(
        origin: Arc<PreparedHotseatStart>,
        clip: ReplayClip,
        prepare: impl FnOnce(PreparedHotseatStart) -> Result<NormalHotseatRuntime, String>
        + Send
        + 'static,
    ) -> Result<Self, String> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU64::new(0));
        let (sender, receiver) = mpsc::sync_channel(1);
        let cancel = Arc::clone(&cancelled);
        let done = Arc::clone(&finished);
        let current = Arc::clone(&progress);
        std::thread::Builder::new()
            .name("w2-replay-prepare".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let _finished = Finished(done);
                let result = (|| {
                    if cancel.load(Ordering::Acquire) {
                        return Err("Replay preparation cancelled.".into());
                    }
                    let mut playback = clip.prepare(&origin, prepare)?;
                    if cancel.load(Ordering::Acquire) {
                        return Err("Replay preparation cancelled.".into());
                    }
                    loop {
                        if cancel.load(Ordering::Acquire) {
                            return Err("Replay preparation cancelled.".into());
                        }
                        playback.pump(1, clip.range.start)?;
                        current.store(playback.tick(), Ordering::Release);
                        if let Some(divergence) =
                            playback.report().and_then(|r| r.divergence.as_ref())
                        {
                            return Err(format!(
                                "Action replay differs at tick {} ({:?}).",
                                divergence.tick, divergence.field
                            ));
                        }
                        if playback.tick() >= clip.range.start || playback.report().is_some() {
                            // Process commands and checkpoint AT the selected boundary,
                            // without advancing beyond it, just as the old bounded pump.
                            playback.pump(1, clip.range.start)?;
                            if let Some(divergence) =
                                playback.report().and_then(|r| r.divergence.as_ref())
                            {
                                return Err(format!(
                                    "Action replay differs at tick {} ({:?}).",
                                    divergence.tick, divergence.field
                                ));
                            }
                            return Ok(playback);
                        }
                    }
                })();
                if !cancel.load(Ordering::Acquire) {
                    let _ = sender.send(result);
                }
                drop(sender);
            })
            .map_err(|e| format!("Could not prepare replay in the background: {e}"))?;
        Ok(Self {
            receiver,
            cancelled,
            finished,
            progress,
        })
    }
    pub(super) fn poll(&self) -> Option<Result<Playback, String>> {
        match self.receiver.try_recv() {
            Ok(value) => Some(value),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err("Replay preparation stopped unexpectedly.".into()))
            }
        }
    }
    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub(super) fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
    pub(super) fn progress(&self) -> u64 {
        self.progress.load(Ordering::Acquire)
    }
}
impl Drop for ReplayPreparation {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Pending has no runtime to paint. Only the explicitly ready branch may use
/// its playback; retaining the small slot also keeps existing owner fixtures
/// readable while they exercise the deterministic inline test executor.
pub(super) struct PlaybackSlot(pub(super) Option<Playback>);
impl PlaybackSlot {
    pub(super) fn ready(&self) -> bool {
        self.0.is_some()
    }
}
impl std::ops::Deref for PlaybackSlot {
    type Target = Playback;
    fn deref(&self) -> &Playback {
        self.0.as_ref().expect("ready replay playback")
    }
}
impl std::ops::DerefMut for PlaybackSlot {
    fn deref_mut(&mut self) -> &mut Playback {
        self.0.as_mut().expect("ready replay playback")
    }
}
