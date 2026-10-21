use crate::{CELL_HEIGHT, CELL_WIDTH, Error, IndexedImage, MonoImage, Object, Theme};
use alloc::vec::Vec;
use w2_content::generation_random::GenerationRandom;
use w2_sim::fixed_word::checked_fixed_div;

pub(crate) struct Cells {
    pub values: Vec<u8>,
}
impl Cells {
    pub fn new() -> Self {
        Self {
            values: alloc::vec![0;CELL_WIDTH*CELL_HEIGHT],
        }
    }
    pub fn get(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= CELL_WIDTH as i32 || y >= CELL_HEIGHT as i32 {
            0
        } else {
            self.values[y as usize * CELL_WIDTH + x as usize]
        }
    }
    pub fn set(&mut self, x: i32, y: i32, value: u8) {
        if x >= 0 && y >= 0 && x < CELL_WIDTH as i32 && y < CELL_HEIGHT as i32 {
            self.values[y as usize * CELL_WIDTH + x as usize] = value;
        }
    }
    pub fn classify(
        &mut self,
        image: &IndexedImage,
        from: [i32; 2],
        to: [i32; 2],
        checkpoint: &mut impl FnMut() -> Result<(), Error>,
    ) -> Result<(), Error> {
        for y in from[1]..to[1] {
            checkpoint()?;
            for x in from[0]..to[0] {
                let mut count = 0;
                for dy in 0..8 {
                    for dx in 0..8 {
                        count += u32::from(image.get(x * 8 + dx, y * 8 + dy) != 0);
                    }
                }
                self.set(
                    x,
                    y,
                    match count {
                        0 => 0,
                        64 => 2,
                        _ => 1,
                    },
                );
            }
        }
        Ok(())
    }
    pub fn occupied(&self, x: i32, y: i32, width: i32, height: i32) -> bool {
        for cy in y / 8..(y + 7 + height) / 8 {
            for cx in x / 8..(x + 7 + width) / 8 {
                if self.get(cx, cy) != 0 {
                    return true;
                }
            }
        }
        false
    }
    pub fn reserve(&mut self, x: i32, y: i32, width: i32, height: i32) {
        for cy in y / 8..(y + 7 + height) / 8 {
            for cx in x / 8..(x + 7 + width) / 8 {
                self.set(cx, cy, 3);
            }
        }
    }
}

struct Descriptor<'a> {
    object: &'a Object,
    width: usize,
    height: usize,
    requirements: Vec<u8>,
}
fn transform(direction: u8, width: usize, height: usize, u: usize, v: usize) -> [usize; 2] {
    match direction {
        0 => [width - v - 1, u],
        1 => [v, u],
        2 => [u, height - v - 1],
        _ => [u, v],
    }
}
fn descriptor(object: &Object) -> Descriptor<'_> {
    let width = usize::from(object.image.width).div_ceil(8);
    let height = usize::from(object.image.height).div_ceil(8);
    let mut occupancy = alloc::vec![0;width*height];
    for y in 0..height {
        for x in 0..width {
            let mut count = 0;
            for dy in 0..8 {
                for dx in 0..8 {
                    count += usize::from(
                        object.image.get((x * 8 + dx) as i32, (y * 8 + dy) as i32) != 0,
                    );
                }
            }
            occupancy[y * width + x] = match count {
                0 => 0,
                64 => 2,
                _ => 1,
            };
        }
    }
    // 404770 copies to scratch only: there is no erosion/neighbor mutation.
    let mut requirements: Vec<u8> = occupancy
        .iter()
        .map(|value| u8::from(*value == 0))
        .collect();
    let (cross, depth) = if object.direction < 2 {
        (height, width)
    } else {
        (width, height)
    };
    let mut v = depth - 1;
    for _ in 0..((cross + depth) / 16).max(1) {
        if v < 1 {
            break;
        }
        for u in 0..cross {
            let [x, y] = transform(object.direction, width, height, u, v);
            requirements[y * width + x] = if occupancy[y * width + x] == 0 { 1 } else { 2 };
        }
        v -= 1;
    }
    for _ in 0..((cross + depth) / 8).max(1) {
        if v < 1 {
            break;
        }
        for u in 0..cross {
            let [x, y] = transform(object.direction, width, height, u, v);
            requirements[y * width + x] = 1;
        }
        v -= 1;
    }
    Descriptor {
        object,
        width,
        height,
        requirements,
    }
}
fn matches(cells: &Cells, descriptor: &Descriptor<'_>, x: i32, y: i32) -> bool {
    for dy in 0..descriptor.height {
        for dx in 0..descriptor.width {
            let cell = cells.get(x + dx as i32, y + dy as i32);
            let requirement = descriptor.requirements[dy * descriptor.width + dx];
            if cell == 3
                || cell & 0x80 != 0
                || (requirement == 0 && cell != 0)
                || (requirement == 2 && cell != 2)
            {
                return false;
            }
        }
    }
    true
}
fn apply(
    image: &mut IndexedImage,
    masks: &mut [MonoImage; 2],
    cells: &mut Cells,
    descriptor: &Descriptor<'_>,
    x: i32,
    y: i32,
    checkpoint: &mut impl FnMut() -> Result<(), Error>,
) -> Result<(), Error> {
    let object = descriptor.object;
    if object.operation == 0 {
        crate::paint::blit_into_empty(image, &object.image, x * 8, y * 8);
    } else {
        crate::paint::blit(image, &object.image, x * 8, y * 8, false)?;
    }
    if object.first_mask {
        crate::paint::blit_mono(&mut masks[0], &object.image, x * 8, y * 8);
    }
    if object.second_mask {
        crate::paint::blit_mono(&mut masks[1], &object.image, x * 8, y * 8);
    }
    if object.reserve_cells {
        for dy in 0..descriptor.height {
            for dx in 0..descriptor.width {
                cells.set(x + dx as i32, y + dy as i32, 3);
            }
        }
    } else {
        cells.classify(
            image,
            [x, y],
            [x + descriptor.width as i32, y + descriptor.height as i32],
            checkpoint,
        )?;
    }
    Ok(())
}
fn slide(
    image: &mut IndexedImage,
    masks: &mut [MonoImage; 2],
    cells: &mut Cells,
    descriptor: &Descriptor<'_>,
    position: [i32; 2],
    direction: u8,
    checkpoint: &mut impl FnMut() -> Result<(), Error>,
) -> Result<bool, Error> {
    let [mut x, mut y] = position;
    while x >= 0
        && y >= 0
        && x + descriptor.width as i32 <= CELL_WIDTH as i32
        && y + descriptor.height as i32 <= CELL_HEIGHT as i32
    {
        checkpoint()?;
        if matches(cells, descriptor, x, y) {
            apply(image, masks, cells, descriptor, x, y, checkpoint)?;
            return Ok(true);
        }
        match direction {
            0 => x -= 1,
            1 => x += 1,
            2 => y -= 1,
            _ => y += 1,
        }
    }
    Ok(false)
}

