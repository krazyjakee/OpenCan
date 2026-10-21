//! Safe narrow terrain BMP import: BITMAPINFOHEADER, one plane, one bit,
//! BI_RGB and two RGBQUAD entries. UI filtering and resizing are caller-owned.

pub const MAX_BITMAP_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_BITMAP_SIDE: u32 = 8192;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BitmapError {
    Size,
    Header,
    UnsupportedProfile,
    Dimensions,
    PixelBoundary,
}
debug_error!(BitmapError, "invalid or unsupported mono BMP");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoBitmap<'a> {
    pub width: u32,
    pub height: u32,
    pub top_down: bool,
    pub row_stride: usize,
    /// Stored B,G,R,reserved entries. A bit is an index; no terrain solidity or
    /// implicit luminance conversion is inferred from its palette.
    pub palette: &'a [u8],
    rows: &'a [u8],
}

impl<'a> MonoBitmap<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, BitmapError> {
        if bytes.len() > MAX_BITMAP_BYTES {
            return Err(BitmapError::Size);
        }
        if bytes.len() < 62 || bytes[..2] != *b"BM" {
            return Err(BitmapError::Header);
        }
        let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        let short = |offset| u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap());
        if word(2) as usize != bytes.len() || short(6) != 0 || short(8) != 0 {
            return Err(BitmapError::Header);
        }
        if word(14) != 40
            || short(26) != 1
            || short(28) != 1
            || word(30) != 0
            || ![0, 2].contains(&word(46))
            || word(50) > 2
        {
            return Err(BitmapError::UnsupportedProfile);
        }
        let signed_width = word(18) as i32;
        let signed_height = word(22) as i32;
        if signed_width <= 0
            || signed_height == 0
            || signed_height == i32::MIN
            || signed_width as u32 > MAX_BITMAP_SIDE
            || signed_height.unsigned_abs() > MAX_BITMAP_SIDE
        {
            return Err(BitmapError::Dimensions);
        }
        let width = signed_width as u32;
        let height = signed_height.unsigned_abs();
        let row_stride = width.div_ceil(32) as usize * 4;
        let length = row_stride
            .checked_mul(height as usize)
            .ok_or(BitmapError::Size)?;
        let offset = word(10) as usize;
        let end = offset.checked_add(length).ok_or(BitmapError::Size)?;
        if offset < 62 || end != bytes.len() || (word(34) != 0 && word(34) as usize != length) {
            return Err(BitmapError::PixelBoundary);
        }
        Ok(Self {
            width,
            height,
            top_down: signed_height < 0,
            row_stride,
            palette: &bytes[54..62],
            rows: &bytes[offset..end],
        })
    }

    pub fn packed_rows(&self) -> &'a [u8] {
        self.rows
    }
    /// BMP MSB-first index in top-origin coordinates, excluding row padding.
    pub fn bit_at(&self, x: u32, y: u32) -> Option<bool> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let row = if self.top_down {
            y
        } else {
            self.height - 1 - y
        } as usize;
        let offset = row
            .checked_mul(self.row_stride)?
            .checked_add((x / 8) as usize)?;
        Some(*self.rows.get(offset)? & (0x80 >> (x % 8)) != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(height: i32) -> Vec<u8> {
        let mut bytes = vec![0; 70];
        bytes[..2].copy_from_slice(b"BM");
        for (offset, value) in [
            (2, 70u32),
            (10, 62),
            (14, 40),
            (18, 9),
            (22, height as u32),
            (34, 8),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[26] = 1;
        bytes[28] = 1;
        bytes[58..61].copy_from_slice(&[255; 3]);
        bytes[62..].copy_from_slice(&[0x80, 0x80, 0xaa, 0xbb, 0x40, 0, 0xcc, 0xdd]);
        bytes
    }

    #[test]
    fn normalizes_bottom_up_and_top_down_coordinates_without_reading_padding() {
        for height in [2, -2] {
            let bytes = fixture(height);
            let bmp = MonoBitmap::parse(&bytes).unwrap();
            let first_row = if height < 0 { 0 } else { 1 };
            assert_eq!(bmp.bit_at(0, first_row), Some(true));
            assert_eq!(bmp.bit_at(8, first_row), Some(true));
            assert_eq!(bmp.bit_at(1, 1 - first_row), Some(true));
            assert_eq!(bmp.bit_at(8, 1 - first_row), Some(false));
            assert_eq!(bmp.bit_at(9, 0), None);
            assert_eq!(bmp.bit_at(0, 2), None);
            assert_eq!(bmp.packed_rows().as_ptr(), bytes[62..].as_ptr());
            assert_eq!(bmp.row_stride, 4);
        }
    }

    #[test]
    fn rejects_every_truncation_and_inconsistent_pixel_offsets_sizes() {
        let bytes = fixture(2);
        for end in 0..bytes.len() {
            assert!(MonoBitmap::parse(&bytes[..end]).is_err());
        }
        for (offset, value) in [(2, 69u32), (10, 54), (10, u32::MAX), (34, 7)] {
            let mut bad = bytes.clone();
            bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(MonoBitmap::parse(&bad).is_err());
        }
    }

    #[test]
    fn edited_public_metadata_never_indexes_or_wraps_past_borrowed_rows() {
        let bytes = fixture(2);
        let mut bmp = MonoBitmap::parse(&bytes).unwrap();
        bmp.row_stride = usize::MAX;
        assert_eq!(bmp.bit_at(0, 0), None);
        bmp.top_down = true;
        bmp.width = u32::MAX;
        assert_eq!(bmp.bit_at(u32::MAX - 1, 0), None);
        bmp.height = 0;
        assert_eq!(bmp.bit_at(0, 0), None);
    }

    #[test]
    fn rejects_unsupported_dib_depth_compression_palette_and_extreme_dimensions() {
        let bytes = fixture(2);
        for (offset, value) in [
            (14, 108u32),
            (26, 2),
            (28, 8),
            (30, 1),
            (46, 3),
            (18, 0),
            (18, u32::MAX),
            (22, 0),
            (22, i32::MIN as u32),
            (18, 8193),
        ] {
            let mut bad = bytes.clone();
            bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(MonoBitmap::parse(&bad).is_err());
        }
        assert_eq!(
            MonoBitmap::parse(&vec![0; MAX_BITMAP_BYTES + 1]),
            Err(BitmapError::Size)
        );
    }
}
