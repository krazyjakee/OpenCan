use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;

/// A borrowed observation of one current registry candidate. The actual owner
/// supplies category/physical identity and preserves registry enumeration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirearmCandidate {
    pub physical_slot: usize,
    pub category: u32,
    pub position: GroundPosition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirearmRay {
    pub origin: GroundPosition,
    /// Original packet convention, passed unchanged to4175c0/424a30.
    pub direction: MotionVelocity,
    pub range_pixels: i32,
    pub collision_mask: u32,
}

/// Original424a30 returns the nearest integer projection, not a silhouette or
/// circle intersection. Its strict ten-pixel guard and category13 eight-pixel
/// half-width differ from every other candidate's sixteen-pixel half-width.
pub fn contact_distance(
    ray: FirearmRay,
    shooter: usize,
    candidates: impl IntoIterator<Item = FirearmCandidate>,
) -> Option<i32> {
    let allowed = ray.collision_mask & 0xff9bffff;
    let origin = GroundPosition::new(
        (ray.origin.x >> 16).wrapping_shl(16),
        (ray.origin.y >> 16).wrapping_shl(16),
    );
    let mut nearest = ray.range_pixels;
    let mut found = None;
    for candidate in candidates {
        if candidate.physical_slot == shooter
            || allowed & 1_u32.wrapping_shl(candidate.category & 31) == 0
        {
            continue;
        }
        let x = candidate.position.x.wrapping_sub(origin.x);
        let y = candidate.position.y.wrapping_sub(origin.y);
        let forward = fixed_mul(y, ray.direction.y).wrapping_add(fixed_mul(x, ray.direction.x));
        let across = fixed_mul(y, ray.direction.x).wrapping_sub(fixed_mul(x, ray.direction.y));
        let half_width = if candidate.category == 13 {
            0x80000
        } else {
            0x100000
        };
        if forward > 0xa0000 && (forward >> 16) < nearest && across.wrapping_abs() < half_width {
            nearest = forward >> 16;
            found = Some(nearest);
        }
    }
    found
}

/// Original4175c0 tests the rounded-down origin BEFORE its first increment;
/// the range endpoint itself is excluded. Fixed positions wrap after each
/// addition. Caller supplies the same staged terrain used by immediate hits.
pub fn terrain_distance<E>(
    ray: FirearmRay,
    mut solid: impl FnMut(i32, i32) -> Result<bool, E>,
) -> Result<Option<i32>, E> {
    if ray.collision_mask & 0x40000 == 0 {
        return Ok(None);
    }
    let mut x = (ray.origin.x >> 16).wrapping_shl(16);
    let mut y = (ray.origin.y >> 16).wrapping_shl(16);
    for distance in 0..ray.range_pixels {
        if solid(x >> 16, y >> 16)? {
            return Ok(Some(distance));
        }
        x = x.wrapping_add(ray.direction.x);
        y = y.wrapping_add(ray.direction.y);
    }
    Ok(None)
}
