//! Checked indexed zero-skip drawing recovered from original `0x43ef30`.
//!
//! This supports depth 8, no extra map and modes 1/0x10001 only. Source zero
//! leaves the destination unchanged; every other byte is copied verbatim.
//! Indices have no assigned display colors or alpha. Buffers stay borrowed.

use core::fmt;

pub const MAX_INDEXED_AXIS: u32 = 4096;
pub const MAX_INDEXED_STORAGE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_INDEXED_DRAW_PIXELS: usize = 4 * 1024 * 1024;

/// Signed half-open destination clip, contained in the target's logical extent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexedClip {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexedDirection {
    Forward,
    ReverseX,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexedDrawRequest {
    pub dx: i32,
    pub dy: i32,
    pub width: i32,
    pub height: i32,
    pub source_x: i32,
    pub source_y: i32,
    pub direction: IndexedDirection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexedDrawError {
    InvalidDimensions {
        width: u32,
        height: u32,
    },
    DimensionLimitExceeded {
        width: u32,
        height: u32,
    },
    InvalidStride {
        width: u32,
        stride: usize,
    },
    StrideLimitExceeded(usize),
    StorageLimitExceeded(usize),
    StorageTooShort {
        needed: usize,
        actual: usize,
    },
    InvalidClip(IndexedClip),
    NegativeRequestExtents {
        width: i32,
        height: i32,
    },
    SourceOutOfBounds {
        source_x: i32,
        source_y: i32,
        width: i32,
        height: i32,
    },
    WorkLimitExceeded(usize),
    SizeOverflow,
}

impl fmt::Display for IndexedDrawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid or unsupported indexed drawing request: {self:?}"
        )
    }
}

impl core::error::Error for IndexedDrawError {}

/// Checked positive dimensions and stride over immutable 8-bit source storage.
#[derive(Clone, Copy, Debug)]
pub struct IndexedSource<'a> {
    data: &'a [u8],
    width: u32,
    height: u32,
    stride: usize,
}

impl<'a> IndexedSource<'a> {
    pub fn new(
        data: &'a [u8],
        width: u32,
        height: u32,
        stride: usize,
    ) -> Result<Self, IndexedDrawError> {
        validate_layout(data.len(), width, height, stride)?;
        Ok(Self {
            data,
            width,
            height,
            stride,
        })
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.data
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    pub const fn stride(&self) -> usize {
        self.stride
    }
}

/// Exclusive destination storage and a validated contained clip.
#[derive(Debug)]
pub struct IndexedTarget<'a> {
    data: &'a mut [u8],
    width: u32,
    height: u32,
    stride: usize,
    clip: IndexedClip,
}

