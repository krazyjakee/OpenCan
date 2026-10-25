//! Ninja Rope bindings for the normal client. The existing actor, registry,
//! constraint, inventory and journal remain the sole mutable authorities.
use super::ninja_rope::{NormalRopeContext, RopeAux};
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    ninja_rope::{
        AttachedFireWords, Class1ThrowField, HangInputs, RopeControlWords, RopeField, RopeUseWords,
    },
    provider_phase::ProviderPhaseEntry,
    worm_movement::{MovementMatchServices, ToolCoefficient, ToolEntryPlan},
};

fn selected(
    ctx: &NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<super::super::configuration::MatchWeapon, String> {
    let index = *ctx
        .controls
        .selected_weapons
        .get(slot)
        .ok_or("The rope physical slot is unavailable.")?;
    ctx.configuration
        .weapons
        .get(index)
        .copied()
        .ok_or_else(|| "The selected rope descriptor is unavailable.".into())
}
fn discriminators(ctx: &NormalRopeContext<'_, '_, '_>, slot: usize) -> Result<[u32; 3], String> {
    let weapon = selected(ctx, slot)?;
    Ok(ctx.configuration.weapon_discriminators[weapon.id.index()])
}
///ROOT supplies exact common actor/body/roster/command operations. No rope
///branch, raycast, corner search, shot arithmetic or algorithm lives in them.
pub(super) fn control_words(
    ctx: &NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<RopeControlWords, String> {
    let actor = ctx.services.actor(slot).string_err()?;
    let cells = ctx.controls.animal_actor[slot];
    Ok(RopeControlWords {
        mode_8c: actor.words().body.contact.landing.entry.word_8c,
        selected_168: cells.selected_168,
        input_260: cells.input_260,
        discriminators: discriminators(ctx, slot)?,
    })
}
pub(super) fn roster_blocked(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<bool, String> {
    //Exact415ed0 and415f00 address the SAME roster word at team*538+
    //worm*70-51c. The prepared physical slot owns that retained output.
    Ok(ctx.services.actor(slot).string_err()?.tools().roster_f00 != 0)
}
///Only actual21c/264/268 stores, with no family branch or stock debit.
pub(super) fn fire_words(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    words: [u32; 3],
) -> Result<(), String> {
    ctx.services.actor(slot).string_err()?;
    ctx.controls.shooting[slot].charge = words[0] as i32;
    ctx.controls.animal_actor[slot].ordinal_264 = words[1] as i32;
    ctx.controls.animal_actor[slot].total_268 = words[2] as i32;
    Ok(())
}
pub(super) fn auxiliary(
    ctx: &NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<RopeAux, String> {
    let actor = ctx.services.actor(slot).string_err()?;
    Ok(RopeAux {
        word_140: actor.tools().word_140,
        selected_168: ctx.controls.animal_actor[slot].selected_168,
        angle_104: actor.words().body.contact.landing.angle_d4 as i32,
    })
}
pub(super) fn position_fc(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    target: GroundPosition,
) -> Result<bool, String> {
    let registry = ctx.families.constraint_registry();
    constraint_host::position_fc(
        ctx.services,
        registry.resources,
        registry.configuration,
        registry.projectiles,
        registry.graves,
        registry.changes,
        slot,
        target,
    )
}
///4194f0 common numeric prefix only. Owned normal_fire runs421f70 once.
pub(super) fn common_entry(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    mode: u32,
    clear: bool,
    poses: &[ProviderPhaseEntry],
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
    if !matches!(mode, 0x78 | 0x79)
        && ctx
            .services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_104
            != 0
    {
        ctx.services
            .set_match_fall_context(slot, u32::from(ctx.configuration.fall_damage_percent))
            .string_err()?;
        ninja_rope::normal_release_constraint(ctx, slot)?;
    }
    if mode == 0x65 {
        let mask = w2_sim::terrain::MonoMask::new(
            ctx.resources.terrain.mask().layout(),
            &ctx.terrain.collision,
        )
        .string_err()?;
        ctx.services
            .enter_match_tool_idle(
                slot,
                MovementTerrain::new(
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
                    mode,
                    clear,
                    poses,
                    roster_before_provider: None,
                    coefficient_c8_after_provider: None,
                    parachute_6c: 0,
                },
            )
            .string_err()?;
        if mode == 0x67 && selected(ctx, slot)?.rope.is_some() {
            let aim = ctx.controls.shooting[slot].aim;
            let physical = selected(ctx, slot)?.id.value();
            ninja_rope::normal_aim(ctx, slot, previous, aim, physical)?;
        }
    }
    ctx.journal.flush(ctx.services).string_err()
}
pub(super) fn use_words(
    ctx: &NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<RopeUseWords, String> {
    let entry = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry;
    let cells = ctx.controls.animal_actor[slot];
    Ok(RopeUseWords {
        identity: [entry.word_134, entry.word_138],
        uses_258: cells.uses_258,
        word_25c: cells.limit_25c as u32,
        word_264: cells.ordinal_264 as u32,
        word_268: cells.total_268 as u32,
        selected_168: cells.selected_168,
    })
}

///419480 keeps the actor's current mode/provider, including an earlier
///synchronous interruption. Only its common fields and one425/debit are changed.
pub(super) fn reset(ctx: &mut NormalRopeContext<'_, '_, '_>, slot: usize) -> Result<(), String> {
    let entry = ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry;
    let old = ctx.controls.animal_actor[slot].selected_168;
    ctx.journal.flush(ctx.services).string_err()?;
    ctx.controls.animal_actor[slot].uses_258 = 0;
    ctx.controls.animal_actor[slot].limit_25c = 0;
    ctx.controls.animal_actor[slot].selected_168 = 0;
    ctx.services.set_match_herd_total(slot, 0).string_err()?;
    if old != 0 || ctx.controls.ammo_pending[slot] {
        ctx.journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x425,
                    words: [entry.word_134, entry.word_138, old],
                },
            )
            .string_err()?;
        ctx.controls.finish_ammunition(slot);
    }
    Ok(())
}
///Only actual common actor-cell projection/stores/reset. There is no family
///dispatch decision or algorithm in these callbacks.
pub(super) fn attached_words(
    ctx: &NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<AttachedFireWords, String> {
    ctx.services.actor(slot).string_err()?;
    let cells = ctx.controls.animal_actor[slot];
    Ok(AttachedFireWords {
        selected_168: cells.selected_168,
        input_260: cells.input_260,
        discriminators: discriminators(ctx, slot)?,
        uses_258: cells.uses_258,
        aim_lock_23c: ctx.controls.rope[slot].word_23c as u32,
        charge_21c: ctx.controls.shooting[slot].charge,
        word_264: cells.ordinal_264 as u32,
        word_268: cells.total_268 as u32,
    })
}
pub(super) fn class3_words(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    words: AttachedFireWords,
) -> Result<(), String> {
    ctx.services.actor(slot).string_err()?;
    ctx.controls.animal_actor[slot].uses_258 = words.uses_258;
    ctx.controls.shooting[slot].charge = words.charge_21c;
    ctx.controls.animal_actor[slot].ordinal_264 = words.word_264 as i32;
    ctx.controls.animal_actor[slot].total_268 = words.word_268 as i32;
    Ok(())
}
///Only the requested existing264/258/268/21c scalar;23c stays the SAME
///rope slot. This is not a class3 prelude or a whole snapshot publication.
pub(super) fn throw_word(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    field: Class1ThrowField,
    value: u32,
) -> Result<(), String> {
    ctx.services.actor(slot).string_err()?;
    match field {
        Class1ThrowField::AimLock23c => ctx.controls.rope[slot].word_23c = value as i32,
        Class1ThrowField::Word264 => ctx.controls.animal_actor[slot].ordinal_264 = value as i32,
        Class1ThrowField::Uses258 => ctx.controls.animal_actor[slot].uses_258 = value,
        Class1ThrowField::Word268 => ctx.controls.animal_actor[slot].total_268 = value as i32,
        Class1ThrowField::Charge21c => ctx.controls.shooting[slot].charge = value as i32,
    }
    Ok(())
}

pub(super) fn charge_21c(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    value: i32,
) -> Result<(), String> {
    ctx.controls.shooting[slot].charge = value;
    Ok(())
}
pub(super) fn aim_220(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    value: i32,
) -> Result<(), String> {
    ctx.controls.shooting[slot].aim = value;
    Ok(())
}
pub(super) fn directional_inputs(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    HangInputs(words): HangInputs,
) -> Result<(), String> {
    ctx.services
        .set_match_directional_inputs(slot, words)
        .string_err()
}
pub(super) fn word_2ac(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.services.set_tool_word_2ac(slot, value).string_err()
}
///The SAME61 BungeeState1d8, if a synchronous callback changes the mode.
pub(super) fn value_1d8(ctx: &NormalRopeContext<'_, '_, '_>, slot: usize) -> Result<i32, String> {
    Ok(ctx.controls.mobility[slot].bungee.spring_1d8)
}
pub(super) fn update_1d8(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    value: i32,
) -> Result<(), String> {
    ctx.controls.mobility[slot].bungee.spring_1d8 = value;
    Ok(())
}
pub(super) fn override_ec(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
) -> Result<u32, String> {
    Ok(ctx.services.actor(slot).string_err()?.combat().word_ec)
}
///Only the selected existing224/228/22c scalar; no whole stale snapshot.
pub(super) fn actor_word(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
    field: RopeField,
    value: i32,
) -> Result<(), String> {
    services
        .set_match_rope_word(slot, field, value)
        .string_err()
}
pub(super) fn coefficient_a8(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    slot: usize,
    value: i32,
) -> Result<(), String> {
    services
        .set_tool_coefficient(slot, ToolCoefficient::C8, value)
        .string_err()
}
pub(super) fn roster_415f80(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    amount: u32,
) -> Result<(), String> {
    let value = ctx
        .services
        .actor(slot)
        .string_err()?
        .tools()
        .roster_f80
        .wrapping_add(amount);
    ctx.services
        .set_roster_tool_word(slot, 0xf80, value)
        .string_err()
}
pub(super) fn roster_415f00(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.services
        .set_roster_tool_word(slot, 0xf00, value)
        .string_err()
}
pub(super) fn uses_258(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    value: u32,
) -> Result<(), String> {
    ctx.controls.animal_actor[slot].uses_258 = value;
    Ok(())
}
pub(super) fn command_424(
    ctx: &mut NormalRopeContext<'_, '_, '_>,
    slot: usize,
    words: [u32; 8],
) -> Result<(), String> {
    ctx.families.acknowledge_use(
        ctx.services,
        ctx.configuration,
        ctx.controls,
        ctx.journal,
        slot,
        words,
    )
}

///One temporary borrow of the normal tick's existing owners. This is not a
///second registry or an additional retained tool/action clock.
pub(super) struct RopeFamilies<'a> {
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub turn: &'a mut TurnState,
    pub projectiles: &'a mut ProjectilePool,
    pub sequence: &'a mut u64,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a mut terrain_changes::TerrainChanges,
    pub launches: &'a mut Vec<(usize, [u32; 11])>,
    pub use_requests: &'a mut Vec<(usize, [u32; 8])>,
    pub fire: &'a mut fire_host::FireRegistryState,
    pub focus: &'a mut [u32; 5],
    pub busy: &'a mut bool,
    pub kamikaze_started: &'a mut bool,
    pub environment: Option<mobility_tools::AttachedToolEnvironment<'a>>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct RopeInputOutcome {
    pub handled: bool,
    pub finished: bool,
}

impl RopeFamilies<'_> {
    pub fn visit<R>(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        consume: impl FnOnce(&mut NormalRopeContext<'_, '_, '_>) -> Result<R, String>,
    ) -> Result<R, String> {
        let resources = self.resources;
        let configuration = self.configuration;
        let terrain = self.changes.stage(resources)?;
        let mut ctx = NormalRopeContext {
            services,
            resources,
            journal,
            terrain: &terrain,
            configuration,
            controls,
            families: self,
        };
        consume(&mut ctx)
    }

    ///Called at the actual FIFO input boundary, before newly selected weapon
    ///dispatch and before the ordinary clear104 Jump admission.
    pub fn input(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
        action: MatchAction,
    ) -> Result<RopeInputOutcome, String> {
        let actor = services.actor(slot).string_err()?;
        let mode = actor.words().body.contact.landing.entry.word_8c;
        let angle = actor.words().body.contact.landing.angle_d4 as i32;
        let selected = controls.selected_weapons[slot];
        let weapon = self.configuration.weapons[selected];
        if weapon.rope.is_none() && !matches!(mode, 0x72 | 0x78) {
            return Ok(RopeInputOutcome::default());
        }
        let owns_input = self.turn.active.map(physical_slot) == Some(slot)
            && matches!(
                self.turn.phase,
                w2_sim::hotseat_match::TurnPhase::Active
                    | w2_sim::hotseat_match::TurnPhase::Retreat
            )
            && actor.health().is_some_and(|health| health.current > 0);
        if !owns_input {
            return Ok(RopeInputOutcome::default());
        }
        let firing_allowed = self.turn.phase == w2_sim::hotseat_match::TurnPhase::Active;
        journal.flush(services).string_err()?;
        let before = journal.requests.len();
        let handled = self.visit(services, controls, journal, |ctx| match action {
            MatchAction::Movement(tag) if mode == 0x78 && matches!(tag, 0x405 | 0x406) => {
                Ok(ninja_rope::normal_detach(ctx, slot, tag, angle)?
                    != w2_sim::ninja_rope::RopeDetachOutcome::NotHandled)
            }
            MatchAction::Aim { up, down } if mode == 0x78 => {
                ninja_rope::normal_aim_input(ctx, slot, up, down)
            }
            MatchAction::Aim { up, down } if weapon.rope.is_some() => {
                if matches!(mode, 0x65..=0x67)
                    && up != down
                    && super::super::controls::ready(ctx.services.actor(slot).string_err()?)
                {
                    ctx.controls.shooting[slot].aim(up, down);
                    let aim = ctx.controls.shooting[slot].aim;
                    if mode != 0x67 {
                        common_entry(ctx, slot, 0x67, false, &[])?;
                    } else {
                        ninja_rope::normal_aim(ctx, slot, mode, aim, weapon.id.value())?;
                    }
                }
                Ok(true)
            }
            MatchAction::BeginCharge if mode == 0x78 => {
                //A finished foreign425 leaves its attachment available for
                //retreat movement. It cannot restore the cleared168 and begin
                //another foreign use while the same countdown is running.
                //The separate72 repeat-rope path retains its original gate.
                if firing_allowed && ctx.controls.ammunition[selected][slot / 8] != 0 {
                    ctx.controls.animal_actor[slot].selected_168 = weapon.id.value();
                    let _ = ninja_rope::normal_rope_attached_fire(ctx, slot)?;
                }
                Ok(true)
            }
            MatchAction::BeginCharge if weapon.rope.is_some() || mode == 0x72 => {
                let settings = weapon
                    .rope
                    .or_else(|| {
                        ctx.configuration
                            .weapons
                            .iter()
                            .find_map(|weapon| weapon.rope)
                    })
                    .ok_or("The current rope mode has no checked original rope profile.")?;
                //4234d8/422d30: once the first attachment's419480 cleared168,
                //Fire is ignored until a412 selection retains the rope again.
                //Only the airborne72 repeat keeps its own224/228 gate.
                let cells = ctx.controls.animal_actor[slot];
                if mode != 0x72 && (cells.selected_168 == 0 || cells.input_260 == 0) {
                    return Ok(true);
                }
                if mode == 0x72 || ctx.controls.ammunition[selected][slot / 8] != 0 {
                    let aim = ctx.controls.shooting[slot].aim;
                    let _ = ninja_rope::normal_fire(ctx, slot, aim, settings)?;
                }
                Ok(true)
            }
            MatchAction::ReleaseFire if weapon.rope.is_some() || mode == 0x78 || mode == 0x72 => {
                Ok(true)
            }
            _ => Ok(false),
        })?;
        journal.flush(services).string_err()?;
        let finished = journal.requests[before..]
            .iter()
            .any(|(source, request)| *source == slot && request.tag == 0x425);
        Ok(RopeInputOutcome { handled, finished })
    }
}
impl RopeFamilies<'_> {
    ///Fresh readonly views of this SAME captured common transaction. C8/D4
    ///borrow them only for the immediate61 neutral-host call, so a prior
    ///foreign producer's current registry/terrain changes remain observable.
    pub(super) fn constraint_registry(&self) -> mobility_tools::ConstraintRegistry<'_> {
        mobility_tools::ConstraintRegistry {
            resources: self.resources,
            configuration: self.configuration,
            projectiles: self.projectiles,
            graves: self.graves,
            changes: self.changes,
        }
    }
    ///The same borrowed common controller; avoids two mutable turn captures.
    pub(super) fn request_turn_busy(&mut self) -> Result<(), String> {
        *self.busy = true;
        Ok(())
    }
    ///The actual first-attachment424 consumer, including the retained command
    ///payload, single debit latch and ordinary signed retirement owner.
    pub(super) fn acknowledge_use(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        configuration: &CheckedHotseatSetup,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
        words: [u32; 8],
    ) -> Result<(), String> {
        let weapon = configuration.weapons[controls.selected_weapons[slot]];
        if weapon.id.value() != words[7] {
            return Err(
                "The current descriptor does not match the rope attachment424 payload.".into(),
            );
        }
        if self.use_requests.len() == 1024 {
            return Err("The committed rope use receipt budget is full.".into());
        }
        journal.flush(services).string_err()?;
        journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x424,
                    words: [words[0], words[1], words[7]],
                },
            )
            .string_err()?;
        self.use_requests.push((slot, words));
        controls.ammo_pending[slot] = true;
        let terrain = self.changes.stage(self.resources)?;
        inventory_actions::record_team_firing_sequence(
            services,
            self.turn,
            self.resources,
            Some(&terrain.collision),
            slot,
            [words[2] as i32, words[3] as i32],
            crate::hotseat_match::configuration::descriptor_counts_attack(words[7]),
        )?;
        self.turn.record_weapon_retirement(
            weapon.fire_retreat_ms,
            self.turn.active.map(physical_slot) == Some(slot)
                && services
                    .actor(slot)
                    .string_err()?
                    .health()
                    .is_some_and(|h| h.current > 0),
        );
        Ok(())
    }
    pub(super) fn stop_sound(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
    ) -> Result<(), String> {
        journal.flush(services).string_err()?;
        controls.firearm_loop[slot] = false;
        Ok(())
    }
    ///Existing synchronous factory only; the owned child already executed
    ///all423060 guards/stores/velocity/origin and launch-record arithmetic.
    pub(super) fn dispatch_packet(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        configuration: &CheckedHotseatSetup,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
        packet: [u32; 11],
    ) -> Result<(), String> {
        let index = controls.selected_weapons[slot];
        let weapon = configuration.weapons[index];
        journal.flush(services).string_err()?;
        journal
            .retain_detached(
                slot,
                MovementRequest {
                    tag: 0x424,
                    words: [packet[0], packet[1], weapon.id.value()],
                },
            )
            .string_err()?;
        controls.ammo_pending[slot] = true;
        let sequence = controls.animal_actor[slot];
        let terrain = self.changes.stage(self.resources)?;
        inventory_actions::record_team_firing_sequence(
            services,
            self.turn,
            self.resources,
            Some(&terrain.collision),
            slot,
            [sequence.uses_258 as i32, sequence.limit_25c],
            weapon.counts_attack(),
        )?;
        self.turn.record_weapon_retirement(
            weapon.fire_retreat_ms,
            self.turn.active.map(physical_slot) == Some(slot)
                && services
                    .actor(slot)
                    .string_err()?
                    .health()
                    .is_some_and(|h| h.current > 0),
        );
        let mask = w2_sim::terrain::MonoMask::new(
            self.resources.terrain.mask().layout(),
            &terrain.collision,
        )
        .string_err()?;
        launch_into(
            configuration,
            self.resources,
            services.actors(),
            self.projectiles,
            self.sequence,
            Some(mask),
            index,
            packet,
            journal,
        )?;
        self.launches.push((index, packet));
        let resources = self.resources;
        let journal_cell = RefCell::new(journal);
        let common = RefCell::new((controls, &mut *self.turn, &mut *self.graves, &journal_cell));
        let fire = &mut *self.fire;
        homing::finish_constructors(
            configuration,
            resources,
            services,
            self.projectiles,
            self.sequence,
            self.changes,
            &mut |services, blast, rows, projectiles| {
                let mut common = common.borrow_mut();
                let (controls, turn, graves, journal) = &mut *common;
                settle_registered_blast(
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
                fire_host::dispatch(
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
                    fire,
                    event,
                )
            },
            &journal_cell,
        )
    }
    ///The existing animal425520 consumer at this SAME rope prefix, before
    ///water/principal. It owns herd semantics and synchronous constructors.
    pub(super) fn advance_attached_herd(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
    ) -> Result<bool, String> {
        let entry = services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry;
        if entry.word_8c != 0x78
            || entry.word_2a0 == 0
            || self.configuration.weapons[controls.selected_weapons[slot]]
                .animal
                .is_none()
        {
            return Ok(false);
        }
        let mut ctx = animal_actor::NormalAnimalActorContext {
            services,
            resources: self.resources,
            configuration: self.configuration,
            controls,
            turn: self.turn,
            projectiles: self.projectiles,
            sequence: self.sequence,
            graves: self.graves,
            changes: self.changes,
            journal,
            launches: self.launches,
            slot,
        };
        animals::normal_actor_after_suffix(&mut ctx)
    }
    pub(super) fn deploy_423190(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        _configuration: &CheckedHotseatSetup,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
    ) -> Result<(), String> {
        //The outer422ef0 already stopped once. The sole shared423190 kernel
        //uses the CURRENT descriptor, including installed class2 animals.
        self.visit(services, controls, journal, |ctx| {
            ninja_rope::normal_deploy_current_class2(ctx, slot).map(|_| ())
        })
    }
    pub(super) fn tool_4232d0(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        configuration: &CheckedHotseatSetup,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
    ) -> Result<(), String> {
        let weapon = configuration.weapons[controls.selected_weapons[slot]];
        if matches!(weapon.id.value(), 26 | 27 | 47) {
            let environment = self
                .environment
                .as_mut()
                .map(mobility_tools::AttachedToolEnvironment::reborrow);
            let common = melee_host::NormalMeleeContext {
                services,
                resources: self.resources,
                configuration,
                controls,
                turn: self.turn,
                projectiles: self.projectiles,
                effects: super::fire_host::CommonEffects {
                    sequence: self.sequence,
                    state: self.fire,
                },
                graves: self.graves,
                changes: self.changes,
                journal,
                kamikaze_started: self.kamikaze_started,
                task_source: None,
            };
            return mobility_tools::normal_attached_foreign_tool(
                common,
                self.launches,
                mobility_tools::AttachedUseSource::Rope,
                environment,
                slot,
            )
            .map(|_| ());
        }
        let settings = configuration.weapons[controls.selected_weapons[slot]]
            .mobility
            .ok_or("The selected attached tool has no installed checked direct producer.")?;
        if settings.id != w2_sim::mobility_tools::MobilityId::Teleport {
            return Err("This attached tool is not the installed4/10 Teleport producer.".into());
        }
        let mut ctx = mobility_tools::NormalMobilityContext {
            services,
            resources: self.resources,
            configuration,
            controls,
            turn: self.turn,
            changes: self.changes,
            journal,
            actor_slot: slot,
            settings,
            projectiles: self.projectiles,
            projectile_sequence: self.sequence,
            graves: self.graves,
            launches: self.launches,
            foreign: Some(mobility_tools::MobilityForeign {
                fire: self.fire,
                focus: self.focus,
                busy: self.busy,
                kamikaze_started: self.kamikaze_started,
                environment: self
                    .environment
                    .as_mut()
                    .map(mobility_tools::AttachedToolEnvironment::reborrow),
            }),
        };
        mobility_tools::normal_attached_teleport(&mut ctx, slot, settings).map(|_| ())
    }
    pub(super) fn dispatch_class3(
        &mut self,
        services: &mut MovementMatchServices<'_, MATCH_WORMS>,
        configuration: &CheckedHotseatSetup,
        controls: &mut MatchControls,
        journal: &mut request_journal::MatchRequestJournal,
        slot: usize,
    ) -> Result<(), String> {
        let settings = configuration.weapons[controls.selected_weapons[slot]]
            .strike
            .ok_or("The selected attached class3 has no checked carrier profile.")?;
        let mut receiver = strike_host::NormalStrikeActorContext {
            resources: self.resources,
            configuration,
            controls,
            turn: self.turn,
            projectiles: self.projectiles,
            sequence: self.sequence,
            graves: self.graves,
            changes: self.changes,
            journal,
            fire: self.fire,
            launches: self.launches,
            focus: self.focus,
            busy: self.busy,
            roster_guard: 0,
        };
        if !receiver.admission(slot).target_admitted {
            return Err("Choose a world target and direction for the attached strike.".into());
        }
        let packet =
            w2_sim::air_strikes::strike_launch_packet(receiver.launch_input(services, slot));
        receiver.construct_carrier(services, slot, settings, packet)
    }
}
