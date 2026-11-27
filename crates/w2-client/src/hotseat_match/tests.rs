//! Owned synthetic resources exercising the real prepared match consumer.

use super::*;
use w2_app::{ResolvedSeed, SeedProvenance, TeamId, ValidationAcceptance, ValidationProfileId};
use w2_assets::{AssetData, AssetError, AssetInfo, AssetSource};
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_sim::hotseat_match::{
    BallisticProfile, PlacementPool, Roster, RosterInput, SpawnProfile, TurnConfig, TurnState,
    initialize_movement,
};
use w2_sim::random::GameRandomStreams;
use w2_sim::worm_movement::{MovementEnvironment, MovementTerrain, WormControlContext};

pub(in crate::hotseat_match) mod common_scene;
mod cpu_pace;
mod install_turns;

struct Source {
    land: Vec<u8>,
    sprites: Vec<u8>,
}
impl AssetSource for Source {
    fn read(&self, path: &str) -> Result<AssetData, AssetError> {
        let bytes = match path {
            "land" => self.land.clone(),
            "sprites" => self.sprites.clone(),
            "Water/Water.dir" => common_scene::water_archive(),
            _ => {
                return Err(AssetError::Missing {
                    path: path.to_owned(),
                });
            }
        };
        Ok(AssetData {
            info: AssetInfo {
                path: path.to_owned(),
                bytes: bytes.len() as u64,
            },
            bytes,
        })
    }
}

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut bytes = b"DIR\x1a\0\0\0\0\0\0\0\0".to_vec();
    let offsets: Vec<_> = entries
        .iter()
        .map(|(_, data)| {
            let offset = bytes.len();
            bytes.extend_from_slice(data);
            offset
        })
        .collect();
    let base = bytes.len();
    bytes.resize(base + 4 + w2_formats::archive::BUCKETS * 4, 0);
    bytes[base..base + 4].copy_from_slice(&10_u32.to_le_bytes());
    for ((name, data), offset) in entries.iter().zip(offsets) {
        let head = base + 4 + w2_formats::archive::name_bucket(name) * 4;
        let previous = u32::from_le_bytes(bytes[head..head + 4].try_into().unwrap());
        let record = (bytes.len() - base) as u32;
        bytes[head..head + 4].copy_from_slice(&record.to_le_bytes());
        for word in [previous, offset as u32, data.len() as u32] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        while !(bytes.len() - base).is_multiple_of(4) {
            bytes.push(0);
        }
    }
    let len = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&len.to_le_bytes());
    bytes[8..12].copy_from_slice(&(base as u32).to_le_bytes());
    bytes
}

fn source() -> Source {
    source_with_recovery(false)
}

///wuzibak/wshgbak/whgnbak/wmgnbak. Other follow-through targets belong to
///their family fixtures, which already append some of the same files.
const FIREARM_PUT_AWAY: [u32; 4] = [0x183, 0x192, 0x19e, 0x1aa];

fn source_with_recovery(animated_recovery: bool) -> Source {
    let mut land = crate::match_scene::tests::supported_walk_landscape();
    land[20..24].copy_from_slice(&2_u32.to_le_bytes());
    land[24..28].copy_from_slice(&800_u32.to_le_bytes());
    land[28..32].copy_from_slice(&150_u32.to_le_bytes());
    land.splice(
        32..32,
        [860_u32.to_le_bytes(), 150_u32.to_le_bytes()].concat(),
    );
    let len = land.len() as u32;
    land[4..8].copy_from_slice(&len.to_le_bytes());
    let sprite = crate::walk_preview::tests::sprite(6, 2, 1, 1);
    let mut animated = sprite.clone();
    let tail = w2_formats::sprite::SpriteEnvelope::parse(&animated)
        .unwrap()
        .opaque_tail_offset;
    animated[tail + 14..tail + 18].copy_from_slice(&(6_u32 << 16).to_le_bytes());
    animated[tail + 18..tail + 20].copy_from_slice(&0_u16.to_le_bytes());
    let mut masks = b"IMG\x1a\0\0\0\0Synthetic\0".to_vec();
    for word in [8_u16, 256, 32] {
        masks.extend_from_slice(&word.to_le_bytes());
    }
    masks.extend_from_slice(&[1; 256 * 32]);
    let len = masks.len() as u32;
    masks[4..8].copy_from_slice(&len.to_le_bytes());
    let mut entries = vec![(r"data\img\masks.img", masks.as_slice())];
    for (resource, path) in resources::MOVEMENT_SPRITES
        .into_iter()
        .chain(resources::ACTION_SPRITES)
        .chain(resources::WORLD_PRESENTATION_SPRITES)
        .chain(resources::common_scene::BODY_SPRITES.iter().copied())
        .chain(resources::common_scene::EFFECT_SPRITES.iter().copied())
        .chain(common_scene::GRAVE_SPRITES.iter().copied())
        .chain(super::engine::firearms::resources::SPRITES)
        .chain(
            super::engine::idle_pose::TARGET_SPRITES
                .into_iter()
                .filter(|&(resource, _)| FIREARM_PUT_AWAY.contains(&resource)),
        )
        .chain(
            super::controls::inventory::utility_action::sprite_bindings()
                .expect("checked utility registrations")
                .iter()
                .copied(),
        )
    {
        if entries.iter().any(|(existing, _)| *existing == path) {
            continue;
        }
        //Firearm put-away poses must finish before41fe40 queues breathing.
        let bytes = if matches!(resource, 0x18 | 0xe | 0xf)
            || (animated_recovery && matches!(resource, 0x1b0 | 0x1b3 | 0x1b6 | 0x1f | 0x22))
            || FIREARM_PUT_AWAY.contains(&resource)
        {
            &animated
        } else {
            &sprite
        };
        entries.push((path, bytes.as_slice()));
    }
    Source {
        land,
        sprites: archive(&entries),
    }
}

