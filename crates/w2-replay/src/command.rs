use crate::codec::{HEADER_BYTES, Reader, header, read_header};
use crate::snapshot::validate_snapshots;
use crate::{Header, Limits, ReplayError, Snapshot, limit};
use alloc::vec::Vec;
mod action_packet;

/// These are explicitly assigned Rust wire codes, never original opcodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Control {
    WalkLeft = 0,
    WalkRight = 1,
    Jump = 2,
    Backflip = 3,
    AimUp = 4,
    AimDown = 5,
    PreviousWeapon = 6,
    NextWeapon = 7,
    Fuse = 8,
    Fire = 9,
    Skip = 10,
    Pause = 11,
    LowBounce = 12,
    HighBounce = 13,
}
impl Control {
    pub const ALL: [Self; 14] = [
        Self::WalkLeft,
        Self::WalkRight,
        Self::Jump,
        Self::Backflip,
        Self::AimUp,
        Self::AimDown,
        Self::PreviousWeapon,
        Self::NextWeapon,
        Self::Fuse,
        Self::Fire,
        Self::Skip,
        Self::Pause,
        Self::LowBounce,
        Self::HighBounce,
    ];
    /// Controls that stay down until released, rather than acting once.
    pub fn held(self) -> bool {
        matches!(
            self,
            Self::WalkLeft | Self::WalkRight | Self::AimUp | Self::AimDown | Self::Fire
        )
    }
}
impl TryFrom<u8> for Control {
    type Error = ReplayError;
    fn try_from(tag: u8) -> Result<Self, ReplayError> {
        Self::ALL
            .get(usize::from(tag))
            .copied()
            .ok_or(ReplayError::InvalidTag(tag))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Press(Control),
    Release(Control),
    Cancel,
    SelectWeapon(u32),
    SetTarget {
        owner: [u32; 2],
        position: [i32; 2],
    },
    SetStrikeDirection(i32),
    SetGirderVariant(i32),
    AimUp,
    AimDown,
    CycleFuse,
    SetBounce(bool),
    BeginCharge,
    ReleaseFire,
    SetPaused(bool),
    Skip,
    Surrender,
    ForceDraw,
    RequestSuddenDeath,
    CycleWorm,
    ///Classic gameplay gesture; codes0..20 are choices/Return/Girder,21/22 are
    ///the contextual Space press/release. Presentation shortcuts
    ///cannot be injected into the authoritative stream with this tag.
    Classic(u8),
    ///One normal environment base dispatch, distinct from a physics tick.
    EnvironmentBase(Option<[i32; 2]>),
    ///A typed cheat word's `0x3f5` code (1..=7); typing itself stays local.
    ActivateCheat(u8),
    ///Modern pointer aim held up (1), down (-1) or released (0). It aims like
    ///the aim keys but leaves the next-worm choice open.
    PointerAim(i8),
}
impl Action {
    fn argument_len(self) -> usize {
        match self {
            Self::Press(_)
            | Self::Release(_)
            | Self::SetPaused(_)
            | Self::SetBounce(_)
            | Self::Classic(_)
            | Self::ActivateCheat(_)
            | Self::PointerAim(_) => 1,
            Self::SelectWeapon(_) | Self::SetStrikeDirection(_) | Self::SetGirderVariant(_) => 4,
            Self::SetTarget { .. } => 16,
            Self::EnvironmentBase(emission) => {
                if emission.is_some() {
                    9
                } else {
                    1
                }
            }
            _ => 0,
        }
    }
    fn write(self, out: &mut Vec<u8>) {
        match self {
            Self::Press(control) => out.extend([1, control as u8]),
            Self::Release(control) => out.extend([2, control as u8]),
            Self::Cancel => out.push(3),
            Self::SelectWeapon(weapon) => {
                out.push(4);
                out.extend(weapon.to_le_bytes());
            }
            Self::SetStrikeDirection(direction) => {
                out.push(13);
                out.extend(direction.to_le_bytes());
            }
            Self::SetGirderVariant(variant) => {
                out.push(14);
                out.extend(variant.to_le_bytes());
            }
            Self::SetTarget { owner, position } => {
                out.push(12);
                for word in owner {
                    out.extend(word.to_le_bytes());
                }
                for word in position {
                    out.extend(word.to_le_bytes());
                }
            }
            Self::AimUp => out.push(5),
            Self::AimDown => out.push(6),
            Self::CycleFuse => out.push(7),
            Self::SetBounce(high) => out.extend([15, u8::from(high)]),
            Self::BeginCharge => out.push(8),
            Self::ReleaseFire => out.push(9),
            Self::SetPaused(paused) => out.extend([10, u8::from(paused)]),
            Self::Skip => out.push(11),
            Self::Surrender => out.push(16),
            Self::ForceDraw => out.push(18),
            Self::RequestSuddenDeath => out.push(19),
            Self::CycleWorm => out.push(20),
            Self::Classic(code) => out.extend([21, code]),
            Self::ActivateCheat(code) => out.extend([22, code]),
            Self::PointerAim(direction) => out.extend([23, direction as u8]),
            Self::EnvironmentBase(emission) => {
                out.extend([17, u8::from(emission.is_some())]);
                if let Some(words) = emission {
                    for word in words {
                        out.extend(word.to_le_bytes());
                    }
                }
            }
        }
    }
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReplayError> {
        match reader.u8()? {
            21 => match reader.u8()? {
                code @ 0..=22 => Ok(Self::Classic(code)),
                code => Err(ReplayError::InvalidTag(code)),
            },
            1 => Ok(Self::Press(Control::try_from(reader.u8()?)?)),
            2 => Ok(Self::Release(Control::try_from(reader.u8()?)?)),
            3 => Ok(Self::Cancel),
            4 => Ok(Self::SelectWeapon(reader.u32()?)),
            13 => Ok(Self::SetStrikeDirection(reader.u32()? as i32)),
            14 => Ok(Self::SetGirderVariant(reader.u32()? as i32)),
            12 => Ok(Self::SetTarget {
                owner: [reader.u32()?, reader.u32()?],
                position: [reader.u32()? as i32, reader.u32()? as i32],
            }),
            5 => Ok(Self::AimUp),
            6 => Ok(Self::AimDown),
            7 => Ok(Self::CycleFuse),
            15 => Ok(Self::SetBounce(reader.boolean()?)),
            8 => Ok(Self::BeginCharge),
            9 => Ok(Self::ReleaseFire),
            10 => Ok(Self::SetPaused(reader.boolean()?)),
            11 => Ok(Self::Skip),
            16 => Ok(Self::Surrender),
            18 => Ok(Self::ForceDraw),
            19 => Ok(Self::RequestSuddenDeath),
            20 => Ok(Self::CycleWorm),
            22 => match reader.u8()? {
                code @ 1..=7 => Ok(Self::ActivateCheat(code)),
                code => Err(ReplayError::InvalidTag(code)),
            },
            23 => match reader.u8()? as i8 {
                direction @ -1..=1 => Ok(Self::PointerAim(direction)),
                direction => Err(ReplayError::InvalidTag(direction as u8)),
            },
            17 => Ok(Self::EnvironmentBase(if reader.boolean()? {
                Some([reader.u32()? as i32, reader.u32()? as i32])
            } else {
                None
            })),
            value => Err(ReplayError::InvalidTag(value)),
        }
    }
}

#[cfg(test)]
mod bounce_tests;
#[cfg(test)]
mod cheat_tests;
#[cfg(test)]
mod environment_tests;
#[cfg(test)]
mod match_menu_tests;
#[cfg(test)]
mod pointer_aim_tests;
#[cfg(test)]
mod surrender_tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcceptedCommand {
    pub tick: u64,
    pub receipt: u64,
    pub input_ordinal: Option<u64>,
    pub epoch: u64,
    pub action: Action,
}
impl AcceptedCommand {
    fn payload_len(self) -> usize {
        26 + if self.input_ordinal.is_some() { 8 } else { 0 } + self.action.argument_len()
    }
}
fn validate_command(
    previous: Option<&AcceptedCommand>,
    actual: AcceptedCommand,
) -> Result<(), ReplayError> {
    if let Some(previous) = previous {
        if actual.receipt <= previous.receipt {
            return Err(ReplayError::ReceiptOrder {
                previous: previous.receipt,
                actual: actual.receipt,
            });
        }
        if actual.tick < previous.tick {
            return Err(ReplayError::TickOrder {
                previous: previous.tick,
                actual: actual.tick,
            });
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayLog {
    header: Header,
    commands: Vec<AcceptedCommand>,
    snapshots: Vec<Snapshot>,
}
impl ReplayLog {
    pub fn new(
        header: Header,
        commands: Vec<AcceptedCommand>,
        snapshots: Vec<Snapshot>,
        limits: Limits,
    ) -> Result<Self, ReplayError> {
        let value = Self {
            header,
            commands,
            snapshots,
        };
        value.validate(limits)?;
        Ok(value)
    }
    pub fn header(&self) -> Header {
        self.header
    }
    pub fn commands(&self) -> &[AcceptedCommand] {
        &self.commands
    }
    pub fn snapshots(&self) -> &[Snapshot] {
        &self.snapshots
    }
    fn encoded_len(&self) -> Result<usize, ReplayError> {
        let mut size = HEADER_BYTES;
        for command in &self.commands {
            size = size
                .checked_add(4 + command.payload_len())
                .ok_or(ReplayError::Overflow)?;
        }
        for snapshot in &self.snapshots {
            size = size
                .checked_add(12)
                .and_then(|n| n.checked_add(snapshot.payload.len()))
                .ok_or(ReplayError::Overflow)?;
        }
        Ok(size)
    }
    fn allocation_len(
        &self,
        commands: usize,
        snapshots: usize,
        payload_capacity: usize,
    ) -> Result<usize, ReplayError> {
        let base = allocation_base(commands, snapshots, payload_capacity)?;
        self.snapshots.iter().try_fold(base, |n, snapshot| {
            n.checked_add(snapshot.payload.capacity())
                .ok_or(ReplayError::Overflow)
        })
    }
    pub fn validate(&self, limits: Limits) -> Result<(), ReplayError> {
        limits.validate()?;
        limit(self.commands.len(), limits.commands)?;
        validate_snapshots(&self.snapshots, limits)?;
        let mut previous = None;
        for command in &self.commands {
            validate_command(previous, *command)?;
            previous = Some(command);
        }
        limit(self.encoded_len()?, limits.log_bytes)?;
        limit(
            self.allocation_len(self.commands.capacity(), self.snapshots.capacity(), 0)?,
            limits.log_bytes,
        )
    }
    pub fn encode(&self, limits: Limits) -> Result<Vec<u8>, ReplayError> {
        self.validate(limits)?;
        let mut out = Vec::new();
        out.try_reserve_exact(self.encoded_len()?)
            .map_err(|_| ReplayError::Allocation)?;
        header(
            &mut out,
            self.header,
            self.commands.len(),
            self.snapshots.len(),
        )?;
        for command in &self.commands {
            out.extend((command.payload_len() as u32).to_le_bytes());
            out.extend(command.tick.to_le_bytes());
            out.extend(command.receipt.to_le_bytes());
            out.extend(command.epoch.to_le_bytes());
            out.push(u8::from(command.input_ordinal.is_some()));
            if let Some(ordinal) = command.input_ordinal {
                out.extend(ordinal.to_le_bytes());
            }
            command.action.write(&mut out);
        }
        for snapshot in &self.snapshots {
            out.extend(snapshot.tick.to_le_bytes());
            out.extend(
                u32::try_from(snapshot.payload.len())
                    .map_err(|_| ReplayError::Overflow)?
                    .to_le_bytes(),
            );
            out.extend(&snapshot.payload);
        }
        Ok(out)
    }
    pub fn decode(bytes: &[u8], expected: Header, limits: Limits) -> Result<Self, ReplayError> {
        limits.validate()?;
        limit(bytes.len(), limits.log_bytes)?;
        let mut reader = Reader::new(bytes);
        let (header, command_count, snapshot_count) = read_header(&mut reader, expected)?;
        limit(command_count, limits.commands)?;
        limit(snapshot_count, limits.snapshots)?;
        let minimum = command_count
            .checked_mul(30)
            .and_then(|n| {
                snapshot_count
                    .checked_mul(12)
                    .and_then(|m| n.checked_add(m))
            })
            .ok_or(ReplayError::Overflow)?;
        if minimum > reader.remaining() {
            return Err(ReplayError::CountLength);
        }
        let mut writer = LogWriter::new(header, limits)?;
        // Validate complete framing/order/budget before retaining any payload.
        let mut scan = Reader::new(&bytes[reader.position..]);
        let mut previous = None;
        for _ in 0..command_count {
            let command = read_command(&mut scan)?;
            validate_command(previous.as_ref(), command)?;
            previous = Some(command);
        }
        let mut previous_tick = None;
        let mut payload_bytes = 0usize;
        for _ in 0..snapshot_count {
            let tick = scan.u64()?;
            let length = scan.u32()? as usize;
            limit(length, limits.snapshot_bytes)?;
            if let Some(previous) = previous_tick
                && tick <= previous
            {
                return Err(ReplayError::TickOrder {
                    previous,
                    actual: tick,
                });
            }
            previous_tick = Some(tick);
            payload_bytes = payload_bytes
                .checked_add(length)
                .ok_or(ReplayError::Overflow)?;
            scan.take(length)?;
        }
        scan.end()?;
        limit(
            writer
                .log
                .allocation_len(command_count, snapshot_count, payload_bytes)?,
            limits.log_bytes,
        )?;
        writer
            .log
            .commands
            .try_reserve_exact(command_count)
            .map_err(|_| ReplayError::Allocation)?;
        writer
            .log
            .snapshots
            .try_reserve_exact(snapshot_count)
            .map_err(|_| ReplayError::Allocation)?;
        for _ in 0..command_count {
            writer.log.commands.push(read_command(&mut reader)?);
        }
        for _ in 0..snapshot_count {
            let tick = reader.u64()?;
            let length = reader.u32()? as usize;
            let source = reader.take(length)?;
            let mut payload = Vec::new();
            payload
                .try_reserve_exact(length)
                .map_err(|_| ReplayError::Allocation)?;
            payload.extend(source);
            writer.log.snapshots.push(Snapshot { tick, payload });
        }
        reader.end()?;
        writer.log.validate(limits)?;
        Ok(writer.log)
    }
}
fn read_command(reader: &mut Reader<'_>) -> Result<AcceptedCommand, ReplayError> {
    let length = reader.u32()? as usize;
    if !(26..=50).contains(&length) {
        return Err(ReplayError::CountLength);
    }
    let mut command = Reader::new(reader.take(length)?);
    let tick = command.u64()?;
    let receipt = command.u64()?;
    let epoch = command.u64()?;
    let input_ordinal = if command.boolean()? {
        Some(command.u64()?)
    } else {
        None
    };
    let action = Action::read(&mut command)?;
    command.end()?;
    Ok(AcceptedCommand {
        tick,
        receipt,
        epoch,
        input_ordinal,
        action,
    })
}

fn allocation_base(
    commands: usize,
    snapshots: usize,
    payload_capacity: usize,
) -> Result<usize, ReplayError> {
    commands
        .checked_mul(core::mem::size_of::<AcceptedCommand>())
        .and_then(|n| {
            snapshots
                .checked_mul(core::mem::size_of::<Snapshot>())
                .and_then(|m| n.checked_add(m))
        })
        .and_then(|n| n.checked_add(HEADER_BYTES))
        .and_then(|n| n.checked_add(payload_capacity))
        .ok_or(ReplayError::Overflow)
}

#[derive(Debug)]
pub struct LogWriter {
    log: ReplayLog,
    limits: Limits,
    // Append-only totals avoid rescanning the retained log on every request.
    encoded_bytes: usize,
    snapshot_payload_capacity: usize,
}
impl Clone for LogWriter {
    fn clone(&self) -> Self {
        let log = self.log.clone();
        // Vec cloning can reduce spare capacity, including snapshot payloads.
        let snapshot_payload_capacity = log
            .snapshots
            .iter()
            .map(|snapshot| snapshot.payload.capacity())
            .sum();
        Self {
            log,
            limits: self.limits,
            encoded_bytes: self.encoded_bytes,
            snapshot_payload_capacity,
        }
    }
}
impl LogWriter {
    pub fn new(header: Header, limits: Limits) -> Result<Self, ReplayError> {
        limits.validate()?;
        limit(HEADER_BYTES, limits.log_bytes)?;
        Ok(Self {
            log: ReplayLog {
                header,
                commands: Vec::new(),
                snapshots: Vec::new(),
            },
            limits,
            encoded_bytes: HEADER_BYTES,
            snapshot_payload_capacity: 0,
        })
    }
    fn allocation_len(
        &self,
        commands: usize,
        snapshots: usize,
        payload_capacity: usize,
    ) -> Result<usize, ReplayError> {
        allocation_base(commands, snapshots, payload_capacity)?
            .checked_add(self.snapshot_payload_capacity)
            .ok_or(ReplayError::Overflow)
    }
    pub fn push_command(&mut self, command: AcceptedCommand) -> Result<(), ReplayError> {
        validate_command(self.log.commands.last(), command)?;
        let count = self
            .log
            .commands
            .len()
            .checked_add(1)
            .ok_or(ReplayError::Overflow)?;
        limit(count, self.limits.commands)?;
        let encoded_bytes = self
            .encoded_bytes
            .checked_add(4 + command.payload_len())
            .ok_or(ReplayError::Overflow)?;
        limit(encoded_bytes, self.limits.log_bytes)?;
        limit(
            self.allocation_len(
                self.log.commands.capacity().max(count),
                self.log.snapshots.capacity(),
                0,
            )?,
            self.limits.log_bytes,
        )?;
        self.log
            .commands
            .try_reserve_exact(1)
            .map_err(|_| ReplayError::Allocation)?;
        self.log.commands.push(command);
        self.encoded_bytes = encoded_bytes;
        Ok(())
    }
    pub fn push_snapshot(&mut self, snapshot: Snapshot) -> Result<(), ReplayError> {
        limit(snapshot.payload.len(), self.limits.snapshot_bytes)?;
        if let Some(last) = self.log.snapshots.last()
            && snapshot.tick <= last.tick
        {
            return Err(ReplayError::TickOrder {
                previous: last.tick,
                actual: snapshot.tick,
            });
        }
        let count = self
            .log
            .snapshots
            .len()
            .checked_add(1)
            .ok_or(ReplayError::Overflow)?;
        limit(count, self.limits.snapshots)?;
        let encoded_bytes = self
            .encoded_bytes
            .checked_add(12)
            .and_then(|n| n.checked_add(snapshot.payload.len()))
            .ok_or(ReplayError::Overflow)?;
        limit(encoded_bytes, self.limits.log_bytes)?;
        limit(
            self.allocation_len(
                self.log.commands.capacity(),
                self.log.snapshots.capacity().max(count),
                snapshot.payload.capacity(),
            )?,
            self.limits.log_bytes,
        )?;
        self.log
            .snapshots
            .try_reserve_exact(1)
            .map_err(|_| ReplayError::Allocation)?;
        self.snapshot_payload_capacity += snapshot.payload.capacity();
        self.log.snapshots.push(snapshot);
        self.encoded_bytes = encoded_bytes;
        Ok(())
    }
    /// Drop snapshots that no later reader can start from: keep the last one
    /// at or before `tick` and every later one. Commands are always kept, so
    /// the log still replays from its header; only its checks get sparser.
    pub fn retain_snapshots_from(&mut self, tick: u64) {
        let keep_from = self
            .log
            .snapshots
            .partition_point(|snapshot| snapshot.tick <= tick)
            .saturating_sub(1);
        for removed in self.log.snapshots.drain(..keep_from) {
            self.encoded_bytes -= 12 + removed.payload.len();
            self.snapshot_payload_capacity -= removed.payload.capacity();
        }
    }
    pub fn log(&self) -> &ReplayLog {
        &self.log
    }
    pub fn finish(self) -> ReplayLog {
        self.log
    }
}

#[cfg(test)]
mod classic_tests;
#[cfg(test)]
mod writer_tests;
