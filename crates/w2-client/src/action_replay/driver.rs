//! Incremental form of the existing normal-runtime headless replay driver.
use crate::StringErr;
use crate::hotseat_match::PreparedHotseatStart;
use crate::hotseat_match::{NormalHotseatRuntime, ReplayDivergence, ReplayReport};
use w2_replay::{Limits, ReplayLog, Snapshot};

pub(crate) struct Playback {
    pub(crate) runtime: NormalHotseatRuntime,
    log: ReplayLog,
    command: usize,
    snapshot: usize,
    checked_snapshots: usize,
    final_tick: u64,
    report: Option<ReplayReport>,
}
impl Playback {
    #[cfg(test)]
    pub(crate) fn from_runtime_bytes(
        runtime: NormalHotseatRuntime,
        bytes: &[u8],
    ) -> Result<Self, String> {
        let log = ReplayLog::decode(bytes, runtime.core().replay_header()?, Limits::default())
            .string_err()?;
        Self::with_runtime(runtime, log)
    }
    pub(crate) fn from_runtime_log(
        runtime: NormalHotseatRuntime,
        log: ReplayLog,
    ) -> Result<Self, String> {
        Self::with_runtime(runtime, log)
    }
    pub(crate) fn new(start: PreparedHotseatStart, log: ReplayLog) -> Result<Self, String> {
        Self::with_runtime(NormalHotseatRuntime::new(start)?, log)
    }
    fn with_runtime(mut runtime: NormalHotseatRuntime, log: ReplayLog) -> Result<Self, String> {
        log.validate(Limits::default()).string_err()?;
        let final_tick = log
            .snapshots()
            .last()
            .ok_or("Replay has no final snapshot.")?
            .tick;
        if final_tick > super::MAX_PREPARATION_TICKS
            || log
                .commands()
                .last()
                .is_some_and(|command| command.tick > final_tick)
        {
            return Err("Replay execution range is invalid or exceeds one million ticks.".into());
        }
        runtime.disable_replay_recording();
        if runtime.core().replay_header()? != log.header() {
            return Err("Replay preparation identity is incompatible.".into());
        }
        Ok(Self {
            runtime,
            log,
            command: 0,
            snapshot: 0,
            checked_snapshots: 0,
            final_tick,
            report: None,
        })
    }
    /// Only an internally captured, immutable live anchor may enter here.
    /// Resume by accepted prefix so later admissions on this SAME tick are
    /// still replayed. Encoded/imported logs always use the origin path.
    pub(crate) fn from_trusted_anchor(
        runtime: NormalHotseatRuntime,
        log: ReplayLog,
    ) -> Result<Self, String> {
        let accepted = runtime.accepted_commands().len();
        let tick = runtime.core().movement().next_tick().0;
        let mut playback = Self::with_runtime(runtime, log)?;
        if accepted > playback.log.commands().len()
            || playback.log.commands()[..accepted]
                .iter()
                .zip(playback.runtime.accepted_commands())
                .any(|(wire, accepted)| {
                    wire.receipt != accepted.receipt || wire.tick != accepted.tick.0
                })
        {
            return Err("Replay anchor has no matching accepted prefix.".into());
        }
        playback.command = accepted;
        playback.snapshot = playback
            .log
            .snapshots()
            .partition_point(|snapshot| snapshot.tick < tick);
        Ok(playback)
    }
    pub(crate) fn tick(&self) -> u64 {
        self.runtime.core().movement().next_tick().0
    }
    pub(crate) fn report(&self) -> Option<&ReplayReport> {
        self.report.as_ref()
    }
    /// A presentation callback may stop only BETWEEN complete authoritative
    /// ticks. Its wall budget never enters the runtime or changes command order.
    pub(crate) fn pump_timed(
        &mut self,
        budget: u32,
        until: u64,
        wall_budget: std::time::Duration,
    ) -> Result<u32, String> {
        if budget == 0 || budget > super::MAX_TICKS_PER_PUMP {
            return Err("The replay pump budget is outside its bounded range.".into());
        }
        let started = std::time::Instant::now();
        let initial = self.tick();
        for n in 0..budget {
            if n != 0 && started.elapsed() >= wall_budget {
                break;
            }
            self.pump(1, until)?;
            if self.report.is_some() {
                break;
            }
            if self.tick() >= until {
                self.pump(1, until)?;
                break;
            }
        }
        Ok((self.tick() - initial) as u32)
    }

    /// Admit current-tick commands, verify a checkpoint, then advance the sole
    /// normal processor. Every pump has a caller-supplied finite tick budget.
    pub(crate) fn pump(&mut self, budget: u32, until: u64) -> Result<(), String> {
        if budget == 0 || budget > super::MAX_TICKS_PER_PUMP {
            return Err("The replay pump budget is outside its bounded range.".into());
        }
        let until = until.min(self.final_tick);
        for _ in 0..budget {
            if self.report.is_some() {
                break;
            }
            let tick = self.tick();
            while self
                .log
                .commands()
                .get(self.command)
                .is_some_and(|command| command.tick == tick)
            {
                self.runtime
                    .replay_admission(self.log.commands()[self.command])?;
                self.command += 1;
            }
            if let Some(expected) = self
                .log
                .snapshots()
                .get(self.snapshot)
                .filter(|snapshot| snapshot.tick == tick)
            {
                let projection = self.runtime.canonical_projection()?;
                let actual = Snapshot {
                    tick,
                    payload: projection.payload.clone(),
                };
                self.snapshot += 1;
                self.checked_snapshots += 1;
                let digest =
                    w2_replay::snapshot_digest(self.log.header(), &actual, Limits::default())
                        .string_err()?;
                let difference = w2_replay::first_difference(
                    core::slice::from_ref(expected),
                    core::slice::from_ref(&actual),
                    Limits::default(),
                )
                .string_err()?;
                if difference.is_some() || tick == self.final_tick {
                    self.report = Some(ReplayReport {
                        ticks: tick,
                        checked_snapshots: self.checked_snapshots,
                        final_digest: digest,
                        divergence: difference.map(|difference| ReplayDivergence {
                            tick,
                            field: difference
                                .byte_offset
                                .and_then(|offset| projection.field_at(offset)),
                            byte_offset: difference.byte_offset.unwrap_or(0),
                            expected: difference.expected,
                            actual: difference.actual,
                        }),
                    });
                    break;
                }
            }
            if tick >= until {
                break;
            }
            if self.runtime.advance_action_replay_ticks(1)? != 1 {
                return Err("Replay cannot advance a paused or completed match.".into());
            }
        }
        Ok(())
    }
}
