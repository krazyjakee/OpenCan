//! Turn lifecycles (drill, rope selection) against an original installation.
use crate::desktop::hotseat::{HotseatAction, HotseatRuntime};
use crate::hotseat_match::{MatchResourceSelection, NormalHotseatRuntime, SupportedMatchOptions};
use crate::shell::{Destination, Shell};
use w2_assets::NativeDirectory;
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_sim::hotseat_match::TurnPhase;

fn runtime(root: &str) -> NormalHotseatRuntime {
    let source = NativeDirectory::open(root).unwrap();
    let files = super::files();
    let file = |name: &str| {
        files
            .iter()
            .find(|(path, _)| *path == name)
            .unwrap()
            .1
            .clone()
    };
    let mut shell = Shell::default();
    shell.enter(Destination::Play).unwrap();
    shell.hotseat().unwrap();
    shell
        .import_teams(
            crate::team_import::TeamImport::from_bytes(&file("Teams/Local.st1")).unwrap(),
            [0, 1, -1, -1, -1, -1],
        )
        .unwrap();
    shell
        .import_options(SupportedMatchOptions::preview_rules(100).unwrap())
        .unwrap();
    shell
        .import_weapons(&std::fs::read(format!("{root}/Weapons/Worms.wep")).unwrap())
        .unwrap();
    shell.edit_seed("123").unwrap();
    let setup = crate::network_lobby::NetworkSetup::from_host_with_terrain(
        &shell,
        None,
        SupportedMatchOptions {
            worms_per_team: [1, 1, 0, 0, 0, 0],
            first_team: 0,
            gravity_percent: 100,
            fuse_seconds: 3,
        },
        &MatchResourceSelection {
            landscape_path: "Data/land.dat".into(),
            sprite_archive_path: "Data/Gfx/Gfx.dir".into(),
        },
        &source,
        0,
        None,
    )
    .unwrap();
    NormalHotseatRuntime::new(setup.prepare_start(&source).unwrap()).unwrap()
}

fn state(runtime: &NormalHotseatRuntime) -> String {
    let core = runtime.core();
    let slot = core
        .turn
        .active
        .map(crate::hotseat_match::controls::physical_slot);
    let actor = slot.and_then(|slot| core.movement().actors()[slot]);
    format!(
        "phase={:?} active={:?} ack={} ended={} retreat={} turn_ms={} mode={:?} f00={:?} tool={:?}",
        core.turn.phase,
        core.turn.active,
        core.turn.shooting_acknowledgement,
        core.turn.controls_ended,
        core.turn.retreat_ms,
        core.turn.turn_ms,
        actor.map(|actor| actor.words().body.contact.landing.entry.word_8c),
        actor.map(|actor| actor.tools().roster_f00),
        slot.map(|slot| core.controls.terrain_tools[slot].phase),
    )
}

fn settle_turn(runtime: &mut NormalHotseatRuntime) -> (u8, u8) {
    for _ in 0..2000 {
        runtime.advance_test_ticks(1).unwrap();
        if runtime.core().turn.phase == TurnPhase::Active {
            return runtime.core().turn.active.unwrap();
        }
    }
    panic!("no turn began: {}", state(runtime));
}

/// Fire the drill, optionally stop it with a second Fire or Skip, then require
/// the turn to leave Active long before its 60 s timer could end it.
fn drill_turn(stop_after: Option<u32>, skip_after: Option<u32>) {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut runtime = runtime(&root);
    let owner = settle_turn(&mut runtime);
    runtime
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(26).unwrap()))
        .unwrap();
    runtime.advance_test_ticks(5).unwrap();
    runtime.action(HotseatAction::BeginCharge).unwrap();
    runtime.advance_test_ticks(1).unwrap();
    runtime.action(HotseatAction::ReleaseFire).unwrap();
    let mut log = Vec::new();
    let mut previous = String::new();
    for tick in 0..600 {
        if stop_after == Some(tick) {
            log.push(format!("{tick}: second Fire"));
            runtime.action(HotseatAction::BeginCharge).unwrap();
        }
        if skip_after == Some(tick) {
            log.push(format!(
                "{tick}: Skip {:?}",
                runtime.action(HotseatAction::Skip)
            ));
        }
        runtime.advance_test_ticks(1).unwrap();
        let line =
            state(&runtime).replace(&format!(" turn_ms={}", runtime.core().turn.turn_ms), "");
        if previous != line {
            log.push(format!("{tick}: {line}"));
            previous = line;
        }
        if runtime.core().turn.phase != TurnPhase::Active
            || runtime.core().turn.active != Some(owner)
        {
            return;
        }
    }
    panic!("the drill turn never ended:\n{}", log.join("\n"));
}

#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn drill_turn_ends_when_the_drill_runs_out() {
    drill_turn(None, None);
}

#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn drill_turn_ends_when_fire_stops_the_drill() {
    drill_turn(Some(40), None);
}

#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn skip_after_a_stopped_drill_ends_the_turn() {
    drill_turn(Some(40), Some(80));
}

#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn skip_while_drilling_ends_the_turn() {
    drill_turn(None, Some(20));
}

/// Selecting the rope from another weapon's aiming pose (0x67) re-aims it
/// through the rope owner inside the same accepted tick.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn selecting_the_rope_from_an_aiming_pose_keeps_the_match_running() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut runtime = runtime(&root);
    let owner = settle_turn(&mut runtime);
    let slot = crate::hotseat_match::controls::physical_slot(owner);
    runtime
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(1).unwrap()))
        .unwrap();
    let mode = |runtime: &NormalHotseatRuntime| {
        runtime.core().movement().actors()[slot]
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c
    };
    for _ in 0..200 {
        runtime.advance_test_ticks(1).unwrap();
        if mode(&runtime) == 0x67 {
            break;
        }
    }
    assert_eq!(mode(&runtime), 0x67, "{}", state(&runtime));
    runtime
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(29).unwrap()))
        .unwrap();
    runtime.advance_test_ticks(50).unwrap();
    assert_eq!(runtime.core().turn.phase, TurnPhase::Active);
}