/// One owned filesystem fixture shared by actual normal-factory and root UI
/// acceptance. Resource bytes come from the same checked builder as Core tests.
pub(super) fn files() -> Vec<(&'static str, Vec<u8>)> {
    files_from_source(source())
}

pub(super) fn playable_files() -> Vec<(&'static str, Vec<u8>)> {
    let mut source = source_with_recovery(true);
    // Keep the winner fixture outside the other worm's blast/fall chain.
    // The separate close-placement case deliberately exercises a final draw.
    source.land[32..36].copy_from_slice(&1200_u32.to_le_bytes());
    files_from_source(source)
}

fn set_weapon_setting(
    bytes: &mut [u8],
    target: w2_formats::game_weapon_settings::WeaponSettingTarget,
    value: u32,
) {
    use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingConversion};
    use w2_formats::weapon_projection::WeaponProjection;
    use w2_formats::weapon_scheme::OwnedWeaponScheme;

    let scheme = OwnedWeaponScheme::parse(bytes).unwrap();
    let projection = WeaponProjection::from_scheme(scheme.as_borrowed());
    let settings = GameWeaponSettings::from_projection(&projection).unwrap();
    let Some(setting) = settings.settings().find(|setting| setting.target == target) else {
        return;
    };
    let patch = projection
        .patches()
        .find(|patch| patch.game_offset() == setting.game_offset)
        .unwrap();
    let Some(word) = patch.source_word() else {
        return;
    };
    let raw = match setting.conversion {
        WeaponSettingConversion::Unsigned8 | WeaponSettingConversion::Unsigned16 => value,
        WeaponSettingConversion::Signed8Milliseconds
        | WeaponSettingConversion::Unsigned8Milliseconds => value / 1000,
        WeaponSettingConversion::Scale50 => value / 50,
        WeaponSettingConversion::Inverse10000 => 10000 / value,
    };
    let offset = 24 + (patch.source_row() * 35 + word) * 4;
    bytes[offset..offset + 4].copy_from_slice(&raw.to_le_bytes());
}

/// The preview rules with secret weapons off. With OPT27 on, Start prepares
/// every special weapon the supershopper shower can deal (#95), and the
/// synthetic archive holds only the two-weapon baseline's art.
pub(super) fn preview_options(health: u16) -> w2_formats::option_rules::ImportedOptions {
    let mut options = SupportedMatchOptions::preview_rules(health)
        .unwrap()
        .raw_bytes()
        .to_vec();
    options[7 + 27 * 4..11 + 27 * 4].copy_from_slice(&0_i32.to_le_bytes());
    w2_formats::option_rules::ImportedOptions::parse(&options).unwrap()
}

fn files_from_source(source: Source) -> Vec<(&'static str, Vec<u8>)> {
    use w2_formats::game_weapon_settings::WeaponSettingTarget;
    let mut teams = vec![0; 2 * w2_formats::team::TEAM_RECORD_BYTES];
    for team in 0..2 {
        let base = team * w2_formats::team::TEAM_RECORD_BYTES;
        let name = format!("Local {}", team + 1);
        teams[base + 2..base + 2 + name.len()].copy_from_slice(name.as_bytes());
        for worm in 0..8 {
            let name = format!("Worm {}-{}", team + 1, worm + 1);
            let offset = base + 0x68 + worm * 0x14;
            teams[offset..offset + name.len()].copy_from_slice(name.as_bytes());
        }
    }
    let options = preview_options(100).raw_bytes().to_vec();
    let mut weapons = vec![0; w2_formats::schemes::WEAPON_SCHEME_BYTES];
    weapons[16..24].copy_from_slice(b"WEPFILE\0");
    for word in weapons[24..].as_chunks_mut::<4>().0 {
        word.copy_from_slice(&1_u32.to_le_bytes());
    }
    // Explicit synthetic finite inventories; unused numeric inverse settings
    // stay nonzero so the complete checked projection is constructible.
    for row in 0..38 {
        let stock = if matches!(row, 0 | 2) { 3_u32 } else { 0 };
        weapons[24 + row * 140..28 + row * 140].copy_from_slice(&stock.to_le_bytes());
    }
    // These existing fixtures intentionally exercise the accepted two-weapon
    // baseline.51 fixtures explicitly enable their own settings and resources.
    for row in [1, 33, 35] {
        weapons[24 + row * 140..28 + row * 140].copy_from_slice(&0_u32.to_le_bytes());
    }
    for selector in [1, 5] {
        set_weapon_setting(&mut weapons, WeaponSettingTarget::Delay { selector }, 0);
        for (offset, value) in [
            (0x64, 1),
            (0x68, if selector == 1 { 3 } else { 2 }),
            (0x6c, 2),
            (0x74, 0),
            (0x88, 50),
            (0x8c, 0),
            (0x84, 100),
            (0x80, 0),
            (0xac, 100),
            (0xb0, 0),
            (0xb4, 0),
            (0xb8, 100),
            (0xe0, if selector == 1 { 1 } else { 0 }),
            (0xe4, if selector == 1 { 0 } else { 100 }),
            (0xc0, 0),
            (0xd0, 0),
        ] {
            set_weapon_setting(
                &mut weapons,
                WeaponSettingTarget::Descriptor { selector, offset },
                value,
            );
        }
    }
    let mut files = vec![
        ("Data/land.dat", source.land),
        ("Data/Gfx/Gfx.dir", source.sprites),
        ("Teams/Local.st1", teams),
        ("Options/Local.opt", options),
        ("Weapons/Worms.wep", weapons),
        ("Water/Water.dir", common_scene::water_archive()),
    ];
    //External files for the actual normal factory include the indexed
    //world and complete device-palette registration prefix. Controlled
    //core-only Source constructors retain their original numeric profile.
    engine::clusters::tests::upgrade_resources(&mut files);
    runtime::presentation::environment::install_synthetic_scene_art(&mut files, 37);
    files
}

