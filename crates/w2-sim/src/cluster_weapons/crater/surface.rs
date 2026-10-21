//! Borrowed terrain planes for the recovered crater compositor. The host
//! retains the checked LND images and theme samples; this kernel owns no assets.
use super::{ClusterCraterPlan, CraterBank};
use crate::ground_step::GroundPosition;
use crate::raster::draw_mono_disc;
use crate::terrain::{MaskLayout, MonoMaskMut};

// Largest4173a0 bank: radius100, allocation211 square, aligned mono stride28.
const BANK_BYTES: usize = 28 * 211;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraterSurfaceError {
    DifferentPlanes,
    IndexedStride,
    IndexedLength,
}

/// The three world images passed by416c90:38bc indexed pixels,38c0 collision,
/// and38ac the independently mutable second LND mono plane. Soil is the256²
/// indexed theme tile; grass is the already checked palette sample at(128,0).
/// Neither mono plane can be reconstructed from the other after a crater.
pub struct ClusterCraterSurface<'a> {
    collision: MonoMaskMut<'a>,
    material: MonoMaskMut<'a>,
    indexed: &'a mut [u8],
    indexed_stride: usize,
    soil: &'a [u8; 256 * 256],
    grass: u8,
}

impl<'a> ClusterCraterSurface<'a> {
    /// Check every extent before mutation. Mono strides may differ, while
    /// dimensions and clips must describe the same world pixels.
    pub fn new(
        collision: MonoMaskMut<'a>,
        material: MonoMaskMut<'a>,
        indexed: &'a mut [u8],
        indexed_stride: usize,
        soil: &'a [u8; 256 * 256],
        grass: u8,
    ) -> Result<Self, CraterSurfaceError> {
        let a = collision.as_mask().layout();
        let b = material.as_mask().layout();
        if a.width() != b.width() || a.height() != b.height() || a.clip() != b.clip() {
            return Err(CraterSurfaceError::DifferentPlanes);
        }
        if indexed_stride < usize::from(a.width()) {
            return Err(CraterSurfaceError::IndexedStride);
        }
        if indexed_stride.checked_mul(usize::from(a.height())) != Some(indexed.len()) {
            return Err(CraterSurfaceError::IndexedLength);
        }
        Ok(Self {
            collision,
            material,
            indexed,
            indexed_stride,
            soil,
            grass,
        })
    }

    ///417040's complete ordered composition.4021bd first clears the extra
    /// material disc at high powers;401b17 then paints the primary disc and
    /// clears collision;402044 paints the paired ring only on surviving
    /// collision. The original dirty/backup services remain host-owned.
    pub fn apply(&mut self, origin: GroundPosition, power: i32) -> ClusterCraterPlan {
        let plan = ClusterCraterPlan::for_power(power);
        self.clear_extra(origin, power);
        self.visit_bank(origin, plan.primary, false, Self::primary_pixel);
        self.visit_bank(origin, plan.primary, true, Self::ring_pixel);
        plan
    }

    fn primary_pixel(&mut self, x: i32, y: i32) {
        let offset = y as usize * self.indexed_stride + x as usize;
        if self.material.get(x, y) != 0 {
            self.indexed[offset] = self.soil[((y as usize & 255) << 8) + (x as usize & 255)];
        } else if self.collision.get(x, y) != 0 {
            self.indexed[offset] = 0;
        }
        //40201c..402020 applies AND-NOT to38c0, independently of the
        // material/soil decision. It never copies38ac back into collision.
        self.collision.set(x, y, 0);
    }

    fn ring_pixel(&mut self, x: i32, y: i32) {
        if self.collision.get(x, y) != 0 {
            self.indexed[y as usize * self.indexed_stride + x as usize] = self.grass;
        }
    }

    fn extra_pixel(&mut self, x: i32, y: i32) {
        self.indexed[y as usize * self.indexed_stride + x as usize] = 0;
        self.material.set(x, y, 0);
    }

    /// Complete4021bd operation, applied only at power75 and above. Clear the
    /// indexed image and38ac under the extra bank. It deliberately leaves38c0
    /// unchanged; the following primary operation has separate plane algebra.
    pub fn clear_extra(&mut self, origin: GroundPosition, power: i32) -> Option<CraterBank> {
        let bank = ClusterCraterPlan::for_power(power).extra?;
        self.visit_bank(origin, bank, false, Self::extra_pixel);
        Some(bank)
    }

