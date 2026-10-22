//! Concrete logical-mask contacts for the ordinary worm/projectile registry.

use super::{BallisticBody, ContactBody, ProjectileContacts};
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::overlap::{MonoStamp, StampError, nonzero_overlap};
use crate::terrain::MonoMask;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionActor {
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
    pub category: u8,
    pub enabled: bool,
    /// Actor mode (`+0x8c`), mass (`+0x94`) and tangent (`+0xbc`), which the
    /// contacted worm's `418d30`/`414330` read.
    pub mode_8c: u32,
    pub mass_94: i32,
    pub tangent_bc: i32,
}

/// A tick-local view of the actual movement actors. Contact response writes
/// back to these same physical slots; the enclosing transaction commits them.
/// Baseline overlaps are excluded for a complete physics visit, so a grenade
/// can leave its firing worm without colliding with it on its first sweep.
pub struct MatchContacts<'a, const N: usize> {
    terrain: MonoMask<'a>,
    worm: MonoMask<'a>,
    worm_offset: (i32, i32),
    projectile: MonoStamp<'a>,
    pub actors: [Option<CollisionActor>; N],
    excluded: [bool; N],
}

impl<'a, const N: usize> MatchContacts<'a, N> {
    pub fn new(
        terrain: MonoMask<'a>,
        worm: MonoMask<'a>,
        worm_offset: (i32, i32),
        projectile: MonoMask<'a>,
        projectile_offset: (i32, i32),
        actors: [Option<CollisionActor>; N],
    ) -> Result<Self, StampError> {
        Ok(Self {
            terrain,
            worm,
            worm_offset,
            projectile: MonoStamp::new(
                projectile,
                i32::from(projectile.layout().width()),
                i32::from(projectile.layout().height()),
                projectile_offset.0.wrapping_neg(),
                projectile_offset.1.wrapping_neg(),
            )?,
            actors,
            excluded: [false; N],
        })
    }

    ///Select the current registered body's checked holder while retaining the
    ///same live actors and their synchronous contact velocity writes.
    pub fn set_projectile(
        &mut self,
        mask: MonoMask<'a>,
        offset: (i32, i32),
    ) -> Result<(), StampError> {
        self.projectile = MonoStamp::new(
            mask,
            i32::from(mask.layout().width()),
            i32::from(mask.layout().height()),
            offset.0.wrapping_neg(),
            offset.1.wrapping_neg(),
        )?;
        self.excluded = [false; N];
        Ok(())
    }

    /// Leave one actor out of later queries until the next `prepare` or
    /// footprint change, as a baseline overlap is left out of a visit.
    pub fn exclude(&mut self, slot: usize) {
        if let Some(excluded) = self.excluded.get_mut(slot) {
            *excluded = true;
        }
    }

    fn overlaps_actor(&self, position: GroundPosition, actor: CollisionActor) -> bool {
        let actor_x = (actor.position.x >> 16).wrapping_add(self.worm_offset.0);
        let actor_y = (actor.position.y >> 16).wrapping_add(self.worm_offset.1);
        nonzero_overlap(
            &self.worm,
            &self.projectile,
            (position.x >> 16).wrapping_sub(actor_x),
            (position.y >> 16).wrapping_sub(actor_y),
        )
    }
    /// Query the SAME registry/footprints against the caller's current staged
    /// collision plane. No query retains this borrow across a synchronous hit.
    pub fn query_on(
        &mut self,
        body: &BallisticBody,
        position: GroundPosition,
        terrain: MonoMask<'_>,
    ) -> Result<Option<ContactBody>, core::convert::Infallible> {
        // Original registry searches categories first, then physical bucket
        // slots including holes. Terrain occupies its actual category18.
        for category in 0..32_u8 {
            if body.collision_mask & (1_u32 << category) == 0 {
                continue;
            }
            for (slot, actor) in self.actors.iter().enumerate() {
                if let Some(actor) = actor
                    && actor.enabled
                    && actor.category == category
                    && !self.excluded[slot]
                    && self.overlaps_actor(position, *actor)
                {
                    return Ok(Some(ContactBody {
                        slot,
                        category,
                        velocity: actor.velocity,
                    }));
                }
            }
            if category == 18
                && nonzero_overlap(
                    &terrain,
                    &self.projectile,
                    position.x >> 16,
                    position.y >> 16,
                )
            {
                return Ok(Some(ContactBody {
                    slot: N,
                    category,
                    velocity: MotionVelocity { x: 0, y: 0 },
                }));
            }
        }
        Ok(None)
    }
}

