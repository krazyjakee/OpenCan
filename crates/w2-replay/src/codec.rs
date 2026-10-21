use crate::{FORMAT_VERSION, Header, ReplayError, TICK_RATE};
use alloc::vec::Vec;
pub(crate) const MAGIC: &[u8; 8] = b"W2REPLAY";
pub(crate) const HEADER_BYTES: usize = 100;
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    pub position: usize,
}
impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }
    pub fn take(&mut self, count: usize) -> Result<&'a [u8], ReplayError> {
        let end = self
            .position
            .checked_add(count)
            .ok_or(ReplayError::Overflow)?;
        let value = self
            .bytes
            .get(self.position..end)
            .ok_or(ReplayError::Truncated {
                offset: self.position,
                requested: count,
            })?;
        self.position = end;
        Ok(value)
    }
    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.position
    }
    pub fn u8(&mut self) -> Result<u8, ReplayError> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16, ReplayError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Result<u32, ReplayError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Result<u64, ReplayError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn boolean(&mut self) -> Result<bool, ReplayError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(ReplayError::InvalidBoolean(value)),
        }
    }
    pub fn end(&self) -> Result<(), ReplayError> {
        if self.remaining() == 0 {
            Ok(())
        } else {
            Err(ReplayError::TrailingData)
        }
    }
}
pub(crate) fn header(
    out: &mut Vec<u8>,
    value: Header,
    commands: usize,
    snapshots: usize,
) -> Result<(), ReplayError> {
    out.extend(MAGIC);
    out.extend(FORMAT_VERSION.to_le_bytes());
    out.extend(TICK_RATE.to_le_bytes());
    out.extend(value.profile.to_le_bytes());
    out.extend(value.seed.to_le_bytes());
    out.extend(value.configuration);
    out.extend(value.resources);
    out.extend(value.snapshot_version.to_le_bytes());
    out.extend(
        u32::try_from(commands)
            .map_err(|_| ReplayError::Overflow)?
            .to_le_bytes(),
    );
    out.extend(
        u32::try_from(snapshots)
            .map_err(|_| ReplayError::Overflow)?
            .to_le_bytes(),
    );
    Ok(())
}
pub(crate) fn read_header(
    reader: &mut Reader<'_>,
    expected: Header,
) -> Result<(Header, usize, usize), ReplayError> {
    if reader.take(8)? != MAGIC {
        return Err(ReplayError::Magic);
    }
    let version = reader.u16()?;
    if version != FORMAT_VERSION {
        return Err(ReplayError::Version(version));
    }
    let tick_rate = reader.u16()?;
    if tick_rate != TICK_RATE {
        return Err(ReplayError::TickRate(tick_rate));
    }
    let header = Header {
        profile: reader.u64()?,
        seed: reader.u32()?,
        configuration: reader.take(32)?.try_into().unwrap(),
        resources: reader.take(32)?.try_into().unwrap(),
        snapshot_version: reader.u32()?,
    };
    if header != expected {
        return Err(ReplayError::IncompatibleHeader);
    }
    Ok((header, reader.u32()? as usize, reader.u32()? as usize))
}
