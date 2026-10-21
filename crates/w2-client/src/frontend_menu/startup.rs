//! Selected DAT298 label used by the recovered landscape code handlers.
use super::*;

pub(super) const RECORD: u16 = 0x7ffb;
const RESOURCE_BYTES: usize = 2004;
const LABEL_INDEX: usize = 48;

/// Exact41f84a/41f8a4 data operation. The four-byte resource header is
/// skipped, not interpreted as a password count or a difficulty selector.
pub fn decode_label(bytes: &[u8], index: usize) -> Result<Vec<u8>, String> {
    if bytes.len() != RESOURCE_BYTES {
        return Err("Original frontend startup labels have an unsupported size.".to_owned());
    }
    if index >= 50 {
        return Err(
            "Original frontend startup label index is outside its 2000-byte body.".to_owned(),
        );
    }
    let encoded = &bytes[4 + index * 40..4 + (index + 1) * 40];
    let mut result = Vec::with_capacity(20);
    for pair in encoded.as_chunks::<2>().0 {
        let byte = pair[0].wrapping_add(pair[1]);
        if byte == 0 {
            break;
        }
        result.push(byte);
    }
    Ok(result)
}

pub(super) fn reserved_code(bytes: &[u8]) -> Result<String, String> {
    let decoded = decode_label(bytes, LABEL_INDEX)?;
    if decoded
        .iter()
        .any(|byte| !byte.is_ascii() || byte.is_ascii_control())
    {
        return Err("Original landscape reserved code is outside its ASCII profile.".to_owned());
    }
    if decoded.is_empty() {
        return Err("Original landscape reserved code is empty.".to_owned());
    }
    Ok(String::from_utf8(decoded).expect("checked ASCII landscape code"))
}

pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    let Some(bytes) = resources.startup_labels()? else {
        return Ok(());
    };
    reserved_code(bytes)?;
    if bundle.len() + 6 + bytes.len() > MAX_BUNDLE_BYTES {
        return Err("Original frontend startup labels exceed the bounded import.".to_owned());
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    bundle.extend_from_slice(bytes);
    Ok(())
}
