use w2_app::{MatchDraft, TeamId};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_sim::homing_weapons::{HomingProfile, MortarChildren};
use w2_sim::hotseat_match::{BallisticProfile, RosterInput, TurnConfig};

use crate::StringErr;
use crate::shell::Shell;

pub(super) mod ai;
pub(super) mod capabilities;
mod weapons;

pub(in crate::hotseat_match::configuration) use weapons::tool_weapon;
pub(super) use weapons::weapon;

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
    pub(in crate::hotseat_match) fn base(id: GameWeaponId, ammo: [u8; 6]) -> Self {
        Self {
            id,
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
            ammo,
            body_mode: 0,
            homing: None,
            remote: w2_sim::cluster_weapons::RemoteSelector::None,
            children: None,
            firearm: None,
            melee: None,
            terrain_tool: None,
            fire: None,
            animal: None,
            strike: None,
            placed: None,
            mobility: None,
            rope: None,
            fire_retreat_ms: 0,
            fire_selection_word: 0,
            melee_actions: 0,
            melee_retreat_ms: 0,
        }
    }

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
