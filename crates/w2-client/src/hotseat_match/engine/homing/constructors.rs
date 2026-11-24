//! Synchronous projectile constructor settlement, weapon profile resolution, and staged terrain.

use super::super::terrain_changes::LazyStagedTerrain;
use super::super::{
    CheckedHotseatSetup, MatchControls, PreparedMatchResources, ProjectilePool, TurnState,
    fire_host, inventory_actions, launch_into, physical_slot, request_journal,
    settle_registered_blast, terrain_changes,
};
use super::explosion::explosion;
use super::{BlastReceiver, FireReceiver, JournalCell};
use crate::StringErr;
use crate::hotseat_match::MatchWeapon;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::{MATCH_WORMS, clear_ordinary_crater};
use w2_sim::worm_movement::{MovementMatchServices, MovementRequest};

pub(in crate::hotseat_match::engine) fn profile(
    configuration: &CheckedHotseatSetup,
    weapon: usize,
    secondary: bool,
) -> Result<MatchWeapon, String> {
    let mut result = *configuration
        .weapons
        .get(weapon)
        .ok_or("The selected weapon is unavailable.")?;
    if let Some(strike) = result.strike {
        let payload = strike.payload.projectile();
        result.ballistic = payload.ballistic;
        result.body_mode = payload.body_mode;
        result.blast_power = payload.blast_power;
        result.blast_variation_percent = payload.blast_variation_percent;
        result.impulse_percent = payload.impulse_percent;
        result.blast_y_offset_percent = payload.blast_y_offset_percent;
        result.homing = payload.homing;
        result.remote = payload.remote;
        result.fire = strike.payload.fire();
        result.children = None;
        result.animal = None;
        return Ok(result);
    }
    if secondary {
        let child = result
            .children
            .ok_or("The selected weapon has no child projectile profile.")?;
        result.ballistic = child.ballistic;
        result.body_mode = child.body_mode;
        result.blast_power = child.blast_power;
        result.blast_variation_percent = child.blast_variation_percent;
        result.impulse_percent = child.impulse_percent;
        result.blast_y_offset_percent = child.blast_y_offset_percent;
        result.children = None;
        result.animal = None;
        //A secondary owns its own descriptor. In particular Ming fragments
        //must not retain the primary's class2/fuse-policy projection.
        result.placed = None;
        result.homing = child.homing;
        result.remote = child.remote;
    }
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
fn finish_constructors(
    configuration: &CheckedHotseatSetup,
    resources: &PreparedMatchResources,
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    projectiles: &mut ProjectilePool,
    sequence: &mut u64,
    blasts: &mut terrain_changes::TerrainChanges,
    receiver: &mut BlastReceiver<'_>,
    fire_receiver: &mut FireReceiver<'_>,
    journal: &JournalCell<'_>,
) -> Result<(), String> {
    if !projectiles
        .iter()
        .flatten()
        .any(|body| body.constructor_pending)
    {
        return Ok(());
    }
    let mut terrain = LazyStagedTerrain::from_changes(resources, blasts)?;
    let mut pending: Vec<_> = projectiles
        .iter()
        .enumerate()
        .filter_map(|(slot, body)| {
            body.filter(|body| body.constructor_pending)
                .map(|body| (body.order, slot))
        })
        .collect();
    pending.sort_unstable();
    for (_, slot) in pending {
        if let Some(active) = projectiles[slot] {
            explosion(
                configuration,
                resources,
                services,
                projectiles,
                sequence,
                active,
                slot,
                &mut terrain,
                blasts,
                &mut Vec::new(),
                receiver,
                fire_receiver,
                journal,
            )?;
            journal.borrow_mut().remove_projectile(slot, active.order)?;
            projectiles[slot] = None;
        }
    }
    Ok(())
}

/// Shared borrowed context for synchronous constructor blast/fire settlement.
pub(in crate::hotseat_match::engine) struct ConstructorContext<'a, 'session> {
    pub configuration: &'a CheckedHotseatSetup,
    pub resources: &'a PreparedMatchResources,
    pub services: &'a mut MovementMatchServices<'session, MATCH_WORMS>,
    pub controls: &'a mut MatchControls,
    pub turn: &'a mut TurnState,
    pub projectiles: &'a mut ProjectilePool,
    pub sequence: &'a mut u64,
    pub graves: &'a mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    pub changes: &'a mut terrain_changes::TerrainChanges,
    pub journal: &'a mut request_journal::MatchRequestJournal,
    pub fire: Option<&'a mut fire_host::FireRegistryState>,
    pub missing_fire_error: &'static str,
}

/// Wraps the common `RefCell` blast/fire receiver setup around `finish_constructors`.
pub(in crate::hotseat_match::engine) fn finish_constructors_with_context(
    ctx: ConstructorContext<'_, '_>,
) -> Result<(), String> {
    let configuration = ctx.configuration;
    let resources = ctx.resources;
    let missing_fire_error = ctx.missing_fire_error;
    let journal_cell = std::cell::RefCell::new(ctx.journal);
    let common = std::cell::RefCell::new((ctx.controls, ctx.turn, ctx.graves, ctx.fire));
    finish_constructors(
        configuration,
        resources,
        ctx.services,
        ctx.projectiles,
        ctx.sequence,
        ctx.changes,
        &mut |services, blast, rows, projectiles| {
            let mut common = common.borrow_mut();
            let (controls, turn, graves, _) = &mut *common;
            settle_registered_blast(
                blast,
                services,
                resources,
                rows,
                controls,
                turn,
                graves,
                &mut journal_cell.borrow_mut(),
                configuration,
                projectiles,
            )
        },
        &mut |services, projectiles, sequence, changes, terrain, event| {
            let mut common = common.borrow_mut();
            let (controls, turn, graves, fire) = &mut *common;
            let fire = fire
                .as_deref_mut()
                .ok_or_else(|| missing_fire_error.to_owned())?;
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
                &mut journal_cell.borrow_mut(),
                fire,
                event,
            )
        },
        &journal_cell,
    )
}

