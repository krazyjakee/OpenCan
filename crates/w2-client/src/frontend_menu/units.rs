//! Two bounded external unit buffers referenced by the captured readout code.
//! This profile admits printable ASCII/upper Latin1, matching those selected
//! Windows1252 bytes, without claiming a generic locale/ANSI conversion.
pub(super) const RECORD: u16 = 0x7ffe;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadoutUnits {
    pub percent: String,
    pub angle: String,
}

pub(super) fn decode(bytes: &[u8]) -> Result<ReadoutUnits, String> {
    if bytes.len() != 8 {
        return Err("Unsupported frontend unit-buffer extent.".to_owned());
    }
    fn unit(bytes: &[u8]) -> Result<String, String> {
        let end = bytes
            .iter()
            .position(|byte| *byte == 0)
            .ok_or("Unterminated frontend readout unit.")?;
        if end == 0
            || bytes[end..].iter().any(|byte| *byte != 0)
            || !bytes[..end]
                .iter()
                .all(|byte| (0x20..=0x7e).contains(byte) || *byte >= 0xa0)
        {
            return Err("Unsupported frontend readout unit encoding.".to_owned());
        }
        Ok(bytes[..end].iter().copied().map(char::from).collect())
    }
    Ok(ReadoutUnits {
        percent: unit(&bytes[..4])?,
        angle: unit(&bytes[4..])?,
    })
}
