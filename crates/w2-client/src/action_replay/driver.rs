//! Incremental form of the existing normal-runtime headless replay driver.
use crate::StringErr;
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
    pub(crate) fn decode_log(
        bytes: &[u8],
        expected_header: w2_replay::Header,
    ) -> Result<ReplayLog, String> {
        let log = ReplayLog::decode(bytes, expected_header, Limits::default())
            .map_err(|error| describe_decode_error(error, bytes, expected_header))?;
        Self::validate_range(&log)?;
        Ok(log)
    }
    pub(crate) fn from_runtime_bytes(
        runtime: NormalHotseatRuntime,
        bytes: &[u8],
    ) -> Result<Self, String> {
        let log = Self::decode_log(bytes, runtime.core().replay_header()?)?;
        Self::with_runtime(runtime, log)
    }
    pub(crate) fn from_runtime_log(
        runtime: NormalHotseatRuntime,
        log: ReplayLog,
    ) -> Result<Self, String> {
        Self::with_runtime(runtime, log)
    }
    fn validate_range(log: &ReplayLog) -> Result<u64, String> {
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
        Ok(final_tick)
    }
    fn with_runtime(mut runtime: NormalHotseatRuntime, log: ReplayLog) -> Result<Self, String> {
        log.validate(Limits::default()).string_err()?;
        let final_tick = Self::validate_range(&log)?;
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

fn describe_decode_error(
    error: w2_replay::ReplayError,
    bytes: &[u8],
    expected: w2_replay::Header,
) -> String {
    use w2_replay::ReplayError;
    match error {
        ReplayError::Magic => "Invalid replay file: missing W2REPLAY header.".into(),
        ReplayError::Version(found) => format!(
            "Incompatible replay format version {found} (expected {}).",
            w2_replay::FORMAT_VERSION
        ),
        ReplayError::TickRate(found) => format!(
            "Incompatible replay tick rate {found} Hz (expected {} Hz).",
            w2_replay::TICK_RATE
        ),
        ReplayError::IncompatibleHeader => describe_header_mismatch(bytes, expected),
        ReplayError::Truncated { .. } => "Malformed replay file: data is truncated.".into(),
        ReplayError::TrailingData => "Malformed replay file: unexpected trailing bytes.".into(),
        ReplayError::Limit { actual, maximum } => {
            format!("Replay exceeds supported limit ({actual} > {maximum}).")
        }
        other => format!("Malformed replay file: {other}."),
    }
}

fn describe_header_mismatch(bytes: &[u8], expected: w2_replay::Header) -> String {
    // W2REPLAY header layout: magic[8], version[2], tick_rate[2],
    // profile[8], seed[4], configuration[32], resources[32], snapshot_version[4].
    if bytes.len() < 92 {
        return "Incompatible replay: belongs to a different match, version, or game assets."
            .into();
    }
    let profile = u64::from_le_bytes(bytes[12..20].try_into().expect("8-byte profile"));
    let seed = u32::from_le_bytes(bytes[20..24].try_into().expect("4-byte seed"));
    let configuration = &bytes[24..56];
    let resources = &bytes[56..88];
    let snapshot_version =
        u32::from_le_bytes(bytes[88..92].try_into().expect("4-byte snapshot_version"));

    let mut reasons = Vec::new();
    if snapshot_version != expected.snapshot_version {
        reasons.push(format!(
            "snapshot version (file v{snapshot_version}, current v{})",
            expected.snapshot_version
        ));
    }
    if profile != expected.profile {
        reasons.push("engine profile".to_owned());
    }
    if seed != expected.seed {
        reasons.push(format!("seed (file {seed}, current {})", expected.seed));
    }
    if configuration != expected.configuration {
        reasons.push("match configuration".to_owned());
    }
    if resources != expected.resources {
        reasons.push("game assets/resources".to_owned());
    }
    if reasons.is_empty() {
        "Incompatible replay: belongs to a different match, version, or game assets.".into()
    } else {
        format!("Incompatible replay: mismatch in {}.", reasons.join(", "))
    }
}
