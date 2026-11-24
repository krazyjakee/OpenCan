//! Optional complete multiplayer/network artwork group. Original
//! RT_BITMAP DIBs stay external; the group is admitted whole or not at all.
use super::*;

const RECORD: u16 = 0x7ff5;
const GROUP: dib::BitmapGroup<'static> = dib::BitmapGroup {
    label: "Multiplayer",
    record: RECORD,
    max_wire_bytes: Some(MAX_WIRE_BYTES),
};
pub(super) const CLICK: u16 = 322;
pub(super) const CLICK_WIRE_BYTES: usize = 6 + MAX_SAMPLE_BYTES;

pub(super) fn decode_click(
    bytes: &[u8],
    cursor: &mut usize,
) -> Result<Option<std::sync::Arc<[u8]>>, String> {
    if *cursor == bytes.len() || word(bytes, *cursor)? != (SAMPLE_RECORD | CLICK) {
        return Ok(None);
    }
    let length = dword(bytes, *cursor + 2)? as usize;
    let sample = region(bytes, *cursor + 6, length)?;
    check_sample(sample)?;
    *cursor += 6 + length;
    Ok(Some(std::sync::Arc::from(sample)))
}

pub(super) fn append_click(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    let Some(sample) = resources.waveform(CLICK)? else {
        return Ok(());
    };
    check_sample(sample)?;
    if bundle.len() + 6 + sample.len() > MAX_BUNDLE_BYTES {
        return Err("Multiplayer click exceeds the bounded frontend import.".to_owned());
    }
    bundle.extend_from_slice(&(SAMPLE_RECORD | CLICK).to_le_bytes());
    bundle.extend_from_slice(&(sample.len() as u32).to_le_bytes());
    bundle.extend_from_slice(sample);
    Ok(())
}
/// Twenty 8-bit panels/buttons, then fifty-six 4-bit strips (340..=395).
const EIGHT_BIT: [(u16, u16, u16); 20] = [
    (230, 518, 88),
    (233, 70, 88),
    (234, 70, 88),
    (242, 319, 150),
    (256, 70, 88),
    (257, 70, 88),
    (258, 70, 88),
    (260, 629, 358),
    (438, 208, 200),
    (439, 208, 200),
    (440, 319, 150),
    (441, 630, 360),
    (442, 319, 150),
    (443, 90, 54),
    (444, 96, 54),
    (445, 96, 54),
    (446, 208, 200),
    (447, 90, 54),
    (448, 90, 54),
    (449, 96, 54),
];
const FOUR_BIT_FIRST: u16 = 340;
const FOUR_BIT_LAST: u16 = 395;
const COUNT: usize = EIGHT_BIT.len() + (FOUR_BIT_LAST - FOUR_BIT_FIRST + 1) as usize;
/// Observed game profile (2057, except387/1033): id, width, height and bits per pixel, in
/// wire order. Every row is a positive-height (bottom-up) BI_RGB DIB.
const BITMAPS: [(u16, u16, u16, u16); COUNT] = table();
//Pinned frontend resource387 has only1033; all other selected game bitmaps
//have2057. This is an explicit per-resource profile, not a language fallback.
const fn bitmap_language(id: u16) -> u16 {
    if id == 387 { 1033 } else { 2057 }
}

/// The prior frontend budget remains available to its existing groups. This
/// is exactly every maximum indexed-DIB envelope in the table: 40-byte header,
/// a full 2^bpp RGBQUAD palette, DWORD-padded rows, 76 inner and 1 outer records.
pub(super) const MAX_WIRE_BYTES: usize = wire_bytes();

const fn table() -> [(u16, u16, u16, u16); COUNT] {
    let mut rows = [(0, 0, 0, 0); COUNT];
    let mut index = 0;
    while index < EIGHT_BIT.len() {
        let (id, width, height) = EIGHT_BIT[index];
        rows[index] = (id, width, height, 8);
        index += 1;
    }
    let mut id = FOUR_BIT_FIRST;
    while id <= FOUR_BIT_LAST {
        let (width, height) = match id {
            341 => (968, 18),
            394 => (1320, 36),
            395 => (970, 36),
            _ => (572, 18),
        };
        rows[index] = (id, width, height, 4);
        index += 1;
        id += 1;
    }
    rows
}