impl<const N: usize> ProjectileContacts for MatchContacts<'_, N> {
    type Error = core::convert::Infallible;

    fn prepare(&mut self, body: &BallisticBody) -> Result<(), Self::Error> {
        self.excluded = core::array::from_fn(|slot| {
            self.actors[slot]
                .is_some_and(|actor| actor.enabled && self.overlaps_actor(body.position, actor))
        });
        Ok(())
    }

    fn query(
        &mut self,
        body: &BallisticBody,
        position: GroundPosition,
    ) -> Result<Option<ContactBody>, Self::Error> {
        self.query_on(body, position, self.terrain)
    }

    fn set_contact_velocity(&mut self, slot: usize, velocity: MotionVelocity) {
        if let Some(Some(actor)) = self.actors.get_mut(slot) {
            actor.velocity = velocity;
        }
    }

    fn contacted_worm(&self, hit: &ContactBody) -> Option<crate::moving_contact::ContactedWorm> {
        let actor = self.actors.get(hit.slot)?.as_ref()?;
        Some(crate::moving_contact::ContactedWorm {
            mode: actor.mode_8c,
            position: actor.position,
            body: crate::moving_contact::MovingBody {
                velocity: actor.velocity,
                mass_94: actor.mass_94,
                tangent_bc: actor.tangent_bc,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotseat_match::BallisticProfile;
    use crate::terrain::MaskLayout;

    fn body() -> BallisticBody {
        BallisticBody::new(
            [0; 11],
            BallisticProfile {
                force_velocity_percent: 100,
                force_wind_percent: 0,
                force_random_percent: 0,
                force_gravity_percent: 100,
                bounce_percent: 30,
                friction_percent: 100,
                collision_mask: (1 << 9) | (1 << 10) | (1 << 18),
                impact_detonation_mask: 0,
                primary_fuse_ms: 3000,
                secondary_fuse_ms: 0,
                late_fuse_notice: false,
            },
            96,
        )
    }
    fn actor(x: i32, category: u8) -> Option<CollisionActor> {
        Some(CollisionActor {
            position: GroundPosition { x: x << 16, y: 0 },
            category,
            enabled: true,
            velocity: MotionVelocity { x: 0, y: 0 },
            mode_8c: 0x65,
            mass_94: 0x1_0000,
            tangent_bc: 0x1_0000,
        })
    }

    #[test]
    fn actual_mask_query_orders_categories_before_physical_slots_and_terrain() {
        let terrain = MonoMask::new(MaskLayout::packed(8, 1).unwrap(), &[4]).unwrap();
        let pixel = MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &[1]).unwrap();
        let mut contacts = MatchContacts::new(
            terrain,
            pixel,
            (0, 0),
            pixel,
            (0, 0),
            [actor(2, 10), None, actor(2, 9)],
        )
        .unwrap();
        let mut body = body();
        contacts.prepare(&body).unwrap();
        let position = GroundPosition { x: 2 << 16, y: 0 };
        assert_eq!(contacts.query(&body, position).unwrap().unwrap().slot, 2);
        contacts.set_contact_velocity(2, MotionVelocity { x: 7, y: 8 });
        assert_eq!(
            contacts.query(&body, position).unwrap().unwrap().velocity,
            MotionVelocity { x: 7, y: 8 }
        );
        body.collision_mask = 1 << 18;
        assert_eq!(contacts.query(&body, position).unwrap().unwrap().slot, 3);
        assert!(contacts.actors[1].is_none());
    }

    #[test]
    fn selected_holder_changes_reach_without_losing_live_contact_velocity_or_baseline() {
        let clear = MonoMask::new(MaskLayout::packed(16, 1).unwrap(), &[0, 0]).unwrap();
        let pixel = MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &[1]).unwrap();
        let wide = MonoMask::new(MaskLayout::packed(5, 1).unwrap(), &[31]).unwrap();
        let mut contacts =
            MatchContacts::new(clear, pixel, (0, 0), pixel, (0, 0), [actor(4, 9)]).unwrap();
        let mut body = body();
        body.collision_mask = 1 << 9;
        contacts.prepare(&body).unwrap();
        assert!(contacts.query(&body, body.position).unwrap().is_none());
        contacts.set_contact_velocity(0, MotionVelocity { x: 17, y: -9 });
        contacts.set_projectile(wide, (0, 0)).unwrap();
        let hit = contacts.query(&body, body.position).unwrap().unwrap();
        assert_eq!(hit.velocity, MotionVelocity { x: 17, y: -9 });
        //The selected body begins inside the wider mask's baseline, so its
        //first sweep excludes that actor; changing to the next body restores
        //an independent baseline while retaining the actual velocity write.
        contacts.prepare(&body).unwrap();
        assert!(contacts.query(&body, body.position).unwrap().is_none());
        contacts.set_projectile(pixel, (0, 0)).unwrap();
        contacts.prepare(&body).unwrap();
        assert_eq!(
            contacts
                .query(&body, GroundPosition { x: 4 << 16, y: 0 })
                .unwrap()
                .unwrap()
                .velocity,
            MotionVelocity { x: 17, y: -9 }
        );
        assert!(contacts.query(&body, body.position).unwrap().is_none());
    }

    #[test]
    fn airborne_contacted_worms_exchange_momentum_instead_of_the_base_bounce() {
        use crate::body_contact::{BodyContactParameters, body_contact};
        use crate::moving_contact::{MovingBody, moving_body_contact};
        let clear = MonoMask::new(MaskLayout::packed(8, 1).unwrap(), &[0]).unwrap();
        let pixel = MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &[1]).unwrap();
        for mode in [0x65, 0x76, 0x7b, 0x7d] {
            let mut worm = actor(2, 9).unwrap();
            worm.mode_8c = mode;
            worm.velocity = MotionVelocity::new(-0x8000, 0x2_0000);
            worm.tangent_bc = 0xc000;
            let mut contacts =
                MatchContacts::new(clear, pixel, (0, 0), pixel, (0, 0), [Some(worm)]).unwrap();
            let mut body = body();
            body.velocity = MotionVelocity::new(0x3_0000, 0x4_0000);
            contacts.prepare(&body).unwrap();
            let hit = contacts
                .query(&body, GroundPosition { x: 2 << 16, y: 0 })
                .unwrap()
                .unwrap();
            let before = body.velocity;
            body.base_contact(hit, 1, &mut contacts);
            let (mover, contacted) = if mode == 0x65 {
                let base = body_contact(
                    before,
                    hit.velocity,
                    1,
                    0,
                    BodyContactParameters {
                        horizontal_scale: body.motion.contact_b4,
                        vertical_scale: body.motion.contact_b8,
                        tangent_scale: body.motion.contact_bc,
                    },
                )
                .unwrap();
                (base.velocity, base.contact_velocity)
            } else {
                let exchange = moving_body_contact(
                    MovingBody {
                        velocity: hit.velocity,
                        mass_94: worm.mass_94,
                        tangent_bc: worm.tangent_bc,
                    },
                    MovingBody {
                        velocity: before,
                        mass_94: body.impulse_scale,
                        tangent_bc: body.motion.contact_bc,
                    },
                    1,
                )
                .unwrap();
                (exchange.mover, exchange.contacted)
            };
            assert_eq!(body.velocity, mover, "mode {mode:#x}");
            assert_eq!(contacts.actors[0].unwrap().velocity, contacted);
        }
    }

    #[test]
    fn first_visit_excludes_firing_worm_then_next_visit_can_hit_it() {
        let clear = MonoMask::new(MaskLayout::packed(8, 1).unwrap(), &[0]).unwrap();
        let pixel = MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &[1]).unwrap();
        let mut contacts =
            MatchContacts::new(clear, pixel, (0, 0), pixel, (0, 0), [actor(0, 9), None]).unwrap();
        let mut body = body();
        contacts.prepare(&body).unwrap();
        assert_eq!(contacts.query(&body, body.position).unwrap(), None);
        body.position.x = 1 << 16;
        contacts.prepare(&body).unwrap();
        assert_eq!(
            contacts
                .query(&body, GroundPosition { x: 0, y: 0 })
                .unwrap()
                .unwrap()
                .slot,
            0
        );
    }
}
