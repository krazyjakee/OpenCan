use crate::objects::Cells;
use crate::{Error, HEIGHT, IndexedImage, MonoImage, Theme, WIDTH};
use alloc::vec::Vec;
use w2_content::generation_random::GenerationRandom;

fn supported(cells: &Cells, mask: &MonoImage, x: i32, y: i32) -> bool {
    mask.get(x + 11, y + 43) && !cells.occupied(x, y, 22, 32)
}
fn search(
    cells: &Cells,
    mask: &MonoImage,
    random: &mut GenerationRandom,
    checkpoint: &mut impl FnMut() -> Result<(), Error>,
) -> Result<Option<[i32; 2]>, Error> {
    for _ in 0..500 {
        checkpoint()?;
        let x = ((random.next_u32() >> 16) % (WIDTH as u32 - 22 - 40) + 20) as i32;
        let initial = ((random.next_u32() >> 16) % (HEIGHT as u32 - 32 - 40) + 20) as i32;
        for y in initial..HEIGHT as i32 - 32 - 20 {
            if supported(cells, mask, x, y) {
                return Ok(Some([x, y]));
            }
        }
        for y in (21..=initial).rev() {
            if supported(cells, mask, x, y) {
                return Ok(Some([x, y]));
            }
        }
    }
    Ok(None)
}

pub(crate) fn place(
    image: &mut IndexedImage,
    masks: &mut [MonoImage; 2],
    cells: &mut Cells,
    theme: &Theme,
    random: &mut GenerationRandom,
    checkpoint: &mut impl FnMut() -> Result<(), Error>,
) -> Result<Vec<[u32; 2]>, Error> {
    let mut points = Vec::new();
    while points.len() < 32 {
        let Some([x, y]) = search(cells, &masks[0], random, checkpoint)? else {
            break;
        };
        cells.reserve(x - 39, y - 34, 100, 100);
        points.push([(x + 11) as u32, (y + 16) as u32]);
    }
    if points.len() < 18 {
        fallback(image, masks, theme, random, &mut points, checkpoint)?;
    }
    Ok(points)
}

fn fallback(
    image: &mut IndexedImage,
    masks: &mut [MonoImage; 2],
    theme: &Theme,
    random: &mut GenerationRandom,
    points: &mut Vec<[u32; 2]>,
    checkpoint: &mut impl FnMut() -> Result<(), Error>,
) -> Result<(), Error> {
    // The fixed masks use the recovered half-pixel circle raster, not libm.
    let (inner, ring) = clearance_masks()?;
    let color = theme.grass.get(128, 0);
    for _ in 0..16_384 {
        if points.len() >= 18 {
            return Ok(());
        }
        checkpoint()?;
        let x = ((random.next_u32() & 0xffff) % (WIDTH as u32 - 130) + 65) as i32;
        let y = ((random.next_u32() & 0xffff) % (HEIGHT as u32 - 130) + 65) as i32;
        if points.iter().any(|point| {
            let dx = x - point[0] as i32;
            let dy = y - point[1] as i32;
            dx * dx + dy * dy < 130 * 130
        }) {
            continue;
        }
        let left = x - 55;
        let top = y - 55;
        for sy in 0..111 {
            for sx in 0..111 {
                if inner.get(sx, sy) {
                    if masks[0].get(left + sx, top + sy) {
                        image.set(left + sx, top + sy, 0);
                    }
                    masks[0].set(left + sx, top + sy, false);
                    masks[1].set(left + sx, top + sy, false);
                }
            }
        }
        for sy in 0..111 {
            for sx in 0..111 {
                if ring.get(sx, sy) && masks[0].get(left + sx, top + sy) {
                    image.set(left + sx, top + sy, color);
                }
            }
        }
        let bridge = &theme.bridges[1];
        let bx = x - i32::from(bridge.width) / 2;
        let by = y - i32::from(bridge.height) / 2 + 24;
        crate::paint::blit_mono(&mut masks[0], bridge, bx, by);
        crate::paint::blit(image, bridge, bx, by, false)?;
        points.push([x as u32, y as u32]);
    }
    if points.len() >= 18 {
        Ok(())
    } else {
        Err(Error::PlacementLimit)
    }
}

fn clearance_masks() -> Result<(MonoImage, MonoImage), Error> {
    let empty = || MonoImage::new(111, 111, alloc::vec![0;111_usize.div_ceil(8)*111]);
    let mut inner = empty()?;
    let mut ring = empty()?;
    clearance_disk(&mut inner, 50, true);
    clearance_disk(&mut ring, 55, true);
    clearance_disk(&mut ring, 50, false);
    Ok((inner, ring))
}

fn clearance_disk(image: &mut MonoImage, radius: u32, value: bool) {
    // 402b20 adds the exact double 0.5 to radius and row, squares, subtracts,
    // SQRTs and truncates. For these fixed radii the difference is the exact
    // small integer r*r+r-y*y-y; isqrt gives the same exclusive x bound.
    // Both loops exclude their upper endpoint. Four stores include the axes.
    let squared = radius * radius + radius;
    for row in 0..radius {
        let extent = (squared - row * row - row).isqrt();
        for column in 0..extent {
            for y in [55 - row as i32, 55 + row as i32] {
                for x in [55 - column as i32, 55 + column as i32] {
                    image.set(x, y, value);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clearance_disks_preserve_half_pixel_exclusive_edges_and_clear_the_inner_ring() {
        let (inner, ring) = clearance_masks().unwrap();
        assert!(inner.get(55, 55));
        assert!(inner.get(104, 55));
        assert!(inner.get(55, 104));
        assert!(!inner.get(105, 55));
        assert!(!inner.get(55, 105));
        assert!(!inner.get(104, 64));
        // The exclusive x bound is observable: do not replace the recovered
        // row raster with a transposition-symmetric analytic circle predicate.
        assert!(inner.get(64, 104));
        assert!(!ring.get(55, 55));
        assert!(ring.get(105, 55));
        assert!(ring.get(109, 55));
        assert!(!ring.get(110, 55));
        assert!(!ring.get(0, 55));
        for y in 0..111 {
            for x in 0..111 {
                assert!(!(inner.get(x, y) && ring.get(x, y)));
                for plane in [&inner, &ring] {
                    assert_eq!(plane.get(x, y), plane.get(110 - x, y));
                    assert_eq!(plane.get(x, y), plane.get(x, 110 - y));
                }
            }
        }
    }
}