/// Shared `0x424` detached request, team firing sequence, retirement recording,
/// `launch_into`, and synchronous constructor settlement used by placed and rope launches.
pub(in crate::hotseat_match::engine) fn dispatch_detached_launch(
    slot: usize,
    owner_words: [u32; 2],
    packet: [u32; 11],
    launches: &mut Vec<(usize, [u32; 11])>,
    ctx: ConstructorContext<'_, '_>,
) -> Result<(), String> {
    let index = ctx.controls.selected_weapons[slot];
    let weapon = ctx.configuration.weapons[index];
    ctx.journal.flush(ctx.services).string_err()?;
    ctx.journal
        .retain_detached(
            slot,
            MovementRequest {
                tag: 0x424,
                words: [owner_words[0], owner_words[1], weapon.id.value()],
            },
        )
        .string_err()?;
    ctx.controls.ammo_pending[slot] = true;
    let sequence = ctx.controls.animal_actor[slot];
    {
        let collision = ctx.changes.collision(ctx.resources)?;
        inventory_actions::record_team_firing_sequence(
            ctx.services,
            ctx.turn,
            ctx.resources,
            Some(&collision),
            slot,
            [sequence.uses_258 as i32, sequence.limit_25c],
            weapon.counts_attack(),
        )?;
        ctx.turn.record_weapon_retirement(
            weapon.fire_retreat_ms,
            ctx.turn.active.map(physical_slot) == Some(slot)
                && ctx
                    .services
                    .actor(slot)
                    .string_err()?
                    .health()
                    .is_some_and(|health| health.current > 0),
        );
        let mask =
            w2_sim::terrain::MonoMask::new(ctx.resources.terrain.mask().layout(), &collision)
                .string_err()?;
        launch_into(
            ctx.configuration,
            ctx.resources,
            ctx.services.actors(),
            ctx.projectiles,
            ctx.sequence,
            Some(mask),
            index,
            packet,
            ctx.journal,
        )?;
    }
    launches.push((index, packet));
    finish_constructors_with_context(ctx)
}

#[derive(Clone)]
pub(in crate::hotseat_match::engine) struct StagedTerrain {
    pub(in crate::hotseat_match::engine) collision: Vec<u8>,
    pub(in crate::hotseat_match::engine) cluster:
        Option<super::super::super::resources::ClusterTerrain>,
}

impl StagedTerrain {
    pub(in crate::hotseat_match::engine) fn apply(
        &mut self,
        resources: &PreparedMatchResources,
        position: GroundPosition,
        power: i32,
    ) -> Result<(), String> {
        let mut collision = w2_sim::terrain::MonoMaskMut::new(
            resources.terrain.mask().layout(),
            &mut self.collision,
        )
        .map_err(|error| format!("Blast collision staging failed: {error:?}"))?;
        if let Some(cluster) = &mut self.cluster {
            let material = w2_sim::terrain::MonoMaskMut::new(
                cluster.material.layout,
                &mut cluster.material.rows,
            )
            .map_err(|error| format!("Blast material staging failed: {error:?}"))?;
            let mut surface = w2_sim::cluster_weapons::ClusterCraterSurface::new(
                collision,
                material,
                &mut cluster.indexed,
                cluster.indexed_stride,
                cluster.soil.as_ref(),
                cluster.grass,
            )
            .map_err(|error| format!("Blast terrain planes are unavailable: {error:?}"))?;
            surface.apply(position, power);
            Ok(())
        } else {
            clear_ordinary_crater(&mut collision, position, power)
                .map(|_| ())
                .map_err(|error| format!("Blast terrain staging failed: {error:?}"))
        }
    }
}
