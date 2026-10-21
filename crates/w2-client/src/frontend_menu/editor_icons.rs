//! Selected external frontend icon resources; never executable icon loading.
//! Group and leaf identity are distinct from RT_BITMAP identities.
use super::*;

const RECORD: u16 = 0x7ff6;
const FACES: [(u16, u16, u16); 3] = [(143, 16, 16), (145, 32, 16), (147, 16, 16)];
/// Complete three selected icon DIBs plus244's five-cell setup strip,
/// including four inner records and the six-byte outer framing.
pub(super) const MAX_WIRE_BYTES: usize = 2_430;

fn shape(dib: &[u8]) -> Result<(usize, usize, usize, usize), String> {
    if dword(dib, 0)? != 40 || word(dib, 12)? != 1 || dword(dib, 16)? != 0 {
        return Err("Frontend icon requires an uncompressed indexed40-byte DIB.".into());
    }
    let width = dword(dib, 4)? as i32;
    let doubled = dword(dib, 8)? as i32;
    let bpp = usize::from(word(dib, 14)?);
    if !(1..=32).contains(&width)
        || !(2..=64).contains(&doubled)
        || doubled % 2 != 0
        || !matches!(bpp, 1 | 4)
    {
        return Err("Frontend icon dimensions or indexed depth are unsupported.".into());
    }
    let width = width as usize;
    let height = doubled as usize / 2;
    let colours = 1_usize << bpp;
    let declared = dword(dib, 32)? as usize;
    if declared != 0 && declared != colours {
        return Err("Frontend icon palette is incomplete.".into());
    }
    let stride = (width * bpp).div_ceil(32) * 4;
    let mask_stride = width.div_ceil(32) * 4;
    let length = 40 + colours * 4 + (stride + mask_stride) * height;
    if dib.len() != length || dword(dib, 20)? as usize != stride * height {
        return Err("Frontend icon has truncated/trailing pixels, mask or image length.".into());
    }
    Ok((width, height, bpp, colours))
}

fn decode_face(id: u16, width: u16, height: u16, dib: &[u8]) -> Result<MenuImage, String> {
    let (w, h, bpp, colours) = shape(dib)?;
    if (w, h, bpp) != (usize::from(width), usize::from(height), 4) {
        return Err("Frontend icon does not match its selected colour face.".into());
    }
    let stride = (w * 4).div_ceil(32) * 4;
    let mask_stride = w.div_ceil(32) * 4;
    let palette = region(dib, 40, colours * 4)?;
    let pixels = region(dib, 40 + palette.len(), stride * h)?;
    let masks = region(dib, 40 + palette.len() + pixels.len(), mask_stride * h)?;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in (0..h).rev() {
        for x in 0..w {
            let byte = pixels[y * stride + x / 2];
            let index = usize::from(if x % 2 == 0 { byte >> 4 } else { byte & 15 });
            let masked = masks[y * mask_stride + x / 8] & (0x80 >> (x % 8)) != 0;
            // Destination-XOR icons require a different compositor. The
            // selected colour faces have transparent black mask pixels only.
            if masked && index != 0 {
                return Err("Frontend icon uses unsupported destination-XOR pixels.".into());
            }
            let colour = &palette[index * 4..index * 4 + 4];
            if masked && colour[..3] != [0, 0, 0] {
                return Err("Frontend icon transparent index uses destination-XOR colour.".into());
            }
            rgba.extend_from_slice(&[
                colour[2],
                colour[1],
                colour[0],
                if masked { 0 } else { 255 },
            ]);
        }
    }
    Ok(MenuImage {
        id,
        width,
        height,
        rgba,
    })
}

fn selected<'a>(
    resources: &pe::BitmapResources<'a>,
    id: u16,
    width: u16,
    height: u16,
    group: &[u8],
) -> Result<&'a [u8], String> {
    let count = usize::from(word(group, 4)?);
    if word(group, 0)? != 0
        || word(group, 2)? != 1
        || !(1..=2).contains(&count)
        || group.len() != 6 + count * 14
    {
        return Err("Frontend icon group is malformed or exceeds two faces.".into());
    }
    let mut chosen = None;
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..count {
        let entry = region(group, 6 + i * 14, 14)?;
        let leaf = word(entry, 12)?;
        if entry[3] != 0 || !seen.insert(leaf) {
            return Err("Frontend icon group repeats a leaf or reserved entry.".into());
        }
        let dib = resources
            .icon_leaf(leaf, 2057)?
            .ok_or("Frontend icon group has a missing leaf.")?;
        let (w, h, bpp, palette) = shape(dib)?;
        if (w, h, bpp, palette)
            != (
                usize::from(entry[0]),
                usize::from(entry[1]),
                usize::from(word(entry, 6)?),
                usize::from(entry[2]),
            )
            || word(entry, 4)? != 1
            || dword(entry, 8)? as usize != dib.len()
        {
            return Err("Frontend icon group and leaf disagree.".into());
        }
        if (w, h, bpp) == (usize::from(width), usize::from(height), 4)
            && chosen.replace(dib).is_some()
        {
            return Err("Frontend icon group has ambiguous colour faces.".into());
        }
    }
    chosen.ok_or_else(|| format!("Frontend icon{id} has no supported selected colour face."))
}

