//!Class2 action on Root's actual borrowed actor/factory transaction. The caller
//!runs the one prefix and permitted suffix; this child never advances either.
use super::super::placed_actor::NormalPlacedActorContext;
use super::PlacedFamily;
use crate::StringErr;
use w2_sim::{
    hotseat_match::ShotPhase,
    placed_explosives::{deployment_charge, deployment_packet},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct PlacedControlOutcome {
    pub finished: bool,
    pub continues_suffix: bool,
}
impl PlacedControlOutcome {
    const CONTINUING: Self = Self {
        finished: false,
        continues_suffix: true,
    };
}

fn aim_resource(family: PlacedFamily) -> Result<u32, String> {
    match family {
        //Accepted398/538/503: descriptor94/4238f0, not filename guesses.
        PlacedFamily::Dynamite => Ok(0xd9),
        PlacedFamily::DeployableMine => Ok(0xe5),
        //4238f0 class2/mode2 descriptor94=1ef selects df.
        PlacedFamily::MingVase => Ok(0xdf),
        _ => Err("This actor adapter requires Dynamite or a deployable Mine.".to_owned()),
    }
}

///420580 class2:278=1, selected aim provider at220, no class1 voice draw.
///Keep an already selected provider and update phase instead of clearing it.
fn enter_before(ctx: &mut NormalPlacedActorContext<'_, '_>) -> Result<(), String> {
    let slot = ctx.slot;
    let resource = aim_resource(ctx.settings()?.family)?;
    let current = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .provider
        .current;
    let phase = ctx.controls.shooting[slot].aim as u32;
    ctx.set_phase(ShotPhase::BeforeLaunch, 1);
    if current.resource_8 == resource {
        ctx.enter(0x69, false, &[])?;
        ctx.services.set_match_phase(slot, phase).string_err()?;
    } else {
        let pose = ctx.pose(resource, phase)?;
        ctx.enter(0x69, true, &[pose])?;
    }
    Ok(())
}

///Normal active-human/ready/stock admission is already performed by Root's
///input hook. Preserve actual260 and one-action cells; the checked selection
///is bound into the common168 slot at the same actual action boundary.
pub(in crate::hotseat_match::engine) fn normal_actor_begin(
    ctx: &mut NormalPlacedActorContext<'_, '_>,
) -> Result<bool, String> {
    let slot = ctx.slot;
    let settings = ctx.settings()?;
    if !matches!(
        settings.family,
        PlacedFamily::Dynamite | PlacedFamily::DeployableMine | PlacedFamily::MingVase
    ) {
        return Ok(false);
    }
    let mode = ctx.mode()?;
    if matches!(mode, 0x75..=0x77 | 0x7b) {
        return ctx.airborne_drop(false);
    }
    if !matches!(mode, 0x65..=0x67)
        || ctx.controls.shooting[slot].phase != ShotPhase::Aiming
        || ctx.controls.animal_actor[slot].input_260 == 0
    {
        return Ok(false);
    }
    let charge = deployment_charge(
        settings.family,
        settings.shared_fixed_power_percent.unwrap_or(0),
    )
    .ok_or("The checked class2 deployment charge is unavailable.")?;
    let cells = &mut ctx.controls.animal_actor[slot];
    cells.selected_168 = settings.family.physical_id();
    cells.uses_258 = cells.uses_258.wrapping_add(1);
    ctx.controls.shooting[slot].charge = charge;
    cells.ordinal_264 = 1;
    cells.total_268 = 1;
    //Root's current common45bee0 binding stops the retained loop only.
    ctx.controls.firearm_loop[slot] = false;
    enter_before(ctx)?;
    Ok(true)
}

fn enter_after(ctx: &mut NormalPlacedActorContext<'_, '_>) -> Result<(), String> {
    //420a90 class2 clears278 before provider clear/append87 at8000, then5.
    ctx.set_phase(ShotPhase::AfterLaunch, 0);
    let pose = ctx.pose(0x87, 0x8000)?;
    ctx.enter(0x6a, true, &[pose])?;
    ctx.set_phase(ShotPhase::AfterLaunch, 5);
    Ok(())
}

fn enter_finishing(ctx: &mut NormalPlacedActorContext<'_, '_>) -> Result<(), String> {
    let slot = ctx.slot;
    let cells = ctx.controls.animal_actor[slot];
    let current = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .provider
        .current;
    let mut poses = Vec::new();
    //420d40 class2 considers BOTH ordinal/total and25c/258. No provider clear.
    if cells.ordinal_264 != cells.total_268 || cells.limit_25c as u32 != cells.uses_258 {
        let resource = aim_resource(ctx.settings()?.family)?;
        if current.resource_8 != resource {
            poses.push(ctx.pose(resource, current.phase_c)?);
        }
    }
    ctx.set_phase(ShotPhase::Finishing, ctx.counter());
    ctx.enter(0x6b, false, &poses)
}

fn finish_removed(ctx: &mut NormalPlacedActorContext<'_, '_>) -> PlacedControlOutcome {
    //The constructor/death owner removed the actor; there is no live header
    //for another mode entry or suffix. Consume the already pending debit once.
    let slot = ctx.slot;
    ctx.controls.finish_ammunition(slot);
    ctx.controls.shooting[slot].interrupt();
    let cells = &mut ctx.controls.animal_actor[slot];
    cells.selected_168 = 0;
    cells.uses_258 = 0;
    cells.limit_25c = 0;
    PlacedControlOutcome {
        finished: true,
        continues_suffix: false,
    }
}

///420830/420c80/420df0 inside the installed principal hook, after ONE prefix.
///All state remains in actual ShootingState/common cells. Constructors and
///health receivers are immediate; reread their mode before choosing a6a pose.
pub(in crate::hotseat_match::engine) fn normal_actor_control(
    ctx: &mut NormalPlacedActorContext<'_, '_>,
) -> Result<PlacedControlOutcome, String> {
    let slot = ctx.slot;
    if ctx
        .services
        .actors()
        .get(slot)
        .and_then(Option::as_ref)
        .is_none()
    {
        return Ok(PlacedControlOutcome {
            finished: false,
            continues_suffix: false,
        });
    }
    let mode = ctx.mode()?;
    let expected = match ctx.controls.shooting[slot].phase {
        ShotPhase::BeforeLaunch => Some(0x69),
        ShotPhase::AfterLaunch => Some(0x6a),
        ShotPhase::Finishing => Some(0x6b),
        _ => None,
    };
    let cells = ctx.controls.animal_actor[slot];
    //Common recovery can already interrupt ShootingState and consume pending
    //ammo before this principal, leaving168/258 as the actual action marker.
    //Do not require the old phase to survive that immediate receiver.
    let retained_action = cells.selected_168 != 0 && cells.uses_258 != 0;
    let herd = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_2a0;
    let continuing_action = ctx.controls.ammo_pending[slot]
        && ((mode == 0x67 && cells.input_260 != 0 && (cells.uses_258 as i32) < cells.limit_25c)
            || (mode == 0x65 && herd != 0));
    let recovered_action =
        expected.is_none() && retained_action && !matches!(mode, 0x69..=0x6b) && !continuing_action;
    if expected.is_some_and(|expected| expected != mode) || recovered_action {
        ctx.finish()?;
        return Ok(PlacedControlOutcome {
            finished: true,
            continues_suffix: true,
        });
    }
    match mode {
        0x69 => {
            let old = ctx.counter();
            ctx.set_phase(ShotPhase::BeforeLaunch, old.wrapping_sub(1));
            if old == 0 {
                let input = ctx.deployment_input()?;
                let packet = deployment_packet(input)
                    .ok_or("The class2 deployment packet is unavailable.")?;
                ctx.construct(packet)?;
                if ctx.services.actors()[slot].is_none() {
                    return Ok(finish_removed(ctx));
                }
                if ctx.mode()? == 0x69 {
                    enter_after(ctx)?;
                } else {
                    //Keep a constructor-selected hit/death/idle mode intact.
                    ctx.finish()?;
                    return Ok(PlacedControlOutcome {
                        finished: true,
                        continues_suffix: true,
                    });
                }
            }
        }
        0x6a => {
            let old = ctx.counter();
            ctx.set_phase(ShotPhase::AfterLaunch, old.wrapping_sub(1));
            if old == 0 {
                let herd = ctx
                    .services
                    .actor(slot)
                    .string_err()?
                    .words()
                    .body
                    .contact
                    .landing
                    .entry
                    .word_2a0;
                if herd != 0 {
                    //420c80's independent common herd suffix retains its own
                    //pending consumer. Ordinary17/18 mode0 creates no herd.
                    ctx.set_phase(ShotPhase::Aiming, ctx.counter());
                    ctx.enter(0x65, false, &[])?;
                } else {
                    enter_finishing(ctx)?;
                }
            }
        }
        0x6b => {
            let cells = ctx.controls.animal_actor[slot];
            if cells.ordinal_264 < cells.total_268 {
                //420580 initialized26c=0 for these class2 modes;420df0's
                //20ms subtraction expires immediately before the next69.
                ctx.controls.animal_actor[slot].ordinal_264 = cells.ordinal_264.wrapping_add(1);
                enter_before(ctx)?;
            } else if cells.input_260 != 0 && (cells.uses_258 as i32) < cells.limit_25c {
                ctx.set_phase(ShotPhase::Aiming, ctx.counter());
                ctx.enter(0x67, false, &[])?;
            } else {
                ctx.enter(0x65, false, &[])?;
                ctx.finish()?;
                return Ok(PlacedControlOutcome {
                    finished: true,
                    continues_suffix: true,
                });
            }
        }
        _ => {}
    }
    Ok(PlacedControlOutcome::CONTINUING)
}
