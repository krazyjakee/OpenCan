//! Consuming actor/action stages. The common engine calls these inside its
//! existing physical actor visit, after one prefix and before one suffix.

use w2_sim::hotseat_match::TurnPhase;
use w2_sim::terrain_tools::{
    DigVisit, TerrainToolAction, TerrainToolControl, TerrainToolId, TerrainToolPhase,
    TerrainToolWorld, enter_digging, visit_digging,
};

use super::{NormalTerrainToolContext, PreparedTerrainTool, apply_girder, host};
use crate::StringErr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct TerrainToolControlOutcome {
    pub finished: bool,
    pub continues_suffix: bool,
}

impl TerrainToolControlOutcome {
    const CONTINUING: Self = Self {
        finished: false,
        continues_suffix: true,
    };
}

///423490 ordinary human use, after the common active/stock/health/readiness
///guards. A second use in the actual digging mode stops through the common
///65 entry; it does not consume another action, RNG draw or stock item.
///Returns true only when this press finished the fired use, like an expiry.
pub(in crate::hotseat_match::engine) fn begin_tool(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    prepared: PreparedTerrainTool,
    action: &mut TerrainToolAction,
) -> Result<bool, String> {
    let id = prepared.behavior.id();
    let actor = ctx.common.services.actor(slot).string_err()?;
    let mode = actor.words().body.contact.landing.entry.word_8c;
    let selected = *ctx
        .common
        .controls
        .selected_weapons
        .get(slot)
        .ok_or("The terrain-tool actor selection is unavailable.")?;
    if ctx
        .common
        .configuration
        .weapons
        .get(selected)
        .is_none_or(|weapon| weapon.id.value() != id.raw())
    {
        return Err("The selected terrain-tool profile is stale.".to_owned());
    }
    if ctx.common.turn.phase != TurnPhase::Active
        || ctx
            .common
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)
            != Some(slot)
        || actor.health().is_none_or(|health| health.current <= 0)
    {
        return Ok(false);
    }
    if action.can_stop(mode, id) {
        TerrainToolWorld::enter_mode(ctx, slot as u32, 0x65)?;
        action.interrupt();
        ctx.common.controls.finish_ammunition(slot);
        return Ok(true);
    }
    if !matches!(mode, 0x65..=0x67)
        || !crate::hotseat_match::controls::ready(actor)
        || ctx.common.controls.ammunition[selected][slot / 8] == 0
        || ctx.common.controls.shooting[slot].phase != w2_sim::hotseat_match::ShotPhase::Aiming
        || action.phase != TerrainToolPhase::Aiming
        || action.actions_used >= prepared.actions
    {
        return Ok(false);
    }
    //The human4127f0 admission precedes accepted411/Before and any use/debit.
    //Retain that one accepted placement through the later Fire visit; cursor
    //proposals cannot substitute a different target after this point.
    let placement = if id == TerrainToolId::Girder {
        let Some(admitted) = super::placement::admit_current(ctx, slot)? else {
            return Ok(false);
        };
        Some(admitted.placement())
    } else {
        None
    };
    if !action.begin(prepared.actions) {
        return Ok(false);
    }
    action.girder = placement;
    let selection = host::selection_168(ctx, slot)?;
    let aim = id
        .prepared_aim(ctx.common.controls.shooting[slot].aim, selection)
        .map_err(|error| format!("Terrain-tool selected aim is unavailable: {error:?}"))?;
    ctx.common.controls.shooting[slot].aim = aim;
    //420060/420580 retain the selected aim provider. None of these three
    //subkinds has a separate before animation or charging voice draw.
    if mode != 0x67 {
        aiming_pose(ctx, slot, id, mode, aim)?;
    }
    let current = ctx
        .common
        .services
        .actor(slot)
        .string_err()?
        .words()
        .provider
        .current
        .resource_8;
    //420580's Before entry uses virtual18(resource,actor220), including
    //non-aimable Drill/Girder. This differs from420060's initial virtual1c
    //phase0 append; retain that raw phase even when direction remains zero.
    if current != id.aim_resource() {
        let pose = ctx.common.resources.pose(id.aim_resource(), aim as u32)?;
        ctx.common
            .services
            .set_match_provider(slot, true, &[pose])
            .string_err()?;
    } else {
        ctx.common
            .services
            .set_match_phase(slot, aim as u32)
            .string_err()?;
    }
    ctx.common
        .services
        .enter_match_pose(slot, 0x69, false, &[])
        .string_err()?;
    Ok(false)
}