const fn wire_bytes() -> usize {
    let mut total = 6;
    let mut index = 0;
    while index < COUNT {
        let (_, width, height, bpp) = BITMAPS[index];
        total += 6
            + 40
            + (1_usize << (bpp as u32)) * 4
            + dib::stride(width as usize, bpp as usize) * height as usize;
        index += 1;
    }
    total
}

/// Exact envelope check, then pixels. 8-bit rows reuse the shared menu
/// decoder unchanged; 4-bit rows use high-nibble-first BI_RGB order.
fn image(id: u16, width: u16, height: u16, bpp: u16, dib: &[u8]) -> Result<MenuImage, String> {
    if dword(dib, 0)? != 40
        || dword(dib, 4)? != u32::from(width)
        || dword(dib, 8)? != u32::from(height)
        || word(dib, 12)? != 1
        || word(dib, 14)? != bpp
        || dword(dib, 16)? != 0
    {
        return Err(format!(
            "Multiplayer bitmap {id} does not match its selected bottom-up indexed DIB profile."
        ));
    }
    let colours = 1_usize << bpp;
    let palette = match dword(dib, 32)? as usize {
        0 => colours,
        count if count <= colours => count,
        _ => {
            return Err(format!(
                "Multiplayer bitmap {id} palette exceeds its depth."
            ));
        }
    };
    let row_bytes = dib::stride(usize::from(width), usize::from(bpp));
    let rows = row_bytes * usize::from(height);
    let declared = dword(dib, 20)? as usize;
    if dib.len() != 40 + palette * 4 + rows || (declared != 0 && declared != rows) {
        return Err(format!(
            "Multiplayer bitmap {id} contains truncated or trailing indexed-DIB bytes."
        ));
    }
    if bpp == 8 {
        return decode_dib(id, width, height, dib);
    }
    let inks = &dib[40..40 + palette * 4];
    let pixels = &dib[40 + palette * 4..];
    let size = (usize::from(width), usize::from(height));
    // 0x41fda0 creates these image lists with COLORREF 0x800080.
    let rgba = dib::indexed_rgba(inks, pixels, size, 4, false, Some([128, 0, 128]))
        .ok_or_else(|| format!("Multiplayer bitmap {id} indexes outside its palette."))?;
    Ok(MenuImage {
        id,
        width,
        height,
        rgba,
    })
}

/// Absent groups keep older bundles usable. A present group is complete,
/// ordered and exact; errors never advance the caller's cursor.
pub(super) fn decode(bytes: &[u8], cursor: &mut usize) -> Result<Option<Vec<MenuImage>>, String> {
    dib::decode_bitmap_group(
        GROUP,
        &BITMAPS,
        bytes,
        cursor,
        |&(id, ..)| (id, false),
        |&(id, width, height, bpp), dib| image(id, width, height, bpp, dib),
    )
}

/// Validate the complete borrowed selected group and byte budget before the
/// first write. A missing group is compatible with older external sources.
pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    if bundle.len() > MAX_BUNDLE_BYTES {
        return Err("Multiplayer artwork exceeds the bounded frontend import.".into());
    }
    let dibs = BITMAPS
        .iter()
        .map(|&(id, ..)| resources.optional_bitmap(id, bitmap_language(id)))
        .collect::<Result<Vec<_>, _>>()?;
    if dibs.iter().all(Option::is_none) {
        return Ok(());
    }
    if let Some(((id, ..), _)) = BITMAPS.iter().zip(&dibs).find(|(_, dib)| dib.is_none()) {
        return Err(format!(
            "Multiplayer artwork is incomplete: original bitmap {id} is missing."
        ));
    }
    let mut items = Vec::with_capacity(BITMAPS.len());
    for ((id, width, height, bpp), dib) in BITMAPS.into_iter().zip(dibs) {
        let dib = dib.expect("complete multiplayer group");
        image(id, width, height, bpp, dib)?;
        items.push((id, dib));
    }
    dib::append_bitmap_group(GROUP, &items, bundle)
}
