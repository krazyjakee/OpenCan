//!Immutable anonymous Main8e5c primary, copied from initialized568c BEFORE
//!WEP application, with only+C=41e00 and+64=0 overrides. It is never weapon19
//!stock, a prepared profile index or a clone of user-modified Sheep settings.
use super::super::{animals, fire_host::NormalFireContext};
use super::*;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    animal_weapons::AnimalId,
    cluster_weapons::{ClusterTrailProfile, RemoteSelector},
    fire_hazards::FireBlast,
    ground_step::GroundPosition,
    hotseat_match::BallisticProfile,
};

pub(in crate::hotseat_match::engine) const fn settings() -> animals::AnimalSettings {
    animals::AnimalSettings {
        id: AnimalId::Sheep,
        ballistic: BallisticProfile {
            force_velocity_percent: 100,
            force_wind_percent: 0,
            force_random_percent: 0,
            force_gravity_percent: 100,
            bounce_percent: 0,
            friction_percent: 0,
            collision_mask: 0x41e00 | 0xe45e00,
            impact_detonation_mask: 0x41e00,
            primary_fuse_ms: 20000,
            secondary_fuse_ms: 0,
            late_fuse_notice: false,
        },
        blast_power: 75,
        blast_variation_percent: 0,
        impulse_percent: 100,
        blast_y_offset_percent: 0,
        remote: RemoteSelector::None,
        mode4_words: [100, 4, 0, 0, 0, 25, 100, 18, -10],
        flight_words: [0; 4],
        offspring: None,
        secondary_requires_rest: false,
        secondary_fuse_cue: 0,
        trail: ClusterTrailProfile {
            dry_rate: 0,
            wet_rate: 50,
        },
        trail_lifetime_percent: 100,
        control_word_bc: 5000,
        launch_power_percent: 5,
        footprint_selector: 3,
        sprite: 460,
        sprite_kind: 6,
        extra_sprite: 629,
    }
}

pub(super) fn construct(
    fire: &mut NormalFireContext<'_, '_>,
    packet: [u32; 11],
) -> Result<bool, String> {
    let slot = fire
        .projectiles
        .free_slot()
        .ok_or(super::super::POOL_BOUND)?;
    let next = fire
        .sequence
        .checked_add(1)
        .ok_or("World appearance order is exhausted.")?;
    let settings = settings();
    let (body, state) = settings.initialize_body(packet, fire.configuration.friction_byte);
    let geometry = super::initial::ConstructionGeometry {
        resources: fire.resources,
        actors: fire.services.actors(),
        entries: fire.projectiles,
        holder: 3,
        collision: Some(&fire.terrain.collision),
        exclude: None,
    };
    let requested = GroundPosition::new(packet[2] as i32, packet[3] as i32);
    let blocked = geometry.query(requested, 0x41e00 | 0x40000)?;
    let order = *fire.sequence;
    let mut entry = super::initial::entry(
        body,
        WorldObjectState::BreakupSheep,
        packet,
        order,
        fire.projectiles.iter().flatten().count() as u32,
    );
    entry.animal = Some(state);
    fire.journal.register_projectile(
        slot,
        order,
        super::super::common_registry::RegistrationKind::PhysicalAppend,
        super::super::request_journal::MatchRequestJournal::source_actor(&packet),
    )?;
    fire.projectiles[slot] = Some(entry);
    *fire.sequence = next;
    if blocked {
        //435b40 calls436db0 NOW, before returning to458680's cue12.
        let current = fire.current_slot.replace(slot);
        let result = explode(fire, requested);
        fire.current_slot = current;
        result?;
        fire.journal.remove_projectile(slot, order)?;
        fire.projectiles[slot] = None;
    }
    Ok(true)
}

pub(super) fn explode(
    fire: &mut NormalFireContext<'_, '_>,
    position: GroundPosition,
) -> Result<(), String> {
    //45cad0 consumes its one percentage draw even for zero variation.
    let power = fire
        .services
        .with_random(|random| Ok::<_, String>(random.percentage_variation(75, 0)))?;
    //436db0 always passes final1, so receivers send their3fe percentage.
    fire.emit_blast(
        None,
        FireBlast {
            position,
            power,
            impulse_percent: 100,
            effect_word: 1,
            flags: 0,
        },
        true,
    )
}

impl w2_sim::world_objects::CrateBreakupHost for NormalFireContext<'_, '_> {
    fn construct_breakup_sheep(&mut self, packet: [u32; 11]) -> Result<bool, String> {
        construct(self, packet)
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::hotseat_match::engine) fn visit(
    services: &mut w2_sim::worm_movement::MovementMatchServices<'_, MATCH_WORMS>,
    resources: &crate::hotseat_match::PreparedMatchResources,
    configuration: &crate::hotseat_match::CheckedHotseatSetup,
    controls: &mut crate::hotseat_match::MatchControls,
    turn: &mut w2_sim::hotseat_match::TurnState,
    entries: &mut super::super::ProjectilePool,
    sequence: &mut u64,
    graves: &mut [Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &mut super::super::terrain_changes::TerrainChanges,
    terrain: &mut super::super::homing::StagedTerrain,
    journal: &mut super::super::request_journal::MatchRequestJournal,
    fire_state: &mut super::super::fire_host::FireRegistryState,
    scene_tasks: &mut super::super::environment_rules::SceneTasks,
    marker: &mut [u32; 5],
    slot: usize,
    active: &mut super::super::MatchProjectile,
    removal_y: i32,
) -> Result<(), String> {
    use super::super::{animal_host, contacts, homing};
    let state = active
        .animal
        .take()
        .ok_or("The anonymous world projectile lost its retained state.")?;
    let stage = std::cell::RefCell::new(std::mem::replace(
        terrain,
        homing::StagedTerrain {
            collision: Vec::new(),
            cluster: None,
        },
    ));
    let mut contacts = animal_host::StagedContacts {
        inner: contacts(resources, services.actors())?,
        stage: &stage,
        resources,
        world: WorldContactView::new(entries, slot, 3),
    };
    let result = animal_host::visit(
        &mut animal_host::NormalAnimalContext {
            effects: super::super::fire_host::CommonEffects {
                sequence,
                state: fire_state,
            },
            scene_tasks,
            services,
            resources,
            configuration,
            controls,
            turn,
            projectiles: entries,
            graves,
            changes,
            journal,
            marker,
            body: &mut active.body,
            contacts: &mut contacts,
            packet: active.packet,
            order: active.order,
            registry_slot: slot,
            loop_cue: &mut active.animal_loop,
        },
        settings(),
        state,
        &mut active.remote,
        &mut active.trail,
        removal_y,
        |_| Ok(0),
    );
    contacts.world.commit_velocities(entries);
    *terrain = stage.into_inner();
    active.animal = Some(result?);
    if active.body.detonation_requested && !active.body.removed {
        active.body.removed = true;
        entries[slot] = Some(*active);
        let mut fire = NormalFireContext {
            services,
            resources,
            configuration,
            controls,
            turn,
            projectiles: entries,
            sequence,
            graves,
            changes,
            terrain,
            journal,
            state: fire_state,
            weapon: usize::MAX,
            packet: active.packet,
            current_slot: Some(slot),
            failure: None,
        };
        explode(&mut fire, active.body.position)?;
        fire.finish()?;
    }
    Ok(())
}
