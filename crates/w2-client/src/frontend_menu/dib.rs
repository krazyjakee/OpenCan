//! Pixel rows of an uncompressed indexed (BI_RGB) DIB. Callers check their
//! own header profile; this only converts validated rows to RGBA.

/// Row bytes, padded to a four-byte boundary.
pub(crate) const fn stride(width: usize, bpp: usize) -> usize {
    (width * bpp).div_ceil(32) * 4
}

/// 4-bit (high nibble first) or 8-bit rows to RGBA. RGBQUAD's fourth byte is
/// reserved, not per-pixel alpha: pixels are opaque unless their palette
/// colour equals `transparent` (stored blue, green, red). `None` when the
/// rows are truncated or a pixel indexes outside `palette`.
pub(crate) fn indexed_rgba(
    palette: &[u8],
    pixels: &[u8],
    (width, height): (usize, usize),
    bpp: usize,
    top_down: bool,
    transparent: Option<[u8; 3]>,
) -> Option<Vec<u8>> {
    let stride = stride(width, bpp);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let row = if top_down { y } else { height - 1 - y };
        let line = pixels.get(row * stride..(row + 1) * stride)?;
        for x in 0..width {
            let index = if bpp == 8 {
                usize::from(line[x])
            } else {
                usize::from((line[x / 2] >> if x % 2 == 0 { 4 } else { 0 }) & 0x0f)
            };
            let ink = palette.get(index * 4..index * 4 + 4)?;
            let alpha = if transparent == Some([ink[0], ink[1], ink[2]]) {
                0
            } else {
                255
            };
            rgba.extend_from_slice(&[ink[2], ink[1], ink[0], alpha]);
        }
    }
    Some(rgba)
}

#[derive(Clone, Copy)]
pub(super) struct BitmapGroup<'a> {
    pub label: &'a str,
    pub record: u16,
    pub max_wire_bytes: Option<usize>,
}

/// Decode one optional outer-framed `(record, length, payload)` bitmap group of
/// `(id, length, dib)` inner records. Errors never advance `*cursor`.
pub(super) fn decode_bitmap_group<T>(
    group: BitmapGroup<'_>,
    entries: &[T],
    bytes: &[u8],
    cursor: &mut usize,
    entry_meta: impl Fn(&T) -> (u16, bool),
    mut decode_entry: impl FnMut(&T, &[u8]) -> Result<super::MenuImage, String>,
) -> Result<Option<Vec<super::MenuImage>>, String> {
    let BitmapGroup {
        label,
        record,
        max_wire_bytes,
    } = group;
    if bytes.len() > super::MAX_BUNDLE_BYTES || *cursor > bytes.len() {
        return Err(format!(
            "{label} artwork exceeds the bounded frontend range."
        ));
    }
    if *cursor == bytes.len() || super::word(bytes, *cursor)? != record {
        return Ok(None);
    }
    let start = *cursor;
    let length = super::dword(bytes, start + 2)? as usize;
    if let Some(max_wire_bytes) = max_wire_bytes
        && length > max_wire_bytes - 6
    {
        return Err(format!("{label} artwork exceeds its exact wire budget."));
    }
    let payload = super::region(bytes, start + 6, length)?;
    let end = start
        .checked_add(6)
        .and_then(|at| at.checked_add(length))
        .ok_or_else(|| format!("{label} artwork range overflows."))?;
    let mut at = 0;
    let mut images = Vec::with_capacity(entries.len());
    for entry in entries {
        let (id, optional) = entry_meta(entry);
        if optional && (at == payload.len() || super::word(payload, at)? != id) {
            continue;
        }
        if super::word(payload, at)? != id {
            return Err(format!(
                "{label} artwork is incomplete, duplicated or unordered."
            ));
        }
        let length = super::dword(payload, at + 2)? as usize;
        at += 6;
        let dib = super::region(payload, at, length)?;
        images.push(decode_entry(entry, dib)?);
        at = at
            .checked_add(length)
            .ok_or_else(|| format!("{label} bitmap range overflows."))?;
    }
    if at != payload.len() {
        return Err(format!("{label} artwork contains trailing rows or bytes."));
    }
    *cursor = end;
    Ok(Some(images))
}

/// Validate the wire budget and write an outer-framed `(record, length, ...)`
/// bitmap group of `(id, length, dib)` records.
pub(super) fn append_bitmap_group(
    group: BitmapGroup<'_>,
    items: &[(u16, &[u8])],
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    let BitmapGroup {
        label,
        record,
        max_wire_bytes,
    } = group;
    let mut length = 0_usize;
    for &(_, dib) in items {
        length = length
            .checked_add(6)
            .and_then(|n| n.checked_add(dib.len()))
            .ok_or_else(|| format!("{label} artwork import size overflows."))?;
    }
    let end = bundle
        .len()
        .checked_add(6)
        .and_then(|n| n.checked_add(length))
        .ok_or_else(|| format!("{label} artwork import size overflows."))?;
    if max_wire_bytes.is_some_and(|limit| length + 6 > limit) || end > super::MAX_BUNDLE_BYTES {
        return Err(format!(
            "{label} artwork exceeds the bounded frontend import."
        ));
    }
    bundle.extend_from_slice(&record.to_le_bytes());
    bundle.extend_from_slice(
        &u32::try_from(length)
            .expect("bounded artwork group")
            .to_le_bytes(),
    );
    for &(id, dib) in items {
        bundle.extend_from_slice(&id.to_le_bytes());
        bundle.extend_from_slice(
            &u32::try_from(dib.len())
                .expect("bounded artwork image")
                .to_le_bytes(),
        );
        bundle.extend_from_slice(dib);
    }
    Ok(())
}
