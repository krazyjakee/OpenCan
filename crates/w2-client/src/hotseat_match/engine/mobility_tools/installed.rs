//! Installed61 primitives over the sole normal transaction. Family arithmetic
//! stays in its existing producers; these adapters publish individual live cells.
use super::super::physical_slot;
use super::*;
use crate::StringErr;
use crate::hotseat_match::{MatchAction, MatchWeapon};
use w2_sim::worm_movement::MovementRequest;
use w2_sim::{
    ground_step::GroundPosition,
    mobility_tools::{AttachedTeleportCell, MobilityId},
    ninja_rope::{AttachedFireWords, HangInputs},
    worm_movement::{ToolCoefficient, ToolEntryPlan},
};

///The actual mode wins over a newly selected descriptor. The running tool's
///checked settings remain discoverable in the original prepared inventory.
pub(in crate::hotseat_match::engine) fn running_settings(
    controls: &super::super::MatchControls,
    configuration: &super::super::CheckedHotseatSetup,
    slot: usize,
    mode: u32,
) -> Option<MobilitySettings> {
    let current = controls.mobility[slot].active_tool(mode);
    if let Some(id) = current {
        configuration
            .weapons
            .iter()
            .find_map(|weapon| weapon.mobility.filter(|settings| settings.id == id))
    } else {
        configuration.weapons[controls.selected_weapons[slot]].mobility
    }
}

