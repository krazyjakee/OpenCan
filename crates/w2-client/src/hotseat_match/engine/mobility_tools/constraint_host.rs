//! One60/61 host over Root's actual prepared storage and FC authority.
//! No actor/constraint copy, registry projection or numeric solver lives here.

use super::super::{CheckedHotseatSetup, PreparedMatchResources, terrain_changes::TerrainChanges};
use super::NormalMobilityContext;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    ground_step::GroundPosition,
    mobility_tools::constraint::{
        self, ConstraintCoefficients, ConstraintField, ConstraintSegmentField, ConstraintWorld,
    },
    worm_movement::MovementMatchServices,
};

///Readonly views of the actual enclosing transaction's registry and changes.
///Both families lend the SAME current objects; nothing is staged again here.
pub(in crate::hotseat_match::engine) struct ConstraintRegistry<'a> {
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub projectiles: &'a ProjectilePool,
    pub graves: &'a [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a TerrainChanges,
}

enum Access<'a, 'session> {
    ReadOnly(&'a MovementMatchServices<'session, MATCH_WORMS>),
    ///Mutable retained storage only. Release needs no placement registry;
    ///this capability can never call FC or provide fabricated registry views.
    Retained {
        services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    },
    Placement {
        services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
        registry: ConstraintRegistry<'a>,
    },
}

///A single short-lived physical-slot host. The private readonly variant lets
///D0 use the SAME kernel getter from immutable family bindings. It exposes no
///public mutable handle and can never perform placement through that route.
pub(in crate::hotseat_match::engine) struct BorrowedConstraintHost<'a, 'session> {
    access: Access<'a, 'session>,
    actor_slot: usize,
}

impl<'a, 'session> BorrowedConstraintHost<'a, 'session> {
    pub fn new(
        services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
        registry: ConstraintRegistry<'a>,
        actor_slot: usize,
    ) -> Self {
        Self {
            access: Access::Placement { services, registry },
            actor_slot,
        }
    }

    fn services(&self) -> &MovementMatchServices<'session, MATCH_WORMS> {
        match &self.access {
            Access::ReadOnly(services) => services,
            Access::Placement { services, .. } | Access::Retained { services } => services,
        }
    }

    fn services_mut(
        &mut self,
    ) -> Result<&mut MovementMatchServices<'session, MATCH_WORMS>, String> {
        match &mut self.access {
            Access::Placement { services, .. } | Access::Retained { services } => Ok(services),
            Access::ReadOnly(_) => {
                Err("The readonly constraint getter cannot mutate prepared state.".to_owned())
            }
        }
    }

    pub fn attach_c8(&mut self, anchor: GroundPosition) -> Result<bool, String> {
        constraint::attach_constraint(self, anchor).string_err()
    }
    pub fn value_d0(&self) -> Result<i32, String> {
        constraint::constraint_length(self)
    }
    pub fn update_d4(&mut self, requested: i32) -> Result<bool, String> {
        constraint::resize_constraint(self, requested).string_err()
    }
    pub fn release(&mut self) -> Result<(), String> {
        constraint::release_constraint(self)
    }
}

impl ConstraintWorld for BorrowedConstraintHost<'_, '_> {
    type Error = String;

