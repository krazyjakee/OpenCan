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
