//! Bitmap249 selected by the recovered original Credits302 initializer.
use super::*;

pub(super) const RECORD: u16 = 0x7ffc;

pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    let Some(dib) = resources.optional_bitmap(249, 2057)? else {
        return Ok(());
    };
    decode_dib(249, 630, 360, dib)?;
    if bundle.len() + 6 + dib.len() > MAX_BUNDLE_BYTES {
        return Err("Original Credits resources exceed the bounded frontend import.".to_owned());
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(&(dib.len() as u32).to_le_bytes());
    bundle.extend_from_slice(dib);
    Ok(())
}