pub(super) fn start() -> PreparedHotseatStart {
    start_from_source(source())
}

fn start_from_source(source: Source) -> PreparedHotseatStart {
    start_with_counts(source, [1, 1, 0, 0, 0, 0])
}

fn start_with_counts(source: Source, counts: [u8; 6]) -> PreparedHotseatStart {
    let selection = MatchResourceSelection {
        landscape_path: "land".to_owned(),
        sprite_archive_path: "sprites".to_owned(),
    };
    let mut resources = PreparedMatchResources::prepare(&source, &selection).unwrap();
    resources
        .prepare_common_scene(&source, &selection, Some(&source.land), 2)
        .unwrap();
    //As normal Start: 4496e0 always registers the Skip/Surrender poses.
    resources
        .prepare_weapon_poses(
            &source,
            &selection,
            super::controls::inventory::utility_action::sprite_bindings().unwrap(),
        )
        .unwrap();
    let roster_input = RosterInput {
        counts,
        health: [[100; 8]; 6],
    };
    let mut random = GameRandomStreams::new(123);
    let roster = Roster::initialize(
        roster_input,
        &mut PlacementPool::new(resources.terrain.placement_keys().as_slice()).unwrap(),
        &mut random,
    )
    .unwrap();
    let movement = initialize_movement(
        &roster,
        random,
        MovementTerrain::new(
            resources.terrain.mask(),
            resources.worm.mask(),
            resources.worm.offset.0,
            resources.worm.offset.1,
        ),
        SpawnProfile {
            resources: resources.movement_metadata,
            friction_byte: 96,
            environment: MovementEnvironment {
                waterline: 696,
                force_x: 0,
                force_y: 0,
                context: 0,
            },
            control: WormControlContext {
                input_gate_9d3a: 0,
                boost_1148: 0,
            },
        },
    )
    .unwrap();
    let turn = TurnConfig {
        turn_seconds: 60,
        retreat_seconds: 4,
        previous_team: 2,
    };
    let configuration = CheckedHotseatSetup {
        cpu: None,
        match_menu_scope: super::MatchMenuScope::LocalHotseat,
        weapon_selection_words: core::array::from_fn(|raw| u32::from(matches!(raw, 1 | 5))),
        weapon_action_limits: core::array::from_fn(|raw| match raw {
            0 => 0,
            9 => 2,
            _ => 1,
        }),
        initial_weapon_delays: [0; 49],
        initial_inventories: core::array::from_fn(|team| {
            let mut stock = [0; 49];
            if team < 2 {
                stock[1] = 255;
                stock[5] = 255;
            }
            stock
        }),
        //This isolated baseline has only original1/5 defaults; normal fixtures
        //obtain all three words from actual checked GAME/WEP preparation.
        weapon_discriminators: core::array::from_fn(|raw| {
            let row = GameWeaponId::new(raw as u32).unwrap().metadata();
            [row.kind, row.subkind, row.mode]
        }),
        teams: (0..2)
            .map(|team| MatchTeam {
                app_id: TeamId(team as u64 + 7),
                raw_team: team as u8 + 1,
                selected_slot: team,
                name: b"Synthetic team".to_vec(),
                worms: core::array::from_fn(|_| b"Synthetic worm".to_vec()),
                bank: b"Synthetic".to_vec(),
            })
            .collect(),
        start_order: super::start_order::StartOrder::pending(1),
        roster: roster_input,
        turn,
        gravity: 0,
        wind_percent: 0,
        friction_byte: 96,
        fall_damage_percent: 0,
        //Keep this neutral combat component fixture before round expiry.
        //Zero now has its original immediate-sudden-death meaning and is
        //covered explicitly by environment64's real normal Setup cases.
        round_seconds: 30 * 60,
        water_rise_pixels: 0,
        reduce_energy: false,
        turn_off_user_select: false,
        hide_time: false,
        worm_selection_mode: 0,
        pre_action_pause_seconds: 0,
        initial_retreat_seconds: turn.retreat_seconds,
        scene_detail: None,
        nuclear: super::engine::special_weapons::NuclearSettings {
            mode: 64,
            actions: 1,
            retirement_ms: -1,
        },
        force_borders: false,
        dud_mines: false,
        girder_restrict_word: 4000,
        initial_fuse_seconds: 3,
        secret_weapons: false,
        weapons: [1, 5]
            .map(|raw| MatchWeapon {
                terrain_tool: None,
                animal: None,
                strike: None,
                placed: None,
                mobility: None,
                rope: None,
                fire: None,
                fire_retreat_ms: 0,
                fire_selection_word: 0,
                id: GameWeaponId::new(raw).unwrap(),
                blast_power: 50,
                blast_variation_percent: 0,
                impulse_percent: 100,
                blast_y_offset_percent: 0,
                fixed_power_percent: 0,
                ammo: [255, 255, 0, 0, 0, 0],
                body_mode: 3,
                homing: None,
                children: None,
                firearm: None,
                melee: None,
                melee_actions: 0,
                melee_retreat_ms: 0,
                remote: w2_sim::cluster_weapons::RemoteSelector::None,
                ballistic: BallisticProfile {
                    force_velocity_percent: 100,
                    force_wind_percent: 0,
                    force_random_percent: 0,
                    force_gravity_percent: 0,
                    bounce_percent: 30,
                    friction_percent: 100,
                    collision_mask: 0xe44e00,
                    impact_detonation_mask: 0,
                    primary_fuse_ms: 0,
                    secondary_fuse_ms: 0,
                    late_fuse_notice: false,
                },
            })
            .to_vec(),
    };
    PreparedHotseatStart {
        acceptance: ValidationAcceptance {
            seed: ResolvedSeed {
                value: 123,
                provenance: SeedProvenance::ExplicitRequest,
            },
            profile: ValidationProfileId(1),
        },
        world: super::engine::world_objects::PreparedWorld::empty(movement.random()),
        configuration,
        resources,
        movement: Box::new(movement),
        turn: TurnState::new(turn).unwrap(),
    }
}