fn selected(ctx: &NormalMobilityContext<'_, '_>, slot: usize) -> MatchWeapon {
    ctx.configuration.weapons[ctx.controls.selected_weapons[slot]]
}
pub(super) fn auxiliary(
    ctx: &NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<MobilityAux, String> {
    let actor = ctx.services.actor(slot).string_err()?;
    let tools = actor.tools();
    Ok(MobilityAux {
        word_140: tools.word_140,
        word_168: ctx.controls.animal_actor[slot].selected_168,
        word_198: tools
            .clearance_198
            .ok_or("The actual registry-force constructor clearance is unavailable.")?,
        angle_104: actor.words().body.contact.landing.angle_d4 as i32,
    })
}
pub(super) fn coefficient(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    field: MobilityCoefficient,
    value: i32,
) -> Result<(), String> {
    let field = match field {
        MobilityCoefficient::VirtualA8 => ToolCoefficient::C8,
    };
    ctx.services
        .set_tool_coefficient(slot, field, value)
        .string_err()
}
pub(super) fn position(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    target: GroundPosition,
) -> Result<bool, String> {
    super::super::constraint_host::position_fc(
        ctx.services,
        ctx.resources,
        ctx.configuration,
        ctx.projectiles,
        ctx.graves,
        ctx.changes,
        slot,
        target,
    )
}
pub(super) fn enter(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    plan: &NormalMobilityEntry<'_>,
) -> Result<(), String> {
    ctx.journal.flush(ctx.services).string_err()?;
    let previous = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_8c;
    if !matches!(plan.mode, 0x78 | 0x79)
        && ctx
            .services
            .constraint_field(
                slot,
                w2_sim::mobility_tools::constraint::ConstraintField::Active104,
            )
            .string_err()?
            != 0
    {
        ctx.services
            .set_match_fall_context(slot, u32::from(ctx.configuration.fall_damage_percent))
            .string_err()?;
        normal_release_constraint(ctx, slot)?;
    }
    //420060 owns these actual aim/action fields, before its resolved135 pose.
    if plan.mode == 0x67 {
        ctx.controls.shooting[slot].charge = 0;
        ctx.controls.rope[slot].word_240 = 0;
        ctx.controls.rope[slot].word_23c = 0;
    }
    if plan.mode == 0x65 {
        let stage = ctx.changes.stage(ctx.resources)?;
        let mask =
            w2_sim::terrain::MonoMask::new(ctx.resources.terrain.mask().layout(), &stage.collision)
                .string_err()?;
        ctx.services
            .enter_match_tool_idle(
                slot,
                w2_sim::worm_movement::MovementTerrain::new(
                    mask,
                    ctx.resources.worm.mask(),
                    ctx.resources.worm.offset.0,
                    ctx.resources.worm.offset.1,
                ),
            )
            .string_err()?;
    } else {
        ctx.services
            .enter_match_tool_pose(
                slot,
                &ToolEntryPlan {
                    mode: plan.mode,
                    clear: plan.clear,
                    poses: plan.poses,
                    roster_before_provider: plan.roster_before_provider,
                    coefficient_c8_after_provider: plan.coefficient_a8_after_provider,
                    parachute_6c: ctx.settings.parameter_6c as i32,
                },
            )
            .string_err()?;
    }
    //4194f0/425 acknowledges only an exhausted action which leaves its action
    //mode. Tool6f keeps its pending debit until that actual exit.
    if previous == 0x6f && plan.mode != 0x6f {
        reset(ctx, slot)?;
    }
    ctx.journal.flush(ctx.services).string_err()
}
///Current selected descriptor and its actual common actor cells. This is
///not reconstructed from ctx.settings, which describes the running tool.
pub(super) fn words(
    ctx: &NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<AttachedFireWords, String> {
    ctx.services.actor(slot).string_err()?;
    let weapon = selected(ctx, slot);
    let metadata = weapon.id.metadata();
    let cells = ctx.controls.animal_actor[slot];
    Ok(AttachedFireWords {
        selected_168: cells.selected_168,
        input_260: cells.input_260,
        discriminators: [
            metadata.kind,
            metadata.subkind,
            weapon
                .mobility
                .map_or(metadata.mode, |settings| settings.parameter_6c),
        ],
        uses_258: ctx.controls.mobility[slot].uses_258 as u32,
        aim_lock_23c: ctx.controls.rope[slot].word_23c as u32,
        charge_21c: ctx.controls.shooting[slot].charge,
        word_264: cells.ordinal_264 as u32,
        word_268: cells.total_268 as u32,
    })
}
///Direct common23c/264/268 stores for selected4/10 and class1 throw. The
///owned adapter writes21c in existing shooting and258 in SAMEaction;
///The caller must not create another counter or reorder stores as class3.
pub(super) fn store(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    field: AttachedTeleportCell,
    value: u32,
) -> Result<(), String> {
    match field {
        AttachedTeleportCell::AimLock23c => ctx.controls.rope[slot].word_23c = value as i32,
        AttachedTeleportCell::Charge21c => ctx.controls.shooting[slot].charge = value as i32,
        AttachedTeleportCell::Uses258 => ctx.controls.mobility[slot].uses_258 = value as i32,
        AttachedTeleportCell::Ordinal264 => {
            ctx.controls.animal_actor[slot].ordinal_264 = value as i32
        }
        AttachedTeleportCell::Total268 => ctx.controls.animal_actor[slot].total_268 = value as i32,
    }
    Ok(())
}
///Common419480 clears its actual258/25c/168/2f8/2a0 cells;425/debit
///delivery is completed by the child through the existing ammunition owner.
pub(super) fn reset(ctx: &mut NormalMobilityContext<'_, '_>, slot: usize) -> Result<(), String> {
    let old = ctx.controls.animal_actor[slot].selected_168;
    ctx.journal.flush(ctx.services).string_err()?;
    let identity = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry;
    ctx.controls.mobility[slot].uses_258 = 0;
    ctx.controls.animal_actor[slot].uses_258 = 0;
    ctx.controls.animal_actor[slot].limit_25c = 0;
    ctx.controls.animal_actor[slot].selected_168 = 0;
    ctx.services.set_match_herd_total(slot, 0).string_err()?;
    //The complete419480 body always sends425, including a zero prior168.
    //Controller turn completion is a separate descriptor54 policy.
    ctx.journal
        .retain_detached(
            slot,
            MovementRequest {
                tag: 0x425,
                words: [identity.word_134, identity.word_138, old],
            },
        )
        .string_err()?;
    Ok(())
}

pub(super) fn mask(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.services.set_match_mask(slot, value).string_err()
}
pub(super) fn enabled_64(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.services.set_match_enabled(slot, value).string_err()
}
pub(super) fn clear_slope(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<(), String> {
    ctx.services.clear_match_slope(slot).string_err()
}
pub(super) fn registry_force_1c(ctx: &NormalMobilityContext<'_, '_>) -> Result<i32, String> {
    Ok(ctx.services.environment().force_y)
}
pub(super) fn directional_inputs(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    value: HangInputs,
) -> Result<(), String> {
    ctx.services
        .set_match_directional_inputs(slot, value.0)
        .string_err()
}
pub(super) fn word_2ac(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.services.set_tool_word_2ac(slot, value).string_err()
}
///Read the SAME rope owner's234 only if an immediate shared primitive
///changes the current79 mode to78 during41c710. No copied rope state.
pub(super) fn rope_limit_234(
    ctx: &NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<i32, String> {
    Ok(ctx.controls.rope[slot].word_234)
}
pub(super) fn override_ec(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<u32, String> {
    Ok(ctx.services.actor(slot).string_err()?.combat().word_ec)
}
pub(super) fn fire_gate(
    ctx: &NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<MobilityFireGate, String> {
    Ok(MobilityFireGate {
        word_168: ctx.controls.animal_actor[slot].selected_168,
        word_260: ctx.controls.animal_actor[slot].input_260,
        blocked_415ed0: ctx.services.actor(slot).string_err()?.tools().roster_f00 != 0,
    })
}
///423490 writes both existing264/268 cells to1 after zeroing21c and
///before45bee0. They remain the common shooting owner's cells.
pub(super) fn arm_fire_264_268(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<(), String> {
    ctx.controls.animal_actor[slot].ordinal_264 = 1;
    ctx.controls.animal_actor[slot].total_268 = 1;
    Ok(())
}
///Existing common before-fire service used by423490. Retained sound/state
///ownership stays with its actual producer; the child does not guess it.
pub(super) fn before_fire_45bee0(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<(), String> {
    ctx.controls.firearm_loop[slot] = false;
    Ok(())
}
///Only23c/258/21c/264/268 stores in original source order. Actual foreign
///family dispatch belongs to the direct consumers below, not this setter.
pub(super) fn attached_class3_words(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    value: AttachedFireWords,
) -> Result<(), String> {
    store(
        ctx,
        slot,
        AttachedTeleportCell::AimLock23c,
        value.aim_lock_23c,
    )?;
    store(ctx, slot, AttachedTeleportCell::Uses258, value.uses_258)?;
    store(
        ctx,
        slot,
        AttachedTeleportCell::Charge21c,
        value.charge_21c as u32,
    )?;
    store(ctx, slot, AttachedTeleportCell::Ordinal264, value.word_264)?;
    store(ctx, slot, AttachedTeleportCell::Total268, value.word_268)
}

///Direct owned family producers selected by the composition owner. Each
///constructs that family's actual borrowed context and calls its direct
///body AFTER60's one stop_sound; it contains no family algorithm,
///deferred dispatch queue, implicit detach or fallback shot.
///
///Only the existing synchronous class1 factory. The owned borrowed host
///already ran60's423060 producer and composed this exact current packet.
///Record its one launch/retirement/pending debit in the existing owners;
///do not invoke423060,422ef0,424090 or a second45bee0 here.
pub(super) fn dispatch_class1(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    packet: [u32; 11],
) -> Result<(), String> {
    let index = ctx.controls.selected_weapons[slot];
    let weapon = ctx.configuration.weapons[index];
    let terrain = ctx.changes.stage(ctx.resources)?;
    let mask =
        w2_sim::terrain::MonoMask::new(ctx.resources.terrain.mask().layout(), &terrain.collision)
            .string_err()?;
    ctx.journal.flush(ctx.services).string_err()?;
    ctx.journal
        .retain_detached(
            slot,
            MovementRequest {
                tag: 0x424,
                words: [packet[0], packet[1], weapon.id.value()],
            },
        )
        .string_err()?;
    ctx.controls.ammo_pending[slot] = true;
    ctx.record_retirement(slot, weapon.fire_retreat_ms)?;
    super::super::launch_into(
        ctx.configuration,
        ctx.resources,
        ctx.services.actors(),
        ctx.projectiles,
        ctx.projectile_sequence,
        Some(mask),
        index,
        packet,
        ctx.journal,
    )?;
    ctx.launches.push((index, packet));
    let journal_cell = std::cell::RefCell::new(&mut *ctx.journal);
    let common = std::cell::RefCell::new((
        &mut *ctx.controls,
        &mut *ctx.turn,
        &mut *ctx.graves,
        &journal_cell,
    ));
    let foreign = std::cell::RefCell::new(ctx.foreign.as_mut());
    let resources = ctx.resources;
    let configuration = ctx.configuration;
    super::super::homing::finish_constructors(
        configuration,
        resources,
        ctx.services,
        ctx.projectiles,
        ctx.projectile_sequence,
        ctx.changes,
        &mut |services, blast, rows, projectiles| {
            let mut common = common.borrow_mut();
            let (controls, turn, graves, journal) = &mut *common;
            super::super::settle_registered_blast(
                blast,
                services,
                resources,
                rows,
                controls,
                turn,
                graves,
                &mut journal.borrow_mut(),
                configuration,
                projectiles,
            )
        },
        &mut |services, projectiles, sequence, changes, terrain, event| {
            let mut common = common.borrow_mut();
            let (controls, turn, graves, journal) = &mut *common;
            let mut foreign = foreign.borrow_mut();
            let foreign = foreign
                .as_mut()
                .ok_or("The attached fire factory owners were not lent by this transaction.")?;
            super::super::fire_host::dispatch(
                services,
                resources,
                configuration,
                controls,
                turn,
                projectiles,
                sequence,
                graves,
                changes,
                terrain,
                &mut journal.borrow_mut(),
                foreign.fire,
                event,
            )
        },
        &journal_cell,
    )
}

pub(super) fn deploy(ctx: &mut NormalMobilityContext<'_, '_>, slot: usize) -> Result<(), String> {
    super::super::placed_actor::NormalPlacedActorContext {
        services: ctx.services,
        resources: ctx.resources,
        configuration: ctx.configuration,
        controls: ctx.controls,
        turn: ctx.turn,
        projectiles: ctx.projectiles,
        sequence: ctx.projectile_sequence,
        graves: ctx.graves,
        changes: ctx.changes,
        journal: ctx.journal,
        launches: ctx.launches,
        slot,
    }
    .airborne_drop(true)
    .map(|_| ())
}
pub(super) fn dispatch_strike(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<(), String> {
    let settings = selected(ctx, slot)
        .strike
        .ok_or("The selected attached class3 has no checked carrier profile.")?;
    let foreign = ctx
        .foreign
        .as_mut()
        .ok_or("The attached class3 factory owners were not lent by this transaction.")?;
    let mut receiver = super::super::strike_host::NormalStrikeActorContext {
        resources: ctx.resources,
        configuration: ctx.configuration,
        controls: ctx.controls,
        turn: ctx.turn,
        projectiles: ctx.projectiles,
        sequence: ctx.projectile_sequence,
        graves: ctx.graves,
        changes: ctx.changes,
        journal: ctx.journal,
        launches: ctx.launches,
        fire: foreign.fire,
        focus: foreign.focus,
        busy: foreign.busy,
        roster_guard: 0,
    };
    let admission = receiver.admission(slot);
    if !admission.target_admitted {
        return Err("Choose a world target and direction for the attached strike.".into());
    }
    let packet =
        w2_sim::air_strikes::strike_launch_packet(receiver.launch_input(ctx.services, slot));
    receiver.construct_carrier(ctx.services, slot, settings, packet)
}

pub(super) fn dispatch_tool(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<(), String> {
    let foreign = ctx
        .foreign
        .as_mut()
        .ok_or("The attached tool's actual common owners were not lent by this transaction.")?;
    let environment = foreign
        .environment
        .as_mut()
        .map(super::AttachedToolEnvironment::reborrow);
    let common = super::super::melee_host::NormalMeleeContext {
        services: ctx.services,
        resources: ctx.resources,
        configuration: ctx.configuration,
        controls: ctx.controls,
        turn: ctx.turn,
        projectiles: ctx.projectiles,
        effects: super::super::fire_host::CommonEffects {
            sequence: ctx.projectile_sequence,
            state: foreign.fire,
        },
        graves: ctx.graves,
        changes: ctx.changes,
        journal: ctx.journal,
        kamikaze_started: foreign.kamikaze_started,
        task_source: None,
    };
    super::normal_attached_foreign_tool(
        common,
        ctx.launches,
        super::AttachedUseSource::Mobility,
        environment,
        slot,
    )
    .map(|_| ())
}

///Human input at the existing FIFO command boundary. Attached use and Jump
///precede the newly selected family and the legacy clear104 Jump guard.
pub(in crate::hotseat_match::engine) fn route_input(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    action: MatchAction,
) -> Result<bool, String> {
    let mode = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_8c;
    match action {
        MatchAction::SelectWeapon(_) | MatchAction::CycleWeapon
            if !ctx.controls.mobility[slot].can_change_weapon() =>
        {
            Ok(true)
        }
        MatchAction::SetTarget(target)
            if selected(ctx, slot).id.value() == MobilityId::Teleport.raw() =>
        {
            if ctx.turn.phase != w2_sim::hotseat_match::TurnPhase::Active
                || ctx.controls.shooting[slot].phase != w2_sim::hotseat_match::ShotPhase::Aiming
                || !ctx.controls.mobility[slot].can_change_weapon()
                || ctx.controls.ammunition[ctx.controls.selected_weapons[slot]][slot / 8] == 0
                || super::super::target_cursor::checked_teleport_target(
                    ctx.resources,
                    target.point(),
                ) != Some(target)
            {
                return Err(
                    "The Teleport target is outside its active aiming context or world bounds."
                        .into(),
                );
            }
            ctx.controls.targets[slot] = Some(target);
            Ok(true)
        }
        MatchAction::Movement(tag) if matches!(tag, 0x405 | 0x406) => {
            Ok(normal_detach(ctx, slot, tag)?
                != w2_sim::mobility_tools::MobilityDetachOutcome::NotHandled)
        }
        MatchAction::Aim { up, down } => {
            if normal_aim_input(ctx, slot, up, down)? {
                return Ok(true);
            }
            if selected(ctx, slot).mobility.is_none() {
                return Ok(false);
            }
            if selected(ctx, slot).id.value() == MobilityId::Teleport.raw()
                && up != down
                && matches!(mode, 0x65..=0x67)
                && ctx.turn.phase == w2_sim::hotseat_match::TurnPhase::Active
            {
                let pose = ctx.resources.pose(0x135, 0)?;
                enter(
                    ctx,
                    slot,
                    &NormalMobilityEntry {
                        mode: 0x67,
                        clear: true,
                        poses: &[pose],
                        roster_before_provider: None,
                        coefficient_a8_after_provider: None,
                    },
                )?;
            }
            //Bungee/Parachute have no4238f0 ground aiming resource. Their
            //Up/Down intents steer only a running tool; never show a grenade.
            Ok(true)
        }
        MatchAction::BeginCharge => {
            if ctx.turn.phase != w2_sim::hotseat_match::TurnPhase::Active {
                return Ok(true);
            }
            let index = ctx.controls.selected_weapons[slot];
            if ctx.controls.ammunition[index][slot / 8] == 0 {
                return Ok(true);
            }
            if matches!(mode, 0x79 | 0x7a) {
                return normal_attached_use(ctx, slot).map(|outcome| outcome.is_some());
            }
            if selected(ctx, slot).mobility.is_some() {
                normal_fire(ctx, slot)?;
                return Ok(true);
            }
            Ok(false)
        }
        MatchAction::ReleaseFire
            if selected(ctx, slot).mobility.is_some()
                || ctx.controls.mobility[slot].active_tool(mode).is_some() =>
        {
            Ok(true)
        }
        _ => Ok(false),
    }
}

///Derived ordinary-client guidance; no gameplay state or presentation clock.
pub(in crate::hotseat_match) fn hud_hint(
    core: &crate::hotseat_match::MatchCore,
) -> Option<&'static str> {
    let slot = core.turn.active.map(physical_slot)?;
    if !matches!(
        core.turn.phase,
        w2_sim::hotseat_match::TurnPhase::Active | w2_sim::hotseat_match::TurnPhase::Retreat
    ) {
        return None;
    }
    let actor = core.movement().actors()[slot].as_ref()?;
    match actor.words().body.contact.landing.entry.word_8c {
        0x79 => Some("Bungee attached. Arrow controls adjust the swing; Jump detaches."),
        0x7a => Some("Parachute open. Arrow controls steer; Jump closes it."),
        0x6f => Some("Teleporting to the retained world destination."),
        0x69 if core.controls.mobility[slot].phase == MobilityPhase::TeleportBefore => {
            Some("Preparing Teleport.")
        }
        _ => match core.configuration.weapons[core.controls.selected_weapons[slot]]
            .mobility?
            .id
        {
            MobilityId::Bungee => Some("Bungee activates when walking off a suitable ledge."),
            MobilityId::Parachute => {
                Some("Parachute opens during a fast fall, or use Fire while airborne.")
            }
            MobilityId::Teleport => Some("Choose a world destination, then use Fire to teleport."),
        },
    }
}
