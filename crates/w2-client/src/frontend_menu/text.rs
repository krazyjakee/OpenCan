//! Complete retained2057 frontend captions and context hints through the
//! existing bounded resource/cache owner.4306fc loads control IDs;4081fb,
//! 40d078 and48a0c4 request control+500. No other code page is inferred.
use super::*;
use std::collections::BTreeMap;

pub(super) const RECORD: u16 = 0x7fff;
// The retained2057 inventory has104 RT_STRING blocks/47,952 payload bytes.
// Complete caption/context-help import plus bounded record headers fits64KiB.
const MAX_BYTES: usize = 64 * 1024;
const BLOCKS: [u16; 355] = {
    let mut blocks = [0; 355];
    let mut index = 0;
    while index < blocks.len() {
        blocks[index] = index as u16 + 1;
        index += 1;
    }
    blocks
};

pub(super) fn decode(bytes: &[u8]) -> Result<BTreeMap<u16, String>, String> {
    if bytes.len() > MAX_BYTES {
        return Err("Selected frontend text exceeds its bound.".to_owned());
    }
    let mut at = 0;
    let mut previous = 0;
    let mut strings = BTreeMap::new();
    while at < bytes.len() {
        let block = word(bytes, at)?;
        let length = dword(bytes, at + 2)? as usize;
        if !BLOCKS.contains(&block) || block <= previous {
            return Err("Frontend text blocks are unsupported, duplicate or unordered.".to_owned());
        }
        previous = block;
        at += 6;
        decode_block(block, region(bytes, at, length)?, &mut strings)?;
        at += length;
    }
    Ok(strings)
}

fn decode_block(
    block: u16,
    bytes: &[u8],
    strings: &mut BTreeMap<u16, String>,
) -> Result<(), String> {
    let mut at = 0;
    for slot in 0..16_u16 {
        let count = usize::from(word(bytes, at)?);
        if count > 4096 {
            return Err("Frontend resource text exceeds its bounded string size.".to_owned());
        }
        at += 2;
        let units = region(bytes, at, count * 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>();
        let text = String::from_utf16(&units)
            .map_err(|_| "Frontend text contains invalid UTF16.".to_owned())?;
        if text.contains('\0') {
            return Err("Frontend text contains an embedded terminator.".to_owned());
        }
        let id = (block - 1) * 16 + slot;
        if !text.is_empty() {
            strings.insert(id, text);
        }
        at += count * 2;
    }
    if at != bytes.len() {
        return Err("Unexpected trailing frontend string-table data.".to_owned());
    }
    Ok(())
}

pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    let mut text = Vec::new();
    for block in BLOCKS {
        if let Some(bytes) = resources.string_table(block)? {
            if text.len() + 6 + bytes.len() > MAX_BYTES {
                return Err("Selected frontend text exceeds its import bound.".to_owned());
            }
            decode_block(block, bytes, &mut BTreeMap::new())?;
            text.extend_from_slice(&block.to_le_bytes());
            text.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            text.extend_from_slice(bytes);
        }
    }
    if text.is_empty() {
        return Ok(());
    }
    if bundle.len() + 6 + text.len() > MAX_BUNDLE_BYTES {
        return Err("Original frontend resources exceed the bounded import.".to_owned());
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(&(text.len() as u32).to_le_bytes());
    bundle.extend_from_slice(&text);
    Ok(())
}
