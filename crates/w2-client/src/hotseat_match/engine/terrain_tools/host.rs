//! Concrete #62 binding to the same MatchCore actor/registry/terrain owners.
//! This child contains no second physics controller, health store or RNG.
use super::{GirderPlane, NormalTerrainToolContext, ToolRosterOperation};
use crate::StringErr;
use w2_sim::{
    ground_step::GroundPosition,
    terrain_tools::{DigMask, GirderPlacement},
};

///Actual authoritative168 selection/control word; never infer it from a
///task class, provider resource or generic nonzero placeholder.
pub(super) fn selection_168(
    ctx: &NormalTerrainToolContext<'_, '_>,
    slot: usize,
) -> Result<u32, String> {
    ctx.controls
        .animal_actor
        .get(slot)
        .map(|actor| actor.selected_168)
        .ok_or_else(|| "The selected digging actor is unavailable.".to_owned())
}
///Call owned normal_mode_exit exactly once while OLD mode is retained,
///before common4194f0 flags/tail. External hit/fall/water/death transitions
///must use that same pre-entry hook, never the later control admission.
pub(super) fn common_entry(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    mode: u32,
) -> Result<(), String> {
    ctx.common.enter_mode(slot, mode)
}
pub(super) fn position_fc(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    target: [i32; 2],
) -> Result<bool, String> {
    super::super::constraint_host::position_fc(
        ctx.common.services,
        ctx.common.resources,
        ctx.common.configuration,
        ctx.common.projectiles,
        ctx.common.graves,
        ctx.common.changes,
        slot,
        GroundPosition::new(target[0], target[1]),
    )
}
///Non-mutating originalf8 query; preserve its raw result/polarity and the
///same physical actor's current collision mask. Exact40a910 returns
///44ff30!=0 and does not commit a position or invert that result.
pub(super) fn position_f8(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    target: [i32; 2],
) -> Result<bool, String> {
    //40a910 returns44ff30!=0 (CMP1/SBB/INC), with no position write.
    //It is the blocked query; FC commits only on the opposite result.
    registry_collision(ctx, slot, target)
}
pub(super) fn registry_collision(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    target: [i32; 2],
) -> Result<bool, String> {
    let terrain = ctx.common.changes.staged(ctx.common.resources)?;
    super::super::constraint_host::position_blocked(
        ctx.common.services,
        ctx.common.resources,
        ctx.common.configuration,
        ctx.common.projectiles,
        ctx.common.graves,
        &terrain.collision,
        slot,
        GroundPosition::new(target[0], target[1]),
    )
}
pub(super) fn entry_18c(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.services.set_dig_entry18c(slot, value).string_err()
}
///Current actual checked descriptor's4238f0 projection, even on exit.
pub(super) fn selected_aim_resource(
    ctx: &NormalTerrainToolContext<'_, '_>,
    slot: usize,
) -> Result<u32, String> {
    let selected = *ctx
        .controls
        .selected_weapons
        .get(slot)
        .ok_or("The selected tool slot is unavailable.")?;
    let id = ctx
        .configuration
        .weapons
        .get(selected)
        .ok_or("The selected descriptor is unavailable.")?
        .id
        .value();
    let id = w2_sim::terrain_tools::TerrainToolId::from_raw(id)
        .ok_or("The selected exit resource has no terrain-tool descriptor.")?;
    Ok(id.aim_resource())
}
pub(super) fn collision_mask(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.services.set_match_mask(slot, value).string_err()
}
pub(super) fn body_90(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.services.set_dig_body90(slot, value).string_err()
}
pub(super) fn clear_aim_tracking(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
) -> Result<(), String> {
    ctx.controls
        .rope
        .get_mut(slot)
        .ok_or("The actor's retained23c cell is unavailable.")?
        .word_23c = 0;
    Ok(())
}
pub(super) fn roster(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    identity: [u32; 2],
    operation: ToolRosterOperation,
    value: u32,
) -> Result<(), String> {
    if !(1..=ctx.common.configuration.teams.len() as u32).contains(&identity[0])
        || !(1..=8).contains(&identity[1])
    {
        return Err("The digging roster identity is outside the physical match.".to_owned());
    }
    let slot = ((identity[0] - 1) * 8 + identity[1] - 1) as usize;
    ctx.services
        .emit_dig_roster(slot, operation == ToolRosterOperation::Mark416080, value)
        .string_err()
}
pub(super) fn loop_active(
    ctx: &NormalTerrainToolContext<'_, '_>,
    slot: usize,
) -> Result<bool, String> {
    ctx.controls
        .firearm_loop
        .get(slot)
        .copied()
        .ok_or_else(|| "The actor314 loop is unavailable.".to_owned())
}
pub(super) fn start_loop(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    words: [u32; 4],
) -> Result<(), String> {
    let team = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_134;
    //41d050 releases the old314 then calls45bf60(cue,3,p2,p3,p4).
    //The committed audio consumer owns native handles and replacement.
    ctx.common.journal.flush(ctx.common.services).string_err()?;
    ctx.journal
        .retain_direct_fire_effect(slot, team, [words[0], 3, words[1], words[2], words[3]])
        .string_err()?;
    ctx.controls.tool_loop_words[slot] = words;
    ctx.controls.firearm_loop[slot] = true;
    ctx.controls.tool_loop_volume[slot] = words[2] as i32;
    Ok(())
}
pub(super) fn loop_volume(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    value: i32,
) -> Result<(), String> {
    ctx.controls.tool_loop_volume[slot] = value;
    Ok(())
}
pub(super) fn stamp(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    kind: DigMask,
    pixel: [i32; 2],
) -> Result<(), String> {
    ctx.changes.tool_stamp(kind, pixel)
}
pub(super) fn girder_plane(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    plane: GirderPlane,
    placement: GirderPlacement,
) -> Result<(), String> {
    if ctx.resources.girder_image(placement.variant)?.size() != placement.size {
        return Err(
            "Girder placement dimensions do not match the selected source image.".to_owned(),
        );
    }
    ctx.changes.girder_plane(plane, placement)
}
pub(super) fn invalidate(
    _ctx: &mut NormalTerrainToolContext<'_, '_>,
    _bounds: [i32; 4],
) -> Result<(), String> {
    //The enclosing successful terrain transaction publishes its one rebuilt
    //scene projection. No drawing callback mutates collision or material.
    Ok(())
}
