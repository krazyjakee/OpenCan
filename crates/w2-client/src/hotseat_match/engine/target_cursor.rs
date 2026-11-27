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

    /// 412d7a..412de7: clamp the Girder cursor with 412740 and test 4127f0
    /// (terrain/worm/object overlap and girder-restrict distance) BEFORE
    /// closing the cursor or sending 411. Invalid clicks return Ok(None) so
    /// the UI keeps the Girder preview open and plays WarningBeep (0x54).
    pub(in crate::hotseat_match) fn clicked_girder_target(
        &self,
        requested: GroundPosition,
    ) -> Result<Option<GroundPosition>, String> {
        use crate::StringErr;
        use w2_sim::terrain_tools::{
            GirderAdmissionWorld, GirderPlacement, GirderVariant, admit_girder, clamp_girder_cursor,
        };
        let slot = self
            .turn
            .active
            .map(super::physical_slot)
            .ok_or("There is no active Girder target owner.")?;
        let variant = GirderVariant::checked(self.controls.girder_variant[slot], 18)
            .ok_or("The selected Girder source image is unavailable.")?;
        let size = self.resources.girder_image(variant)?.size();
        let [x, y] = clamp_girder_cursor([requested.x, requested.y], size);
        let clamped = GroundPosition::new(x, y);
        let bounds = self.resources.terrain.mask().layout();
        let Some(target) =
            w2_sim::homing_weapons::WorldTarget::checked(clamped, bounds.width(), bounds.height())
        else {
            return Ok(None);
        };
        let point = target.point();
        let placement = GirderPlacement::from_target(variant, [point.x, point.y], size)
            .ok_or("The selected Girder source dimensions are invalid.")?;
        struct ReadOnlyAdmission<'a> {
            core: &'a super::MatchCore,
            slot: usize,
        }
        impl GirderAdmissionWorld for ReadOnlyAdmission<'_> {
            type Error = String;
            fn actor_position(&mut self) -> Result<Option<[i32; 2]>, String> {
                Ok(self
                    .core
                    .movement
                    .actors()
                    .get(self.slot)
                    .and_then(Option::as_ref)
                    .map(|actor| {
                        let pos = actor.words().body.contact.landing.position;
                        [pos.x, pos.y]
                    }))
            }
            fn overlaps(&mut self, placement: GirderPlacement) -> Result<bool, String> {
                let rows = super::terrain_tools::girder_scratch(
                    self.core.resources.terrain.mask().rows(),
                    self.core.movement.actors(),
                    &self.core.projectiles,
                    &self.core.deaths.graves,
                    &self.core.resources,
                    &self.core.configuration,
                )?;
                let scratch = w2_sim::terrain::MonoMask::new(
                    self.core.resources.terrain.mask().layout(),
                    &rows,
                )
                .string_err()?;
                super::terrain_tools::girder_overlaps(
                    self.core.resources.girder_image(placement.variant)?,
                    scratch,
                    placement.pixel,
                )
            }
        }
        let admitted = admit_girder(
            &mut ReadOnlyAdmission { core: self, slot },
            placement,
            self.configuration.girder_restrict_word,
        )?;
        Ok(admitted.then_some(point))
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