fn aiming_pose(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    id: TerrainToolId,
    old_mode: u32,
    aim: i32,
) -> Result<(), String> {
    let mut poses = Vec::with_capacity(2);
    if id == TerrainToolId::BlowTorch && old_mode == 0x65 {
        //420060's selected70 inserts the actual6a draw animation first.
        poses.push(ctx.common.resources.pose(0x6a, 0)?);
    }
    let phase = if id == TerrainToolId::BlowTorch {
        aim as u32
    } else {
        0
    };
    poses.push(ctx.common.resources.pose(id.aim_resource(), phase)?);
    ctx.common
        .services
        .enter_match_pose(slot, 0x67, true, &poses)
        .string_err()
}

///Ordinary held aim, using the SAME actor's common repeat counters. ROOT
///delegates the selected tool before its generic charged-shot aiming path.
pub(in crate::hotseat_match::engine) fn aim_tool(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    prepared: PreparedTerrainTool,
    up: bool,
    down: bool,
) -> Result<(), String> {
    let actor = *ctx.common.services.actor(slot).string_err()?;
    let mode = actor.words().body.contact.landing.entry.word_8c;
    if (!up && !down)
        || prepared.behavior.id() != TerrainToolId::BlowTorch
        || !matches!(mode, 0x65..=0x67)
        || !crate::hotseat_match::controls::ready(&actor)
        || ctx.common.turn.phase != TurnPhase::Active
        || ctx
            .common
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)
            != Some(slot)
    {
        return Ok(());
    }
    let id = prepared.behavior.id();
    let selection = host::selection_168(ctx, slot)?;
    let mut common = *actor.common();
    let aim = id
        .adjust_aim(
            ctx.common.controls.shooting[slot].aim,
            up,
            down,
            selection,
            &mut common,
        )
        .map_err(|error| format!("Terrain-tool held aim is unavailable: {error:?}"))?;
    ctx.common.controls.shooting[slot].aim = aim;
    ctx.common.services.set_common(slot, common).string_err()?;
    if mode != 0x67 {
        aiming_pose(ctx, slot, id, mode, aim)?;
    }
    ctx.common
        .services
        .set_match_phase(slot, aim as u32)
        .string_err()
}

///The normal actor continuation. The placement retained by ordinary Before
///comes only from the OWNED human admission, not from a later cursor rectangle.
///No family child task is created by this immediate factory branch.
pub(in crate::hotseat_match::engine) fn normal_actor_control(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    prepared: PreparedTerrainTool,
    action: &mut TerrainToolAction,
) -> Result<TerrainToolControlOutcome, String> {
    let id = prepared.behavior.id();
    let selected = *ctx
        .common
        .controls
        .selected_weapons
        .get(slot)
        .ok_or("The terrain-tool physical slot is unavailable.")?;
    if ctx
        .common
        .configuration
        .weapons
        .get(selected)
        .is_none_or(|weapon| weapon.id.value() != id.raw())
    {
        return Err("The selected weapon and terrain-tool profile disagree.".to_owned());
    }
    let actor = *ctx.common.services.actor(slot).string_err()?;
    let mode = actor.words().body.contact.landing.entry.word_8c;
    let admitted = match action.phase {
        TerrainToolPhase::Before => mode == 0x69,
        TerrainToolPhase::After => mode == 0x6a,
        TerrainToolPhase::Finishing => mode == 0x6b,
        TerrainToolPhase::Aiming | TerrainToolPhase::Retired => true,
        TerrainToolPhase::Actor => id.actor_mode() == Some(mode),
    };
    if !admitted {
        //A use that already fired (e.g. the worm fell out of its drill hole)
        //still ends like an expiry; an unfired Before use does not.
        let fired = matches!(
            action.phase,
            TerrainToolPhase::Actor | TerrainToolPhase::After | TerrainToolPhase::Finishing
        );
        action.interrupt();
        ctx.common.controls.finish_ammunition(slot);
        return Ok(TerrainToolControlOutcome {
            finished: fired,
            continues_suffix: true,
        });
    }
    if action.phase == TerrainToolPhase::Actor {
        let mut dig = action.dig;
        let visit = visit_digging(ctx, slot as u32, prepared.behavior, &mut dig)?;
        action.dig = dig;
        if visit == DigVisit::Stopped {
            //421170/422740 return directly to65; no6a/6b animation is added.
            action.interrupt();
            ctx.common.controls.finish_ammunition(slot);
        }
        ctx.common.journal.flush(ctx.common.services).string_err()?;
        return Ok(TerrainToolControlOutcome {
            finished: visit == DigVisit::Stopped,
            continues_suffix: true,
        });
    }
    let active = ctx.common.turn.phase == TurnPhase::Active
        && ctx
            .common
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)
            == Some(slot);
    let mut staged = *action;
    let control = staged.control(active, prepared.actions);
    let mut outcome = TerrainToolControlOutcome::CONTINUING;
    match control {
        TerrainToolControl::Fire => {
            //No mutation or ammo arm can precede placement admission. The
            //containing normal transaction rolls all borrowed owners back on
            //a later error, including either of the two terrain writes.
            if id == TerrainToolId::Girder && staged.girder.is_none() {
                return Err("Girder requires an admitted placement before firing.".to_owned());
            }
            dispatch_factory(ctx, slot, prepared, &mut staged)?;
            let mode = ctx
                .common
                .services
                .actor(slot)
                .string_err()?
                .words()
                .body
                .contact
                .landing
                .entry
                .word_8c;
            staged.dispatched(id, mode);
            if staged.phase == TerrainToolPhase::After {
                ctx.common
                    .services
                    .enter_match_pose(slot, 0x6a, false, &[])
                    .string_err()?;
            } else if staged.phase == TerrainToolPhase::Retired {
                ctx.common.controls.finish_ammunition(slot);
            }
        }
        TerrainToolControl::Finishing => ctx
            .common
            .services
            .enter_match_pose(slot, 0x6b, false, &[])
            .string_err()?,
        TerrainToolControl::Aiming => {
            let phase = if id == TerrainToolId::BlowTorch {
                ctx.common.controls.shooting[slot].aim as u32
            } else {
                0
            };
            let pose = ctx.common.resources.pose(id.aim_resource(), phase)?;
            ctx.common
                .services
                .enter_match_pose(slot, 0x67, true, &[pose])
                .string_err()?;
        }
        TerrainToolControl::Retired => {
            TerrainToolWorld::enter_mode(ctx, slot as u32, 0x65)?;
            ctx.common.controls.finish_ammunition(slot);
            outcome.finished = true;
        }
        TerrainToolControl::None => {}
    }
    ctx.common.journal.flush(ctx.common.services).string_err()?;
    *action = staged;
    Ok(outcome)
}