    fn visit_bank(
        &mut self,
        origin: GroundPosition,
        bank: CraterBank,
        ring: bool,
        pixel: fn(&mut Self, i32, i32),
    ) {
        let mut rows = [0; BANK_BYTES];
        let layout = MaskLayout::aligned(bank.side as u16, bank.side as u16)
            .expect("bounded procedural crater bank");
        let mut mask = MonoMaskMut::new(layout, &mut rows[..layout.storage_bytes()])
            .expect("complete stack bank storage");
        draw_mono_disc(
            &mut mask,
            bank.center,
            bank.center,
            bank.radius + if ring { 5 } else { 0 },
            1,
        )
        .expect("procedural radius is at most100");
        if ring {
            draw_mono_disc(&mut mask, bank.center, bank.center, bank.radius, 0)
                .expect("procedural radius is at most100");
        }
        let left = (origin.x >> 16).wrapping_sub(bank.center);
        let top = (origin.y >> 16).wrapping_sub(bank.center);
        let clip = self.collision.as_mask().layout().clip();
        for by in 0..bank.side {
            let y = top.wrapping_add(by);
            if y < clip.top || y >= clip.bottom {
                continue;
            }
            for bx in 0..bank.side {
                let x = left.wrapping_add(bx);
                if x < clip.left || x >= clip.right || mask.get(bx, by) == 0 {
                    continue;
                }
                pixel(self, x, y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::ClipRect;

    #[test]
    fn primary_keeps_distinct_material_collision_and_empty_pixel_branches_and_ring_only_paints() {
        let layout = MaskLayout::packed(32, 32).unwrap();
        let mut collision = [0; 128];
        let mut material = [0; 128];
        let mut pixels = [7; 1024];
        let mut soil = [9; 65536];
        soil[16 * 256 + 17] = 23;
        let mut collision = MonoMaskMut::new(layout, &mut collision).unwrap();
        let mut material = MonoMaskMut::new(layout, &mut material).unwrap();
        collision.set(16, 16, 1);
        material.set(17, 16, 1);
        collision.set(18, 16, 1);
        material.set(18, 16, 1);
        collision.set(24, 16, 1);
        let mut surface =
            ClusterCraterSurface::new(collision, material, &mut pixels, 32, &soil, 0).unwrap();
        surface.apply(GroundPosition::new(16 << 16, 16 << 16), 0);
        assert_eq!(&surface.indexed[16 * 32 + 16..16 * 32 + 20], &[0, 23, 9, 7]);
        for x in 16..20 {
            assert_eq!(surface.collision.get(x, 16), 0);
        }
        assert_eq!(surface.material.get(17, 16), 1);
        assert_eq!(surface.material.get(18, 16), 1);
        // A transparent grass sample may leave a solid collision pixel. The
        // ring never derives either mono plane from alpha or the colour.
        assert_eq!(surface.indexed[16 * 32 + 24], 0);
        assert_eq!(surface.collision.get(24, 16), 1);
        assert_eq!(surface.material.get(24, 16), 0);
    }

    #[test]
    fn high_power_extra_disc_leaves_a_separate_soil_annulus_and_grass_ring() {
        let layout = MaskLayout::packed(128, 128).unwrap();
        let mut collision = [0xff; 2048];
        let mut material = [0xff; 2048];
        let mut pixels = [7; 128 * 128];
        let soil = [9; 65536];
        let mut surface = ClusterCraterSurface::new(
            MonoMaskMut::new(layout, &mut collision).unwrap(),
            MonoMaskMut::new(layout, &mut material).unwrap(),
            &mut pixels,
            128,
            &soil,
            11,
        )
        .unwrap();
        let plan = surface.apply(GroundPosition { x: 0, y: 0 }, 75);
        assert_eq!(plan.extra.unwrap().radius, 56);
        assert_eq!(plan.primary.radius, 74);
        for (x, color, solid, material) in [
            (0, 0, 0, 0),
            (55, 0, 0, 0),
            (56, 9, 0, 1),
            (73, 9, 0, 1),
            (74, 11, 1, 1),
            (78, 11, 1, 1),
            (79, 7, 1, 1),
        ] {
            assert_eq!(surface.indexed[x], color, "x{x}");
            assert_eq!(surface.collision.get(x as i32, 0), solid, "x{x}");
            assert_eq!(surface.material.get(x as i32, 0), material, "x{x}");
        }
        // A later ordinary crater consumes the retained independent plane;
        // material already erased by the high-power pass must stay erased.
        surface.apply(GroundPosition { x: 0, y: 0 }, 0);
        assert_eq!(surface.indexed[0], 0);
        assert_eq!(surface.material.get(0, 0), 0);
        assert_eq!(surface.material.get(60, 0), 1);
    }

    #[test]
    fn extra_pass_clears_color_and_second_plane_but_never_collision_or_padding() {
        let layout = MaskLayout::aligned(13, 3).unwrap();
        let mut collision = [0xff; 12];
        let mut material = [0xff; 12];
        let mut indexed = [7; 48];
        let soil = [9; 256 * 256];
        let mut surface = ClusterCraterSurface::new(
            MonoMaskMut::new(layout, &mut collision).unwrap(),
            MonoMaskMut::new(layout, &mut material).unwrap(),
            &mut indexed,
            16,
            &soil,
            11,
        )
        .unwrap();
        let origin = GroundPosition::new(6 << 16, 1 << 16);
        assert_eq!(surface.clear_extra(origin, 74), None);
        assert!(surface.indexed.iter().all(|value| *value == 7));
        assert_eq!(surface.clear_extra(origin, 75).unwrap().index, 8);
        assert_eq!(surface.collision.as_mask().rows(), &[0xff; 12]);
        assert_eq!(
            surface.material.as_mask().rows(),
            &[
                0, 0xe0, 0xff, 0xff, 0, 0xe0, 0xff, 0xff, 0, 0xe0, 0xff, 0xff
            ]
        );
        for row in surface.indexed.as_chunks::<16>().0 {
            assert_eq!(&row[..13], &[0; 13]);
            assert_eq!(&row[13..], &[7; 3]);
        }
    }

    #[test]
    fn extra_pass_honors_signed_clip_and_extreme_wrapping_center_without_touching_neighbors() {
        let layout = MaskLayout::packed(9, 3)
            .unwrap()
            .with_clip(ClipRect {
                left: 1,
                top: 1,
                right: 8,
                bottom: 2,
            })
            .unwrap();
        let mut collision = [0xa5; 6];
        let mut material = [0xff; 6];
        let mut indexed = [7; 27];
        let soil = [9; 256 * 256];
        let mut surface = ClusterCraterSurface::new(
            MonoMaskMut::new(layout, &mut collision).unwrap(),
            MonoMaskMut::new(layout, &mut material).unwrap(),
            &mut indexed,
            9,
            &soil,
            11,
        )
        .unwrap();
        for x in [i32::MIN, i32::MAX] {
            surface.clear_extra(GroundPosition { x, y: 0 }, 100);
        }
        assert_eq!(surface.material.as_mask().rows(), &[0xff; 6]);
        surface.clear_extra(GroundPosition { x: -1, y: -1 }, 100);
        assert_eq!(
            surface.material.as_mask().rows(),
            &[0xff, 0xff, 1, 0xff, 0xff, 0xff]
        );
        assert_eq!(&surface.indexed[..9], &[7; 9]);
        assert_eq!(&surface.indexed[9..18], &[7, 0, 0, 0, 0, 0, 0, 0, 7]);
        assert_eq!(&surface.indexed[18..], &[7; 9]);
        assert_eq!(surface.collision.as_mask().rows(), &[0xa5; 6]);
    }

    #[test]
    fn malformed_color_and_plane_extents_fail_before_any_write() {
        let layout = MaskLayout::packed(9, 3).unwrap();
        let other = MaskLayout::packed(8, 3).unwrap();
        let mut collision = [0xa5; 6];
        let mut material = [0x5a; 6];
        let mut indexed = [7; 27];
        let soil = [9; 256 * 256];
        assert!(matches!(
            ClusterCraterSurface::new(
                MonoMaskMut::new(layout, &mut collision).unwrap(),
                MonoMaskMut::new(other, &mut material[..3]).unwrap(),
                &mut indexed,
                9,
                &soil,
                11
            ),
            Err(CraterSurfaceError::DifferentPlanes)
        ));
        assert!(matches!(
            ClusterCraterSurface::new(
                MonoMaskMut::new(layout, &mut collision).unwrap(),
                MonoMaskMut::new(layout, &mut material).unwrap(),
                &mut indexed,
                8,
                &soil,
                11
            ),
            Err(CraterSurfaceError::IndexedStride)
        ));
        assert!(matches!(
            ClusterCraterSurface::new(
                MonoMaskMut::new(layout, &mut collision).unwrap(),
                MonoMaskMut::new(layout, &mut material).unwrap(),
                &mut indexed[..26],
                9,
                &soil,
                11
            ),
            Err(CraterSurfaceError::IndexedLength)
        ));
        assert_eq!(collision, [0xa5; 6]);
        assert_eq!(material, [0x5a; 6]);
        assert_eq!(indexed, [7; 27]);
    }
}
