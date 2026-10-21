//! Base-event pacing for the admitted ordinary human scene.
//!
//! Cached `442ef0` combines elapsed time and its retained remainder, caps that
//! combined delta at 250 ms, then dispatches one base event per 20 ms. This
//! private presentation remainder never advances the match or reads a clock.

use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SceneClock {
    remainder: Duration,
}

impl SceneClock {
    /// `elapsed` comes from the normal runtime's existing monotonic sample.
    /// Render calls do not sample or call this method. The normal caller
    /// interleaves these visits with ordinary work rather than drawing them.
    pub(in crate::hotseat_match) fn elapsed(&mut self, elapsed: Duration) -> u32 {
        let combined = self
            .remainder
            .saturating_add(elapsed)
            .min(Duration::from_millis(250));
        let visits = (combined.as_nanos() / 20_000_000) as u32;
        self.remainder = combined - Duration::from_millis(u64::from(visits) * 20);
        visits
    }
}
