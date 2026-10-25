//! Admission recording and headless execution of the normal runtime itself.
//! No alternative command processor or simulation is maintained here.
use super::{AcceptedMatchAction, AcceptedMatchCommand, NormalHotseatRuntime};
use crate::StringErr;
use crate::desktop::hotseat::HotseatAction;
use crate::desktop::{GameInput, InputCommand};
use crate::hotseat_match::engine::replay::Builder;
use crate::hotseat_match::{CanonicalProjection, PreparedHotseatStart};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_replay::{AcceptedCommand, Action, Limits, LogWriter, ReplayLog, Snapshot};

pub(super) struct Recording {
    writer: LogWriter,
    cache: crate::hotseat_match::engine::replay::ProjectionCache,
    interval: u64,
    error: Option<String>,
}
impl Recording {
    pub(super) fn new(core: &super::MatchCore, interval: u64) -> Result<Self, String> {
        if interval == 0 {
            return Err("Replay checkpoint interval must be positive.".to_owned());
        }
        let cache = crate::hotseat_match::engine::replay::ProjectionCache::new(core)?;
        let (header, _) = cache.inputs(core)?;
        Ok(Self {
            cache,
            // The recording and every replay consumer share the codec's finite
            // aggregate budget. A smaller producer budget permanently poisons
            // otherwise valid long-match captures before encoding is reached.
            writer: LogWriter::new(header, Limits::default()).string_err()?,
            interval,
            error: None,
        })
    }
    /// Clips start at or after the latest turn anchor, so earlier
    /// checkpoints are never read again; without this a long match grows
    /// its recording by about 10 KB a tick until it hits the codec limit.
    pub(super) fn forget_checkpoints_before(&mut self, tick: u64) {
        self.writer.retain_snapshots_from(tick);
    }
    fn result(&mut self, result: Result<(), w2_replay::ReplayError>) {
        if let Err(error) = result {
            self.error = Some(error.to_string());
        }
    }
}

fn wire(command: AcceptedMatchCommand) -> AcceptedCommand {
    AcceptedCommand {
        tick: command.tick.0,
        receipt: command.receipt,
        input_ordinal: command.input_ordinal,
        epoch: command.epoch,
        action: wire_action(command.action),
    }
}
/// The recorded and network wire form of one accepted match action.
pub(crate) fn wire_action(action: AcceptedMatchAction) -> Action {
    match action {
        AcceptedMatchAction::EnvironmentBase(emission) => Action::EnvironmentBase(emission),
        AcceptedMatchAction::Input(input) => match input {
            GameInput::Shortcut(shortcut) => Action::Classic(shortcut as u8),
            GameInput::ClassicFire(pressed) => Action::Classic(if pressed { 21 } else { 22 }),
            GameInput::Press(control) => Action::Press(control),
            GameInput::Release(control) => Action::Release(control),
            GameInput::Cancel => Action::Cancel,
            GameInput::PointerAim(direction) => Action::PointerAim(direction),
        },
        AcceptedMatchAction::Hud(action) => match action {
            HotseatAction::SelectWeapon(id) => Action::SelectWeapon(id.index() as u32),
            HotseatAction::SetTarget(target) => Action::SetTarget {
                owner: target.owner,
                position: [target.position.x, target.position.y],
            },
            HotseatAction::SetStrikeDirection(direction) => Action::SetStrikeDirection(direction),
            HotseatAction::SetGirderVariant(variant) => Action::SetGirderVariant(variant),
            HotseatAction::AimUp => Action::AimUp,
            HotseatAction::AimDown => Action::AimDown,
            HotseatAction::CycleFuse => Action::CycleFuse,
            HotseatAction::SetBounce(high) => Action::SetBounce(high),
            HotseatAction::BeginCharge => Action::BeginCharge,
            HotseatAction::ReleaseFire => Action::ReleaseFire,
            HotseatAction::SetPaused(paused) => Action::SetPaused(paused),
            HotseatAction::Skip => Action::Skip,
            HotseatAction::Surrender => Action::Surrender,
            HotseatAction::ForceDraw => Action::ForceDraw,
            HotseatAction::RequestSuddenDeath => Action::RequestSuddenDeath,
            HotseatAction::CycleWorm => Action::CycleWorm,
            HotseatAction::ActivateCheat(code) => Action::ActivateCheat(code),
        },
    }
}

