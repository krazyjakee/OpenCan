//! Text tiling, grass edges, compact indexed palette, and shared image drawing.
use crate::{Error, HEIGHT, IndexedImage, MonoImage, Theme, WIDTH};
use alloc::vec::Vec;
use w2_render::indexed::{
    IndexedClip, IndexedDirection, IndexedDrawRequest, IndexedSource, IndexedTarget,
    draw_indexed_zero_skip,
};

pub(crate) fn texture(
    image: &mut IndexedImage,
    theme: &Theme,
    checkpoint: &mut impl FnMut() -> Result<(), Error>,
) -> Result<(), Error> {
    for y in 0..HEIGHT {
        checkpoint()?;
        for x in 0..WIDTH {
            if image.pixels[y * WIDTH + x] != 0 {
                image.pixels[y * WIDTH + x] = theme.text.pixels[(y & 255) * 256 + (x & 255)];
            }
        }
    }
    let height = usize::from(theme.grass.height);
    let mut edges = [[0_i32, -1_i32]; 128];
    for (x, edge) in edges.iter_mut().enumerate() {
        let mut first = 0;
        while first < height && theme.grass.get(x as i32, first as i32) == 0 {
            first += 1;
        }
        let mut last = height as i32 - 1;
        while last >= 0 && theme.grass.get(x as i32, last) == 0 {
            last -= 1;
        }
        *edge = [first as i32, last];
    }
    for x in 0..WIDTH as i32 {
        checkpoint()?;
        let mut y = HEIGHT as i32 - 1;
        while y > 0 {
            while y > 0 && image.get(x, y) == 0 {
                y -= 1;
            }
            let bottom = y;
            while y > 0 && image.get(x, y) != 0 {
                y -= 1;
            }
            if y > 0 {
                let half = (bottom - y + 1) / 2;
                let column = x & 63;
                let [first, last] = edges[column as usize];
                for row in 0..height as i32 {
                    if row >= half {
                        break;
                    }
                    if row < first {
                        image.set(x, y + 1 + row, 0);
                    } else if row < last {
                        image.set(x, y + 1 + row, theme.grass.get(column, row));
                    }
                }
            }
            if bottom < HEIGHT as i32 - 1 {
                let half = (bottom - y) / 2;
                let column = (x & 63) + 64;
                let [first, last] = edges[column as usize];
                for row in 0..height as i32 {
                    if row >= half {
                        break;
                    }
                    let source_y = height as i32 - row - 1;
                    if source_y >= last {
                        image.set(x, bottom - row, 0);
                    } else if source_y >= first && source_y < last {
                        image.set(x, bottom - row, theme.grass.get(column, source_y));
                    }
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn blit(
    image: &mut IndexedImage,
    source: &IndexedImage,
    x: i32,
    y: i32,
    reflected: bool,
) -> Result<(), Error> {
    let width = u32::from(image.width);
    let height = u32::from(image.height);
    let mut target = IndexedTarget::new(
        &mut image.pixels,
        width,
        height,
        width as usize,
        IndexedClip {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        },
    )
    .map_err(|_| Error::InvalidImage)?;
    let source = IndexedSource::new(
        &source.pixels,
        u32::from(source.width),
        u32::from(source.height),
        usize::from(source.width),
    )
    .map_err(|_| Error::InvalidImage)?;
    draw_indexed_zero_skip(
        &mut target,
        &source,
        IndexedDrawRequest {
            dx: x,
            dy: y,
            width: source.width() as i32,
            height: source.height() as i32,
            source_x: 0,
            source_y: 0,
            direction: if reflected {
                IndexedDirection::ReverseX
            } else {
                IndexedDirection::Forward
            },
        },
    )
    .map_err(|_| Error::InvalidImage)?;
    Ok(())
}

pub(crate) fn blit_mono(image: &mut MonoImage, source: &IndexedImage, x: i32, y: i32) {
    for sy in 0..i32::from(source.height) {
        for sx in 0..i32::from(source.width) {
            if source.get(sx, sy) != 0 {
                image.set(x + sx, y + sy, true);
            }
        }
    }
}

/// Recovered generic indexed operation3 (403810 case3 -> 403696), also proved
/// by the optimized 8-bit case's row routine401229.
/// Nonzero source pixels copy only into zero destination pixels. Operation1
/// continues to use the shared zero-skip renderer above.
pub(crate) fn blit_into_empty(image: &mut IndexedImage, source: &IndexedImage, x: i32, y: i32) {
    for sy in 0..i32::from(source.height) {
        for sx in 0..i32::from(source.width) {
            let value = source.get(sx, sy);
            if value != 0 && image.get(x + sx, y + sy) == 0 {
                image.set(x + sx, y + sy, value);
            }
        }
    }
}

pub(crate) fn compact(image: &mut IndexedImage, palette: &[[u8; 3]; 256]) -> Vec<[u8; 3]> {
    let mut used = [false; 256];
    for index in &image.pixels {
        used[usize::from(*index)] = true;
    }
    let mut map = [0; 256];
    let mut output = Vec::new();
    for index in 1..256 {
        if used[index] {
            output.push(palette[index]);
            map[index] = output.len() as u8;
        }
    }
    for index in &mut image.pixels {
        *index = map[usize::from(*index)];
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn into_empty_keeps_occupied_pixels_and_transparent_source_with_clipped_coordinates() {
        let source = IndexedImage::new(3, 2, alloc::vec![0, 7, 8, 9, 0, 10]).unwrap();
        let original = source.clone();
        let mut target =
            IndexedImage::new(4, 3, alloc::vec![1, 0, 2, 0, 0, 0, 2, 4, 0, 3, 0, 0]).unwrap();
        blit_into_empty(&mut target, &source, 0, 1);
        assert_eq!(
            target.pixels,
            alloc::vec![1, 0, 2, 0, 0, 7, 2, 4, 9, 3, 10, 0]
        );
        let mut clipped = IndexedImage::new(2, 2, alloc::vec![0;4]).unwrap();
        blit_into_empty(&mut clipped, &source, -1, -1);
        assert_eq!(clipped.pixels, alloc::vec![0, 10, 0, 0]);
        assert_eq!(source, original);
    }
}