#[test]
fn prepared_resources_feed_actual_spawn_projectile_damage_and_collision_mutation() {
    let mut core = MatchCore::new(start());
    let actor = core.movement().actors()[0].unwrap();
    let position = actor.words().body.contact.landing.position;
    assert_eq!(position.y >> 16, 193);
    assert_eq!(core.roster().team_health(1), 100);
    let packet = [
        1,
        1,
        position.x as u32,
        position.y as u32,
        0,
        0,
        0,
        0,
        0,
        30,
        20,
    ];
    core.launch(1, packet).unwrap();
    assert!(core.advance(&[]).unwrap().blasts.is_empty());
    let receipt = core.advance(&[]).unwrap();
    assert_eq!(receipt.blasts.len(), 1);
    assert_eq!(receipt.blasts[0].power, 50);
    assert!(
        core.projectiles()
            .iter()
            .flatten()
            .all(|entry| !entry.body.enabled)
    );
    assert_eq!(core.roster().team_health(1), 50);
    assert!(core.roster().team_health(2) < 100);
    assert_eq!(core.resources.terrain.mask().get(position.x >> 16, 200), 0);
}

#[test]
fn unavailable_blast_rolls_back_complete_accepted_tick_and_retains_collision_rows() {
    let mut core = MatchCore::new(start());
    core.configuration.weapons[1].blast_power = 75;
    let position = core.movement().actors()[0]
        .unwrap()
        .words()
        .body
        .contact
        .landing
        .position;
    core.launch(
        1,
        [
            1,
            1,
            position.x as u32,
            position.y as u32,
            0,
            0,
            0,
            0,
            0,
            30,
            20,
        ],
    )
    .unwrap();
    core.advance(&[]).unwrap();
    let before = (
        boxed_snapshot(core.movement()),
        Box::new(core.projectiles().clone()),
        core.resources.terrain.mask().rows().to_vec(),
    );
    let error = core.advance(&[]).unwrap_err();
    assert!(
        error.contains("AdditionalComposition"),
        "missing full terrain planes must reject high-power composition: {error}"
    );
    assert_eq!(core.movement(), before.0.as_ref());
    assert_eq!(core.projectiles(), before.1.as_ref());
    assert_eq!(core.resources.terrain.mask().rows(), before.2);
}

#[inline(never)]
fn boxed_snapshot<T: Copy>(owner: &T) -> Box<T> {
    Box::new(*owner)
}

#[test]
fn cheat_words_need_a_local_match_outside_missions_not_secret_weapons() {
    for (scope, admitted) in [
        (MatchMenuScope::LocalHotseat, true),
        (MatchMenuScope::Network, false),
        (MatchMenuScope::Mission, false),
    ] {
        let mut start = start();
        assert!(!start.configuration.secret_weapons);
        start.configuration.match_menu_scope = scope;
        let mut core = MatchCore::new(start);
        assert_eq!(core.cheat_codes_available(), admitted, "{scope:?}");
        assert_eq!(core.activate_cheat(7).is_ok(), admitted, "{scope:?}");
    }
}