fn decode_setup_strip(dib: &[u8]) -> Result<MenuImage, String> {
    if dib.len() != 1_384
        || dword(dib, 0)? != 40
        || dword(dib, 4)? != 160
        || dword(dib, 8)? != 16
        || word(dib, 12)? != 1
        || word(dib, 14)? != 4
        || dword(dib, 16)? != 0
        || dword(dib, 20)? != 1_280
        || !matches!(dword(dib, 32)?, 0 | 16)
    {
        return Err("Setup team icons require their complete160x16 indexed strip.".into());
    }
    // Actual source/capture comparison binds magenta to the list's
    // transparent background; neither index0 nor RGBQUAD.reserved is alpha.
    let rgba = dib::indexed_rgba(
        &dib[40..104],
        &dib[104..],
        (160, 16),
        4,
        false,
        Some([255, 0, 255]),
    )
    .ok_or("Setup team icons require their complete160x16 indexed strip.")?;
    Ok(MenuImage {
        id: 244,
        width: 160,
        height: 16,
        rgba,
    })
}

pub(super) fn append(
    resources: &pe::BitmapResources<'_>,
    bundle: &mut Vec<u8>,
) -> Result<(), String> {
    let groups = FACES
        .map(|(id, _, _)| resources.icon_group(id, 2057))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let strip = resources.optional_bitmap(244, 2057)?;
    if groups.iter().all(Option::is_none) && strip.is_none() {
        return Ok(());
    }
    if groups.iter().any(Option::is_none) || strip.is_none() {
        return Err(
            "Frontend editor icons require the complete selected group and setup strip.".into(),
        );
    }
    let mut payload = Vec::with_capacity(MAX_WIRE_BYTES - 6);
    for ((id, width, height), group) in FACES.into_iter().zip(groups) {
        let dib = selected(
            resources,
            id,
            width,
            height,
            group.expect("complete selected icons"),
        )?;
        decode_face(id, width, height, dib)?;
        payload.extend_from_slice(&id.to_le_bytes());
        payload.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        payload.extend_from_slice(dib);
    }
    let strip = strip.expect("complete selected setup strip");
    decode_setup_strip(strip)?;
    payload.extend_from_slice(&244_u16.to_le_bytes());
    payload.extend_from_slice(&(strip.len() as u32).to_le_bytes());
    payload.extend_from_slice(strip);
    if payload.len() + 6 != MAX_WIRE_BYTES
        || bundle
            .len()
            .checked_add(MAX_WIRE_BYTES)
            .is_none_or(|n| n > MAX_BUNDLE_BYTES)
    {
        return Err("Frontend editor icons exceed their exact wire budget.".into());
    }
    bundle.extend_from_slice(&RECORD.to_le_bytes());
    bundle.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bundle.extend_from_slice(&payload);
    Ok(())
}

pub(super) fn decode(bytes: &[u8], cursor: &mut usize) -> Result<Option<Vec<MenuImage>>, String> {
    if *cursor == bytes.len() || word(bytes, *cursor)? != RECORD {
        return Ok(None);
    }
    let length = dword(bytes, *cursor + 2)? as usize;
    if length != MAX_WIRE_BYTES - 6 {
        return Err("Frontend editor icon group exceeds its exact wire profile.".into());
    }
    let payload = region(bytes, *cursor + 6, length)?;
    let mut at = 0;
    let mut images = Vec::with_capacity(FACES.len());
    for (id, width, height) in FACES {
        if word(payload, at)? != id {
            return Err(
                "Frontend editor icon group is incomplete, duplicated or unordered.".into(),
            );
        }
        let length = dword(payload, at + 2)? as usize;
        at += 6;
        images.push(decode_face(
            id,
            width,
            height,
            region(payload, at, length)?,
        )?);
        at += length;
    }
    if word(payload, at)? != 244 {
        return Err("Frontend editor icons have no final setup strip.".into());
    }
    let strip_length = dword(payload, at + 2)? as usize;
    at += 6;
    images.push(decode_setup_strip(region(payload, at, strip_length)?)?);
    at += strip_length;
    if at != payload.len() {
        return Err("Frontend editor icon group has trailing bytes.".into());
    }
    *cursor += 6 + length;
    Ok(Some(images))
}