    fn read(&self, field: ConstraintField) -> Result<u32, String> {
        self.services()
            .constraint_field(self.actor_slot, field)
            .string_err()
    }
    fn write(&mut self, field: ConstraintField, value: u32) -> Result<(), String> {
        let slot = self.actor_slot;
        self.services_mut()?
            .set_constraint_field(slot, field, value)
            .string_err()
    }
    fn read_segment(&self, index: usize, field: ConstraintSegmentField) -> Result<u32, String> {
        self.services()
            .constraint_segment(self.actor_slot, index, field)
            .string_err()
    }
    fn write_segment(
        &mut self,
        index: usize,
        field: ConstraintSegmentField,
        value: u32,
    ) -> Result<(), String> {
        let slot = self.actor_slot;
        self.services_mut()?
            .set_constraint_segment(slot, index, field, value)
            .string_err()
    }
    fn allocate_segments_130(&mut self) -> Result<(), String> {
        let slot = self.actor_slot;
        self.services_mut()?
            .allocate_constraint_segments(slot)
            .string_err()
    }
    fn release_segments_130(&mut self) -> Result<(), String> {
        let slot = self.actor_slot;
        self.services_mut()?
            .release_constraint_segments(slot)
            .string_err()
    }
    fn position(&self) -> Result<GroundPosition, String> {
        Ok(self
            .services()
            .actor(self.actor_slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .position)
    }
    fn try_position_fc(&mut self, target: GroundPosition) -> Result<bool, String> {
        match &mut self.access {
            Access::Placement { services, registry } => super::super::constraint_host::position_fc(
                services,
                registry.resources,
                registry.configuration,
                registry.projectiles,
                registry.graves,
                registry.changes,
                self.actor_slot,
                target,
            ),
            Access::ReadOnly(_) => {
                Err("The readonly constraint getter cannot place an actor.".to_owned())
            }
            Access::Retained { .. } => {
                Err("The retained constraint release cannot place an actor.".to_owned())
            }
        }
    }
    fn coefficients(&self, phase: i32) -> Result<ConstraintCoefficients, String> {
        //Pass the complete signed phase. No masking or negative alias here.
        Ok(constraint::constraint_coefficients(phase))
    }
}

///Neutral D0 for either family's immutable binding; same kernel, same live110.
pub(in crate::hotseat_match::engine) fn borrowed_constraint_length(
    services: &MovementMatchServices<'_, MATCH_WORMS>,
    actor_slot: usize,
) -> Result<i32, String> {
    BorrowedConstraintHost {
        access: Access::ReadOnly(services),
        actor_slot,
    }
    .value_d0()
}

///Common incoming recovery/water/death transition. Same host and sole CC
///kernel; only the real services are borrowed, without any placement view.
pub(in crate::hotseat_match::engine) fn borrowed_constraint_release(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    actor_slot: usize,
) -> Result<(), String> {
    constraint::release_constraint(&mut BorrowedConstraintHost {
        access: Access::Retained { services },
        actor_slot,
    })
}

fn check_mobility_slot(ctx: &NormalMobilityContext<'_, '_>, slot: usize) -> Result<(), String> {
    if slot != ctx.actor_slot || slot >= ctx.controls.mobility.len() {
        return Err(
            "The constraint binding does not borrow this mobility physical slot.".to_owned(),
        );
    }
    Ok(())
}

fn mobility_host<'a, 'session>(
    ctx: &'a mut NormalMobilityContext<'_, 'session>,
) -> BorrowedConstraintHost<'a, 'session> {
    BorrowedConstraintHost::new(
        ctx.services,
        ConstraintRegistry {
            resources: ctx.resources,
            configuration: ctx.configuration,
            projectiles: ctx.projectiles,
            graves: ctx.graves,
            changes: ctx.changes,
        },
        ctx.actor_slot,
    )
}

///414af0 constructs the SAME actor's attachment104, anchor108/10c,
///length110/count114 and bounded segment130 state. A false return can
///follow successful FC placement; preserve those ordered body writes.
///Both60/61 hosts call mobility_tools::constraint::attach_constraint
///on the short-lived actual PreparedControl/FC ConstraintWorld.
pub(in crate::hotseat_match::engine) fn normal_attach_c8(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    anchor: GroundPosition,
) -> Result<bool, String> {
    check_mobility_slot(ctx, slot)?;
    mobility_host(ctx).attach_c8(anchor)
}

///414d20 reads actual constraint length110, never positionD0.
///Consume the SAME constraint_length getter; no second length cell.
///No mutable ctx/substate alias is required.
pub(in crate::hotseat_match::engine) fn normal_value_d0(
    ctx: &NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<i32, String> {
    check_mobility_slot(ctx, slot)?;
    borrowed_constraint_length(ctx.services, ctx.actor_slot)
}

///414d30 changes length through the existing polyline and FC registry;
///success scales actual X/Y velocities by old110/new110 before storing110.
///Both tools consume constraint::resize_constraint, never another kernel.
pub(in crate::hotseat_match::engine) fn normal_update_d4(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    requested: i32,
) -> Result<bool, String> {
    check_mobility_slot(ctx, slot)?;
    mobility_host(ctx).update_d4(requested)
}

///Common entry/exit calls this when the actual controller releases attachment.
pub(in crate::hotseat_match::engine) fn normal_release_constraint(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<(), String> {
    check_mobility_slot(ctx, slot)?;
    mobility_host(ctx).release()
}
