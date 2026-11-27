//!424f20 uses43eef0/43ef30 mode1: copy nonzero source pixels. The collision
//!destination converts nonzero indexed values to set bits; the indexed plane
//!keeps their checked registered indices. This operation is not admission.
use super::super::{PreparedMatchResources, homing::StagedTerrain};
use super::GirderPlane;
use crate::StringErr;
use w2_sim::{
    terrain::{MonoMask, MonoMaskMut},
    terrain_tools::GirderVariant,
};

///4127f0's final mode5 query reads nonzero source pixels against the scratch
///collision image. Transparent holes do not occupy their bounding rectangle.
///The caller supplies the scratch AFTER the exact registry raster stage.
pub(in crate::hotseat_match::engine) fn overlaps(
    image: &super::PreparedGirderImage,
    scratch: MonoMask<'_>,
    pixel: [i32; 2],
) -> Result<bool, String> {
    let rows = image.indices()?;
    let [width, height] = image.size();
    if rows.len() != width as usize * height as usize {
        return Err("Girder source indices have incompatible dimensions.".to_owned());
    }
    for y in 0..height {
        for x in 0..width {
            if rows[y as usize * width as usize + x as usize] != 0
                && scratch.get(pixel[0].wrapping_add(x), pixel[1].wrapping_add(y)) != 0
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub(in crate::hotseat_match::engine) fn apply_plane(
    resources: &PreparedMatchResources,
    terrain: &mut StagedTerrain,
    plane: GirderPlane,
    variant: GirderVariant,
    pixel: [i32; 2],
) -> Result<(), String> {
    let image = resources.girder_image(variant)?;
    let rows = image.indices()?;
    let [width, height] = image.size();
    let layout = resources.terrain.mask().layout();
    let clip = layout.clip();
    if rows.len() != width as usize * height as usize {
        return Err("Girder source indices have incompatible dimensions.".to_owned());
    }
    match plane {
        GirderPlane::Holder => {
            let mut collision = MonoMaskMut::new(layout, &mut terrain.collision).string_err()?;
            for y in 0..height {
                for x in 0..width {
                    if rows[y as usize * width as usize + x as usize] == 0 {
                        continue;
                    }
                    let px = pixel[0].wrapping_add(x);
                    let py = pixel[1].wrapping_add(y);
                    if px >= clip.left && py >= clip.top && px < clip.right && py < clip.bottom {
                        collision.set(px, py, 1);
                    }
                }
            }
        }
        GirderPlane::Primary => {
            let cluster = terrain
                .cluster
                .as_mut()
                .ok_or("Girder requires the indexed terrain destination.")?;
            if cluster.indexed_stride < usize::from(layout.width())
                || cluster.indexed.len() != cluster.indexed_stride * usize::from(layout.height())
            {
                return Err("Girder destination indices have incompatible dimensions.".to_owned());
            }
            for y in 0..height {
                for x in 0..width {
                    let value = rows[y as usize * width as usize + x as usize];
                    if value == 0 {
                        continue;
                    }
                    let px = pixel[0].wrapping_add(x);
                    let py = pixel[1].wrapping_add(y);
                    if px >= clip.left && py >= clip.top && px < clip.right && py < clip.bottom {
                        cluster.indexed[py as usize * cluster.indexed_stride + px as usize] = value;
                    }
                }
            }
        }
    }
    Ok(())
}
