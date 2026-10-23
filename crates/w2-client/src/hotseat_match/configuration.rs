use w2_app::{MatchDraft, TeamId};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::homing_weapons::{HomingProfile, MortarChildren};
use w2_sim::hotseat_match::{BallisticProfile, RosterInput, TurnConfig};

use crate::StringErr;
use crate::shell::Shell;

pub(super) mod ai;
pub(super) mod capabilities;

/// Deliberate supported match choices. Counts and starting team are explicit
/// configuration, never inferred from an ST1 file's length or imported names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupportedMatchOptions {
    pub worms_per_team: [u8; 6],
    pub first_team: u8,
    pub gravity_percent: u8,
    pub fuse_seconds: u8,
}

impl SupportedMatchOptions {
    /// Recommended first-match rules, also available as an explicit user preset.
    /// Other option words keep their recovered frontend defaults. Original
    /// scheme files remain unchanged.
    pub fn preview_rules(health: u16) -> Result<w2_formats::option_rules::ImportedOptions, String> {
        if !(1..=200).contains(&health) {
            return Err("Choose starting health between one and 200.".to_owned());
        }
        let mut bytes = w2_formats::option_rules::ImportedOptions::frontend_defaults()
            .string_err()?
            .raw_bytes()
            .to_vec();
        //Explicit preview choices: longest checked round, no initial hazards,
        //calm wind, no random crates, one shot and movement. Original zero arms sudden death;
        //it must never be presented or implemented as an unlimited round.
        for word in [4, 7, 13, 15, 16, 19, 23, 29] {
            bytes[7 + word * 4..11 + word * 4].copy_from_slice(&0_i32.to_le_bytes());
        }
        bytes[7..11].copy_from_slice(&30_i32.to_le_bytes());
        bytes[7 + 28 * 4..11 + 28 * 4].copy_from_slice(&i32::from(health).to_le_bytes());
        let options = w2_formats::option_rules::ImportedOptions::parse(&bytes).string_err()?;
        options.validated().string_err()?;
        Ok(options)
    }

    /// The original slider's per-team limit for `team_count` teams. Every
    /// uniform choice within it also fits the eighteen-worm total.
    pub fn worm_maximum(team_count: usize) -> u8 {
        [8, 6, 4, 3, 3][team_count.clamp(2, 6) - 2]
    }