/// #95: word 2's shower deals from the special bag. A match that did not
/// prepare every weapon in it (secret weapons off) refuses the word rather
/// than fault when such a crate is collected; other words are unaffected.
#[test]
fn supershopper_needs_every_weapon_its_shower_can_deal_prepared() {
    use w2_sim::world_objects::{CrateChoice, SpecialCrateBag};
    let mut start = start();
    start.configuration.match_menu_scope = MatchMenuScope::LocalHotseat;
    assert!(
        start
            .world
            .state
            .registry
            .forced
            .bag
            .available()
            .iter()
            .any(|choice| matches!(choice, CrateChoice::Weapon(raw) if *raw != 1 && *raw != 5))
    );
    let mut core = MatchCore::new(start);
    assert!(core.activate_cheat(2).is_err());
    assert!(core.activate_cheat(4).is_ok());

    let mut start = self::start();
    start.configuration.match_menu_scope = MatchMenuScope::LocalHotseat;
    start.world.state.registry.forced.bag = SpecialCrateBag::new(|raw| raw == 5);
    let mut core = MatchCore::new(start);
    assert!(core.activate_cheat(2).is_ok());
}

/// #97: 41a850 throws worm-hit particles off every worm a blast damages,
/// `wormhit1.spr` normally and `wormhit2.spr` once `**redblood**` set 1154.
#[test]
fn blast_hits_throw_worm_hit_particles_that_redblood_turns_red() {
    for (red_blood, sprite, other) in [(false, 0x297, 0x298), (true, 0x298, 0x297)] {
        let mut start = start();
        start.configuration.match_menu_scope = MatchMenuScope::LocalHotseat;
        let mut core = MatchCore::new(start);
        if red_blood {
            core.activate_cheat(4).unwrap();
            core.advance(&[]).unwrap();
        }
        let position = core.movement().actors()[0]
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .position;
        core.launch(
            1,
            [
                1,
                1,
                position.x as u32,
                position.y as u32,
                0,
                0,
                0,
                0,
                0,
                30,
                20,
            ],
        )
        .unwrap();
        core.advance(&[]).unwrap();
        assert!(core.common_sprite_records().is_empty(), "{red_blood}");
        assert_eq!(core.advance(&[]).unwrap().blasts.len(), 1);
        // The struck worm sits at the blast centre, which has no direction;
        // the other team's worm is hit off-centre.
        assert!(core.roster().team_health(2) < 100);
        // 41b2f9: the blast's full damage reaches1ec for the hurt fidget.
        let struck = core.movement().actors()[0].unwrap();
        assert!(struck.combat().damage_1ec > 0, "{red_blood}");
        let hits: Vec<_> = core
            .common_sprite_records()
            .iter()
            .filter(|record| matches!(record.words[11], 0x297 | 0x298))
            .collect();
        assert!(!hits.is_empty(), "{red_blood}");
        assert!(hits.len() % 2 == 1, "{red_blood}: one fan of 2n+1");
        assert!(
            hits.iter()
                .all(|record| record.words[11] == sprite && record.words[0] == 0x60000),
            "{red_blood}"
        );
        assert!(
            !hits.iter().any(|record| record.words[11] == other),
            "{red_blood}"
        );
    }
}

/// #59: a turn ended by a hit or knock-back never reaches its owner's 416,
/// so a 414's controls-ended word 140 survived into that worm's next turn and
/// refused every weapon change but the activation default.
#[test]
fn a_worm_whose_last_turn_missed_416_can_change_weapon_next_turn() {
    let mut start = start();
    for slot in [0, 8] {
        start
            .movement
            .transact_match(|services| services.set_match_tool_word_140(slot, 1))
            .unwrap();
    }
    let mut core = MatchCore::new(start);
    let mut active = None;
    for _ in 0..2000 {
        core.advance(&[]).unwrap();
        if core.turn.phase == w2_sim::hotseat_match::TurnPhase::Active {
            active = core.turn.active;
            break;
        }
    }
    let slot = super::controls::physical_slot(active.expect("a turn began"));
    let actor = core.movement().actors()[slot].unwrap();
    assert_eq!(actor.tools().word_140, 0);
    assert!(super::controls::inventory::selection::principal_admitted(
        &actor,
        core.controls.animal_actor[slot].uses_258 as i32,
    ));
    // Only the activated worm is repaired; the other keeps its word until
    // its own activation.
    let other = if slot == 0 { 8 } else { 0 };
    assert_eq!(core.movement().actors()[other].unwrap().tools().word_140, 1);
}

