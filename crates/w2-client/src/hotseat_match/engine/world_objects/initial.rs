//! Fallible normal Start preparation. Entries move into MatchCore's existing
//! registry; this object is not retained as another entity container.
use super::super::MatchProjectile;
use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use crate::{
    hotseat_match::{CheckedHotseatSetup, MatchResourceSelection, PreparedMatchResources},
    shell::Shell,
};
use w2_assets::AssetSource;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::hotseat_match::MAX_TEAMS;
use w2_sim::{
    ground_step::GroundPosition,
    hotseat_match::{BallisticBody, PlacementPool},
    random::GameRandomStreams,
    world_objects::{
        InitialHazard, InitialHazardHost, InitialHazardKind, WorldConstructionGeometry,
        initial_mine_body, oil_drum_body, spawn_initial_hazards,
    },
    worm_movement::PreparedMovementSession,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct WorldMatchState {
    pub options: WorldObjectOptions,
    pub catalog: CrateCatalog,
    /// Immutable GAME945b candidate template, never the mutable inventory.
    pub initial_stock: [[u8; 49]; MAX_TEAMS],
    pub registry: WorldRegistryState,
}
impl WorldMatchState {
    pub fn configuration_words(&self) -> Vec<u32> {
        let initial = self.options.initial;
        let drop = self.options.drop;
        let mut words = vec![
            u32::from(initial.count),
            u32::from(initial.delay_byte),
            u32::from(initial.oil_drums),
            u32::from(drop.chance),
            u32::from(drop.health_difference),
            u32::from(drop.intelligence_chance),
            u32::from(drop.secrets_enabled),
            u32::from(self.options.booby_word),
        ];
        words.extend(self.catalog.canonical_words());
        words.extend(
            self.initial_stock
                .iter()
                .flatten()
                .map(|&word| u32::from(word)),
        );
        words
    }
}

#[derive(Clone)]
pub(in crate::hotseat_match) struct PreparedWorld {
    pub entries: ProjectilePool,
    pub sequence: u64,
    ///Actual constructor receipts retained before Start publishes the Core;
    ///they are adopted after its proven actor-population chronology.
    pub registry_events: Vec<super::super::common_registry::RegistryEvent>,
    pub state: WorldMatchState,
}
impl PreparedWorld {
    pub fn empty(states: w2_sim::random::GameRandomStates) -> Self {
        let random = GameRandomStreams::from_states(states);
        let catalog = CrateCatalog::empty();
        Self {
            entries: ProjectilePool::new(),
            sequence: 0,
            registry_events: Vec::new(),
            state: WorldMatchState {
                options: WorldObjectOptions::empty(),
                catalog,
                initial_stock: [[0; 49]; MAX_TEAMS],
                registry: WorldRegistryState::new(&catalog, 0, &random, 0),
            },
        }
    }
    pub fn prepare(
        setup: &Shell,
        configuration: &CheckedHotseatSetup,
        resources: &PreparedMatchResources,
        movement: &mut PreparedMovementSession<MATCH_WORMS>,
        placements: &mut PlacementPool,
    ) -> Result<Self, String> {
        let options = WorldObjectOptions::prepare(
            setup
                .option_projection()
                .ok_or("The world-object option projection is unavailable.")?
                .projection(),
        )?;
        Self::prepare_with_options(
            setup,
            configuration,
            resources,
            movement,
            placements,
            options,
        )
    }

    pub fn prepare_with_options(
        setup: &Shell,
        configuration: &CheckedHotseatSetup,
        resources: &PreparedMatchResources,
        movement: &mut PreparedMovementSession<MATCH_WORMS>,
        placements: &mut PlacementPool,
        options: WorldObjectOptions,
    ) -> Result<Self, String> {
        let settings = setup
            .weapon_configuration()
            .ok_or("The crate settings are unavailable.")?
            .settings()
            .string_err()?;
        let catalog = CrateCatalog::prepare(settings);
        let mut prepared = Self::empty(movement.random());
        prepared.state = WorldMatchState {
            options,
            catalog,
            initial_stock: normal_drop::initial_candidate_stock(configuration),
            registry: WorldRegistryState::new(
                &catalog,
                resources.terrain.opaque_scalar(),
                &GameRandomStreams::from_states(movement.random()),
                options.booby_word,
            ),
        };
        // The caller still owns an uncommitted Start. A failure here cannot
        // replace its previous runtime, Setup selection or accepted seed.
        movement.transact_match(|services| {
            // with_random's borrow must not overlap the constructor's immutable
            // actor view. Geometry snapshots only accepted constructor inputs.
            let actors = *services.actors();
            let waterline = services.environment().waterline;
            let mut construction = InitialConstruction {
                resources,
                configuration,
                actors: &actors,
                waterline,
                entries: &mut prepared.entries,
                sequence: &mut prepared.sequence,
                registry_events: &mut prepared.registry_events,
            };
            services.with_random(|random| {
                spawn_initial_hazards(options.initial, placements, random, &mut construction)
            })?;
            Ok::<_, String>(())
        })?;
        Ok(prepared)
    }
}

// Only constructor-local borrowed inputs; no actor or world state is committed
// here except through the returned entries and the same services RNG owner.
struct InitialConstruction<'a> {
    resources: &'a PreparedMatchResources,
    configuration: &'a CheckedHotseatSetup,
    actors: &'a [Option<w2_sim::worm_movement::PreparedControl>; MATCH_WORMS],
    waterline: i32,
    entries: &'a mut ProjectilePool,
    sequence: &'a mut u64,
    registry_events: &'a mut Vec<super::super::common_registry::RegistryEvent>,
}
impl InitialHazardHost for InitialConstruction<'_> {
    type Error = String;
    fn construct_initial(&mut self, hazard: InitialHazard) -> Result<bool, String> {
        let slot = self.entries.free_slot().ok_or(super::super::POOL_BOUND)?;
        let next = self
            .sequence
            .checked_add(1)
            .ok_or("World appearance order is exhausted.")?;
        let selector = if hazard.kind == InitialHazardKind::Mine {
            3
        } else {
            6
        };
        let mut geometry = ConstructionGeometry {
            resources: self.resources,
            actors: self.actors,
            entries: self.entries,
            holder: selector,
            collision: None,
            exclude: None,
        };
        let (body, mine, world, mine_word_9c) = match hazard.kind {
            InitialHazardKind::Mine => {
                let init = initial_mine_body(
                    hazard,
                    self.configuration.friction_byte,
                    self.waterline,
                    &mut geometry,
                )
                .string_err()?;
                (
                    init.body,
                    hazard.mine_state(),
                    WorldObjectState::InitialMine,
                    init.word_9c,
                )
            }
            InitialHazardKind::OilDrum => {
                let body = oil_drum_body(
                    hazard.position,
                    self.configuration.friction_byte,
                    self.waterline,
                    &mut geometry,
                )
                .string_err()?
                .body;
                (
                    body,
                    None,
                    WorldObjectState::OilDrum(w2_sim::world_objects::OilDrumState::default()),
                    0,
                )
            }
        };
        self.registry_events
            .push(super::super::common_registry::RegistryEvent::Insert {
                entity: super::super::common_registry::RegistryEntity::Projectile {
                    slot: slot as u16,
                    order: *self.sequence,
                },
                kind: super::super::common_registry::RegistrationKind::PhysicalFront,
                source_actor: None,
                parent_address: Some([6, 0]),
            });
        self.entries[slot] = Some(MatchProjectile {
            body,
            weapon: usize::MAX,
            world: Some(world),
            packet: hazard.packet(),
            order: *self.sequence,
            homing: None,
            constructor_pending: false,
            team_task_notification: false,
            blast_damage: 0,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            trail: w2_sim::cluster_weapons::ClusterTrailState::default(),
            dragon_ball: None,
            flame: None,
            fire_spark: None,
            common_debris: None,
            animal: None,
            mine,
            mine_word_9c,
            physical_rank: self.entries.iter().flatten().count() as u32,
            animal_loop: None,
            strike_carrier: None,
            strike_payload: false,
            strike_sprite: None,
        });
        *self.sequence = next;
        Ok(true)
    }
}

