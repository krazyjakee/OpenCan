use super::super::installed;
use super::*;
use crate::StringErr;
use w2_sim::mobility_tools::{
    BungeeActivation, MobilityWorld, ParachuteGate, activate_bungee_retained,
    parachute_opening_requested, parachute_should_close, visit_bungee_retained,
    visit_teleport_retained,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct MobilityControlOutcome {
    pub handled: bool,
    pub finished: bool,
    pub discontinuity: bool,
    pub continues_suffix: bool,
}

impl MobilityControlOutcome {
    const UNHANDLED: Self = Self {
        handled: false,
        finished: false,
        discontinuity: false,
        continues_suffix: true,
    };
    const CONTINUING: Self = Self {
        handled: true,
        ..Self::UNHANDLED
    };
}

///Actual mode7a common-input branch; call at41cd40 instead of its ordinary
///timer path. All four supplied controls are consumed once, including held
///controller routing, through the sole actor's virtual114-equivalent service.
pub(in crate::hotseat_match::engine) fn normal_parachute_control(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<(), String> {
    ctx.check_slot(slot)?;
    let actor = ctx.services.actor(slot).string_err()?;
    let common = *actor.common();
    let left = actor.words().control.word_1cc;
    let force = installed::registry_force_1c(ctx)?;
    let impulse = w2_sim::mobility_tools::parachute_control_impulse(
        force,
        left,
        common.word_1d0,
        common.word_1c4,
        common.word_1c8,
    );
    ctx.services.add_match_impulse(slot, impulse).string_err()?;
    installed::directional_inputs(ctx, slot, w2_sim::ninja_rope::HangInputs::default())
}

///At the existing physical actor principal boundary AFTER the one common
///provider/health/input prefix. Never runs physics/provider/another tick itself.
pub(in crate::hotseat_match::engine) fn normal_actor_control(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<MobilityControlOutcome, String> {
    ctx.check_slot(slot)?;
    let actor = *ctx.services.actor(slot).string_err()?;
    let mode = actor.words().body.contact.landing.entry.word_8c;
    let mut outcome = MobilityControlOutcome::CONTINUING;
    match mode {
        0x69 if ctx.action().phase == MobilityPhase::TeleportBefore => {
            if ctx
                .action_mut()
                .before
                .advance(actor.words().provider.current.phase_c as i32)
            {
                //Snapshot before424/retirement, then actual factory enters6f.
                let packet = ctx.packet(slot)?;
                ctx.dispatch_teleport_packet(slot, ctx.settings, packet)?;
            }
        }
        0x6f => {
            let target = ctx.controls.targets[slot]
                .ok_or("The admitted Teleport actor has no retained world destination.")?
                .point();
            //417ea0 initializes184 to846600; no replacement with normal248.
            let result = visit_teleport_retained(ctx, slot, target, 0x846600)?;
            outcome.discontinuity = result.discontinuity;
            if result.finished {
                ctx.action_mut().phase = MobilityPhase::Idle;
                ctx.controls.finish_ammunition(slot);
                ctx.action_mut().uses_258 = 0;
                outcome.finished = ctx
                    .turn
                    .active
                    .map(crate::hotseat_match::controls::physical_slot)
                    == Some(slot);
            }
        }
        0x79 => {
            visit_bungee_retained(ctx, slot)?;
        }
        0x7a => {
            let actor = MobilityWorld::view(ctx, slot)?;
            if parachute_should_close(actor.word_13c, actor.word_140) {
                MobilityWorld::enter(ctx, slot, 0x65)?;
            }
        }
        _ => {
            if ctx.action().phase != MobilityPhase::Idle {
                //A preceding collision, water, damage or death transition has
                //already chosen the authoritative mode. Do not overwrite it.
                ctx.action_mut().phase = MobilityPhase::Idle;
                ctx.controls.finish_ammunition(slot);
            }
            return Ok(MobilityControlOutcome::UNHANDLED);
        }
    }
    if matches!(
        ctx.action().phase,
        MobilityPhase::Bungee | MobilityPhase::Parachute
    ) && !matches!(MobilityWorld::view(ctx, slot)?.mode_8c, 0x79 | 0x7a)
    {
        ctx.action_mut().phase = MobilityPhase::Idle;
    }
    ctx.flush()?;
    Ok(outcome)
}

///Called at the accepted walking off-edge continuation41c972, after the
///walker's new pose is committed, not on every airborne frame or Fire press.
pub(in crate::hotseat_match::engine) fn normal_bungee_edge(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<BungeeActivation, String> {
    ctx.check_slot(slot)?;
    let [kind, subkind] = ctx.settings.id.factory_kind();
    let result = activate_bungee_retained(ctx, slot, kind, subkind)?;
    ctx.flush()?;
    Ok(result)
}

///Called only at the existing41db1c fast-fall activation point. Preserve its
///signed80000 guard and reread actual mode before the common7d fallback.
pub(in crate::hotseat_match::engine) fn normal_parachute_fast_fall(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<bool, String> {
    ctx.check_slot(slot)?;
    let actor = MobilityWorld::view(ctx, slot)?;
    let velocity_y = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .velocity_y;
    let [kind, subkind] = ctx.settings.id.factory_kind();
    if velocity_y < 0x80000
        || !parachute_opening_requested(ParachuteGate {
            word_168: actor.word_168,
            word_13c: actor.word_13c,
            word_140: actor.word_140,
            descriptor_kind: kind,
            descriptor_subkind: subkind,
        })
    {
        return Ok(false);
    }
    MobilityWorld::enter(ctx, slot, 0x7a)?;
    MobilityWorld::finish_tool_use(ctx, slot)?;
    ctx.flush()?;
    Ok(true)
}