/// #59 again: Tab hands the turn to a worm whose previous turn spent a melee
/// action. Only the team activation rearmed that state, so the selected worm
/// refused every weapon change and kept the restored Bazooka.
#[test]
fn a_worm_chosen_with_tab_can_change_weapon_after_a_spent_melee_turn() {
    // A third placement for the second worm of team 1.
    let mut source = source();
    source.land[20..24].copy_from_slice(&3_u32.to_le_bytes());
    source.land.splice(
        40..40,
        [740_u32.to_le_bytes(), 150_u32.to_le_bytes()].concat(),
    );
    let len = source.land.len() as u32;
    source.land[4..8].copy_from_slice(&len.to_le_bytes());
    let mut start = start_with_counts(source, [2, 1, 0, 0, 0, 0]);
    start.configuration.worm_selection_mode = 2;
    let mut core = MatchCore::new(start);
    // Both team-1 worms used a melee weapon on an earlier turn.
    let mut spent = w2_sim::melee::MeleeAction::default();
    assert!(spent.begin(1));
    spent.interrupt();
    core.controls.melee[..2].fill(spent);
    let mut active = None;
    for _ in 0..2000 {
        core.advance(&[]).unwrap();
        if core.turn.phase == w2_sim::hotseat_match::TurnPhase::Active {
            active = core.turn.active;
            break;
        }
    }
    let (team, worm) = active.expect("a turn began");
    assert_eq!(team, 1);
    let slot = super::controls::physical_slot((team, worm));
    let other = super::controls::physical_slot((team, if worm == 1 { 2 } else { 1 }));
    core.advance_commands(&[MatchCommand {
        actor_slot: slot,
        action: MatchAction::CycleWorm,
    }])
    .unwrap();
    assert_eq!(
        core.turn.active.map(super::controls::physical_slot),
        Some(other)
    );
    assert!(core.controls.melee[other].can_change_weapon());
}

/// Modern pointer aim moves the crosshair like the aim keys, but it sends no
/// 422, so the next worm can still be chosen; an aim key closes that choice.
#[test]
fn pointer_aim_keeps_the_next_worm_choice_open() {
    use crate::desktop::hotseat::HotseatRuntime;
    use crate::desktop::{Control, GameInput, InputCommand};
    let start = || {
        let mut source = source();
        source.land[20..24].copy_from_slice(&3_u32.to_le_bytes());
        source.land.splice(
            40..40,
            [740_u32.to_le_bytes(), 150_u32.to_le_bytes()].concat(),
        );
        let len = source.land.len() as u32;
        source.land[4..8].copy_from_slice(&len.to_le_bytes());
        let mut start = start_with_counts(source, [2, 1, 0, 0, 0, 0]);
        start.configuration.worm_selection_mode = 2;
        start
    };
    let aim_with = |input: fn(i8) -> GameInput| {
        let mut runtime = NormalHotseatRuntime::new(start()).unwrap();
        for _ in 0..2000 {
            runtime.advance_test_ticks(1).unwrap();
            if runtime.core().turn.phase == w2_sim::hotseat_match::TurnPhase::Active
                && runtime.manual_worm_selection_available()
            {
                break;
            }
        }
        assert!(runtime.manual_worm_selection_available());
        let slot = super::controls::physical_slot(runtime.core().turn.active.unwrap());
        let before = runtime.core().controls.shooting[slot].aim;
        let context = runtime.input_context();
        runtime
            .submit_input(InputCommand {
                tick: context.tick,
                epoch: context.epoch,
                ordinal: 1,
                input: input(1),
            })
            .unwrap();
        runtime.advance_test_ticks(5).unwrap();
        (
            runtime.core().controls.shooting[slot].aim != before,
            runtime.manual_worm_selection_available(),
        )
    };
    assert_eq!(aim_with(GameInput::PointerAim), (true, true));
    assert_eq!(
        aim_with(|_| GameInput::Press(Control::AimUp)),
        (true, false)
    );
}

