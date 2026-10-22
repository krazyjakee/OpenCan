//! Shared Start/rematch resource, roster and authoritative movement preparation.

use super::{
    CheckedHotseatSetup, MatchResourceSelection, PreparedMatchResources, SupportedMatchOptions,
};
use crate::shell::Shell;
use w2_app::{MatchDraft, ResolvedSeed, SeedProvenance, ValidationAcceptance, ValidationProfileId};
use w2_assets::AssetSource;
use w2_sim::hotseat_match::{PlacementPool, Roster, SpawnProfile, TurnState, initialize_movement};
use w2_sim::random::GameRandomStreams;
use w2_sim::worm_movement::{
    MovementEnvironment, MovementTerrain, PreparedMovementSession, WormControlContext,
};

mod theme_friction;

#[derive(Clone)]
pub struct PreparedHotseatStart {
    pub acceptance: ValidationAcceptance,
    pub configuration: CheckedHotseatSetup,
    pub resources: PreparedMatchResources,
    /// Bounded physical actor storage stays off nested Start/rematch stacks.
    pub movement: Box<PreparedMovementSession<48>>,
    pub turn: TurnState,
    pub(super) world: super::engine::world_objects::PreparedWorld,
}

impl PreparedHotseatStart {
    /// Prepare every fallible resource/configuration input before the app freezes
    /// navigation or removes an outgoing runtime. Caller resolves new seed intent;
    /// the simulation consumes only the returned accepted32-bit value.
    pub fn prepare(
        setup: &Shell,
        draft: &MatchDraft,
        source: &dyn AssetSource,
        resources: &MatchResourceSelection,
        choices: SupportedMatchOptions,
        new_seed: u32,
    ) -> Result<Self, String> {
        Self::prepare_inner(
            setup, draft, source, resources, choices, new_seed, None, None, None,
        )
    }

    /// In-memory terrain follows exactly the same configuration/seed/roster
    /// constructor as an original landscape. Callers retain immutable bytes
    /// for future Start/rematch; damaged match terrain never becomes the draft.
    pub fn prepare_with_landscape(
        setup: &Shell,
        draft: &MatchDraft,
        source: &dyn AssetSource,
        resources: &MatchResourceSelection,
        choices: SupportedMatchOptions,
        new_seed: u32,
        landscape: &[u8],
    ) -> Result<Self, String> {
        Self::prepare_inner(
            setup,
            draft,
            source,
            resources,
            choices,
            new_seed,
            Some(landscape),
            None,
            None,
        )
    }

    pub fn prepare_for_launch(
        launch: &crate::desktop::hotseat::HotseatLaunch<'_>,
        landscape: Option<&[u8]>,
    ) -> Result<Self, String> {
        let source = launch
            .data
            .ok_or("Choose the original game-data folder before starting.")?;
        Self::prepare_inner(
            launch.setup,
            launch.draft,
            source.as_ref(),
            &launch.resources,
            launch.choices,
            launch.new_seed,
            landscape,
            launch.start_order,
            None,
        )
    }