pub(crate) fn decorate(
    image: &mut IndexedImage,
    masks: &mut [MonoImage; 2],
    cells: &mut Cells,
    theme: &Theme,
    amount: u8,
    random: &mut GenerationRandom,
    checkpoint: &mut impl FnMut() -> Result<(), Error>,
) -> Result<(), Error> {
    let attempts = usize::from(amount) * 32 / 100;
    if attempts == 0 || theme.objects.is_empty() {
        return Ok(());
    }
    let total = theme
        .objects
        .iter()
        .fold(0i32, |sum, object| sum.wrapping_add(object.weight as i32));
    let mut sum = 0i32;
    let mut intervals = Vec::new();
    for object in &theme.objects {
        let start = checked_fixed_div(sum, total).map_err(|_| Error::Arithmetic)?;
        sum = sum.wrapping_add(object.weight as i32);
        let end = checked_fixed_div(sum, total).map_err(|_| Error::Arithmetic)?;
        intervals.push((start, end));
    }
    let descriptors: Vec<_> = theme.objects.iter().map(descriptor).collect();
    cells.classify(
        image,
        [0, 0],
        [CELL_WIDTH as i32, CELL_HEIGHT as i32],
        checkpoint,
    )?;
    for _ in 0..attempts {
        checkpoint()?;
        let choice = (random.next_u32() & 0xffff) as i32;
        let index = intervals
            .iter()
            .position(|(start, end)| *start <= choice && choice < *end)
            .unwrap_or(0);
        let descriptor = &descriptors[index];
        for _ in 0..16 {
            let x = (random.next_u32() & 0xffff) as usize % (CELL_WIDTH - descriptor.width);
            let y = (random.next_u32() & 0xffff) as usize % (CELL_HEIGHT - descriptor.height);
            if slide(
                image,
                masks,
                cells,
                descriptor,
                [x as i32, y as i32],
                descriptor.object.direction,
                checkpoint,
            )? || slide(
                image,
                masks,
                cells,
                descriptor,
                [x as i32, y as i32],
                descriptor.object.direction ^ 1,
                checkpoint,
            )? {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovered_direction_maps_preserve_descriptor_axes_and_attachment_rows() {
        assert_eq!(transform(0, 4, 3, 1, 2), [1, 1]);
        assert_eq!(transform(1, 4, 3, 1, 2), [2, 1]);
        assert_eq!(transform(2, 4, 3, 1, 2), [1, 0]);
        assert_eq!(transform(3, 4, 3, 1, 2), [1, 2]);
        for direction in 0..4 {
            let object = Object {
                weight: 1,
                operation: 1,
                second_mask: false,
                first_mask: false,
                reserve_cells: false,
                direction,
                image: IndexedImage::new(32, 24, alloc::vec![1;32*24]).unwrap(),
            };
            let d = descriptor(&object);
            let expected = match direction {
                0 => alloc::vec![2, 1, 0, 0, 2, 1, 0, 0, 2, 1, 0, 0],
                1 => alloc::vec![0, 0, 1, 2, 0, 0, 1, 2, 0, 0, 1, 2],
                2 => alloc::vec![2, 2, 2, 2, 1, 1, 1, 1, 0, 0, 0, 0],
                _ => alloc::vec![0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2],
            };
            assert_eq!(d.requirements, expected);
            assert_eq!(d.object.image.pixels, alloc::vec![1;32*24]);
        }
    }
    #[test]
    fn whole_cell_reclassification_replaces_reservations_before_actor_placement() {
        let image = IndexedImage::new(1920, 696, alloc::vec![0;1920*696]).unwrap();
        let mut cells = Cells::new();
        cells.set(10, 10, 0x80 | 3);
        cells
            .classify(&image, [10, 10], [11, 11], &mut || Ok(()))
            .unwrap();
        assert_eq!(cells.get(10, 10), 0);
        cells.reserve(80, 80, 8, 8);
        assert_eq!(cells.get(10, 10), 3);
        assert!(cells.occupied(80, 80, 8, 8));
        assert_eq!(cells.get(-1, 0), 0);
    }
}
