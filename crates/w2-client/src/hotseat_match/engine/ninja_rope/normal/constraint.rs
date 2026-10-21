//! Rope-side reborrows of the sole61 host. No ConstraintWorld implementation,
//! copied actor/state, geometric query or numerical algorithm lives here.
use super::super::super::mobility_tools::{BorrowedConstraintHost, borrowed_constraint_length};
use super::NormalRopeContext;
use crate::StringErr;
use w2_sim::ground_step::GroundPosition;

fn check_slot(ctx: &NormalRopeContext<'_, '_, '_>, slot: usize) -> Result<(), String> {
    if slot >= ctx.controls.rope.len() {
        return Err("The constraint binding has no rope physical slot.".to_owned());
    }
    ctx.services.actor(slot).map(|_| ()).string_err()
}

fn host<'a, 'session>(
    ctx: &'a mut NormalRopeContext<'_, 'session, '_>,
    slot: usize,
) -> Result<BorrowedConstraintHost<'a, 'session>, String> {
    check_slot(ctx, slot)?;
    let registry = ctx.families.constraint_registry();
    Ok(BorrowedConstraintHost::new(ctx.services, registry, slot))
}

///The SAME61 neutral host calls constraint::attach_constraint;
///no collision-negation stand-in or late-false state rollback.
pub(in crate::hotseat_match::engine) fn normal_attach_c8(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    anchor: GroundPosition,
) -> Result<bool, String> {
    host(ctx, slot)?.attach_c8(anchor)
}

///The sole61 neutral host calls constraint::constraint_length on Root's
///actual PreparedControl storage through its scalar/segment services;
///read actual110 even when104 is zero, never bodyY or a rope-state copy.
///The same immutableD0 capability/kernel, without borrowing any registry view.
pub(in crate::hotseat_match::engine) fn normal_value_d0(
    ctx: &NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<i32, String> {
    check_slot(ctx, slot)?;
    borrowed_constraint_length(ctx.services, slot)
}

///The SAME61 neutral host calls constraint::resize_constraint.
///Map its Display error to String; preserve false/FC partial effects and
///the full signed coefficient argument, never mask phase to low16. A false
///result and its source partial effects stay owned by the existing transaction.
pub(in crate::hotseat_match::engine) fn normal_update_d4(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    requested: i32,
) -> Result<bool, String> {
    host(ctx, slot)?.update_d4(requested)
}

///Root chooses the actual common entry/exit release callsite. This callback
///does not infer detachment, a mode transition or a numeric-state reset.
pub(in crate::hotseat_match::engine) fn normal_release_constraint(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<(), String> {
    host(ctx, slot)?.release()
}