/// Clicking a horizontal strike (such as Napalm Strike) defaults an unset
/// flight direction to +1 (from left, as TEAM+f0 starts at 4073d1), so both
/// a click once the radio is out and a click-then-Fire from idle launch
/// without requiring a Left/Right press first, while an explicit Left choice
/// still flies from the right.
#[test]
fn napalm_strike_target_defaults_direction_and_launches() {
    use crate::desktop::hotseat::{HotseatAction, HotseatRuntime};
    use w2_sim::air_strikes::{CarrierProfile, StrikeId};
    use w2_sim::ground_step::GroundPosition;

    let build_runtime = || {
        // Clone an existing pose sprite entry for the radio actor sprites
        // (300/303) so NormalStrikeActor can enter 0x67 and 0x69 without external assets.
        let mut start = start_from_source(source());
        let base_sprite = start
            .resources
            .sprites
            .iter()
            .find(|sprite| sprite.resource == 0x15c)
            .unwrap()
            .clone();
        for resource in [300, 303] {
            if !start
                .resources
                .sprites
                .iter()
                .any(|sprite| sprite.resource == resource)
            {
                let mut cloned = base_sprite.clone();
                cloned.resource = resource;
                start.resources.sprites.push(cloned);
            }
        }
        let template = start.configuration.weapons[0];
        let napalm_id = GameWeaponId::new(23).unwrap();
        let napalm = MatchWeapon {
            id: napalm_id,
            strike: Some(engine::air_strikes::StrikeSettings {
                id: StrikeId::Napalm,
                descriptor_4c: 0,
                selection_word: 1,
                retreat_ms: 3000,
                carrier: CarrierProfile {
                    sprite: 501,
                    count: 5,
                    spacing: 48,
                    horizontal_percent: 100,
                    constructor_cue: 20,
                    fixed_radius: false,
                },
                payload: engine::air_strikes::StrikePayload::Ordinary(
                    engine::air_strikes::OrdinaryStrikePayload {
                        footprint_selector: 3,
                        projectile: engine::clusters::ClusterProjectileSettings {
                            body_mode: 3,
                            ballistic: template.ballistic,
                            blast_power: 30,
                            blast_variation_percent: 0,
                            impulse_percent: 100,
                            blast_y_offset_percent: 0,
                            remote: w2_sim::cluster_weapons::RemoteSelector::None,
                            homing: None,
                        },
                        contact: None,
                        contact_power: 0,
                        contact_variation: 0,
                        contact_impulse: 0,
                        contact_cue: 0,
                        sprite: 478,
                        sprite_kind: 2,
                        extra_sprite: 629,
                        trail_lifetime_percent: 100,
                        trail: w2_sim::cluster_weapons::ClusterTrailProfile {
                            dry_rate: 10,
                            wet_rate: 50,
                        },
                        fire: Some(w2_sim::fire_hazards::PetrolFire {
                            generation_setting: 3,
                            child_delay_ms: 100,
                            decay_span: 500,
                        }),
                    },
                ),
            }),
            ..template
        };
        start.configuration.weapons.push(napalm);
        start.configuration.weapon_selection_words[23] = 1;
        for team in 0..2 {
            start.configuration.initial_inventories[team][23] = 3;
        }
        let mut runtime = NormalHotseatRuntime::new(start).unwrap();
        for _ in 0..2000 {
            runtime.advance_test_ticks(1).unwrap();
            if runtime.core().turn.phase == w2_sim::hotseat_match::TurnPhase::Active {
                break;
            }
        }
        let slot = super::controls::physical_slot(runtime.core().turn.active.unwrap());
        runtime
            .action(HotseatAction::SelectWeapon(napalm_id))
            .unwrap();
        runtime.advance_test_ticks(1).unwrap();
        (runtime, slot)
    };

    let target = GroundPosition::new(860 << 16, 150 << 16);

    // 1. Selecting Napalm Strike from idle (0x65) immediately pulls out the
    //    radio (0x67, matching worms2.exe 422c20), so a single map click
    //    defaults direction to +1 and immediately starts the strike call.
    {
        let (mut runtime, slot) = build_runtime();
        assert!(runtime.clicked_target_fires());
        runtime.action_clicked_target(target).unwrap();
        runtime.advance_test_ticks(1).unwrap();
        assert_eq!(runtime.core().controls.strike_direction[slot], 1);
        assert_eq!(
            runtime.core().movement().actors()[slot]
                .unwrap()
                .words()
                .body
                .contact
                .landing
                .entry
                .word_8c,
            0x69
        );
    }

    // 2. Walking returns the worm to idle (0x65); clicking there places the
    //    target and defaults direction to +1 so Fire launches without a
    //    direction press.
    {
        let (mut runtime, slot) = build_runtime();
        let ctx = runtime.input_context();
        runtime
            .submit_input(crate::desktop::InputCommand {
                tick: ctx.tick,
                epoch: ctx.epoch,
                ordinal: 1,
                input: crate::desktop::GameInput::Press(crate::desktop::Control::WalkRight),
            })
            .unwrap();
        runtime.advance_test_ticks(1).unwrap();
        let ctx = runtime.input_context();
        runtime
            .submit_input(crate::desktop::InputCommand {
                tick: ctx.tick,
                epoch: ctx.epoch,
                ordinal: 2,
                input: crate::desktop::GameInput::Release(crate::desktop::Control::WalkRight),
            })
            .unwrap();
        runtime.advance_test_ticks(1).unwrap();
        assert!(!runtime.clicked_target_fires());
        runtime.action_clicked_target(target).unwrap();
        runtime.advance_test_ticks(1).unwrap();
        assert_eq!(runtime.core().controls.strike_direction[slot], 1);
        runtime.action(HotseatAction::BeginCharge).unwrap();
        runtime.advance_test_ticks(1).unwrap();
        runtime.action(HotseatAction::ReleaseFire).unwrap();
        assert_eq!(
            runtime.core().movement().actors()[slot]
                .unwrap()
                .words()
                .body
                .contact
                .landing
                .entry
                .word_8c,
            0x69
        );
    }

    // 3. Flipping direction left before clicking keeps -1.
    {
        let (mut runtime, slot) = build_runtime();
        assert!(runtime.clicked_target_fires());
        runtime
            .action(HotseatAction::SetStrikeDirection(-1))
            .unwrap();
        runtime.action_clicked_target(target).unwrap();
        runtime.advance_test_ticks(1).unwrap();
        assert_eq!(runtime.core().controls.strike_direction[slot], -1);
        assert_eq!(
            runtime.core().movement().actors()[slot]
                .unwrap()
                .words()
                .body
                .contact
                .landing
                .entry
                .word_8c,
            0x69
        );
    }
}

