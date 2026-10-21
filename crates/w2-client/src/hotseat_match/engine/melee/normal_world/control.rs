use super::*;
use crate::StringErr;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::TurnPhase;
use w2_sim::launch_record::{LaunchRecordInput, launch_record_words};
use w2_sim::motion_step::MotionVelocity;

/// One existing physical actor visit, after its provider/common/health prefix.
/// Every cross-actor receiver and terrain change completes before returning.
pub(in crate::hotseat_match::engine) fn normal_actor_control(
    ctx: &mut NormalMeleeContext<'_, '_>,
    slot: usize,
) -> Result<MeleeControlOutcome, String> {
    let weapon_index = *ctx
        .controls
        .selected_weapons
        .get(slot)
        .ok_or("The melee actor slot is unavailable.")?;
    let weapon = *ctx
        .configuration
        .weapons
        .get(weapon_index)
        .ok_or("The melee selection is unavailable.")?;
    let profile = weapon
        .melee
        .ok_or("The selected normal weapon has no melee profile.")?;
    let id = profile.id();
    let actor = *ctx.services.actor(slot).string_err()?;
    let words = actor.words();
    let mode = words.body.contact.landing.entry.word_8c;
    let mut action = ctx.controls.melee[slot];
    let admitted_mode = match action.phase {
        MeleePhase::Before => mode == 0x69,
        MeleePhase::Actor => {
            (id == MeleeId::FirePunch && mode == 0x6c) || (id == MeleeId::Kamikaze && mode == 0x6d)
        }
        MeleePhase::After => mode == 0x6a,
        MeleePhase::Finishing => mode == 0x6b,
        MeleePhase::Aiming | MeleePhase::Retired => true,
    };
    if !admitted_mode {
        //An earlier synchronous hit/water/death owner has already selected
        //the actual mode. Retire the old delegate without overwriting it.
        action.interrupt();
        ctx.controls.melee[slot] = action;
        ctx.controls.finish_ammunition(slot);
        return Ok(MeleeControlOutcome::CONTINUING);
    }
    ctx.journal.flush(ctx.services).string_err()?;
    if action.phase == MeleePhase::Actor {
        let result = visit_actor(ctx, slot as u32, profile, &mut action.kamikaze)?;
        match result {
            ActorVisit::Continuing => {}
            ActorVisit::After => action.actor_finished(id),
            ActorVisit::Drowning | ActorVisit::Removed => {
                action.interrupt();
                ctx.controls.finish_ammunition(slot);
            }
        }
        ctx.controls.melee[slot] = action;
        ctx.journal.flush(ctx.services).string_err()?;
        return Ok(MeleeControlOutcome {
            finished: matches!(result, ActorVisit::Drowning | ActorVisit::Removed),
            continues_suffix: result.continues_suffix(),
        });
    }
    let active = ctx.turn.phase == TurnPhase::Active
        && ctx
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)
            == Some(slot);
    let control = action.control(
        id,
        words.provider.current.resource_8,
        words.provider.current.phase_c as i32,
        active,
        weapon.melee_actions,
    );
    let mut outcome = MeleeControlOutcome::CONTINUING;
    match control {
        MeleeControl::KamikazeLaunchPose => {
            ctx.pose(slot as u32, 0x69, 0x7e, false)?;
        }
        MeleeControl::Fire => {
            //423b70 snapshots the packet BEFORE424 and the factory branch.
            let packet = firing_packet(ctx, slot, profile)?;
            ctx.turn.record_firing_sequence(
                action.actions_used,
                weapon.melee_actions,
                weapon.counts_attack(),
            );
            ctx.record_retirement(slot, weapon.melee_retreat_ms)?;
            ctx.controls.ammo_pending[slot] = true;
            if let Some(cue) = profile.fire_sound() {
                NormalMeleeContext::sound(ctx, slot as u32, cue, 3)?;
            }
            match profile {
                MeleeProfile::Prod(_) | MeleeProfile::BaseballBat(_) => {
                    fire_instant(ctx, slot as u32, &actor, profile, packet)?;
                }
                MeleeProfile::FirePunch(_) | MeleeProfile::Kamikaze(_) => {
                    enter_actor(ctx, slot as u32, profile)?;
                    if id == MeleeId::Kamikaze {
                        *ctx.kamikaze_started = true;
                    }
                }
                MeleeProfile::DragonBall(profile) => {
                    ctx.spawn_dragon_ball(weapon_index, DragonBallTask::new(profile, packet))?;
                }
            }
            let actual_mode = ctx
                .services
                .actor(slot)
                .string_err()?
                .words()
                .body
                .contact
                .landing
                .entry
                .word_8c;
            action.dispatched(profile, actual_mode);
            if action.phase == MeleePhase::After {
                ctx.pose(slot as u32, 0x6a, id.after_resource().unwrap_or(0), false)?;
            } else if action.phase == MeleePhase::Retired {
                ctx.controls.finish_ammunition(slot);
            }
        }
        MeleeControl::Finishing => ctx.pose(slot as u32, 0x6b, 0, false)?,
        MeleeControl::Aiming => ctx.pose(slot as u32, 0x67, id.aim_resource(), true)?,
        MeleeControl::Retired => {
            ctx.pose(slot as u32, 0x65, 0, false)?;
            ctx.controls.finish_ammunition(slot);
            outcome.finished = true;
        }
        MeleeControl::None => {}
    }
    ctx.controls.melee[slot] = action;
    ctx.journal.flush(ctx.services).string_err()?;
    Ok(outcome)
}

fn firing_packet(
    ctx: &NormalMeleeContext<'_, '_>,
    slot: usize,
    profile: MeleeProfile,
) -> Result<[i32; 11], String> {
    let actor = ctx.services.actor(slot).string_err()?;
    let words = actor.words();
    let shooting = ctx.controls.shooting[slot];
    let direction = profile
        .packet_direction(shooting.aim, words.body.contact.word_1a0 as i32)
        .map_err(|error| format!("The melee firing direction is unavailable: {error:?}"))?;
    let [class, kind, subtype] = profile.id().discriminators();
    Ok(launch_record_words(LaunchRecordInput {
        position: GroundPosition::new(
            words.body.contact.landing.position.x,
            words.body.contact.landing.position.y,
        ),
        velocity: MotionVelocity::new(direction[0], direction[1]),
        descriptor_class: class,
        descriptor_subtype: subtype,
        descriptor_kind: kind,
        actor_21c: shooting.charge,
        identity: [
            words.body.contact.landing.entry.word_134,
            words.body.contact.landing.entry.word_138,
        ],
        auxiliary: ctx.controls.targets[slot]
            .map(|target| target.packet_words())
            .unwrap_or([0; 2]),
        selector_294: i32::from(shooting.high_bounce),
        selector_290: i32::from(shooting.fuse),
    })
    .map(|word| word as i32))
}

/// ROOT supplies the identity from the same ordered256 child registry. No
/// actor/provider prefix or ballistic movement is run for this attack task.
pub(in crate::hotseat_match::engine) fn normal_task_visit(
    ctx: &mut NormalMeleeContext<'_, '_>,
    source: u32,
    task: &mut DragonBallTask,
) -> Result<bool, String> {
    if source < MATCH_WORMS as u32 {
        return Err("A Dragon Ball visit requires its ordered child identity.".to_owned());
    }
    ctx.owner_slot(source)?;
    let mut staged = *task;
    let alive = visit_dragon_ball(ctx, source, &mut staged)?;
    ctx.journal.flush(ctx.services).string_err()?;
    *task = staged;
    Ok(alive)
}
