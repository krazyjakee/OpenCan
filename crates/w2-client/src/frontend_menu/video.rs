//! Optional dialog195 preview bitmaps in captured selector order.
use super::*;

pub const PREVIEW_IDS: [u16; 6] = [275, 278, 281, 282, 283, 284];
const RECORD: u16 = 0x7ff9;
const HEIGHT: u16 = 240;
const PALETTE_BYTES: usize = 256 * 4;

fn profile(id: u16) -> Result<(u16, usize), String> {
    if !PREVIEW_IDS.contains(&id) {
        return Err(format!("Unsupported original video preview resource {id}."));
    }
    let width: u16 = if id == 283 { 321 } else { 320 };
    let stride = (usize::from(width) + 3) & !3;
    Ok((width, stride * usize::from(HEIGHT)))
}

fn image(id: u16, dib: &[u8]) -> Result<MenuImage, String> {
    let (width, rows) = profile(id)?;
    if dib.len() != 40 + PALETTE_BYTES + rows
        || dword(dib, 8)? != u32::from(HEIGHT)
        || dword(dib, 20)? != u32::try_from(rows).expect("bounded preview rows")
        || dword(dib, 32)? != 0
    {
        return Err(format!(
            "Original video preview {id} does not match its complete bottom-up 256-colour DIB profile."
        ));
    }
    decode_dib(id, width, HEIGHT, dib)
        .map_err(|error| format!("Original video preview {id}: {error}"))
}

///An absent tail keeps legacy imports unchanged. A present group is the final,
///complete six-row record; a statistics tail may follow. Errors never advance
///the caller's cursor.
pub(super) fn decode(bytes: &[u8], cursor: &mut usize) -> Result<Option<Vec<MenuImage>>, String> {
    if bytes.len() > MAX_BUNDLE_BYTES || *cursor > bytes.len() {
        return Err("Original video preview bundle exceeds its bounded range.".to_owned());
    }
    if *cursor == bytes.len() {
        return Ok(None);
    }
    let start = *cursor;
    if matches!(
        word(bytes, start)?,
        STATISTICS_RECORD | MISSION_FAILURE_RECORD | MISSION_FACES_RECORD
    ) {
        return Ok(None);
    }
    if word(bytes, start)? != RECORD {
        return Err("Unsupported trailing original frontend resource record.".to_owned());
    }
    let length = usize::try_from(dword(bytes, start + 2)?)
        .map_err(|_| "Original video preview record length exceeds this platform.".to_owned())?;
    let payload_start = start + 6;
    let payload = region(bytes, payload_start, length)?;
    let end = payload_start
        .checked_add(length)
        .ok_or("Original video preview record range overflows.")?;
    if end != bytes.len()
        && !matches!(
            word(bytes, end)?,
            STATISTICS_RECORD | MISSION_FAILURE_RECORD | MISSION_FACES_RECORD
        )
    {
        return Err("Original video previews contain duplicate or trailing records.".to_owned());
    }
    let mut at = 0;
    let mut images = Vec::with_capacity(PREVIEW_IDS.len());
    for id in PREVIEW_IDS {
        if word(payload, at)? != id {
            return Err(
                "Original video previews are missing, duplicated or out of order.".to_owned(),
            );
        }
        let length = usize::try_from(dword(payload, at + 2)?)
            .map_err(|_| "Original video preview length exceeds this platform.".to_owned())?;
        at += 6;
        let dib = region(payload, at, length)?;
        images.push(image(id, dib)?);
        at = at
            .checked_add(length)
            .ok_or("Original video preview row range overflows.")?;
    }
    if at != payload.len() {
        return Err("Original video preview record has trailing rows or data.".to_owned());
    }
    *cursor = end;
    Ok(Some(images))
}

///Borrow all selected resources, validate the complete group and budget, then
///append once. Partial optional groups and failures leave the bundle untouched.
pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    if bundle.len() > MAX_BUNDLE_BYTES {
        return Err("Original video previews exceed the bounded frontend import.".to_owned());
    }
    let mut dibs = [None; PREVIEW_IDS.len()];
    for (index, id) in PREVIEW_IDS.into_iter().enumerate() {
        dibs[index] = resources.optional_bitmap(id, 2057)?;
    }
    if dibs.iter().all(Option::is_none) {
        return Ok(());
    }
    if dibs.iter().any(Option::is_none) {
        return Err("Original video preview resources must contain all six bitmaps.".to_owned());
    }
    let length = dibs.iter().try_fold(0_usize, |sum, dib| {
        sum.checked_add(6)
            .and_then(|sum| sum.checked_add(dib.expect("complete preview group").len()))
            .ok_or("Original video preview import size overflows.")
    })?;
    let end = bundle
        .len()
        .checked_add(6)
        .and_then(|size| size.checked_add(length))
        .ok_or("Original video preview import size overflows.")?;
    if end > MAX_BUNDLE_BYTES {
        return Err("Original video previews exceed the bounded frontend import.".to_owned());
    }
    for (id, dib) in PREVIEW_IDS.into_iter().zip(dibs) {
        image(id, dib.expect("complete preview group"))?;
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(
        &u32::try_from(length)
            .expect("bounded preview record")
            .to_le_bytes(),
    );
    for (id, dib) in PREVIEW_IDS.into_iter().zip(dibs) {
        let dib = dib.expect("complete preview group");
        bundle.extend_from_slice(&id.to_le_bytes());
        bundle.extend_from_slice(
            &u32::try_from(dib.len())
                .expect("bounded preview bitmap")
                .to_le_bytes(),
        );
        bundle.extend_from_slice(dib);
    }
    Ok(())
}