    pub(crate) fn prepare_for_mission(
        launch: &crate::desktop::hotseat::HotseatLaunch<'_>,
        landscape: &[u8],
        mission: &crate::missions::MissionOverrides,
    ) -> Result<Self, String> {
        let source = launch
            .data
            .ok_or("Choose the original game-data folder before starting.")?;
        Self::prepare_inner(
            launch.setup,
            launch.draft,
            source.as_ref(),
            &launch.resources,
            launch.choices,
            launch.new_seed,
            Some(landscape),
            launch.start_order,
            Some(mission),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_inner(
        setup: &Shell,
        draft: &MatchDraft,
        source: &dyn AssetSource,
        resources: &MatchResourceSelection,
        choices: SupportedMatchOptions,
        new_seed: u32,
        landscape: Option<&[u8]>,
        start_order: Option<super::StartOrderRequest>,
        mission: Option<&crate::missions::MissionOverrides>,
    ) -> Result<Self, String> {
        let reads = super::preparation_reads::PreparationReads::new(source);
        Self::prepare_with_resources(
            setup,
            draft,
            &reads,
            resources,
            choices,
            new_seed,
            landscape,
            start_order,
            mission,
            None,
        )
    }

    pub(super) fn prepare_for_launch_reusing(
        launch: &crate::desktop::hotseat::HotseatLaunch<'_>,
        source: &dyn AssetSource,
        landscape: Option<&[u8]>,
        resources: Option<PreparedMatchResources>,
    ) -> Result<Self, String> {
        Self::prepare_with_resources(
            launch.setup,
            launch.draft,
            source,
            &launch.resources,
            launch.choices,
            launch.new_seed,
            landscape,
            launch.start_order,
            None,
            resources,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_with_resources(
        setup: &Shell,
        draft: &MatchDraft,
        source: &dyn AssetSource,
        resources: &MatchResourceSelection,
        choices: SupportedMatchOptions,
        new_seed: u32,
        landscape: Option<&[u8]>,
        start_order: Option<super::StartOrderRequest>,
        mission: Option<&crate::missions::MissionOverrides>,
        retained: Option<PreparedMatchResources>,
    ) -> Result<Self, String> {
        let reuse = retained.is_some();
        let selection = resources.clone();
        let mut resources = if let Some(retained) = retained {
            retained
        } else {
            PreparedMatchResources::prepare_start(source, resources, landscape)?
        };
        let friction = theme_friction::resolve(setup, source, resources.level_archive_path())?;
        let mut configuration = CheckedHotseatSetup::from_setup(setup, draft, choices, friction)?;
        // Ordinary offline hotseat currently admits the verified English GAME
        // presentation profile. Frontend label language does not select GAME
        // units. Preserve explicitly prepared bytes and leave other scopes to
        // their own declared resource profiles.
        if mission.is_none()
            && configuration.match_menu_scope == super::MatchMenuScope::LocalHotseat
            && resources.pre_action_suffix.is_none()
        {
            resources.pre_action_suffix = Some(
                crate::desktop::match_ui::PreparedPreActionSuffix::from_verified_english_game_profile(),
            );
        }
        if let Some(mission) = mission {
            configuration.match_menu_scope = super::MatchMenuScope::Mission;
            let counts = mission.counts();
            if configuration.teams.len() != 2
                || choices.worms_per_team != [counts[0], counts[1], 0, 0, 0, 0]
                || choices.first_team != mission.first_team()
            {
                return Err(
                    "The retained mission roster or starting-order override changed.".to_owned(),
                );
            }
            for (team, selected) in configuration.teams.iter().enumerate() {
                let health = mission
                    .health()
                    .get(selected.selected_slot)
                    .copied()
                    .ok_or("The mission team lost its selected human/CPU identity.")?;
                configuration.roster.health[team] = [health; 8];
            }
        }
        configuration.prepare_start_order(draft.seed.unwrap_or(new_seed), start_order)?;
        if !reuse {
            resources.prepare_common_scene(
                source,
                &selection,
                landscape,
                configuration.teams.len(),
            )?;
            //Every ordinary normal match uses the same checked indexed terrain,
            //including the admitted1/5-only inventory. Preparation is independent
            //of drawing, FPS, audio, desktop features or later weapon selection.
            if resources.cluster_terrain.is_none() {
                resources.prepare_cluster_terrain(source, &selection, landscape)?;
            }
        }
        configuration.prepare_crate_capabilities(setup, resources.terrain.opaque_scalar())?;
        let mut world_options = super::engine::world_objects::WorldObjectOptions::prepare(
            setup
                .option_projection()
                .ok_or("The world option projection is unavailable.")?
                .projection(),
        )?;
        if let Some(mission) = mission {
            world_options.booby_word = mission.booby_word();
        }
        resources.prepare_world_objects(source, &selection, landscape, world_options)?;
        //42cde0's final eligibility pass clears this actual inventory entry;
        //the checked requested profile remains visible as unavailable in HUD.
        for weapon in &mut configuration.weapons {
            if weapon.strike.is_some_and(|settings| {
                !w2_sim::air_strikes::environment_allows(
                    resources.terrain.opaque_scalar(),
                    settings.descriptor_4c,
                )
            }) {
                weapon.ammo = [0; 6];
            }
        }
        if !reuse {
            if configuration.water_rise_pixels != 0 {
                //417330 mutates indexed and collision planes together. Admit all
                //theme inputs before Start, never read or decode them during a tick.
                resources.prepare_cluster_terrain(source, &selection, landscape)?;
            }
            if configuration
                .weapons
                .iter()
                .any(|weapon| matches!(weapon.id.value(), 2 | 4 | 48))
            {
                resources.prepare_weapon_poses(
                    source,
                    &selection,
                    &super::resources::HOMING_SPRITES,
                )?;
            }
            if configuration
                .weapons
                .iter()
                .any(|weapon| matches!(weapon.id.value(), 6..=8 | 33 | 38 | 48))
                && resources.cluster_terrain.is_none()
            {
                resources.prepare_cluster_terrain(source, &selection, landscape)?;
            }
            if configuration
                .weapons
                .iter()
                .any(|weapon| weapon.placed.is_some())
                && resources.cluster_terrain.is_none()
            {
                resources.prepare_cluster_terrain(source, &selection, landscape)?;
            }
            if configuration
                .weapons
                .iter()
                .any(|weapon| weapon.fire.is_some())
            {
                if resources.cluster_terrain.is_none() {
                    resources.prepare_cluster_terrain(source, &selection, landscape)?;
                }
                resources.prepare_petrol_poses(source, &selection)?;
                resources.prepare_fire_masks(source, &selection)?;
                resources.prepare_weapon_poses(
                    source,
                    &selection,
                    &super::engine::fire_hazards::resources::FLAME_SPRITES,
                )?;
            }
            if configuration
                .weapons
                .iter()
                .any(|weapon| weapon.animal.is_some())
            {
                resources.prepare_animal_poses(source, &selection, landscape)?;
                if resources.cluster_terrain.is_none() {
                    resources.prepare_cluster_terrain(source, &selection, landscape)?;
                }
            }
            for strike in configuration
                .weapons
                .iter()
                .filter_map(|weapon| weapon.strike)
            {
                if resources.cluster_terrain.is_none() {
                    resources.prepare_cluster_terrain(source, &selection, landscape)?;
                }
                resources.prepare_strike_poses(source, &selection, strike, landscape)?;
            }
            let digging = configuration.weapons.iter().any(|weapon| {
                weapon.terrain_tool.is_some_and(|tool| {
                    tool.behavior.id() != w2_sim::terrain_tools::TerrainToolId::Girder
                })
            });
            let girder = configuration
                .weapons
                .iter()
                .any(|weapon| weapon.id.value() == 27);
            if digging || girder {
                if resources.cluster_terrain.is_none() {
                    resources.prepare_cluster_terrain(source, &selection, landscape)?;
                }
                resources.prepare_terrain_tools(source, &selection, digging, girder)?;
                for weapon in &configuration.weapons {
                    if let Some(tool) = weapon.terrain_tool {
                        resources.prepare_weapon_poses(
                            source,
                            &selection,
                            super::engine::terrain_tools::sprite_bindings(tool.behavior.id()),
                        )?;
                    }
                }
            }
            let melee = configuration
                .weapons
                .iter()
                .any(|weapon| weapon.melee.is_some());
            if melee {
                if resources.cluster_terrain.is_none() {
                    resources.prepare_cluster_terrain(source, &selection, landscape)?;
                }
                resources.prepare_melee_masks(source, &selection)?;
                resources.prepare_weapon_poses(
                    source,
                    &selection,
                    super::resources::MELEE_SPRITES,
                )?;
            }
            {
                //The match-load constructor calls4496e0 unconditionally (4416a7),
                //and4496e0 is straight-line code registering all589 rows,
                //including Skip/Surrender268..287, in one449120 call. HUD
                //Surrender is reachable even when a scheme supplies no utility
                //stock, so its41fe40 idle poses are always prepared. A missing
                //binding is a preparation error before any runtime is installed.
                let bindings = super::controls::inventory::utility_action::sprite_bindings()?;
                resources.prepare_weapon_poses(source, &selection, bindings)?;
            }
            for weapon in &configuration.weapons {
                if weapon.id.value() == 47 {
                    resources.prepare_weapon_poses(
                        source,
                        &selection,
                        super::engine::environment_rules::NUCLEAR_SPRITES,
                    )?;
                    resources
                        .pose(100, 0)
                        .map_err(|error| format!("Nuclear selected action resource100: {error}"))?;
                }
                if weapon.rope.is_some() {
                    resources.prepare_weapon_poses(
                        source,
                        &selection,
                        super::resources::ninja_rope_sprite_bindings(),
                    )?;
                }
                if weapon.mobility.is_some() {
                    resources.prepare_mobility_poses(source, &selection, weapon.id.value())?;
                }
                if matches!(weapon.id.value(), 38 | 48) {
                    resources.prepare_special_poses(
                        source,
                        &selection,
                        landscape,
                        weapon.id.value(),
                    )?;
                }
                if weapon.placed.is_some() && weapon.id.value() != 38 {
                    resources.prepare_weapon_poses(
                        source,
                        &selection,
                        super::resources::placed_sprite_bindings(weapon.id.value()),
                    )?;
                    resources.prepare_placed_water_poses(
                        source,
                        &selection,
                        landscape,
                        weapon.id.value(),
                    )?;
                    resources.validate_placed_poses(weapon.id.value())?;
                }
                resources.prepare_weapon_poses(
                    source,
                    &selection,
                    super::resources::cluster_sprite_bindings(weapon.id.value()),
                )?;
                resources.prepare_weapon_poses(
                    source,
                    &selection,
                    super::resources::common_scene::body_art_sprite_bindings(weapon.id.value()),
                )?;
                resources.prepare_theme_poses(
                    source,
                    &selection,
                    landscape,
                    super::resources::common_scene::body_art_water_sprite_bindings(
                        weapon.id.value(),
                    ),
                    "Projectile",
                )?;
                if let Some(profile) = weapon.firearm {
                    resources.prepare_weapon_poses(
                        source,
                        &selection,
                        super::engine::firearms::resources::sprite_bindings(profile.id),
                    )?;
                }
            }
            //After every selected family: admit the41fd10/41fe40 follow-through
            //targets their prepared poses can reach before any tick reads them.
            resources.prepare_idle_follow_through(source, &selection)?;
            resources
                .terrain
                .prepare_borders(configuration.force_borders);
        }
        let seed = ResolvedSeed {
            value: draft.seed.unwrap_or(new_seed),
            provenance: if draft.seed.is_some() {
                SeedProvenance::ExplicitRequest
            } else {
                SeedProvenance::CallerResolved
            },
        };
        let mut random = GameRandomStreams::new(seed.value);
        let mut placements = PlacementPool::new(resources.terrain.placement_keys().as_slice())
            .map_err(|e| format!("Terrain placement keys are unavailable: {e:?}"))?;
        let roster = Roster::initialize(configuration.roster, &mut placements, &mut random)
            .map_err(|e| format!("Could not place the selected worms: {e:?}"))?;
        let terrain = MovementTerrain::new(
            resources.terrain.mask(),
            resources.worm.mask(),
            resources.worm.offset.0,
            resources.worm.offset.1,
        );
        let mut movement = initialize_owned_movement(
            &roster,
            random,
            terrain,
            SpawnProfile {
                resources: resources.movement_metadata,
                friction_byte: configuration.friction_byte,
                environment: MovementEnvironment {
                    waterline: 696,
                    force_x: 0,
                    force_y: configuration.gravity,
                    context: configuration.fall_damage_percent,
                },
                control: WormControlContext {
                    //Same checked retained OPT29 -> GAMEc52 -> shared9d3a.
                    //The context is already retained/canonical per actor;
                    //neither an inventory nor a second physics gate is added.
                    input_gate_9d3a: u8::from(
                        setup
                            .option_projection()
                            .ok_or("The selected option scheme is unavailable.")?
                            .projection()
                            .artillery_flag(),
                    ),
                    boost_1148: 0,
                },
            },
        )
        .map_err(|e| format!("Could not initialize worms on this terrain: {e:?}"))?;
        let world = if mission.is_some() {
            super::engine::world_objects::PreparedWorld::prepare_with_options(
                setup,
                &configuration,
                &resources,
                &mut movement,
                &mut placements,
                world_options,
            )?
        } else {
            super::engine::world_objects::PreparedWorld::prepare(
                setup,
                &configuration,
                &resources,
                &mut movement,
                &mut placements,
            )?
        };
        if movement.actors().iter().flatten().count() + world.entries.iter().flatten().count() > 256
        {
            return Err("The original 256-entry shared physical registry cannot contain this initial world.".into());
        }
        let turn = TurnState::new(configuration.turn)
            .ok_or("Could not initialize the selected turn configuration.")?;
        resources.preparation_archives.release();
        resources.finish_preparation();
        Ok(Self {
            acceptance: ValidationAcceptance {
                seed,
                profile: ValidationProfileId(0x5732_4853_0000_0002),
            },
            configuration,
            resources,
            movement,
            turn,
            world,
        })
    }
}

// Keep the large fallible fixed-slot value out of the outer resource/setup
// preparation frame. Only this short constructor moves it into bounded storage.
fn initialize_owned_movement(
    roster: &Roster,
    random: GameRandomStreams,
    terrain: MovementTerrain<'_>,
    profile: SpawnProfile,
) -> Result<Box<PreparedMovementSession<48>>, w2_sim::hotseat_match::SpawnError> {
    match initialize_movement(roster, random, terrain, profile) {
        Ok(movement) => Ok(Box::new(movement)),
        Err(error) => Err(error),
    }
}