#[test]
fn targeted_weapons_keep_retreat_controls_and_vertical_strike_guards() {
    use crate::desktop::hotseat::{HotseatAction, HotseatRuntime};
    use crate::desktop::{Control, GameInput, InputCommand, Shortcut};
    use w2_formats::game_weapon_dispatch::GameWeaponId;
    use w2_sim::ground_step::GroundPosition;

    let mut start = start();
    let base = start.resources.sprites[0].clone();
    for resource in [300, 303, 478, 515, 629] {
        let mut sprite = base.clone();
        sprite.resource = resource;
        start.resources.sprites.push(sprite);
    }
    let template = start.configuration.weapons[0];
    let napalm_id = GameWeaponId::new(23).unwrap();
    let donkey_id = GameWeaponId::new(44).unwrap();
    let napalm_meta = napalm_id.metadata();
    let donkey_meta = donkey_id.metadata();
    start.configuration.weapon_discriminators[23] =
        [napalm_meta.kind, napalm_meta.subkind, napalm_meta.mode];
    start.configuration.weapon_discriminators[44] =
        [donkey_meta.kind, donkey_meta.subkind, donkey_meta.mode];
    start.configuration.weapon_selection_words[23] = 1;
    start.configuration.weapon_selection_words[44] = 1;

    let make_strike = |id, strike_id, horizontal_percent| super::MatchWeapon {
        id,
        ammo: [1, 1, 0, 0, 0, 0],
        fire_retreat_ms: 3000,
        strike: Some(super::engine::air_strikes::StrikeSettings {
            id: strike_id,
            descriptor_4c: 0,
            selection_word: 1,
            retreat_ms: 3000,
            carrier: w2_sim::air_strikes::CarrierProfile {
                sprite: 515,
                count: 1,
                spacing: 0,
                horizontal_percent,
                constructor_cue: 20,
                fixed_radius: false,
            },
            payload: super::engine::air_strikes::StrikePayload::Ordinary(
                super::engine::air_strikes::OrdinaryStrikePayload {
                    footprint_selector: 3,
                    projectile: super::engine::clusters::ClusterProjectileSettings {
                        body_mode: 3,
                        ballistic: template.ballistic,
                        blast_power: 30,
                        blast_variation_percent: 0,
                        impulse_percent: 100,
                        blast_y_offset_percent: 0,
                        remote: w2_sim::cluster_weapons::RemoteSelector::None,
                        homing: None,
                    },
                    contact: None,
                    contact_power: 0,
                    contact_variation: 0,
                    contact_impulse: 0,
                    contact_cue: 0,
                    sprite: 478,
                    sprite_kind: 2,
                    extra_sprite: 629,
                    trail_lifetime_percent: 100,
                    trail: w2_sim::cluster_weapons::ClusterTrailProfile {
                        dry_rate: 10,
                        wet_rate: 50,
                    },
                    fire: None,
                },
            ),
        }),
        ..template
    };

    start.configuration.weapons.push(make_strike(
        napalm_id,
        w2_sim::air_strikes::StrikeId::Napalm,
        100,
    ));
    start.configuration.weapons.push(make_strike(
        donkey_id,
        w2_sim::air_strikes::StrikeId::Donkey,
        0,
    ));
    for team in 0..2 {
        start.configuration.initial_inventories[team][23] = 1;
        start.configuration.initial_inventories[team][44] = 1;
    }

    let mut runtime = NormalHotseatRuntime::new(start).unwrap();
    for _ in 0..2000 {
        runtime.advance_test_ticks(1).unwrap();
        if runtime.core().turn.phase == w2_sim::hotseat_match::TurnPhase::Active {
            break;
        }
    }

    // Vertical strike (Concrete Donkey) rejects direction flips and omits
    // horizontal direction from HUD charge text.
    runtime
        .action(HotseatAction::SelectWeapon(donkey_id))
        .unwrap();
    runtime.advance_test_ticks(1).unwrap();
    assert!(!HotseatRuntime::classic_direction_available(&runtime));
    assert!(
        runtime
            .action(HotseatAction::SetStrikeDirection(-1))
            .is_err()
    );
    assert!(runtime.hud().charge.starts_with("Strike · "));

    // Horizontal strike (Napalm) enables direction keys while active & armed,
    // and F6 category selection re-arms the cursor.
    let ctx = runtime.input_context();
    runtime
        .submit_input(InputCommand {
            tick: ctx.tick,
            epoch: ctx.epoch,
            ordinal: 1,
            input: GameInput::Shortcut(Shortcut::Category6),
        })
        .unwrap();
    runtime.advance_test_ticks(1).unwrap();
    assert!(HotseatRuntime::classic_direction_available(&runtime));

    // Fire the sole Napalm Strike and advance into Retreat.
    runtime
        .action_clicked_target(GroundPosition::new(860 << 16, 150 << 16))
        .unwrap();
    for _ in 0..200 {
        runtime.advance_test_ticks(1).unwrap();
        if runtime.core().turn.phase == w2_sim::hotseat_match::TurnPhase::Retreat {
            break;
        }
    }
    assert_eq!(
        runtime.core().turn.phase,
        w2_sim::hotseat_match::TurnPhase::Retreat
    );
    // During Retreat, Left/Right must NOT be hijacked as strike direction and
    // accidental Fire presses must NOT return Err and cancel controls.
    assert!(!HotseatRuntime::classic_direction_available(&runtime));
    let ctx = runtime.input_context();
    runtime
        .submit_input(InputCommand {
            tick: ctx.tick,
            epoch: ctx.epoch,
            ordinal: 2,
            input: GameInput::ClassicFire(true),
        })
        .unwrap();
    runtime
        .submit_input(InputCommand {
            tick: ctx.tick,
            epoch: ctx.epoch,
            ordinal: 3,
            input: GameInput::Press(Control::WalkLeft),
        })
        .unwrap();
}
