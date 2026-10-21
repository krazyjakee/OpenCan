//! Pure ordinary indexed sprite placement from original graphics `0x40ca60`.
//!
//! Coordinates are explicit signed 16.16 words. Center and frame offsets are
//! supplied metadata, without assigning camera ownership or an animation clock.
//! The checked source supplies dimensions; indexed drawing owns clipping/work
//! validation. Other original resource flags and device setup stay outside here.

use crate::indexed::{IndexedDirection, IndexedDrawRequest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpritePlacement {
    pub world_x: i32,
    pub world_y: i32,
    pub center_x: i32,
    pub center_y: i32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub direction: IndexedDirection,
}

/// Return the verified placement arithmetic for caller-checked image geometry.
///
/// This permits RGBA presentation to share the indexed placement contract.
/// The caller supplies the dimensions of its already validated image; this
/// function reads no pixels and makes no allocation or animation decision.
/// Original signed shifts and wrapping words are kept: reversed X subtracts the
/// full width and adds the offset, with no extra one-pixel adjustment, and both
/// directions preserve the source y ordering.
pub fn place_sprite_geometry(
    width: u32,
    height: u32,
    placement: SpritePlacement,
) -> IndexedDrawRequest {
    let width = width as i32;
    let height = height as i32;
    let base_x = placement.center_x.wrapping_add(placement.world_x >> 16);
    let dx = match placement.direction {
        IndexedDirection::Forward => base_x.wrapping_sub(placement.offset_x),
        IndexedDirection::ReverseX => base_x.wrapping_sub(width).wrapping_add(placement.offset_x),
    };
    let dy = placement
        .center_y
        .wrapping_add(placement.world_y >> 16)
        .wrapping_sub(placement.offset_y);
    IndexedDrawRequest {
        dx,
        dy,
        width,
        height,
        source_x: 0,
        source_y: 0,
        direction: placement.direction,
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use self::std::vec;
    use super::*;
    use crate::indexed::{IndexedClip, IndexedSource, IndexedTarget, draw_indexed_zero_skip};

    fn place_indexed_sprite(
        source: &IndexedSource<'_>,
        placement: SpritePlacement,
    ) -> IndexedDrawRequest {
        place_sprite_geometry(source.width(), source.height(), placement)
    }

    fn placement(direction: IndexedDirection) -> SpritePlacement {
        SpritePlacement {
            world_x: 0,
            world_y: 0,
            center_x: 0,
            center_y: 0,
            offset_x: 0,
            offset_y: 0,
            direction,
        }
    }

    #[test]
    fn signed_fractional_coordinates_floor_instead_of_truncating_toward_zero() {
        let source = IndexedSource::new(&[0; 6], 2, 3, 2).unwrap();
        for (word, integer) in [
            (0, 0),
            (1, 0),
            (65535, 0),
            (65536, 1),
            (65537, 1),
            (-1, -1),
            (-65535, -1),
            (-65536, -1),
            (-65537, -2),
            (i32::MAX, 32767),
            (i32::MIN, -32768),
        ] {
            let mut pose = placement(IndexedDirection::Forward);
            pose.world_x = word;
            pose.world_y = word;
            let request = place_indexed_sprite(&source, pose);
            assert_eq!((request.dx, request.dy), (integer, integer));
        }
    }

    #[test]
    fn center_additions_and_offset_operations_preserve_wrapping_i32_words() {
        let source = IndexedSource::new(&[0; 12], 4, 3, 4).unwrap();
        let mut pose = SpritePlacement {
            world_x: 65536,
            world_y: -65536,
            center_x: i32::MAX,
            center_y: i32::MIN,
            offset_x: -1,
            offset_y: 1,
            direction: IndexedDirection::Forward,
        };
        let normal = place_indexed_sprite(&source, pose);
        assert_eq!((normal.dx, normal.dy), (i32::MIN + 1, i32::MAX - 1));
        pose.direction = IndexedDirection::ReverseX;
        let reverse = place_indexed_sprite(&source, pose);
        assert_eq!((reverse.dx, reverse.dy), (i32::MAX - 4, i32::MAX - 1));

        pose = placement(IndexedDirection::Forward);
        pose.offset_x = i32::MIN;
        pose.offset_y = i32::MAX;
        let normal = place_indexed_sprite(&source, pose);
        assert_eq!((normal.dx, normal.dy), (i32::MIN, i32::MIN + 1));
        pose.direction = IndexedDirection::ReverseX;
        assert_eq!(place_indexed_sprite(&source, pose).dx, i32::MAX - 3);
    }

    #[test]
    fn reversed_origin_uses_full_width_and_offset_without_a_plus_one() {
        for (width, expected_x) in [(1_u32, 15), (3, 13), (4096, -4080)] {
            let pixels = vec![0; width as usize];
            let source = IndexedSource::new(&pixels, width, 1, width as usize).unwrap();
            let mut pose = placement(IndexedDirection::ReverseX);
            pose.world_x = 2 * 65536;
            pose.center_x = 10;
            pose.offset_x = 4;
            assert_eq!(place_indexed_sprite(&source, pose).dx, expected_x);
            pose.direction = IndexedDirection::Forward;
            assert_eq!(place_indexed_sprite(&source, pose).dx, 8);
        }
    }

    #[test]
    fn returns_whole_source_geometry_and_preserves_bytes_and_padding() {
        let pixels = [0, 1, 80, 0xa5, 0xa5, 255, 0, 7];
        let source = IndexedSource::new(&pixels, 3, 2, 5).unwrap();
        let request = place_indexed_sprite(&source, placement(IndexedDirection::ReverseX));
        assert_eq!(
            request,
            IndexedDrawRequest {
                dx: -3,
                dy: 0,
                width: 3,
                height: 2,
                source_x: 0,
                source_y: 0,
                direction: IndexedDirection::ReverseX,
            }
        );
        assert_eq!(source.bytes(), &pixels);
        assert_eq!(source.bytes().as_ptr(), pixels.as_ptr());
        assert_eq!(source.stride(), 5);
    }

    #[test]
    fn composed_drawing_places_distinct_indices_and_keeps_zero_and_row_padding() {
        let source = IndexedSource::new(&[0, 1, 80, 255, 0, 7], 3, 2, 3).unwrap();
        for (direction, row1, row2) in [
            (
                IndexedDirection::Forward,
                [0x5a, 0x5a, 1, 80, 0x5a, 0x5a, 0x5a],
                [0x5a, 255, 0x5a, 7, 0x5a, 0x5a, 0x5a],
            ),
            (
                IndexedDirection::ReverseX,
                [80, 1, 0x5a, 0x5a, 0x5a, 0x5a, 0x5a],
                [7, 0x5a, 255, 0x5a, 0x5a, 0x5a, 0x5a],
            ),
        ] {
            let mut pose = placement(direction);
            pose.center_x = 2;
            pose.center_y = 1;
            pose.offset_x = 1;
            let request = place_indexed_sprite(&source, pose);
            let mut pixels = [0x5a; 21];
            let clip = IndexedClip {
                left: 0,
                top: 0,
                right: 5,
                bottom: 3,
            };
            let mut target = IndexedTarget::new(&mut pixels, 5, 3, 7, clip).unwrap();
            assert_eq!(
                draw_indexed_zero_skip(&mut target, &source, request),
                Ok(true)
            );
            assert_eq!(&target.bytes()[..7], &[0x5a; 7]);
            assert_eq!(&target.bytes()[7..14], &row1);
            assert_eq!(&target.bytes()[14..], &row2);
        }
    }

    #[test]
    fn composed_clip_keeps_the_correct_source_edge_for_both_placed_directions() {
        let source = IndexedSource::new(&[0, 1, 80, 255, 0, 7], 3, 2, 3).unwrap();
        for (direction, row1, row2) in [
            (
                IndexedDirection::Forward,
                [0x5a, 0x5a, 1, 0x5a, 0x5a, 0x5a],
                [0x5a, 255, 0x5a, 0x5a, 0x5a, 0x5a],
            ),
            (
                IndexedDirection::ReverseX,
                [0x5a, 1, 0x5a, 0x5a, 0x5a, 0x5a],
                [0x5a, 0x5a, 255, 0x5a, 0x5a, 0x5a],
            ),
        ] {
            let mut pose = placement(direction);
            pose.center_x = 2;
            pose.center_y = 1;
            pose.offset_x = 1;
            let mut pixels = [0x5a; 18];
            let clip = IndexedClip {
                left: 1,
                top: 1,
                right: 3,
                bottom: 3,
            };
            let mut target = IndexedTarget::new(&mut pixels, 4, 3, 6, clip).unwrap();
            assert_eq!(
                draw_indexed_zero_skip(&mut target, &source, place_indexed_sprite(&source, pose)),
                Ok(true)
            );
            assert_eq!(&target.bytes()[..6], &[0x5a; 6]);
            assert_eq!(&target.bytes()[6..12], &row1);
            assert_eq!(&target.bytes()[12..], &row2);
        }
    }
}