impl<'a> IndexedTarget<'a> {
    pub fn new(
        data: &'a mut [u8],
        width: u32,
        height: u32,
        stride: usize,
        clip: IndexedClip,
    ) -> Result<Self, IndexedDrawError> {
        validate_layout(data.len(), width, height, stride)?;
        if clip.left < 0
            || clip.top < 0
            || clip.right < clip.left
            || clip.bottom < clip.top
            || clip.right > width as i32
            || clip.bottom > height as i32
        {
            return Err(IndexedDrawError::InvalidClip(clip));
        }
        Ok(Self {
            data,
            width,
            height,
            stride,
            clip,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        self.data
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    pub const fn stride(&self) -> usize {
        self.stride
    }

    pub const fn clip(&self) -> IndexedClip {
        self.clip
    }
}

fn validate_layout(
    bytes: usize,
    width: u32,
    height: u32,
    stride: usize,
) -> Result<(), IndexedDrawError> {
    if width == 0 || height == 0 {
        return Err(IndexedDrawError::InvalidDimensions { width, height });
    }
    if width > MAX_INDEXED_AXIS || height > MAX_INDEXED_AXIS {
        return Err(IndexedDrawError::DimensionLimitExceeded { width, height });
    }
    if stride < width as usize {
        return Err(IndexedDrawError::InvalidStride { width, stride });
    }
    if stride > MAX_INDEXED_STORAGE_BYTES {
        return Err(IndexedDrawError::StrideLimitExceeded(stride));
    }
    if bytes > MAX_INDEXED_STORAGE_BYTES {
        return Err(IndexedDrawError::StorageLimitExceeded(bytes));
    }
    checked_start(0, 0, width as usize, height as usize, stride, bytes)?;
    Ok(())
}

fn checked_start(
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    stride: usize,
    bytes: usize,
) -> Result<usize, IndexedDrawError> {
    let start = y
        .checked_mul(stride)
        .and_then(|offset| offset.checked_add(x))
        .ok_or(IndexedDrawError::SizeOverflow)?;
    let needed = (height - 1)
        .checked_mul(stride)
        .and_then(|offset| offset.checked_add(start))
        .and_then(|offset| offset.checked_add(width))
        .ok_or(IndexedDrawError::SizeOverflow)?;
    if needed > bytes {
        return Err(IndexedDrawError::StorageTooShort {
            needed,
            actual: bytes,
        });
    }
    Ok(start)
}

fn validate_source_request(
    source: &IndexedSource<'_>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), IndexedDrawError> {
    let inside = x >= 0
        && y >= 0
        && x.checked_add(width)
            .is_some_and(|right| right <= source.width as i32)
        && y.checked_add(height)
            .is_some_and(|bottom| bottom <= source.height as i32);
    if !inside {
        return Err(IndexedDrawError::SourceOutOfBounds {
            source_x: x,
            source_y: y,
            width,
            height,
        });
    }
    Ok(())
}

/// Copy accepted nonempty clipped rows, skipping zero source bytes.
///
/// Negative extents error; zero extents return false before checking source
/// origins. A positive request's whole source rectangle is checked even when
/// its destination is disjoint. All layout, source and work checks precede any
/// destination write. Nonempty all-zero requests return true without stores.
pub fn draw_indexed_zero_skip(
    target: &mut IndexedTarget<'_>,
    source: &IndexedSource<'_>,
    request: IndexedDrawRequest,
) -> Result<bool, IndexedDrawError> {
    if request.width < 0 || request.height < 0 {
        return Err(IndexedDrawError::NegativeRequestExtents {
            width: request.width,
            height: request.height,
        });
    }
    if request.width == 0 || request.height == 0 {
        return Ok(false);
    }
    validate_source_request(
        source,
        request.source_x,
        request.source_y,
        request.width,
        request.height,
    )?;

    let requested_right = request.dx.wrapping_add(request.width);
    let requested_bottom = request.dy.wrapping_add(request.height);
    let clip = target.clip;
    if clip.right <= request.dx
        || clip.left >= requested_right
        || clip.bottom <= request.dy
        || clip.top >= requested_bottom
    {
        return Ok(false);
    }
    let left = clip.left.max(request.dx);
    let right = clip.right.min(requested_right);
    let top = clip.top.max(request.dy);
    let bottom = clip.bottom.min(requested_bottom);
    if left >= right || top >= bottom {
        return Ok(false);
    }
    let width = (right - left) as usize;
    let height = (bottom - top) as usize;
    let pixels = width
        .checked_mul(height)
        .ok_or(IndexedDrawError::SizeOverflow)?;
    if pixels > MAX_INDEXED_DRAW_PIXELS {
        return Err(IndexedDrawError::WorkLimitExceeded(pixels));
    }
    let source_x = request.source_x.wrapping_add(match request.direction {
        IndexedDirection::Forward => left.wrapping_sub(request.dx),
        IndexedDirection::ReverseX => requested_right.wrapping_sub(right),
    });
    let source_y = request.source_y.wrapping_add(top.wrapping_sub(request.dy));
    validate_source_request(source, source_x, source_y, width as i32, height as i32)?;
    let source_start = checked_start(
        source_x as usize,
        source_y as usize,
        width,
        height,
        source.stride,
        source.data.len(),
    )?;
    let target_start = checked_start(
        left as usize,
        top as usize,
        width,
        height,
        target.stride,
        target.data.len(),
    )?;

    for row in 0..height {
        let source_row = source_start + row * source.stride;
        let target_row = target_start + row * target.stride;
        for column in 0..width {
            let byte = source.data[source_row + column];
            if byte != 0 {
                let target_column = match request.direction {
                    IndexedDirection::Forward => column,
                    IndexedDirection::ReverseX => width - 1 - column,
                };
                target.data[target_row + target_column] = byte;
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    extern crate std;

    use self::std::vec;
    use super::*;

    fn clip(width: i32, height: i32) -> IndexedClip {
        IndexedClip {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        }
    }

    fn request(
        dx: i32,
        dy: i32,
        width: i32,
        height: i32,
        direction: IndexedDirection,
    ) -> IndexedDrawRequest {
        IndexedDrawRequest {
            dx,
            dy,
            width,
            height,
            source_x: 0,
            source_y: 0,
            direction,
        }
    }

    #[test]
    fn forward_skips_zero_preserves_padding_and_copies_all_nonzero_values() {
        let data = [0, 1, 80, 255, 0xa5, 0xa5, 255, 80, 1, 0];
        let source = IndexedSource::new(&data, 4, 2, 6).unwrap();
        let mut storage = [0x5a; 16];
        let mut target = IndexedTarget::new(&mut storage, 5, 2, 8, clip(5, 2)).unwrap();
        assert_eq!(
            draw_indexed_zero_skip(
                &mut target,
                &source,
                request(1, 0, 4, 2, IndexedDirection::Forward)
            ),
            Ok(true)
        );
        assert_eq!(
            target.bytes(),
            &[
                0x5a, 0x5a, 1, 80, 255, 0x5a, 0x5a, 0x5a, 0x5a, 255, 80, 1, 0x5a, 0x5a, 0x5a, 0x5a
            ]
        );
        assert_eq!(source.bytes(), &data);
        assert_eq!(
            (source.width(), source.height(), source.stride()),
            (4, 2, 6)
        );
        assert_eq!(
            (
                target.width(),
                target.height(),
                target.stride(),
                target.clip()
            ),
            (5, 2, 8, clip(5, 2))
        );
    }

    #[test]
    fn reversed_rows_keep_source_order_and_write_destination_backwards() {
        let source = IndexedSource::new(&[0, 1, 80, 255], 4, 1, 4).unwrap();
        let mut storage = [0x5a; 4];
        let mut target = IndexedTarget::new(&mut storage, 4, 1, 4, clip(4, 1)).unwrap();
        assert_eq!(
            draw_indexed_zero_skip(
                &mut target,
                &source,
                request(0, 0, 4, 1, IndexedDirection::ReverseX)
            ),
            Ok(true)
        );
        assert_eq!(target.bytes(), &[255, 80, 1, 0x5a]);
    }

    #[test]
    fn clipping_selects_opposite_source_edges_for_reversed_x() {
        let source = IndexedSource::new(&[1, 2, 3, 4, 5], 5, 1, 5).unwrap();
        for (dx, direction, expected) in [
            (-2, IndexedDirection::Forward, [3, 4, 5, 0x5a]),
            (-2, IndexedDirection::ReverseX, [3, 2, 1, 0x5a]),
            (2, IndexedDirection::Forward, [0x5a, 0x5a, 1, 2]),
            (2, IndexedDirection::ReverseX, [0x5a, 0x5a, 5, 4]),
        ] {
            let mut storage = [0x5a; 4];
            let mut target = IndexedTarget::new(&mut storage, 4, 1, 4, clip(4, 1)).unwrap();
            assert_eq!(
                draw_indexed_zero_skip(&mut target, &source, request(dx, 0, 5, 1, direction)),
                Ok(true)
            );
            assert_eq!(target.bytes(), &expected);
        }
    }

    #[test]
    fn top_clipping_advances_source_rows_for_both_x_directions() {
        let source = IndexedSource::new(&[1, 2, 3, 4, 5, 6, 7, 8, 9], 3, 3, 3).unwrap();
        for (direction, expected) in [
            (IndexedDirection::Forward, [4, 5, 6, 7, 8, 9]),
            (IndexedDirection::ReverseX, [6, 5, 4, 9, 8, 7]),
        ] {
            let mut storage = [0x5a; 6];
            let mut target = IndexedTarget::new(&mut storage, 3, 2, 3, clip(3, 2)).unwrap();
            assert_eq!(
                draw_indexed_zero_skip(&mut target, &source, request(0, -1, 3, 3, direction)),
                Ok(true)
            );
            assert_eq!(target.bytes(), &expected);
        }
    }

    #[test]
    fn uses_explicit_source_origins_and_strides_without_reading_padding() {
        let data = [1, 2, 3, 4, 0xa5, 5, 6, 7, 8, 0xa5, 9, 10, 11, 12];
        let source = IndexedSource::new(&data, 4, 3, 5).unwrap();
        let mut storage = [0x5a; 4];
        let mut target = IndexedTarget::new(&mut storage, 2, 2, 2, clip(2, 2)).unwrap();
        let mut draw = request(0, 0, 2, 2, IndexedDirection::Forward);
        draw.source_x = 1;
        draw.source_y = 1;
        assert_eq!(draw_indexed_zero_skip(&mut target, &source, draw), Ok(true));
        assert_eq!(target.bytes(), &[6, 7, 10, 11]);
    }

    #[test]
    fn all_zero_nonempty_draw_is_accepted_while_empty_clip_is_not() {
        let source = IndexedSource::new(&[0, 0], 2, 1, 2).unwrap();
        for direction in [IndexedDirection::Forward, IndexedDirection::ReverseX] {
            let mut storage = [0x5a; 2];
            let mut target = IndexedTarget::new(&mut storage, 2, 1, 2, clip(2, 1)).unwrap();
            assert_eq!(
                draw_indexed_zero_skip(&mut target, &source, request(0, 0, 2, 1, direction)),
                Ok(true)
            );
            assert_eq!(target.bytes(), &[0x5a; 2]);
        }
        let mut storage = [0x5a; 2];
        let empty = IndexedClip {
            left: 1,
            top: 0,
            right: 1,
            bottom: 1,
        };
        let mut target = IndexedTarget::new(&mut storage, 2, 1, 2, empty).unwrap();
        assert_eq!(
            draw_indexed_zero_skip(
                &mut target,
                &source,
                request(0, 0, 2, 1, IndexedDirection::Forward)
            ),
            Ok(false)
        );
        assert_eq!(target.bytes(), &[0x5a; 2]);
    }

    #[test]
    fn zero_requests_bypass_origins_but_negative_extents_error_without_mutation() {
        let source = IndexedSource::new(&[1], 1, 1, 1).unwrap();
        let mut storage = [0x5a];
        let mut target = IndexedTarget::new(&mut storage, 1, 1, 1, clip(1, 1)).unwrap();
        for (width, height) in [(0, 5), (5, 0), (0, 0)] {
            let mut draw = request(0, 0, width, height, IndexedDirection::Forward);
            draw.source_x = i32::MIN;
            draw.source_y = i32::MAX;
            assert_eq!(
                draw_indexed_zero_skip(&mut target, &source, draw),
                Ok(false)
            );
        }
        for (width, height) in [(-1, 0), (0, -1), (-1, 1), (1, -1), (i32::MIN, 0)] {
            assert_eq!(
                draw_indexed_zero_skip(
                    &mut target,
                    &source,
                    request(0, 0, width, height, IndexedDirection::Forward)
                ),
                Err(IndexedDrawError::NegativeRequestExtents { width, height })
            );
        }
        assert_eq!(target.bytes(), &[0x5a]);
    }

    #[test]
    fn touching_edges_disjoint_positions_and_wrapping_endpoints_return_false() {
        let source = IndexedSource::new(&[1; 4], 2, 2, 2).unwrap();
        let inner = IndexedClip {
            left: 1,
            top: 1,
            right: 4,
            bottom: 4,
        };
        let mut storage = [0x5a; 25];
        let mut target = IndexedTarget::new(&mut storage, 5, 5, 5, inner).unwrap();
        for (dx, dy) in [
            (4, 1),
            (-1, 1),
            (1, 4),
            (1, -1),
            (i32::MAX, 0),
            (i32::MIN, 0),
            (0, i32::MAX),
            (0, i32::MIN),
        ] {
            for direction in [IndexedDirection::Forward, IndexedDirection::ReverseX] {
                assert_eq!(
                    draw_indexed_zero_skip(&mut target, &source, request(dx, dy, 2, 2, direction)),
                    Ok(false)
                );
            }
        }
        assert_eq!(target.bytes(), &[0x5a; 25]);
    }

    #[test]
    fn whole_source_preflight_rejects_hidden_invalid_requests_before_writing() {
        let source = IndexedSource::new(&[1; 9], 3, 3, 3).unwrap();
        let mut storage = [0x5a; 4];
        let mut target = IndexedTarget::new(&mut storage, 2, 2, 2, clip(2, 2)).unwrap();
        for (x, y, width, height) in [
            (-1, 0, 1, 1),
            (0, -1, 1, 1),
            (2, 0, 2, 1),
            (0, 2, 1, 2),
            (i32::MAX, 0, 1, 1),
        ] {
            for dx in [0, i32::MAX] {
                let mut draw = request(dx, 0, width, height, IndexedDirection::Forward);
                draw.source_x = x;
                draw.source_y = y;
                assert_eq!(
                    draw_indexed_zero_skip(&mut target, &source, draw),
                    Err(IndexedDrawError::SourceOutOfBounds {
                        source_x: x,
                        source_y: y,
                        width,
                        height
                    })
                );
            }
        }
        assert_eq!(target.bytes(), &[0x5a; 4]);
    }

    #[test]
    fn validates_layout_limits_and_allows_missing_final_row_padding() {
        let source = IndexedSource::new(&[1; 10], 4, 2, 6).unwrap();
        assert_eq!(source.bytes().len(), 10);
        assert!(matches!(
            IndexedSource::new(&[1; 9], 4, 2, 6),
            Err(IndexedDrawError::StorageTooShort {
                needed: 10,
                actual: 9
            })
        ));
        assert!(matches!(
            IndexedSource::new(&[1], 0, 1, 1),
            Err(IndexedDrawError::InvalidDimensions { .. })
        ));
        assert!(matches!(
            IndexedSource::new(&[1], 4097, 1, 4097),
            Err(IndexedDrawError::DimensionLimitExceeded { .. })
        ));
        assert!(matches!(
            IndexedSource::new(&[1; 4], 2, 2, 1),
            Err(IndexedDrawError::InvalidStride { .. })
        ));
        assert!(matches!(
            IndexedSource::new(&[1], 1, 1, usize::MAX),
            Err(IndexedDrawError::StrideLimitExceeded(_))
        ));
        // Exercise the storage budget without allocating an oversized fixture.
        assert_eq!(
            validate_layout(MAX_INDEXED_STORAGE_BYTES + 1, 1, 1, 1),
            Err(IndexedDrawError::StorageLimitExceeded(
                MAX_INDEXED_STORAGE_BYTES + 1
            ))
        );
        let mut storage = [0x5a; 10];
        let mut target = IndexedTarget::new(&mut storage, 4, 2, 6, clip(4, 2)).unwrap();
        assert_eq!(
            draw_indexed_zero_skip(
                &mut target,
                &source,
                request(0, 0, 4, 2, IndexedDirection::Forward)
            ),
            Ok(true)
        );
        assert_eq!(target.bytes(), &[1, 1, 1, 1, 0x5a, 0x5a, 1, 1, 1, 1]);
    }

    #[test]
    fn rejects_negative_reversed_and_uncontained_clips_without_mutation() {
        for bad in [
            IndexedClip {
                left: -1,
                top: 0,
                right: 2,
                bottom: 2,
            },
            IndexedClip {
                left: 0,
                top: -1,
                right: 2,
                bottom: 2,
            },
            IndexedClip {
                left: 2,
                top: 0,
                right: 1,
                bottom: 2,
            },
            IndexedClip {
                left: 0,
                top: 2,
                right: 2,
                bottom: 1,
            },
            IndexedClip {
                left: 0,
                top: 0,
                right: 3,
                bottom: 2,
            },
            IndexedClip {
                left: 0,
                top: 0,
                right: 2,
                bottom: 3,
            },
        ] {
            let mut storage = [0x5a; 4];
            assert!(
                matches!(IndexedTarget::new(&mut storage, 2, 2, 2, bad), Err(IndexedDrawError::InvalidClip(actual)) if actual == bad)
            );
            assert_eq!(storage, [0x5a; 4]);
        }
    }

    #[test]
    fn work_budget_applies_to_clipped_area_and_failure_preserves_all_storage() {
        let width = 4096_u32;
        let height = 1025_u32;
        let pixels = width as usize * height as usize;
        let source_data = vec![1; pixels];
        let source = IndexedSource::new(&source_data, width, height, width as usize).unwrap();
        let mut storage = vec![0x5a; pixels];
        let mut target = IndexedTarget::new(
            &mut storage,
            width,
            height,
            width as usize,
            clip(width as i32, height as i32),
        )
        .unwrap();
        let draw = request(0, 0, width as i32, height as i32, IndexedDirection::Forward);
        assert_eq!(
            draw_indexed_zero_skip(&mut target, &source, draw),
            Err(IndexedDrawError::WorkLimitExceeded(pixels))
        );
        assert!(target.bytes().iter().all(|byte| *byte == 0x5a));
        // The same whole source request is valid when only one pixel is clipped in.
        let mut pixel = [0x5a];
        let mut small = IndexedTarget::new(&mut pixel, 1, 1, 1, clip(1, 1)).unwrap();
        assert_eq!(draw_indexed_zero_skip(&mut small, &source, draw), Ok(true));
        assert_eq!(small.bytes(), &[1]);
    }
}
