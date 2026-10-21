//!417330 clears one full-width row in38bc (indexed) and38c0 (collision).
//!38ac (material), palette and landscape metadata are retained unchanged.
use super::super::{PreparedMatchResources, homing::StagedTerrain};
use crate::StringErr;
use w2_sim::terrain::{MaskLayout, MonoMaskMut};

pub(super) fn clear_water_row(
    resources: &PreparedMatchResources,
    terrain: &mut StagedTerrain,
    y: i32,
) -> Result<bool, String> {
    clear_row(resources.terrain.mask().layout(), terrain, y)
}

fn clear_row(layout: MaskLayout, terrain: &mut StagedTerrain, y: i32) -> Result<bool, String> {
    // Check every plane before any write, including an out-of-view request.
    if let Some(cluster) = &terrain.cluster
        && (cluster.indexed_stride < usize::from(layout.width())
            || cluster
                .indexed_stride
                .checked_mul(usize::from(layout.height()))
                != Some(cluster.indexed.len()))
    {
        return Err("Environmental terrain has incompatible indexed row extents.".into());
    }
    let mut collision = MonoMaskMut::new(layout, &mut terrain.collision).string_err()?;
    let clip = layout.clip();
    if y < clip.top || y >= clip.bottom {
        return Ok(false);
    }
    for x in clip.left..clip.right {
        collision.set(x, y, 0);
    }
    if let Some(cluster) = &mut terrain.cluster {
        let row = y as usize * cluster.indexed_stride;
        cluster.indexed[row + clip.left as usize..row + clip.right as usize].fill(0);
    }
    Ok(clip.left < clip.right)
}
