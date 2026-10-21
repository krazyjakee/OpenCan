//! Typed borrowed host and normal command adapter, using the same authoritative
//! actor, target, provider, inventory and committed request window as gameplay.

use super::super::{
    CheckedHotseatSetup, MatchControls, PreparedMatchResources, TurnState,
    request_journal::MatchRequestJournal, terrain_changes::TerrainChanges,
};
use super::installed;
use super::{MobilityAction, MobilityPhase, MobilitySettings};
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::{ShotPhase, TurnPhase};
use w2_sim::mobility_tools::{MobilityId, TeleportBefore};
use w2_sim::worm_movement::MovementMatchServices;

///Additional existing class3 factory owners, borrowed only when installed in
///the normal transaction. Tests of scalar borrowing need not invent these.
pub(in crate::hotseat_match::engine) struct MobilityForeign<'a> {
    pub fire: &'a mut super::super::fire_host::FireRegistryState,
    pub focus: &'a mut [u32; 5],
    pub busy: &'a mut bool,
    pub kamikaze_started: &'a mut bool,
    pub environment: Option<super::AttachedToolEnvironment<'a>>,
}

/// Lives only inside the existing MatchCore transaction. No actor, terrain,
/// tick counter, RNG or target is retained outside its original owner.
pub(in crate::hotseat_match::engine) struct NormalMobilityContext<'a, 'session> {
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub resources: &'a PreparedMatchResources,
    pub configuration: &'a CheckedHotseatSetup,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub changes: &'a mut TerrainChanges,
    pub journal: &'a mut MatchRequestJournal,
    ///Actual physical slot in SAME controls.mobility. Never lend a separate
    ///action/substate reference alongside controls or publish a copied slot.
    pub actor_slot: usize,
    pub settings: MobilitySettings,
    ///Reborrow the existing staged registry and sequence for synchronous
    ///foreign factories. An immutable view alone cannot implement the actual
    ///dispatch_class1 callback. Queries reborrow these without copying them.
    pub projectiles: &'a mut ProjectilePool,
    pub projectile_sequence: &'a mut u64,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    ///Same tick's retained launch receipts. They are already synchronously
    ///dispatched; the transaction excludes them from deferred ballistic construction.
    pub launches: &'a mut Vec<(usize, [u32; 11])>,
    pub foreign: Option<MobilityForeign<'a>>,
}

impl NormalMobilityContext<'_, '_> {
    pub(in crate::hotseat_match::engine) fn action(&self) -> &MobilityAction {
        &self.controls.mobility[self.actor_slot]
    }

    pub(in crate::hotseat_match::engine) fn action_mut(&mut self) -> &mut MobilityAction {
        &mut self.controls.mobility[self.actor_slot]
    }

    fn check_slot(&self, slot: usize) -> Result<(), String> {
        if slot != self.actor_slot || slot >= self.controls.mobility.len() {
            return Err(
                "The mobility context does not borrow this physical actor slot.".to_owned(),
            );
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), String> {
        self.journal.flush(self.services).string_err()
    }

    pub fn record_retirement(&mut self, slot: usize, descriptor_ms: i32) -> Result<(), String> {
        self.check_slot(slot)?;
        let eligible = self
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)
            == Some(slot)
            && self
                .services
                .actor(slot)
                .string_err()?
                .health()
                .is_some_and(|health| health.current > 0);
        //The mobility producer's258 cell is retained in this action. The
        //animal adapter's258 is a different family projection and can still
        //be zero after the actual tool/attached-throw increment.
        let uses = self.action().uses_258;
        let limit = self.controls.animal_actor[slot].limit_25c;
        //Teleport32, Bungee30 and Parachute31 store descriptor5c=0.
        self.turn.record_firing_sequence(uses, limit, false);
        self.turn.record_weapon_retirement(descriptor_ms, eligible);
        Ok(())
    }
}

///423490/422d30 route for an already selected mobility descriptor. A false
///result is a handled no-op, never permission to fall through to ballistic
///charging. Attached78/79/7a Fire goes to the single shared422ef0 adapter owned
///by60 before this grounded route, including when another weapon is selected.
pub(in crate::hotseat_match::engine) fn normal_fire(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
) -> Result<bool, String> {
    ctx.check_slot(slot)?;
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
    //Cached422d30: manual Parachute in75/76/77/7b does not require the
    //automatic fast-fall's13c/140/Vy guards. It checks168/260, stops45bee0
    //once, enters7a BEFORE its one factory/use and419480 completion.
    if matches!(mode, 0x75 | 0x76 | 0x77 | 0x7b) {
        if ctx.settings.id != MobilityId::Parachute {
            return Ok(false);
        }
        let words = installed::words(ctx, slot)?;
        if words.selected_168 == 0
            || words.input_260 == 0
            || !matches!(words.discriminators, [4, 12, _])
        {
            return Ok(false);
        }
        let selected = ctx.controls.selected_weapons[slot];
        if ctx.turn.phase != TurnPhase::Active
            || ctx
                .turn
                .active
                .map(crate::hotseat_match::controls::physical_slot)
                != Some(slot)
            || ctx.configuration.weapons[selected].id.value() != MobilityId::Parachute.raw()
            || ctx.controls.ammunition[selected][slot / 8] == 0
        {
            return Ok(false);
        }
        installed::before_fire_45bee0(ctx, slot)?;
        w2_sim::mobility_tools::MobilityWorld::enter(ctx, slot, 0x7a)?;
        w2_sim::mobility_tools::MobilityWorld::finish_tool_use(ctx, slot)?;
        ctx.flush()?;
        return Ok(true);
    }
    if !matches!(mode, 0x65..=0x67) {
        return Ok(false);
    }
    match ctx.settings.id {
        //423490 returns immediately for4/6 and4/12. Automatic activation
        //belongs solely to the actual off-edge/fast-fall callbacks.
        MobilityId::Bungee | MobilityId::Parachute => Ok(false),
        MobilityId::Teleport => begin_teleport(ctx, slot, ctx.settings),
    }
}

