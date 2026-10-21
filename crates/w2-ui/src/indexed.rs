//! Bounded immutable pixel indices with a separately replaceable byte palette.
//! Palette replacement never expands or copies a full RGBA plane on the host.
use crate::{Color32, ColorImage};
use std::sync::Arc;

const MAX_PIXELS: usize = 8 * 1024 * 1024;
const MAX_SIDE: usize = 8192;

#[derive(Debug, PartialEq)]
pub struct IndexedPixels {
    size: [usize; 2],
    packed: Vec<u8>,
    bits: u32,
    maximum: u16,
}

impl IndexedPixels {
    /// Byte indices paired with a complete256-entry palette. Every possible
    /// input value is covered; no second full-plane maximum scan is required.
    pub fn from_full_u8_palette(size: [usize; 2], indices: &[u8]) -> Result<Arc<Self>, String> {
        Self::check_extent(size, indices.len())?;
        let mut packed = indices.to_vec();
        packed.resize(indices.len().div_ceil(4) * 4, 0);
        Ok(Arc::new(Self {
            size,
            packed,
            bits: 8,
            maximum: 255,
        }))
    }
    pub fn from_u8(size: [usize; 2], indices: &[u8]) -> Result<Arc<Self>, String> {
        Self::check_extent(size, indices.len())?;
        let mut packed = indices.to_vec();
        packed.resize(indices.len().div_ceil(4) * 4, 0);
        Ok(Arc::new(Self {
            size,
            packed,
            bits: 8,
            maximum: u16::from(indices.iter().copied().max().unwrap_or(0)),
        }))
    }
    pub fn from_u16(size: [usize; 2], indices: &[u16]) -> Result<Arc<Self>, String> {
        Self::pack(size, indices.iter().copied(), indices.len(), 16)
    }
    fn pack(
        size: [usize; 2],
        indices: impl Iterator<Item = u16>,
        count: usize,
        bits: u32,
    ) -> Result<Arc<Self>, String> {
        Self::check_extent(size, count)?;
        let mut packed = Vec::with_capacity(count * 2 + 4);
        let mut maximum = 0;
        for value in indices {
            maximum = maximum.max(value);
            packed.extend_from_slice(&value.to_le_bytes());
        }
        packed.resize(packed.len().div_ceil(4) * 4, 0);
        Ok(Arc::new(Self {
            size,
            packed,
            bits,
            maximum,
        }))
    }
    pub fn size(&self) -> [usize; 2] {
        self.size
    }
    fn check_extent(size: [usize; 2], count: usize) -> Result<(), String> {
        if size.contains(&0)
            || size.iter().any(|&side| side > MAX_SIDE)
            || size[0].checked_mul(size[1]) != Some(count)
            || count > MAX_PIXELS
        {
            return Err("Indexed image exceeds its bounded pixel extent.".into());
        }
        Ok(())
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.packed
    }
    pub(crate) fn bits(&self) -> u32 {
        self.bits
    }
    fn index(&self, i: usize) -> usize {
        if self.bits == 8 {
            usize::from(self.packed[i])
        } else {
            usize::from(u16::from_le_bytes([
                self.packed[i * 2],
                self.packed[i * 2 + 1],
            ]))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IndexedImage {
    pixels: Arc<IndexedPixels>,
    palette: Vec<Color32>,
}
impl IndexedImage {
    pub fn new(pixels: Arc<IndexedPixels>, palette: Vec<Color32>) -> Result<Self, String> {
        if palette.len() <= usize::from(pixels.maximum) || palette.len() > 65536 {
            return Err("Indexed image palette does not cover its checked indices.".into());
        }
        Ok(Self { pixels, palette })
    }
    pub fn pixels(&self) -> &Arc<IndexedPixels> {
        &self.pixels
    }
    pub fn palette(&self) -> &[Color32] {
        &self.palette
    }
    pub fn size(&self) -> [usize; 2] {
        self.pixels.size
    }
    pub fn first_pixel(&self) -> Color32 {
        self.palette[self.pixels.index(0)]
    }
    /// Explicit CPU readback for diagnostics/tests; rendering does not call it.
    pub fn to_color_image(&self) -> ColorImage {
        ColorImage::new(
            self.size(),
            (0..self.size()[0] * self.size()[1])
                .map(|i| self.palette[self.pixels.index(i)])
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palettes_share_checked_indices_and_preserve_rgba_bytes() {
        for pixels in [
            IndexedPixels::from_u8([3, 1], &[0, 1, 2]).unwrap(),
            IndexedPixels::from_u16([3, 1], &[0, 1, 2]).unwrap(),
        ] {
            let palette = vec![
                Color32::TRANSPARENT,
                Color32::from_rgba_unmultiplied(12, 34, 56, 255),
                Color32::from_rgba_unmultiplied(71, 0, 99, 0),
            ];
            let a = IndexedImage::new(pixels.clone(), palette.clone()).unwrap();
            assert_eq!(a.to_color_image().pixels, palette);
            let mut next = palette;
            next[1] = Color32::WHITE;
            let b = IndexedImage::new(pixels, next).unwrap();
            assert!(Arc::ptr_eq(a.pixels(), b.pixels()));
            assert_eq!(b.to_color_image().pixels[2].to_array(), [71, 0, 99, 0]);
            assert!(IndexedImage::new(a.pixels().clone(), vec![Color32::WHITE]).is_err());
        }
    }
    #[test]
    fn complete_byte_palette_admits_all_values_without_a_maximum_scan() {
        let indices = (0..=255).collect::<Vec<u8>>();
        let pixels = IndexedPixels::from_full_u8_palette([256, 1], &indices).unwrap();
        assert!(IndexedImage::new(pixels.clone(), vec![Color32::WHITE; 255]).is_err());
        let image = IndexedImage::new(
            pixels,
            (0..=255)
                .map(|value| Color32::from_rgb(value, 0, 0))
                .collect(),
        )
        .unwrap();
        for (i, pixel) in image.to_color_image().pixels.iter().enumerate() {
            assert_eq!(pixel.r(), i as u8);
        }
    }
    #[test]
    fn image_bounds_and_last_packed_index_are_checked() {
        assert!(IndexedPixels::from_u8([0, 1], &[]).is_err());
        assert!(IndexedPixels::from_u8([8193, 1], &[0; 8193]).is_err());
        assert!(IndexedPixels::from_u16([2, 1], &[0]).is_err());
        let p = IndexedPixels::from_u16([3, 1], &[0, 256, 65535]).unwrap();
        assert_eq!(p.index(2), 65535);
        assert!(IndexedImage::new(p, vec![Color32::WHITE; 257]).is_err());
    }
}
