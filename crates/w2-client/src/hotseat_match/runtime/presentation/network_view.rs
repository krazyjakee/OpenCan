//! Explicit modern network display pacing, independent of lockstep work.
//!
//! This is a local camera/palette policy, not a reconstruction of the original
//! network controller. It reuses the ordinary bounded cosmetic clock/consumer
//! without admitting environment BASE events or advancing any match authority.
use super::outer_counter::OuterCounter;
use crate::hotseat_match::runtime::presentation::environment::SceneClock;
use std::time::Duration;

#[derive(Default)]
pub(super) struct NetworkViewClock {
    clock: SceneClock,
    counter: OuterCounter,
}

impl NetworkViewClock {
    pub(super) fn elapsed(&mut self, elapsed: Duration) {
        let visits = self.clock.elapsed(elapsed);
        self.counter.admit(visits);
        // SceneClock caps the sample plus remainder at 250 ms: at most
        // twelve visits. No loop follows sim backlog.
        for _ in 0..visits {
            self.counter.complete_ordinary(false);
        }
    }

    pub(super) fn word(&self) -> Result<u32, String> {
        self.counter.word()
    }

    pub(super) fn fade(&self) -> Result<i32, String> {
        self.counter.ordinary_fade()
    }
}

impl super::MatchPresentation {
    pub(in crate::hotseat_match::runtime) fn bind_network_view(&mut self) {
        self.network_view = Some(NetworkViewClock::default());
    }

    pub(in crate::hotseat_match::runtime) fn network_view_elapsed(
        &mut self,
        elapsed: Duration,
    ) -> Result<(), String> {
        self.network_view
            .as_mut()
            .ok_or("Modern network display clock is not bound.")?
            .elapsed(elapsed);
        Ok(())
    }
}