    /// One through the per-team limit for each selected team, none for the
    /// unused slots, and at most eighteen worms in total.
    pub fn check_worm_counts(&self, team_count: usize) -> Result<(), String> {
        let maximum = Self::worm_maximum(team_count);
        let counts = &self.worms_per_team;
        if !(2..=6).contains(&team_count)
            || counts[..team_count]
                .iter()
                .any(|&count| count == 0 || count > maximum)
            || counts[team_count..].iter().any(|&count| count != 0)
            || counts
                .iter()
                .map(|&count| usize::from(count))
                .sum::<usize>()
                > 18
        {
            return Err(format!(
                "For {team_count} teams choose one through {maximum} worms each, at most 18 total."
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchTeam {
    pub app_id: TeamId,
    pub raw_team: u8,
    pub selected_slot: usize,
    pub name: Vec<u8>,
    pub worms: [Vec<u8>; 8],
    pub bank: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchWeapon {
    pub id: GameWeaponId,
    pub ballistic: BallisticProfile,
    pub blast_power: i32,
    pub blast_variation_percent: i32,
    pub impulse_percent: i32,
    pub blast_y_offset_percent: i32,
    pub fixed_power_percent: i32,
    pub ammo: [u8; 6],
    pub body_mode: u32,
    pub homing: Option<HomingProfile>,
    pub remote: w2_sim::cluster_weapons::RemoteSelector,
    pub children: Option<SecondaryWeapon>,
    pub firearm: Option<w2_sim::firearms::FirearmProfile>,
    pub melee: Option<w2_sim::melee::MeleeProfile>,
    pub(super) terrain_tool: Option<super::engine::terrain_tools::PreparedTerrainTool>,
    pub fire: Option<w2_sim::fire_hazards::PetrolFire>,
    /// Checked class2 family descriptor; actual behavior remains in animals.
    pub(super) animal: Option<super::engine::animals::AnimalSettings>,
    pub(super) strike: Option<super::engine::air_strikes::StrikeSettings>,
    pub(super) placed: Option<super::engine::placed_explosives::PlacedSettings>,
    pub(super) mobility: Option<super::engine::mobility_tools::MobilitySettings>,
    pub(super) rope: Option<super::engine::ninja_rope::RopeSettings>,
    pub fire_retreat_ms: i32,
    pub fire_selection_word: u8,
    /// Actual descriptor50/58, retained independently of the per-turn OPT rule.
    pub melee_actions: i32,
    pub melee_retreat_ms: i32,
}

///42cde0 stores descriptor5c=0 for the empty entry, Prod16, Blow Torch25,
///Pneumatic Drill26, Girder27, Ninja Rope29, Bungee30, Parachute31,
///Teleport32, Skip Go45, Surrender46 and Nuclear Bomb47. Super Sheep20,
///Salvation Army35, Mad Cow41, Old Woman42 and Cloned Sheep43 copy Sheep19's
///nonzero word. Every other physical entry explicitly stores1.
pub(crate) const fn descriptor_counts_attack(physical: u32) -> bool {
    !matches!(physical, 0 | 16 | 25..=27 | 29..=32 | 45..=47) && physical <= 48
}

impl MatchWeapon {
    ///42cde0 initializes descriptor54 to1, except physical29/30/31 which
    ///explicitly store0. The359-setting GAME reader never overwrites54.
    ///This is a checked initializer fact, not another editable WEP field.
    pub(super) fn ends_turn_on_acknowledgement(self) -> bool {
        !matches!(self.id.value(), 29..=31)
    }

    ///42cde0 descriptor5c, read by the424 receiver into4b8/4fc.
    pub(super) fn counts_attack(self) -> bool {
        descriptor_counts_attack(self.id.value())
    }

    pub(super) fn retirement_bound(self) -> i32 {
        if let Some(profile) = self.firearm {
            profile.retreat_ms
        } else if self.melee.is_some() {
            self.melee_retreat_ms
        } else if let Some(profile) = self.terrain_tool {
            profile.retreat_ms
        } else {
            self.fire_retreat_ms
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecondaryWeapon {
    pub launch: MortarChildren,
    pub ballistic: BallisticProfile,
    pub body_mode: u32,
    pub blast_power: i32,
    pub blast_variation_percent: i32,
    pub impulse_percent: i32,
    pub blast_y_offset_percent: i32,
    pub homing: Option<HomingProfile>,
    pub remote: w2_sim::cluster_weapons::RemoteSelector,
}

///Trusted session-host classification corresponding to original game311c.
///It is not selectable by a gameplay command or imported weapon/options file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MatchMenuScope {
    LocalHotseat = 0,
    Network = 1,
    /// Trusted mission Start writes GAMEc56=1 (Main9d3e); ordinary OPT cannot.
    Mission = 2,
}

impl MatchMenuScope {
    /// Original447460 rejects nonzero Main9d3e before offering Draw/SD.
    pub const fn outcome_commands(self) -> bool {
        matches!(self, Self::LocalHotseat)
    }

    pub const fn local_commands(self) -> bool {
        matches!(self, Self::LocalHotseat | Self::Mission)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedHotseatSetup {
    pub(super) cpu: Option<Box<ai::CpuSetup>>,
    pub teams: Vec<MatchTeam>,
    pub roster: RosterInput<6>,
    pub start_order: super::start_order::StartOrder,
    pub turn: TurnConfig,
    pub weapons: Vec<MatchWeapon>,
    ///Checked GAME64/68/6c for every physical selection. Attached input reads
    ///these current descriptor words rather than inferring dispatch from labels.
    pub weapon_discriminators: [[u32; 3]; 49],
    ///Actual checked descriptor48 words, distinct from family retirement flags.
    pub weapon_selection_words: [u32; 49],
    ///Same checked full descriptor50 words used by actor422ae0 selection.
    pub weapon_action_limits: [i32; 49],
    ///Checked initial415540 parallel-delay DWORDs, indexed by physical ID.
    pub initial_weapon_delays: [u32; 49],
    ///Immutable checked GAME physical cells, including unprepared utilities.
    ///Terminal export overwrites prepared IDs from the sole live ammunition.
    pub initial_inventories: [[u8; 49]; 6],
    pub gravity: i32,
    pub wind_percent: u8,
    pub friction_byte: u8,
    pub fall_damage_percent: u8,
    pub round_seconds: u16,
    pub water_rise_pixels: u8,
    pub reduce_energy: bool,
    pub turn_off_user_select: bool,
    pub hide_time: bool,
    pub worm_selection_mode: u8,
    ///Checked OPT21 -> GAMEc50 -> shared9d38; actual team413 multiplies by1000.
    pub pre_action_pause_seconds: u8,
    ///438fd0 initializes4d0 from shared9d25/OPT2; eligible4392a0 uses OPT3 separately.
    pub initial_retreat_seconds: u8,
    ///Supplied checked GAMEccf/live9db7/shared8fb8; None is unavailable
    ///provenance, not detail0 or a modern renderer preference.
    pub(super) scene_detail: Option<u8>,
    pub(super) nuclear: super::engine::special_weapons::NuclearSettings,
    pub match_menu_scope: MatchMenuScope,
    pub force_borders: bool,
    pub dud_mines: bool,
    pub girder_restrict_word: u16,
    pub initial_fuse_seconds: u8,
    ///Checked OPT27 -> GAMEc4b -> shared9d33, the secret-weapons byte.
    pub secret_weapons: bool,
}

impl CheckedHotseatSetup {
    pub(in crate::hotseat_match) fn cpu_team(&self, team: u8) -> bool {
        team.checked_sub(1)
            .and_then(|team| {
                self.cpu
                    .as_ref()
                    .and_then(|cpu| cpu.profiles.get(usize::from(team)))
            })
            .is_some_and(Option::is_some)
    }

    pub fn from_setup(
        setup: &Shell,
        draft: &MatchDraft,
        choices: SupportedMatchOptions,
        default_friction: u8,
    ) -> Result<Self, String> {
        let team_count = draft.teams.len();
        if !(2..=6).contains(&team_count) {
            return Err("Select two through six teams for local hotseat.".to_owned());
        }
        choices.check_worm_counts(team_count)?;
        if usize::from(choices.first_team) > team_count || !(1..=5).contains(&choices.fuse_seconds)
        {
            return Err("Choose original start order or a selected starting team, and a fuse from one through five.".to_owned());
        }
        let pool = setup
            .imported_teams()
            .ok_or("Import the selected teams before starting.")?;
        let selected = pool.selected(setup.team_selectors())?;
        if selected.len() != team_count {
            return Err("The retained team pool does not match the selected teams.".to_owned());
        }
        let options = setup
            .imported_options()
            .ok_or("Import an option scheme before starting.")?;
        let rules = options.validated().string_err()?;
        let projection = setup
            .option_projection()
            .ok_or("The selected option scheme is unavailable.")?;
        //OPT13/GAMEc36 reaches9d1e in421f70/422d30/423490's ROPE
        //branches. Its repeat228 budget is now consumed by checked29;
        //it does not grant extra ordinary weapon actions/25c.
        if draft.options != Some(projection.source_id()) {
            return Err(
                "The option scheme changed. Select the current scheme before starting.".to_owned(),
            );
        }
        let weapon_configuration = setup
            .weapon_configuration()
            .ok_or("Import a weapon scheme before starting.")?;
        if draft.weapons != Some(weapon_configuration.source_id()) {
            return Err(
                "The weapon scheme changed. Select the current scheme before starting.".to_owned(),
            );
        }
        let settings = weapon_configuration.settings().string_err()?;
        crate::scheme_support::verify_projection(weapon_configuration.projection(), settings)?;
        let effects = setup
            .setup_effects(false)?
            .ok_or("The selected schemes could not be prepared.")?;
        let mut teams = Vec::with_capacity(team_count);
        let mut cpu_bytes = [0_i8; 6];
        for (ordinal, team) in selected.iter().enumerate() {
            cpu_bytes[ordinal] = team.record.negated_cpu_low_byte() as i8;
            let mut names: [Vec<u8>; 8] = core::array::from_fn(|_| Vec::new());
            for (worm, name) in names.iter_mut().enumerate() {
                *name = team.record.worm_name(worm).string_err()?.to_vec();
                if worm < usize::from(choices.worms_per_team[ordinal]) && name.is_empty() {
                    return Err(format!(
                        "Team {} needs a name for worm {}.",
                        ordinal + 1,
                        worm + 1
                    ));
                }
            }
            teams.push(MatchTeam {
                app_id: draft.teams[ordinal].team,
                raw_team: ordinal as u8 + 1,
                selected_slot: team.slot,
                name: team.record.team_name().string_err()?.to_vec(),
                worms: names,
                bank: team.record.speech_bank().string_err()?.to_vec(),
            });
        }
        let health = core::array::from_fn(|team| {
            teams.get(team).map_or([0; 8], |selected| {
                effects.effects.health_words()[selected.selected_slot]
            })
        });
        let inventories = core::array::from_fn(|team| {
            teams.get(team).map_or([0; 49], |selected| {
                effects.effects.inventories()[selected.selected_slot]
            })
        });
        let mut weapons = [1, 5]
            .map(|id| weapon(settings, id, inventories))
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        // Keep the established selectors stable. Terrain-dependent crate
        // capabilities are appended during Start before family resources load;
        // profile presence never grants ammunition.
        for raw in [
            2, 3, 4, 6, 7, 8, 33, 9, 10, 11, 12, 13, 14, 15, 16, 28, 37, 19, 20, 41, 42, 21, 22,
            23, 24, 17, 18, 34, 38, 48, 29, 30, 31, 32, 25, 26, 27, 45, 46, 47,
        ] {
            if inventories
                .iter()
                .any(|inventory| inventory[raw as usize] != 0)
            {
                weapons.push(if matches!(raw, 29..=32) {
                    tool_weapon(settings, raw, inventories, projection.projection())?
                } else {
                    weapon(settings, raw, inventories)?
                });
            }
        }
        let nuclear = super::engine::special_weapons::prepare_nuclear(
            settings,
            GameWeaponId::new(47).expect("original Nuclear selector"),
        )?;
        Ok(Self {
            cpu: ai::CpuSetup::prepare(cpu_bytes, settings)?,
            weapon_selection_words: super::controls::inventory::selection_words(settings),
            weapon_action_limits: super::controls::inventory::action_limits(settings),
            initial_weapon_delays: super::controls::inventory::delays::settings_words(settings),
            initial_inventories: inventories,
            teams,
            start_order: super::start_order::StartOrder::pending(choices.first_team),
            roster: RosterInput {
                counts: choices.worms_per_team,
                health,
            },
            turn: TurnConfig {
                turn_seconds: rules.turn_seconds(),
                //4392a0 reads live9d26. The4403e0 copy starts90e8,
                //so GAMEc3e (OPTword3), not neighbouring c3d/OPTword2.
                retreat_seconds: rules.rope_retreat() as u8,
                previous_team: if choices.first_team <= 1 {
                    team_count as u8
                } else {
                    choices.first_team - 1
                },
            },
            weapons,
            weapon_discriminators: core::array::from_fn(|raw| {
                settings.discriminators(
                    GameWeaponId::new(raw as u32).expect("physical descriptor table"),
                )
            }),
            gravity: i32::from(choices.gravity_percent) * 0x3d70 / 100,
            wind_percent: rules.wind_strength() as u8,
            friction_byte: rules.game_friction_byte(i32::from(default_friction)),
            fall_damage_percent: rules.fall_damage() as u8,
            round_seconds: rules.round_seconds(),
            water_rise_pixels: projection.projection().water_rise_pixels(),
            reduce_energy: projection.projection().energy_reduction_flag(),
            turn_off_user_select: projection.projection().turn_off_user_select_flag(),
            hide_time: projection.projection().hide_time_flag(),
            worm_selection_mode: projection.projection().worm_selection_mode(),
            initial_retreat_seconds: rules.worm_retreat() as u8,
            pre_action_pause_seconds: rules
                .effective_value(21)
                .expect("validated OPT21 pause byte") as u8,
            scene_detail: Some(setup.scene_detail_byte()),
            nuclear,
            match_menu_scope: MatchMenuScope::LocalHotseat,
            force_borders: projection.projection().border_flag(),
            dud_mines: projection.projection().dud_mines_flag(),
            girder_restrict_word: projection.projection().girder_projection_word(),
            initial_fuse_seconds: choices.fuse_seconds,
            secret_weapons: projection.projection().secret_weapons_flag(),
        })
    }
}

///Non-ballistic tools retain their checked family settings. The common
///ballistic fields below are inactive storage, never a template projectile or
///permission for deferred construction of a tool's already-dispatched packet.
fn tool_weapon<const N: usize>(
    settings: &GameWeaponSettings,
    raw: u32,
    inventories: [[u8; 49]; N],
    options: &w2_formats::option_projection::OptionProjection,
) -> Result<MatchWeapon, String> {
    let id = GameWeaponId::new(raw).string_err()?;
    let (rope, mobility, retirement, selection) = if raw == 29 {
        let profile = super::engine::ninja_rope::prepare(settings, id, options)?;
        if settings
            .value(WeaponSettingTarget::Delay { selector: 29 })
            .is_none()
        {
            return Err("The selected rope is missing its initial inventory delay setting.".into());
        }
        (Some(profile), None, profile.retirement_ms, 0)
    } else {
        let profile = super::engine::mobility_tools::prepare(settings, id)?;
        (
            None,
            Some(profile),
            profile.retreat_ms,
            profile.selection_word as u8,
        )
    };
    Ok(MatchWeapon {
        terrain_tool: None,
        id,
        rope,
        mobility,
        placed: None,
        strike: None,
        animal: None,
        fire: None,
        firearm: None,
        melee: None,
        melee_actions: 0,
        melee_retreat_ms: 0,
        fire_retreat_ms: retirement,
        fire_selection_word: selection,
        ballistic: BallisticProfile {
            force_velocity_percent: 0,
            force_wind_percent: 0,
            force_random_percent: 0,
            force_gravity_percent: 0,
            bounce_percent: 0,
            friction_percent: 0,
            collision_mask: 0,
            impact_detonation_mask: 0,
            primary_fuse_ms: 0,
            secondary_fuse_ms: 0,
            late_fuse_notice: false,
        },
        body_mode: 0,
        blast_power: 0,
        blast_variation_percent: 0,
        impulse_percent: 0,
        blast_y_offset_percent: 0,
        fixed_power_percent: 0,
        ammo: core::array::from_fn(|team| {
            inventories
                .get(team)
                .map_or(0, |inventory| inventory[id.index()])
        }),
        homing: None,
        remote: w2_sim::cluster_weapons::RemoteSelector::None,
        children: None,
    })
}

pub(super) fn weapon<const N: usize>(
    settings: &GameWeaponSettings,
    raw: u32,
    inventories: [[u8; 49]; N],
) -> Result<MatchWeapon, String> {
    let id = GameWeaponId::new(raw).expect("named original weapon selector");
    if matches!(raw, 38 | 48) {
        return super::engine::special_weapons::prepare_match_weapon(
            settings,
            id,
            core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
        );
    }
    if matches!(raw, 45 | 46) {
        let utility = super::controls::inventory::utility_action::prepare(settings, id)?;
        //Class4/13,14 are actor factories. Inactive ballistic fields cannot
        //reach launch_into; the same normal utility actor consumes them.
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            placed: None,
            strike: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: None,
            firearm: None,
            melee: None,
            melee_actions: 0,
            melee_retreat_ms: 0,
            fire_retreat_ms: utility.retirement_ms,
            fire_selection_word: 0,
            ballistic: BallisticProfile {
                force_velocity_percent: 0,
                force_wind_percent: 0,
                force_random_percent: 0,
                force_gravity_percent: 0,
                bounce_percent: 0,
                friction_percent: 0,
                collision_mask: 0,
                impact_detonation_mask: 0,
                primary_fuse_ms: 0,
                secondary_fuse_ms: 0,
                late_fuse_notice: false,
            },
            body_mode: 0,
            blast_power: 0,
            blast_variation_percent: 0,
            impulse_percent: 0,
            blast_y_offset_percent: 0,
            fixed_power_percent: 0,
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            children: None,
        });
    }
    if raw == 47 {
        let nuclear = super::engine::special_weapons::prepare_nuclear(settings, id)?;
        //Kind4/subkind15 constructs no projectile. These inactive common
        //fields cannot be used by launch_into; the normal actor adapter owns it.
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            placed: None,
            strike: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: None,
            firearm: None,
            melee: None,
            melee_actions: 0,
            melee_retreat_ms: 0,
            fire_retreat_ms: nuclear.retirement_ms,
            fire_selection_word: 0,
            ballistic: BallisticProfile {
                force_velocity_percent: 0,
                force_wind_percent: 0,
                force_random_percent: 0,
                force_gravity_percent: 0,
                bounce_percent: 0,
                friction_percent: 0,
                collision_mask: 0,
                impact_detonation_mask: 0,
                primary_fuse_ms: 0,
                secondary_fuse_ms: 0,
                late_fuse_notice: false,
            },
            body_mode: 0,
            blast_power: 0,
            blast_variation_percent: 0,
            impulse_percent: 0,
            blast_y_offset_percent: 0,
            fixed_power_percent: 0,
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            children: None,
        });
    }
    if w2_sim::terrain_tools::TerrainToolId::from_raw(raw).is_some() {
        let tool = super::engine::terrain_tools::profile(settings, raw)?;
        return Ok(MatchWeapon {
            id,
            terrain_tool: Some(tool),
            placed: None,
            strike: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: None,
            firearm: None,
            melee: None,
            melee_actions: 0,
            melee_retreat_ms: 0,
            fire_retreat_ms: 0,
            fire_selection_word: 0,
            ballistic: BallisticProfile {
                force_velocity_percent: 0,
                force_wind_percent: 0,
                force_random_percent: 0,
                force_gravity_percent: 0,
                bounce_percent: 0,
                friction_percent: 0,
                collision_mask: 0,
                impact_detonation_mask: 0,
                primary_fuse_ms: 0,
                secondary_fuse_ms: 0,
                late_fuse_notice: false,
            },
            body_mode: 0,
            blast_power: 0,
            blast_variation_percent: 0,
            impulse_percent: 0,
            blast_y_offset_percent: 0,
            fixed_power_percent: 0,
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            children: None,
        });
    }
    if matches!(raw, 17 | 18 | 34) {
        let placed = super::engine::placed_explosives::prepare(settings, id)?;
        if settings
            .value(WeaponSettingTarget::Delay {
                selector: raw as u8,
            })
            .is_none()
        {
            return Err(
                "The selected placed explosive is missing its initial inventory delay setting."
                    .into(),
            );
        }
        let (
            ballistic,
            body_mode,
            blast_power,
            blast_variation_percent,
            impulse_percent,
            blast_y_offset_percent,
        ) = match placed.body {
            super::engine::placed_explosives::PlacedBodyProfile::Shared(profile) => (
                profile.ballistic,
                profile.body_mode,
                profile.blast_power,
                profile.blast_variation_percent,
                profile.impulse_percent,
                profile.blast_y_offset_percent,
            ),
            super::engine::placed_explosives::PlacedBodyProfile::Mine(profile) => {
                //451cb0 owns its actual constructor. This projection is solely
                //the shared force profile, not a435b40/mode3 factory alias.
                let init = w2_sim::placed_explosives::mine_body(profile, [0; 11], 0, true);
                (init.body.profile, 2, profile.blast_power, 0, 100, 0)
            }
        };
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            placed: Some(placed),
            strike: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: None,
            firearm: None,
            melee: None,
            melee_actions: 0,
            melee_retreat_ms: 0,
            fire_retreat_ms: placed.retire_ms,
            fire_selection_word: 0,
            ballistic,
            body_mode,
            blast_power,
            blast_variation_percent,
            impulse_percent,
            blast_y_offset_percent,
            fixed_power_percent: placed.shared_fixed_power_percent.unwrap_or(0),
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            children: None,
        });
    }
    if w2_sim::air_strikes::StrikeId::from_physical(raw).is_some() {
        let strike = super::engine::air_strikes::prepare(settings, id)?;
        if (21..=24).contains(&raw)
            && settings
                .value(WeaponSettingTarget::Delay {
                    selector: raw as u8,
                })
                .is_none()
        {
            return Err(
                "The selected strike is missing its initial inventory delay setting.".into(),
            );
        }
        let payload = strike.payload.projectile();
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            strike: Some(strike),
            placed: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: None,
            firearm: None,
            melee: None,
            fire_retreat_ms: strike.retreat_ms,
            fire_selection_word: strike.selection_word,
            melee_actions: 0,
            melee_retreat_ms: 0,
            ballistic: payload.ballistic,
            body_mode: payload.body_mode,
            blast_power: payload.blast_power,
            blast_variation_percent: payload.blast_variation_percent,
            impulse_percent: payload.impulse_percent,
            blast_y_offset_percent: payload.blast_y_offset_percent,
            fixed_power_percent: 0,
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            homing: payload.homing,
            remote: payload.remote,
            children: None,
        });
    }
    if matches!(raw, 19 | 20 | 35 | 41 | 42 | 43) {
        // Descriptor preparation is independent of positive stock. Start can
        // prepare35/43 for the checked crate catalog with unchanged zero stock.
        let animal = super::engine::animals::prepare(settings, id)?;
        if !matches!(raw, 35 | 43)
            && settings
                .value(WeaponSettingTarget::Delay {
                    selector: raw as u8,
                })
                .is_none()
        {
            return Err(
                "The selected animal is missing its initial inventory delay setting.".to_owned(),
            );
        }
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            strike: None,
            placed: None,
            mobility: None,
            rope: None,
            animal: Some(animal),
            fire: None,
            fire_retreat_ms: if matches!(raw, 35 | 43) {
                0
            } else {
                settings
                    .value(WeaponSettingTarget::Descriptor {
                        selector: raw as u8,
                        offset: 0x58,
                    })
                    .ok_or("The animal retirement setting is missing.")? as i32
            },
            fire_selection_word: 0,
            firearm: None,
            melee: None,
            melee_actions: 0,
            melee_retreat_ms: 0,
            ballistic: animal.ballistic,
            blast_power: animal.blast_power,
            blast_variation_percent: animal.blast_variation_percent,
            impulse_percent: animal.impulse_percent,
            blast_y_offset_percent: animal.blast_y_offset_percent,
            fixed_power_percent: animal.launch_power_percent,
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            body_mode: 4,
            homing: None,
            remote: animal.remote,
            children: animal.offspring.map(|child| SecondaryWeapon {
                launch: child.fragmentation.children,
                ballistic: child.ballistic,
                body_mode: 3,
                blast_power: child.blast_power,
                blast_variation_percent: child.blast_variation_percent,
                impulse_percent: child.impulse_percent,
                blast_y_offset_percent: child.blast_y_offset_percent,
                homing: None,
                remote: child.remote,
            }),
        });
    }
    if (9..=12).contains(&raw) {
        let firearm = super::engine::firearms::profile(settings, raw)?;
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            strike: None,
            placed: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: None,
            fire_retreat_ms: 0,
            fire_selection_word: 0,
            firearm: Some(firearm),
            melee: None,
            melee_actions: 0,
            melee_retreat_ms: 0,
            ballistic: BallisticProfile {
                force_velocity_percent: 0,
                force_wind_percent: 0,
                force_random_percent: 0,
                force_gravity_percent: 0,
                bounce_percent: 0,
                friction_percent: 0,
                collision_mask: 0,
                impact_detonation_mask: 0,
                primary_fuse_ms: 0,
                secondary_fuse_ms: 0,
                late_fuse_notice: false,
            },
            blast_power: 0,
            blast_variation_percent: 0,
            impulse_percent: 0,
            blast_y_offset_percent: 0,
            fixed_power_percent: 0,
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            body_mode: 0,
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            children: None,
        });
    }
    if w2_sim::melee::MeleeId::from_raw(raw).is_some() {
        let melee = super::engine::melee::profile(settings, raw)?;
        let required = |offset| {
            settings
                .value(WeaponSettingTarget::Descriptor {
                    selector: raw as u8,
                    offset,
                })
                .map(|word| word as i32)
                .ok_or_else(|| {
                    format!(
                        "{} is missing an action or retirement setting.",
                        melee.id().label()
                    )
                })
        };
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            strike: None,
            placed: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: None,
            fire_retreat_ms: 0,
            fire_selection_word: 0,
            firearm: None,
            melee: Some(melee),
            melee_actions: melee.id().initial_actions(),
            melee_retreat_ms: required(0x58)?,
            // Kind4 owns an actor action or an ordered task, never a ballistic
            // launch. These unused descriptor fields cannot create a body.
            ballistic: BallisticProfile {
                force_velocity_percent: 0,
                force_wind_percent: 0,
                force_random_percent: 0,
                force_gravity_percent: 0,
                bounce_percent: 0,
                friction_percent: 0,
                collision_mask: 0,
                impact_detonation_mask: 0,
                primary_fuse_ms: 0,
                secondary_fuse_ms: 0,
                late_fuse_notice: false,
            },
            blast_power: 0,
            blast_variation_percent: 0,
            impulse_percent: 0,
            blast_y_offset_percent: 0,
            fixed_power_percent: 0,
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            body_mode: 0,
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            children: None,
        });
    }
    if settings
        .value(WeaponSettingTarget::Delay {
            selector: raw as u8,
        })
        .is_none()
    {
        return Err(format!(
            "{} is missing its initial inventory delay setting.",
            id.metadata().short_label.unwrap()
        ));
    }
    if settings.discriminators(id)
        != [
            1,
            match raw {
                1 | 3 => 3,
                2 | 4 => 7,
                _ => 2,
            },
            2,
        ]
    {
        return Err(format!(
            "{} uses an unsupported projectile profile.",
            id.metadata().short_label.unwrap()
        ));
    }
    if raw == 37 {
        let profile = super::engine::fire_hazards::prepare_petrol(settings, id)?;
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            strike: None,
            placed: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: Some(profile.fire),
            fire_retreat_ms: profile.retreat_ms,
            fire_selection_word: profile.selection_word,
            firearm: None,
            melee: None,
            melee_actions: 0,
            melee_retreat_ms: 0,
            ballistic: profile.ballistic,
            blast_power: profile.blast_power,
            blast_variation_percent: profile.blast_variation_percent,
            impulse_percent: profile.impulse_percent,
            blast_y_offset_percent: profile.blast_y_offset_percent,
            fixed_power_percent: 0,
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            body_mode: profile.body_mode,
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            children: None,
        });
    }
    // Selected symbolic defaults from original42cde0, supplemented exclusively
    // by the retained GAME setting projection. No original data table is shipped.
    let value = |offset, fallback| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .unwrap_or(fallback) as i32
    };
    if matches!(raw, 1 | 3 | 5..=8 | 33) {
        checked_contact_template(settings, raw, false)?;
    }
    if matches!(raw, 3 | 6 | 7 | 33) {
        checked_contact_template(settings, raw, true)?;
    }
    if matches!(raw, 6..=8 | 33) {
        let profile = super::engine::clusters::prepare(settings, id)?;
        let primary = profile.primary;
        let child = profile.secondary;
        return Ok(MatchWeapon {
            terrain_tool: None,
            id,
            strike: None,
            placed: None,
            mobility: None,
            rope: None,
            animal: None,
            fire: None,
            fire_retreat_ms: value(0x58, 0),
            fire_selection_word: 0,
            firearm: None,
            melee: None,
            melee_actions: 0,
            melee_retreat_ms: 0,
            ballistic: primary.ballistic,
            blast_power: primary.blast_power,
            blast_variation_percent: primary.blast_variation_percent,
            impulse_percent: primary.impulse_percent,
            blast_y_offset_percent: primary.blast_y_offset_percent,
            fixed_power_percent: value(0x74, 0),
            ammo: core::array::from_fn(|team| {
                inventories
                    .get(team)
                    .map_or(0, |inventory| inventory[id.index()])
            }),
            body_mode: primary.body_mode,
            homing: primary.homing,
            remote: primary.remote,
            children: Some(SecondaryWeapon {
                launch: profile.fragmentation.children,
                ballistic: child.ballistic,
                body_mode: child.body_mode,
                blast_power: child.blast_power,
                blast_variation_percent: child.blast_variation_percent,
                impulse_percent: child.impulse_percent,
                blast_y_offset_percent: child.blast_y_offset_percent,
                homing: child.homing,
                remote: child.remote,
            }),
        });
    }
    let grenade = raw == 5;
    let targeted = matches!(raw, 2 | 4);
    let impact_mask = if grenade {
        0
    } else if raw == 4 {
        0xe45e00
    } else {
        0xa45e00
    };
    let body_mode = if targeted { 2 } else { 3 };
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .map(|value| value as i32)
            .ok_or_else(|| {
                format!(
                    "{} is missing a required projectile setting.",
                    id.metadata().short_label.unwrap()
                )
            })
    };
    let homing = if targeted {
        Some(HomingProfile {
            kind: value(0xf8, if raw == 4 { 2 } else { 1 }) as u32,
            delay_ms: required(0xfc)?,
            duration_ms: required(0x100)?,
        })
    } else {
        None
    };
    if homing.is_some_and(|profile| {
        !matches!(profile.kind, 1 | 2) || profile.delay_ms < 0 || profile.duration_ms < 0
    }) {
        return Err(format!(
            "{} has an unsupported target steering profile.",
            id.metadata().short_label.unwrap()
        ));
    }
    let blast_power = value(0x88, 50);
    let blast_variation_percent = value(0x8c, 0);
    //The normal Factory prepares the indexed/material planes used by the
    //same417040 composition path, already admitted for0..=255 in other families.
    if !(0..=255).contains(&blast_power) || blast_variation_percent != 0 {
        return Err(format!(
            "{} requires a blast profile that is not available yet.",
            id.metadata().short_label.unwrap()
        ));
    }
    Ok(MatchWeapon {
        terrain_tool: None,
        id,
        strike: None,
        placed: None,
        mobility: None,
        rope: None,
        animal: None,
        fire: None,
        fire_retreat_ms: required(0x58)?,
        fire_selection_word: 0,
        firearm: None,
        melee: None,
        melee_actions: 0,
        melee_retreat_ms: 0,
        ballistic: BallisticProfile {
            force_velocity_percent: value(0xac, 100),
            force_wind_percent: value(0xb0, if grenade || targeted { 0 } else { 100 }),
            force_random_percent: value(0xb4, 0),
            force_gravity_percent: value(0xb8, 100),
            bounce_percent: value(0xe0, if grenade { 0 } else { 1 }),
            friction_percent: value(0xe4, if grenade { 100 } else { 0 }),
            collision_mask: impact_mask
                | if grenade {
                    0xe44e00
                } else if targeted {
                    0
                } else {
                    0x400000
                },
            impact_detonation_mask: impact_mask,
            primary_fuse_ms: value(
                0xc0,
                if grenade {
                    5000
                } else if targeted {
                    10000
                } else {
                    9000
                },
            ),
            secondary_fuse_ms: value(0xd0, 0),
            late_fuse_notice: grenade,
        },
        blast_power,
        blast_variation_percent,
        impulse_percent: value(0x84, 100),
        blast_y_offset_percent: value(0x80, 0),
        fixed_power_percent: value(
            0x74,
            match raw {
                3 => 100,
                4 => 33,
                _ => 0,
            },
        ),
        ammo: core::array::from_fn(|team| {
            inventories
                .get(team)
                .map_or(0, |inventory| inventory[id.index()])
        }),
        body_mode,
        homing,
        remote: w2_sim::cluster_weapons::RemoteSelector::None,
        children: if raw == 3 {
            Some(secondary(settings, raw)?)
        } else {
            None
        },
    })
}