pub(super) struct ConstructionGeometry<'a> {
    pub resources: &'a PreparedMatchResources,
    pub actors: &'a [Option<w2_sim::worm_movement::PreparedControl>; MATCH_WORMS],
    pub entries: &'a ProjectilePool,
    pub holder: u32,
    pub collision: Option<&'a [u8]>,
    pub exclude: Option<u64>,
}
impl ConstructionGeometry<'_> {
    pub fn query(&self, position: GroundPosition, mask: u32) -> Result<bool, String> {
        let mut contacts = super::super::contacts(self.resources, self.actors)?;
        let holder = self.resources.projectile_footprint(self.holder)?;
        contacts
            .set_projectile(holder.mask(), holder.offset)
            .string_err()?;
        // Query does not invoke prepare: constructor44ff30 has no fresh-motion
        // baseline exclusion. It observes the requested collision mask directly.
        let mut body = geometry_body(position);
        body.collision_mask = mask;
        let terrain = if let Some(rows) = self.collision {
            w2_sim::terrain::MonoMask::new(self.resources.terrain.mask().layout(), rows)
                .string_err()?
        } else {
            self.resources.terrain.mask()
        };
        if contacts
            .query_on(&body, position, terrain)
            .unwrap_or_else(|never| match never {})
            .is_some()
        {
            return Ok(true);
        }
        let stamp = w2_sim::overlap::MonoStamp::new(
            holder.mask(),
            i32::from(holder.layout.width()),
            i32::from(holder.layout.height()),
            -holder.offset.0,
            -holder.offset.1,
        )
        .string_err()?;
        for entry in self.entries.iter().flatten() {
            let Some(world) = entry.world else {
                continue;
            };
            if self.exclude == Some(entry.order)
                || !entry.body.enabled
                || entry.body.removed
                || mask & (1u32 << world.category()) == 0
            {
                continue;
            }
            let target = self
                .resources
                .projectile_footprint(world.footprint_selector())?;
            if w2_sim::overlap::nonzero_overlap(
                &target.mask(),
                &stamp,
                (position.x >> 16)
                    .wrapping_sub((entry.body.position.x >> 16).wrapping_add(target.offset.0)),
                (position.y >> 16)
                    .wrapping_sub((entry.body.position.y >> 16).wrapping_add(target.offset.1)),
            ) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
impl WorldConstructionGeometry for ConstructionGeometry<'_> {
    type Error = String;
    fn blocked(&mut self, position: GroundPosition, mask: u32) -> Result<bool, String> {
        self.query(position, mask)
    }
    fn ground_slope(
        &mut self,
        position: GroundPosition,
        limit: i32,
    ) -> Result<Option<i32>, String> {
        //414810 temporarily uses terrain-only40000 for every probe and restores
        //the prior mask. These pure queries never modify the retained body.
        w2_sim::ground_angle::ground_angle(
            position,
            limit,
            |point| self.query(point, 0x40000),
            |point, delta, search| {
                w2_sim::ground_step::ground_step(point, delta, search, |x, y| {
                    self.query(GroundPosition { x, y }, 0x40000)
                        .expect("checked immutable world geometry")
                })
                .string_err()
            },
        )
    }
}

pub(in crate::hotseat_match::engine) fn geometry_body(position: GroundPosition) -> BallisticBody {
    //Inactive query storage only. It is never registered as a weapon, stepped,
    //charged or debited; the actual world constructors own their profiles.
    BallisticBody::new_with_mode(
        [
            0,
            0,
            position.x as u32,
            position.y as u32,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ],
        w2_sim::hotseat_match::BallisticProfile {
            force_velocity_percent: 100,
            force_wind_percent: 0,
            force_random_percent: 0,
            force_gravity_percent: 100,
            bounce_percent: 0,
            friction_percent: 0,
            collision_mask: 0,
            impact_detonation_mask: 0,
            primary_fuse_ms: 0,
            secondary_fuse_ms: 0,
            late_fuse_notice: false,
        },
        0,
        0,
    )
}

impl PreparedMatchResources {
    pub(in crate::hotseat_match) fn prepare_world_objects(
        &mut self,
        source: &dyn AssetSource,
        selection: &MatchResourceSelection,
        landscape: Option<&[u8]>,
        options: WorldObjectOptions,
    ) -> Result<(), String> {
        //Turn crates require the same checked holders and poses even when
        //there are no initial hazards. Pickup performs no subsequent IO.
        if options.initial.count == 0 && options.drop.chance == 0 {
            return Ok(());
        }
        if self.world_footprints.is_none() {
            self.world_footprints = Some(WorldFootprints::prepare_cached(
                source,
                selection,
                &mut self.preparation_archives,
            )?);
        }
        self.prepare_weapon_poses(source, selection, DRY_SPRITES)?;
        self.prepare_theme_poses(source, selection, landscape, WATER_SPRITES, "World object")?;
        self.prepare_weapon_poses(
            source,
            selection,
            super::super::super::resources::placed_sprite_bindings(18),
        )?;
        self.prepare_placed_water_poses(source, selection, landscape, 18)?;
        if self.cluster_terrain.is_none() {
            self.prepare_cluster_terrain(source, selection, landscape)?;
        }
        if options.drop.chance != 0 {
            self.prepare_animal_poses(source, selection, landscape)?;
        }
        if options.initial.oil_drums != 0 || options.drop.chance != 0 {
            self.prepare_fire_masks(source, selection)?;
            self.prepare_weapon_poses(
                source,
                selection,
                &super::super::fire_hazards::resources::FLAME_SPRITES,
            )?;
        }
        Ok(())
    }
}

///World constructor registration uses the common entry shape. This supplies
///no weapon profile, stock, remote receiver, private registry or second body.
pub(super) fn entry(
    body: BallisticBody,
    world: WorldObjectState,
    packet: [u32; 11],
    order: u64,
    physical_rank: u32,
) -> MatchProjectile {
    MatchProjectile {
        body,
        weapon: usize::MAX,
        world: Some(world),
        packet,
        order,
        homing: None,
        constructor_pending: false,
        team_task_notification: false,
        blast_damage: 0,
        remote: w2_sim::cluster_weapons::RemoteSelector::None,
        trail: w2_sim::cluster_weapons::ClusterTrailState::default(),
        dragon_ball: None,
        flame: None,
        fire_spark: None,
        common_debris: None,
        animal: None,
        mine: None,
        mine_word_9c: 0,
        physical_rank,
        animal_loop: None,
        strike_carrier: None,
        strike_payload: false,
        strike_sprite: None,
    }
}