impl NormalHotseatRuntime {
    /// Shared replays re-execute commands and keep only the final digest.
    /// Borrow the recording before copying commands so checkpoint payloads
    /// never become a temporary match-age-sized allocation.
    pub(crate) fn replay_command_log(&self) -> Result<ReplayLog, String> {
        let recording = self
            .recording
            .as_ref()
            .ok_or("Replay recording is disabled.")?;
        if let Some(error) = &recording.error {
            return Err(error.clone());
        }
        let log = recording.writer.log();
        ReplayLog::new(
            log.header(),
            log.commands().to_vec(),
            Vec::new(),
            Limits::default(),
        )
        .string_err()
    }

    /// Trusted action clips resume from their in-process anchor and verify only
    /// checkpoints at or after it. Retain exactly those snapshots plus every
    /// command and the current projection, instead of copying the whole log.
    /// An unanchored in-process clip still replays every command from the
    /// origin; it also keeps the last checkpoint at or before `since`, so the
    /// state entering the reviewed range is verified without copying the
    /// match-age-sized checkpoint history at action completion.
    pub(crate) fn capture_action_clip_log(
        &self,
        since: u64,
        anchored: bool,
    ) -> Result<ReplayLog, String> {
        let recording = self
            .recording
            .as_ref()
            .ok_or("Replay recording is disabled.")?;
        if let Some(error) = &recording.error {
            return Err(error.clone());
        }
        let projection = self.project_runtime(Some(&recording.cache))?;
        let retained = recording.writer.log();
        let first = if anchored {
            retained
                .snapshots()
                .partition_point(|snapshot| snapshot.tick < since)
        } else {
            retained
                .snapshots()
                .partition_point(|snapshot| snapshot.tick <= since)
                .saturating_sub(1)
        };
        let mut snapshots = Vec::new();
        snapshots
            .try_reserve_exact(retained.snapshots().len() - first + 1)
            .map_err(|_| "Action replay clip allocation failed.".to_owned())?;
        snapshots.extend_from_slice(&retained.snapshots()[first..]);
        snapshots.push(Snapshot {
            tick: self.core.movement().next_tick().0,
            payload: projection.payload,
        });
        ReplayLog::new(
            retained.header(),
            retained.commands().to_vec(),
            snapshots,
            Limits::default(),
        )
        .string_err()
    }
    /// The producer schema covers all retained logical runtime authority.
    /// Presentation availability, wall time, debt and audio are absent. History
    /// payloads are retained in the log; the projection keeps their total
    /// count, including commands past the retained history prefix.
    pub fn canonical_projection(&self) -> Result<CanonicalProjection, String> {
        self.project_runtime(None)
    }

