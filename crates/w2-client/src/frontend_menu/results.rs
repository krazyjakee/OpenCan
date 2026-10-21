//! Optional complete Results battle-background/award group. Original art stays
//! external; award controls retain their normal and pressed images.
use super::*;
const RECORD: u16 = 0x7ff7;
/// The prior frontend budget remains available to its existing groups. This
/// is exactly the five selected maximum indexed-DIB envelopes plus their framing:
/// 40-byte header, at most256 RGBQUADs, DWORD-padded rows,5 inner and1 outer records.
pub(super) const MAX_WIRE_BYTES: usize = 275_068;
const IMAGES: [(u16, u16, u16); 5] = [
    (250, 630, 360),
    (262, 72, 91),
    (264, 72, 91),
    (265, 143, 101),
    (266, 143, 101),
];

pub(super) fn decode(bytes: &[u8], cursor: &mut usize) -> Result<Option<Vec<MenuImage>>, String> {
    if bytes.len() > MAX_BUNDLE_BYTES || *cursor > bytes.len() {
        return Err("Results artwork exceeds the bounded frontend range.".into());
    }
    if *cursor == bytes.len() || word(bytes, *cursor)? != RECORD {
        return Ok(None);
    }
    let start = *cursor;
    let length = dword(bytes, start + 2)? as usize;
    let payload = region(bytes, start + 6, length)?;
    let end = start
        .checked_add(6)
        .and_then(|at| at.checked_add(length))
        .ok_or("Results artwork range overflows.")?;
    let mut at = 0;
    let mut images = Vec::with_capacity(IMAGES.len());
    for (id, width, height) in IMAGES {
        // Older external bundles contain the three normal illustrations only.
        if matches!(id, 264 | 266) && (at == payload.len() || word(payload, at)? != id) {
            continue;
        }
        if word(payload, at)? != id {
            return Err("Results artwork is incomplete, duplicated or unordered.".into());
        }
        let length = dword(payload, at + 2)? as usize;
        at += 6;
        let dib = region(payload, at, length)?;
        images.push(checked_dib(id, width, height, dib)?);
        at = at
            .checked_add(length)
            .ok_or("Results bitmap range overflows.")?;
    }
    if at != payload.len() {
        return Err("Results artwork contains trailing rows or bytes.".into());
    }
    *cursor = end;
    Ok(Some(images))
}

fn checked_dib(id: u16, width: u16, height: u16, dib: &[u8]) -> Result<MenuImage, String> {
    let palette = match dword(dib, 32)? {
        0 => 256_usize,
        count @ 1..=256 => count as usize,
        _ => return Err("Results bitmap palette exceeds256 colours.".into()),
    };
    let expected = 40 + palette * 4 + ((usize::from(width) + 3) & !3) * usize::from(height);
    if dib.len() != expected {
        return Err("Results bitmap contains truncated or trailing indexed-DIB bytes.".into());
    }
    decode_dib(id, width, height, dib)
}

/// Validate the complete borrowed selected group and byte budget before the
/// first write. A missing group is compatible with older external bundles.
pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    if bundle.len() > MAX_BUNDLE_BYTES {
        return Err("Results artwork exceeds the bounded frontend import.".into());
    }
    let dibs = [
        resources.optional_bitmap(250, 2057)?,
        resources.optional_bitmap(262, 2057)?,
        resources.optional_bitmap(264, 2057)?,
        resources.optional_bitmap(265, 2057)?,
        resources.optional_bitmap(266, 2057)?,
    ];
    if dibs.iter().all(Option::is_none) {
        return Ok(());
    }
    if [0, 1, 3].iter().any(|&index| dibs[index].is_none()) {
        return Err(
            "Results artwork requires the battle background and both normal award images.".into(),
        );
    }
    let mut length = 0_usize;
    for ((id, width, height), dib) in IMAGES.into_iter().zip(dibs) {
        let Some(dib) = dib else {
            continue;
        };
        checked_dib(id, width, height, dib)?;
        length = length
            .checked_add(6)
            .and_then(|n| n.checked_add(dib.len()))
            .ok_or("Results artwork import size overflows.")?;
    }
    let end = bundle
        .len()
        .checked_add(6)
        .and_then(|n| n.checked_add(length))
        .ok_or("Results artwork import size overflows.")?;
    if end > MAX_BUNDLE_BYTES {
        return Err("Results artwork exceeds the bounded frontend import.".into());
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(
        &u32::try_from(length)
            .expect("bounded Results group")
            .to_le_bytes(),
    );
    for ((id, _, _), dib) in IMAGES.into_iter().zip(dibs) {
        let Some(dib) = dib else {
            continue;
        };
        bundle.extend_from_slice(&id.to_le_bytes());
        bundle.extend_from_slice(
            &u32::try_from(dib.len())
                .expect("bounded Results image")
                .to_le_bytes(),
        );
        bundle.extend_from_slice(dib);
    }
    Ok(())
}
