//! Optional external CD208 titles; no original text is compiled into the client.
use super::*;
use crate::StringErr;
use w2_formats::legacy_text::{decode_windows1252, encode_windows1252};
const RECORD: u16 = 0x7ff8;
const MAX_TITLES: usize = 9;
const MAX_TITLE_BYTES: usize = 63;

fn title(bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty()
        || bytes.len() > MAX_TITLE_BYTES
        || bytes.iter().any(|&b| b < 32 || b == 127)
    {
        return Err("Original CD title exceeds its printable bounded profile.".to_owned());
    }
    let text = decode_windows1252(bytes).string_err()?;
    if text.trim().is_empty() {
        return Err("Original CD title is blank.".to_owned());
    }
    Ok(text)
}

pub(super) fn decode(bytes: &[u8], cursor: &mut usize) -> Result<Option<Vec<String>>, String> {
    if *cursor == bytes.len() || word(bytes, *cursor)? != RECORD {
        return Ok(None);
    }
    let start = *cursor;
    let length = dword(bytes, start + 2)? as usize;
    let data = region(bytes, start + 6, length)?;
    let count = usize::from(*data.first().ok_or("Missing original CD title count.")?);
    if !(1..=MAX_TITLES).contains(&count) {
        return Err("Original CD titles exceed the nine-word supported domain.".to_owned());
    }
    let mut at = 1;
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let len = usize::from(*data.get(at).ok_or("Truncated original CD title length.")?);
        at += 1;
        names.push(title(region(data, at, len)?)?);
        at += len;
    }
    if at != data.len() {
        return Err("Unexpected trailing original CD title data.".to_owned());
    }
    *cursor = start + 6 + length;
    Ok(Some(names))
}

pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    let Some(names) = resources.cd_titles()? else {
        return Ok(());
    };
    let mut data = vec![u8::try_from(names.len()).map_err(|_| "Too many original CD titles.")?];
    for name in names {
        let bytes = encode_windows1252(&name).string_err()?;
        title(&bytes)?;
        data.push(bytes.len() as u8);
        data.extend_from_slice(&bytes);
    }
    if bundle.len() + 6 + data.len() > MAX_BUNDLE_BYTES {
        return Err("Original CD titles exceed the frontend import bound.".to_owned());
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bundle.extend_from_slice(&data);
    Ok(())
}
