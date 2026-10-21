//! Original 412970 mouse-target search. The caller lends the real placement
//! query; probing never moves an actor or admits a command by itself.
use w2_sim::ground_step::GroundPosition;

impl super::MatchCore {
    pub(in crate::hotseat_match) fn checked_human_target(
        &self,
        point: GroundPosition,
    ) -> Option<w2_sim::homing_weapons::WorldTarget> {
        let slot = self.turn.active.map(super::physical_slot)?;
        let index = self.controls.selected_profile(slot)?;
        let image = self.resources.terrain.mask().layout();
        if self.configuration.weapons[index].id.value() == 32 {
            checked_teleport_target(&self.resources, point)
        } else {
            w2_sim::homing_weapons::WorldTarget::checked(point, image.width(), image.height())
        }
    }
    ///412aa0 invokes412970 only for the clicked physical32 Teleport target.
    ///7d1 queries FC with417ea0's184 mask846600, then restores the actor.
    ///The immutable query returns that same result without temporary writes.
    pub(in crate::hotseat_match) fn clicked_teleport_target(
        &self,
        requested: GroundPosition,
    ) -> Result<Option<GroundPosition>, String> {
        let slot = self
            .turn
            .active
            .map(super::physical_slot)
            .ok_or("There is no active clicked-target owner.")?;
        let actor = self.movement.actors()[slot]
            .as_ref()
            .ok_or("The clicked-target actor is unavailable.")?;
        let registry = super::constraint_host::PositionRegistry::build_actors(
            self.movement.actors(),
            &self.resources,
            &self.configuration,
            &self.projectiles,
            &self.deaths.graves,
            self.resources.terrain.mask().rows(),
            slot,
            0x846600,
        )?;
        let baseline = actor.words().body.contact.landing.position;
        vertical_free_point(
            requested,
            self.resources.terrain.opaque_scalar() != 0,
            |point| {
                registry
                    .blocked(baseline, point, None)
                    .map(|blocked| !blocked)
            },
        )
    }
}

///Keep the existing image domain for numeric controls. Original clicked32
///also admits integer search results up to31px outside its open cursor range.
///The accepted original411 packs signed16 coordinates; no replay tag changes.
pub(in crate::hotseat_match) fn checked_teleport_target(
    resources: &super::PreparedMatchResources,
    point: GroundPosition,
) -> Option<w2_sim::homing_weapons::WorldTarget> {
    use w2_sim::homing_weapons::WorldTarget;
    let image = resources.terrain.mask().layout();
    if let Some(target) = WorldTarget::checked(point, image.width(), image.height()) {
        return Some(target);
    }
    let top = if resources.terrain.opaque_scalar() == 0 {
        -287
    } else {
        0
    };
    let x = point.x >> 16;
    let y = point.y >> 16;
    (point.x & 0xffff == 0
        && point.y & 0xffff == 0
        && x >= 0
        && x <= i32::from(image.width()) - 8
        && y >= top
        && y <= i32::from(image.height()) + 7)
        .then(|| {
            WorldTarget::from_original_packet(u32::from(x as u16) | (u32::from(y as u16) << 16))
        })
}

pub(super) fn vertical_free_point<E>(
    requested: GroundPosition,
    cavern: bool,
    mut free: impl FnMut(GroundPosition) -> Result<bool, E>,
) -> Result<Option<GroundPosition>, E> {
    let x = requested.x >> 16;
    let y = requested.y >> 16;
    let point = |y: i32| GroundPosition::new(x.wrapping_shl(16), y.wrapping_shl(16));
    if free(point(y))? {
        return Ok(Some(point(y)));
    }
    for offset in 1..32 {
        let candidate = y.wrapping_sub(offset);
        if cavern && candidate < 8 {
            break;
        }
        if free(point(candidate))? {
            return Ok(Some(point(candidate)));
        }
    }
    for offset in 1..32 {
        let candidate = y.wrapping_add(offset);
        if free(point(candidate))? {
            return Ok(Some(point(candidate)));
        }
    }
    Ok(None)
}