    /// Exactly the diagnostic projection's bytes, without field names or
    /// repeated hashing of unchanged resources. Recording faults do not
    /// invalidate its derived identity cache or stop network integrity checks.
    pub(crate) fn canonical_payload(&self) -> Result<Vec<u8>, String> {
        let projection = if let Some(recording) = &self.recording {
            self.project_runtime(Some(&recording.cache))?
        } else {
            let cache = crate::hotseat_match::engine::replay::ProjectionCache::new(&self.core)?;
            self.project_runtime(Some(&cache))?
        };
        Ok(projection.payload)
    }
    fn project_runtime(
        &self,
        cache: Option<&crate::hotseat_match::engine::replay::ProjectionCache>,
    ) -> Result<CanonicalProjection, String> {
        let projection = match cache {
            Some(cache) => self.core.recording_projection(cache)?,
            None => self.core.canonical_projection()?,
        };
        let mut out = Builder::from_projection(projection, cache.is_none());
        out.wide("runtime.next_tick", self.core.movement().next_tick().0);
        out.wide("runtime.epoch", self.epoch);
        out.wide("runtime.next_receipt", self.next_receipt);
        out.flag(
            "runtime.input_ordinal.present",
            self.input_ordinal.is_some(),
        );
        out.wide("runtime.input_ordinal", self.input_ordinal.unwrap_or(0));
        out.flag("runtime.requested_pause", self.requested_pause);
        out.wide("runtime.accepted_history_len", self.accepted.total());
        for (n, held) in self.held.iter().enumerate() {
            out.flag_lazy(|| format!("runtime.held[{n}]"), *held);
        }
        out.wide("runtime.pointer_aim", self.pointer_aim as u64);
        out.wide("runtime.pending.count", self.pending.len() as u64);
        // Reuse the canonical command codec for the pending queue, rather than
        // inventing a second action encoding. Field names retain queue indices.
        for (n, command) in self.pending.iter().enumerate() {
            let command = wire(*command);
            let log = ReplayLog::new(
                match cache {
                    Some(cache) => cache.inputs(&self.core)?.0,
                    None => self.core.replay_header()?,
                },
                vec![command],
                vec![],
                Limits::default(),
            )
            .string_err()?;
            let bytes = log.encode(Limits::default()).string_err()?;
            out.bytes_lazy(|| format!("runtime.pending[{n}]"), &bytes[100..]);
        }
        if out.projection.payload.len() > Limits::default().snapshot_bytes {
            return Err("The runtime snapshot exceeds the replay limit.".to_owned());
        }
        if let Some(cache) = cache {
            cache.remember_payload(out.projection.payload.len());
        }
        Ok(out.projection)
    }
    pub(super) fn record_accepted(&mut self, command: AcceptedMatchCommand) {
        if let Some(recording) = &mut self.recording
            && recording.error.is_none()
        {
            let result = recording.writer.push_command(wire(command));
            recording.result(result);
        }
    }
    pub(super) fn prepare_replay_checkpoint(&self) -> Option<Result<Snapshot, String>> {
        let recording = self.recording.as_ref()?;
        let tick = self.core.movement().next_tick().0;
        if recording.error.is_some() || !tick.is_multiple_of(recording.interval) {
            return None;
        }
        Some(
            self.project_runtime(Some(&recording.cache))
                .map(|projection| Snapshot {
                    tick,
                    payload: projection.payload,
                }),
        )
    }
    pub(super) fn commit_replay_checkpoint(&mut self, snapshot: Option<Result<Snapshot, String>>) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        match snapshot {
            Some(Ok(snapshot)) => {
                let result = recording.writer.push_snapshot(snapshot);
                recording.result(result);
            }
            Some(Err(error)) => recording.error = Some(error),
            None => {}
        }
    }
    pub(crate) fn replay_admission(&mut self, command: AcceptedCommand) -> Result<(), String> {
        if command.tick != self.core.movement().next_tick().0
            || command.epoch != self.epoch
            || command.receipt != self.next_receipt
        {
            return Err("Replay admission has a stale tick, owner or receipt.".to_owned());
        }
        let input = match command.action {
            Action::Classic(21) => Some(GameInput::ClassicFire(true)),
            Action::Classic(22) => Some(GameInput::ClassicFire(false)),
            Action::Classic(code) => Some(GameInput::Shortcut(
                crate::desktop::Shortcut::from_code(code)
                    .filter(|shortcut| shortcut.gameplay())
                    .ok_or("Replay classic shortcut is invalid.")?,
            )),
            Action::Press(control) => Some(GameInput::Press(control)),
            Action::Release(control) => Some(GameInput::Release(control)),
            Action::Cancel => Some(GameInput::Cancel),
            Action::PointerAim(direction) => Some(GameInput::PointerAim(direction)),
            _ => None,
        };
        if let Some(input) = input {
            if let Some(ordinal) = command.input_ordinal {
                return self.submit_input(InputCommand {
                    tick: w2_sim::TickIndex(command.tick),
                    ordinal,
                    epoch: command.epoch,
                    input,
                });
            }
            if input != GameInput::Cancel {
                return Err("Replay input is missing its router ordinal.".to_owned());
            }
            // Actual focus-loss Cancel is accepted without a router ordinal.
            return self.accept(AcceptedMatchAction::Input(input), None);
        }
        if command.input_ordinal.is_some() {
            return Err("Replay HUD action has a router ordinal.".to_owned());
        }
        if let Action::EnvironmentBase(emission) = command.action {
            return self.accept(AcceptedMatchAction::EnvironmentBase(emission), None);
        }
        let action = match command.action {
            Action::SelectWeapon(id) => HotseatAction::SelectWeapon(
                GameWeaponId::new(id).map_err(|_| "Replay weapon selector is invalid.")?,
            ),
            Action::SetTarget { owner, position } => {
                return self.action_clicked_target_request(
                    crate::hotseat_match::MatchTargetRequest {
                        tick: w2_sim::TickIndex(command.tick),
                        epoch: command.epoch,
                        owner,
                        position: w2_sim::ground_step::GroundPosition::new(
                            position[0],
                            position[1],
                        ),
                    },
                );
            }
            Action::SetStrikeDirection(direction) => HotseatAction::SetStrikeDirection(direction),
            Action::SetGirderVariant(variant) => HotseatAction::SetGirderVariant(variant),
            Action::AimUp => HotseatAction::AimUp,
            Action::AimDown => HotseatAction::AimDown,
            Action::CycleFuse => HotseatAction::CycleFuse,
            Action::SetBounce(high) => HotseatAction::SetBounce(high),
            Action::BeginCharge => HotseatAction::BeginCharge,
            Action::ReleaseFire => HotseatAction::ReleaseFire,
            Action::SetPaused(paused) => HotseatAction::SetPaused(paused),
            Action::Skip => HotseatAction::Skip,
            Action::Surrender => HotseatAction::Surrender,
            Action::ForceDraw => HotseatAction::ForceDraw,
            Action::RequestSuddenDeath => HotseatAction::RequestSuddenDeath,
            Action::CycleWorm => HotseatAction::CycleWorm,
            Action::ActivateCheat(code) => HotseatAction::ActivateCheat(code),
            Action::Press(_)
            | Action::Release(_)
            | Action::Cancel
            | Action::Classic(_)
            | Action::PointerAim(_) => {
                unreachable!()
            }
            Action::EnvironmentBase(_) => {
                unreachable!("base dispatch returned before HUD admission")
            }
        };
        self.action(action)
    }
    pub(crate) fn disable_replay_recording(&mut self) {
        self.recording = None;
        self.audio_projection = None;
        self.environment_replay_driven = true;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayDivergence {
    pub tick: u64,
    pub field: Option<String>,
    pub byte_offset: usize,
    pub expected: Option<u8>,
    pub actual: Option<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayReport {
    pub ticks: u64,
    pub checked_snapshots: usize,
    pub final_digest: [u8; 32],
    pub divergence: Option<ReplayDivergence>,
}

/// Execute the *normal runtime* without creating a window/device or sampling a
/// host scheduler. Preparation is caller-owned and identity-checked. A bounded
/// driver only feeds accepted commands and invokes the sole advance_ticks path.
pub fn replay_headlessly(
    start: PreparedHotseatStart,
    log: &ReplayLog,
) -> Result<ReplayReport, String> {
    let mut playback = crate::action_replay::Playback::new(start, log.clone())?;
    loop {
        playback.pump(
            crate::action_replay::MAX_TICKS_PER_PUMP,
            crate::action_replay::MAX_PREPARATION_TICKS,
        )?;
        if let Some(report) = playback.report() {
            return Ok(report.clone());
        }
    }
}