fn secondary(settings: &GameWeaponSettings, raw: u32) -> Result<SecondaryWeapon, String> {
    let value = |offset, fallback| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .unwrap_or(fallback) as i32
    };
    if value(0x114, 1) != 1 || value(0x18c, 3) != 3 {
        return Err("Mortar requires the supported impact-child profile.".to_owned());
    }
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .map(|value| value as i32)
            .ok_or_else(|| "Mortar is missing a required child setting.".to_owned())
    };
    let blast_power = required(0x13c)?;
    let variation = value(0x140, 0);
    //The normal Factory prepares the indexed/material planes used by the
    //same417040 composition path, already admitted for0..=255 in other families.
    if !(0..=255).contains(&blast_power) || variation != 0 {
        return Err("Mortar children require an unavailable terrain blast profile.".to_owned());
    }
    Ok(SecondaryWeapon {
        launch: MortarChildren {
            count: required(0x11c)? as u8,
            power_percent: required(0x120)?,
            power_variation_percent: value(0x124, 30),
            angle_degrees: value(0x128, (-1_i32) as u32),
            spread_degrees: required(0x12c)?,
        },
        ballistic: BallisticProfile {
            force_velocity_percent: value(0x160, 100),
            force_wind_percent: value(0x164, 0),
            force_random_percent: value(0x168, 0),
            force_gravity_percent: value(0x16c, 100),
            bounce_percent: value(0x194, 1),
            friction_percent: value(0x198, 0),
            collision_mask: 0x845e00 | 0x400000,
            impact_detonation_mask: 0x845e00,
            primary_fuse_ms: value(0x174, 9000),
            secondary_fuse_ms: value(0x184, 0),
            late_fuse_notice: false,
        },
        body_mode: 3,
        blast_power,
        blast_variation_percent: variation,
        homing: None,
        remote: w2_sim::cluster_weapons::RemoteSelector::None,
        impulse_percent: value(0x138, 100),
        blast_y_offset_percent: value(0x134, 0),
    })
}

///4363a0 consumes EC/F0/104 for mode3 only. The admitted families have the
///proved8/0/0 template; an unmodeled contact-triggered secondary blast remains
///diagnostic instead of being silently omitted. Homing mode2 skips this union.
fn checked_contact_template(
    settings: &GameWeaponSettings,
    raw: u32,
    secondary: bool,
) -> Result<(), String> {
    let base = if secondary { 0xb4 } else { 0 };
    for (offset, expected) in [(0xec, 8), (0xf0, 0), (0xfc, 0), (0x104, 0)] {
        let actual = settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset: offset + base,
            })
            .unwrap_or(expected);
        if actual != expected {
            return Err(format!(
                "Weapon{raw} requires an unavailable mode3 contact setting {:#x}; previous setup retained.",
                offset + base
            ));
        }
    }
    Ok(())
}