///The sole actual4/7/11/16 factory. Ordinary Before and attached4232d0
///supply their already incremented action count and validated placement.
fn dispatch_factory(
    ctx: &mut NormalTerrainToolContext<'_, '_>,
    slot: usize,
    prepared: PreparedTerrainTool,
    action: &mut TerrainToolAction,
) -> Result<(), String> {
    let id = prepared.behavior.id();
    if id == TerrainToolId::Girder && action.girder.is_none() {
        return Err("Girder requires an admitted placement before firing.".into());
    }
    ctx.common.journal.flush(ctx.common.services).string_err()?;
    let eligible = ctx.turn.phase == TurnPhase::Active
        && ctx
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)
            == Some(slot)
        && ctx
            .services
            .actor(slot)
            .string_err()?
            .health()
            .is_some_and(|health| health.current > 0);
    ctx.turn
        //Blow Torch25, Pneumatic Drill26 and Girder27 store descriptor5c=0.
        .record_firing_sequence(action.actions_used, prepared.actions, false);
    ctx.turn
        .record_weapon_retirement(prepared.retreat_ms, eligible);
    ctx.controls.ammo_pending[slot] = true;
    if id == TerrainToolId::Girder {
        apply_girder(ctx, slot, action.girder.expect("checked placement"))?;
    } else {
        if id == TerrainToolId::BlowTorch && !TerrainToolWorld::loop_active(ctx, slot as u32)? {
            TerrainToolWorld::start_loop(ctx, slot as u32, [0x10015, 0x10000, 0x10000, 0])?;
        }
        let attached = ctx
            .services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_104
            != 0;
        if attached {
            let fall = u32::from(ctx.configuration.fall_damage_percent);
            ctx.services
                .set_match_fall_context(slot, fall)
                .string_err()?;
            super::super::mobility_tools::borrowed_constraint_release(ctx.common.services, slot)?;
        }
        enter_digging(ctx, slot as u32, prepared.behavior, &mut action.dig)?;
    }
    Ok(())
}

impl NormalTerrainToolContext<'_, '_> {
    pub(in crate::hotseat_match::engine) fn admit_attached_girder(
        &mut self,
        slot: usize,
    ) -> Result<Option<w2_sim::terrain_tools::GirderPlacement>, String> {
        super::placement::admit_current(self, slot)
            .map(|value| value.map(|placement| placement.placement()))
    }

    ///Direct factory only: the shared attached producer already owns the
    ///scalar prelude, cue and424 receipt. No standing-ready/69 path runs here.
    pub(in crate::hotseat_match::engine) fn fire_attached_tool(
        &mut self,
        slot: usize,
        prepared: PreparedTerrainTool,
        uses: i32,
        placement: Option<w2_sim::terrain_tools::GirderPlacement>,
    ) -> Result<(), String> {
        let mut action = self.controls.terrain_tools[slot];
        action.actions_used = uses;
        action.girder = placement;
        dispatch_factory(self, slot, prepared, &mut action)?;
        let mode = self
            .services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c;
        action.dispatched(prepared.behavior.id(), mode);
        self.controls.terrain_tools[slot] = action;
        self.common.journal.flush(self.common.services).string_err()
    }
}
