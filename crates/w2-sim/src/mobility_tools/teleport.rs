use super::world::TeleportStateWorld;
use crate::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TeleportState {
    pub clock_180: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeleportVisit {
    pub crossed: bool,
    pub accepted: bool,
    ///Presentation must cut interpolation only for an actual relocation.
    ///Canonical position remains the exact accepted actor coordinate.
    pub discontinuity: bool,
    pub finished: bool,
}

///41c0c0's resource13e presentation phase, borrowed from canonical180. This
///does not change the provider's phase, movement coordinate or fixed tick.
pub const fn teleport_draw_phase(clock_180: i32) -> i32 {
    if clock_180 < 0x8000 {
        clock_180.wrapping_mul(2)
    } else {
        0x10000_i32.wrapping_sub(clock_180).wrapping_mul(2)
    }
}

///421b10 uses its own180 timer, not the provider phase. It attempts the target
///once at the signed8000 crossing, ignoring the placement return for completion.
///A rejected destination therefore does not clobber the last accepted pose.
pub fn visit_teleport_retained<W: TeleportStateWorld>(
    world: &mut W,
    source: usize,
    target: GroundPosition,
    mask_184: u32,
) -> Result<TeleportVisit, W::Error> {
    let clock = world.clock_180(source)?;
    let next = clock.wrapping_add(0x1ca);
    let crossed = clock < 0x8000 && next >= 0x8000;
    let mut accepted = false;
    let mut discontinuity = false;
    if crossed {
        let before = world.view(source)?;
        world.collision_mask(source, mask_184)?;
        accepted = world.try_position(source, target)?;
        world.collision_mask(source, before.mask_7c)?;
        world.clear_teleport_slope(source)?;
        world.actor_update(source)?;
        discontinuity = accepted && world.view(source)?.position != before.position;
    }
    //421b7b publishes the register-held next value BEFORE entry65. A later
    //synchronous entry may change180; there is no snapshot writeback after it.
    world.set_clock_180(source, next)?;
    let finished = next >= 0x10000;
    if finished {
        world.enter(source, 0x65)?;
    }
    Ok(TeleportVisit {
        crossed,
        accepted,
        discontinuity,
        finished,
    })
}