/// The normal BeginCharge route delegates Teleport here rather than creating a
/// ballistic shot. Its before counter belongs in this actor's existing
/// MatchControls family action. Placement/factory completion is a later actual
/// principal, never a relocation performed at button-down.
pub(in crate::hotseat_match::engine) fn begin_teleport(
    ctx: &mut NormalMobilityContext<'_, '_>,
    slot: usize,
    settings: MobilitySettings,
) -> Result<bool, String> {
    ctx.check_slot(slot)?;
    if settings.id != MobilityId::Teleport || settings != ctx.settings {
        return Err("This command adapter requires the Teleport descriptor.".to_owned());
    }
    let actor = ctx.services.actor(slot).string_err()?;
    let selected = *ctx
        .controls
        .selected_weapons
        .get(slot)
        .ok_or("The mobility actor has no selected weapon slot.")?;
    let weapon = ctx
        .configuration
        .weapons
        .get(selected)
        .ok_or("The selected mobility descriptor is unavailable.")?;
    if weapon.id.value() != settings.id.raw() {
        return Err("The mobility profile and selected physical descriptor disagree.".to_owned());
    }
    if ctx.turn.phase != TurnPhase::Active
        || ctx
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot)
            != Some(slot)
        || actor.health().is_none_or(|health| health.current <= 0)
        || !crate::hotseat_match::controls::ready(actor)
        || !matches!(
            actor.words().body.contact.landing.entry.word_8c,
            0x65..=0x67
        )
        || ctx.controls.shooting[slot].phase != ShotPhase::Aiming
        || !ctx.action().can_change_weapon()
        || ctx.controls.ammunition[selected][slot / 8] == 0
    {
        return Ok(false);
    }
    if !installed::fire_gate(ctx, slot)?.admitted() {
        return Ok(false);
    }
    let target =
        ctx.controls.targets[slot].ok_or("Choose a world destination before using Teleport.")?;
    if super::super::target_cursor::checked_teleport_target(ctx.resources, target.point())
        != Some(target)
    {
        return Err("The Teleport target is outside the prepared world.".to_owned());
    }
    //420580 kind4/subkind10: clear, append138, play cue24/kind3. The
    //before counter starts at1; no424, stock debit or relocation occurs here.
    let aim_pose = ctx.resources.pose(0x135, 0)?;
    let pose = ctx.resources.pose(0x138, 0)?;
    ctx.flush()?;
    if ctx
        .services
        .actor(slot)
        .string_err()?
        .words()
        .body
        .contact
        .landing
        .entry
        .word_8c
        != 0x67
    {
        //Use the same common controller entry as normal selection/aim. Its
        //420060 preamble owns21c/240/23c and the existing aim quantization;
        //the family supplies the verified135 pose, not a ballistic fallback.
        installed::enter(
            ctx,
            slot,
            &super::NormalMobilityEntry {
                mode: 0x67,
                clear: true,
                poses: &[aim_pose],
                roster_before_provider: None,
                coefficient_a8_after_provider: None,
            },
        )?;
    }
    {
        let action = ctx.action_mut();
        action.uses_258 = action.uses_258.wrapping_add(1);
    }
    w2_sim::mobility_tools::MobilityWorld::actor_update(ctx, slot)?;
    ctx.controls.shooting[slot].charge = 0;
    installed::arm_fire_264_268(ctx, slot)?;
    installed::before_fire_45bee0(ctx, slot)?;
    installed::enter(
        ctx,
        slot,
        &super::NormalMobilityEntry {
            mode: 0x69,
            clear: true,
            poses: &[pose],
            roster_before_provider: None,
            coefficient_a8_after_provider: None,
        },
    )?;
    ctx.services
        .emit_match_effect_kind(slot, 0x24, 3)
        .string_err()?;
    ctx.flush()?;
    ctx.action_mut().phase = MobilityPhase::TeleportBefore;
    ctx.action_mut().before = TeleportBefore::default();
    Ok(true)
}

mod adapter;
mod attached_teleport;
mod attached_throw;
mod control;
mod detach;
mod shared_control;
pub(in crate::hotseat_match::engine) use attached_teleport::normal_attached_teleport;
pub(in crate::hotseat_match::engine) use control::{
    normal_actor_control, normal_bungee_edge, normal_parachute_control, normal_parachute_fast_fall,
};
pub(in crate::hotseat_match::engine) use detach::normal_detach;
pub(in crate::hotseat_match::engine) use shared_control::{
    normal_aim_input, normal_attached_use, normal_hang_control,
};
