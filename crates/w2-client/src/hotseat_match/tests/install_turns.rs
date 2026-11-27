//! Turn lifecycles (drill, rope selection) against an original installation.
use crate::desktop::hotseat::{HotseatAction, HotseatRuntime};
use crate::hotseat_match::{MatchResourceSelection, NormalHotseatRuntime, SupportedMatchOptions};
use crate::shell::{Destination, Shell};
use w2_assets::NativeDirectory;
use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_sim::hotseat_match::TurnPhase;

fn runtime(root: &str) -> NormalHotseatRuntime {
    runtime_from(&NativeDirectory::open(root).unwrap())
}

/// The install's `land.dat` is a cavern (scalar 1), where every strike is
/// refused; serve it with the open-border scalar instead.
struct OpenLandscape(NativeDirectory);
impl w2_assets::AssetSource for OpenLandscape {
    fn read(&self, path: &str) -> Result<w2_assets::AssetData, w2_assets::AssetError> {
        let mut data = self.0.read(path)?;
        if path == "Data/land.dat" {
            data.bytes[16..20].copy_from_slice(&0_u32.to_le_bytes());
        }
        Ok(data)
    }
}

fn runtime_from(source: &dyn w2_assets::AssetSource) -> NormalHotseatRuntime {
    runtime_with(source, SupportedMatchOptions::preview_rules(100).unwrap())
}

fn runtime_with(
    source: &dyn w2_assets::AssetSource,
    options: w2_formats::option_rules::ImportedOptions,
) -> NormalHotseatRuntime {
    let weapons = source.read("Weapons/Worms.wep").unwrap().bytes;
    runtime_with_weapons(source, options, &weapons)
}

fn runtime_with_weapons(
    source: &dyn w2_assets::AssetSource,
    options: w2_formats::option_rules::ImportedOptions,
    weapons: &[u8],
) -> NormalHotseatRuntime {
    let start = start_with_weapons(source, options, weapons);
    let origin = crate::action_replay::capture_origin(&start);
    let mut runtime = NormalHotseatRuntime::new(start).unwrap();
    runtime.action_replay_origin = Some(origin);
    runtime
}

fn start_with_weapons(
    source: &dyn w2_assets::AssetSource,
    options: w2_formats::option_rules::ImportedOptions,
    weapons: &[u8],
) -> crate::hotseat_match::PreparedHotseatStart {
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
    shell.import_options(options).unwrap();
    shell.import_weapons(weapons).unwrap();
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
        source,
        0,
        None,
    )
    .unwrap();
    setup.prepare_start(source).unwrap()
}

/// Reproduce movement while the radio is selected, before firing, through
/// two actual lockstep replicas using the installation's sprite providers.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn multiplayer_movement_while_preparing_an_air_strike() {
    use crate::network_session::{CommandDecision, OfferParameters, PreparedNetworkMatch};
    use w2_formats::weapon_scheme::{OwnedWeaponScheme, WeaponControlField, weapon_controls};
    use w2_net::{Controller, PeerId, SessionId};
    use w2_replay::{Action, Control};

    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let source = OpenLandscape(NativeDirectory::open(&root).unwrap());
    let mut scheme = OwnedWeaponScheme::parse(
        &w2_assets::AssetSource::read(&source, "Weapons/Worms.wep")
            .unwrap()
            .bytes,
    )
    .unwrap();
    let row = GameWeaponId::new(21).unwrap().metadata().wep_row().unwrap();
    for (field, value) in [
        (WeaponControlField::InitialStock, 3),
        (WeaponControlField::WeaponDelay, 0),
    ] {
        let word = weapon_controls().find(|c| c.field == field).unwrap().word;
        scheme.set_word(row, word, value);
    }
    for control in [
        Control::WalkLeft,
        Control::WalkRight,
        Control::Jump,
        Control::Backflip,
    ] {
        for targeted in [false, true] {
            eprintln!("air strike: {control:?}, target chosen={targeted}");
            let prepare = || {
                PreparedNetworkMatch::prepare(start_with_weapons(
                    &source,
                    SupportedMatchOptions::preview_rules(100).unwrap(),
                    scheme.raw_bytes(),
                ))
                .unwrap()
            };
            let host = PeerId(1);
            let guest = PeerId(2);
            let prepared = prepare();
            let config = prepared
                .offer(OfferParameters {
                    session: SessionId([7; 16]),
                    host,
                    revision: 1,
                    peers: vec![host, guest],
                    teams: vec![Controller::Human(host), Controller::Human(guest)],
                    input_delay: 0,
                    victories: w2_net::DEFAULT_VICTORIES,
                })
                .unwrap();
            let mut a = prepared.join(config.clone(), host).unwrap();
            let mut b = prepare().join(config, guest).unwrap();
            a.accept_ready(host, a.ready().unwrap()).unwrap();
            a.accept_ready(guest, b.ready().unwrap()).unwrap();
            b.accept_ready(guest, b.ready().unwrap()).unwrap();
            b.accept_ready(host, a.ready().unwrap()).unwrap();
            let barrier = a.start_barrier().unwrap();
            a.accept_start(host, barrier).unwrap();
            b.accept_start(host, barrier).unwrap();
            let mut tick = |actions: &[Action]| {
                let frame = a.make_frame(actions).unwrap();
                a.queue_frame(host, frame).unwrap();
                a.queue_frame(guest, b.make_frame(&[]).unwrap()).unwrap();
                let batch = a.prepare_tick().unwrap();
                let report = a.accept_tick(host, &batch).unwrap_or_else(|error| {
                    panic!(
                        "{control:?}, target chosen={targeted}: {error}\n{}",
                        state(a.runtime())
                    )
                });
                let replica = b.accept_tick(host, &batch).unwrap();
                assert_eq!(report.canonical_digest, replica.canonical_digest);
                assert_eq!(report.session_digest, replica.session_digest);
                assert_eq!(report.decisions, replica.decisions);
                assert!(
                    report
                        .decisions
                        .iter()
                        .all(|(_, _, decision)| *decision == CommandDecision::Accepted),
                    "{:?}",
                    report.decisions
                );
            };
            // Allow the initial worms to land and the turn to become active.
            for _ in 0..200 {
                tick(&[]);
            }
            tick(&[Action::SelectWeapon(21)]);
            for _ in 0..5 {
                tick(&[]);
            }
            if targeted {
                tick(&[
                    Action::SetTarget {
                        owner: [1, 1],
                        position: [1000 << 16, 400 << 16],
                    },
                    Action::SetStrikeDirection(1),
                ]);
            }
            tick(&[Action::Press(control)]);
            for _ in 0..20 {
                tick(&[]);
            }
            tick(&[Action::Release(control)]);
            for _ in 0..100 {
                tick(&[]);
            }
        }
    }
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

/// After the radio call (wairlnk/wairtlk) the worm returns to idle through
/// its wairbak follow-through instead of keeping the talking sprite.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn air_strike_caller_returns_to_its_idle_pose() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut runtime = runtime_from(&OpenLandscape(NativeDirectory::open(&root).unwrap()));
    // Skip turns until the scheme's Air Strike delay has ended.
    let slot = (0..40)
        .find_map(|_| {
            let owner = settle_turn(&mut runtime);
            if runtime
                .action(HotseatAction::SelectWeapon(GameWeaponId::new(21).unwrap()))
                .is_ok()
            {
                return Some(crate::hotseat_match::controls::physical_slot(owner));
            }
            runtime.action(HotseatAction::Skip).unwrap();
            runtime.advance_test_ticks(1).unwrap();
            None
        })
        .expect("the Air Strike delay never ended");
    runtime.advance_test_ticks(5).unwrap();
    let target = (0..runtime.core().movement().actors().len())
        .filter(|&other| other != slot)
        .find_map(|other| runtime.core().movement().actors()[other])
        .unwrap()
        .words()
        .body
        .contact
        .landing
        .position;
    let request = runtime.clicked_target_request(target).unwrap();
    runtime.action_clicked_target_request(request).unwrap();
    runtime
        .action(HotseatAction::SetStrikeDirection(1))
        .unwrap();
    runtime.advance_test_ticks(1).unwrap();
    runtime.action(HotseatAction::BeginCharge).unwrap();
    runtime.advance_test_ticks(1).unwrap();
    runtime.action(HotseatAction::ReleaseFire).unwrap();
    let mut log = Vec::new();
    let mut followed = false;
    for tick in 0..1500 {
        runtime.advance_test_ticks(1).unwrap();
        let Some(worm) = runtime.core().movement().actors()[slot] else {
            break;
        };
        let words = worm.words();
        let resource = words.provider.current.resource_8;
        let line = format!(
            "mode={:#x} resource={resource:#x}",
            words.body.contact.landing.entry.word_8c
        );
        if log.last().is_none_or(|(_, last)| *last != line) {
            log.push((tick, line));
        }
        followed |= resource == 0x132;
        if followed && !(0x12c..=0x134).contains(&resource) {
            return;
        }
    }
    panic!(
        "the caller never left its air strike pose through wairbak:\n{}",
        log.iter()
            .map(|(tick, line)| format!("{tick}: {line}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The aimed weapon sprite's frame (provider phase) follows the crosshair's
/// aim word whether the aim changed during the draw animation or the weapon
/// was switched while aiming.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn the_aimed_weapon_follows_the_crosshair() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut runtime = runtime(&root);
    let owner = settle_turn(&mut runtime);
    let slot = crate::hotseat_match::controls::physical_slot(owner);
    let drawn = |runtime: &NormalHotseatRuntime| {
        let actor = runtime.core().movement().actors()[slot].unwrap();
        let provider = actor.words().provider.current;
        (
            provider.resource_8,
            provider.phase_c as i32,
            runtime.core().controls.shooting[slot].aim,
        )
    };
    runtime
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(1).unwrap()))
        .unwrap();
    runtime.advance_test_ticks(5).unwrap();
    // Aim up from idle: the first press draws the bazooka, and the rest
    // land while its draw animation is still playing.
    for _ in 0..4 {
        runtime.action(HotseatAction::AimUp).unwrap();
        runtime.advance_test_ticks(1).unwrap();
    }
    runtime.advance_test_ticks(60).unwrap();
    let (resource, phase, aim) = drawn(&runtime);
    assert_eq!(resource, 0x15c, "the bazooka aim pose is current");
    assert_ne!(aim, 0x8000, "the crosshair left the horizontal");
    assert_eq!(phase, aim, "aim pose after the draw animation");
    // Switching weapon while aiming keeps the same crosshair.
    runtime
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(5).unwrap()))
        .unwrap();
    runtime.advance_test_ticks(60).unwrap();
    let (resource, phase, aim) = drawn(&runtime);
    assert_eq!(resource, 0x8d, "the grenade aim pose is current");
    assert_eq!(phase, aim, "aim pose after a weapon switch");
}

/// Opening the last action's replay after several full turns prepares within
/// a bounded time, independent of how long the match has run.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn action_replay_preparation_after_long_turns() {
    use crate::action_replay::{ActionReplayRuntime, ReplayCommand};
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let turns: usize = std::env::var("W2_REPLAY_TURNS")
        .ok()
        .and_then(|value| value.parse().ok())
        // 16 full turns once overflowed the 512 MiB replay recording.
        .unwrap_or(16);
    let mut replay = ActionReplayRuntime::new(runtime(&root));
    let started = std::time::Instant::now();
    // Let each turn run out its own timer, as a slow player would.
    for _ in 0..turns {
        let owner = loop {
            replay.advance_test_ticks(1).unwrap();
            let core = replay.live_core();
            if core.turn.phase == TurnPhase::Active {
                break core.turn.active.unwrap();
            }
        };
        while replay.live_core().turn.active == Some(owner)
            && replay.live_core().turn.phase == TurnPhase::Active
        {
            replay.advance_test_ticks(50).unwrap();
        }
    }
    loop {
        replay.advance_test_ticks(1).unwrap();
        if replay.live_core().turn.phase == TurnPhase::Active {
            break;
        }
    }
    let ticks = replay.live_core().movement().next_tick().0;
    eprintln!(
        "{turns} turns, {ticks} ticks simulated in {:?}",
        started.elapsed()
    );
    replay
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(1).unwrap()))
        .unwrap();
    replay.advance_test_ticks(5).unwrap();
    replay.action(HotseatAction::BeginCharge).unwrap();
    replay.advance_test_ticks(10).unwrap();
    replay.action(HotseatAction::ReleaseFire).unwrap();
    for _ in 0..3000 {
        replay.advance_test_ticks(1).unwrap();
        if replay.action_replay_status().unwrap().available {
            break;
        }
    }
    assert!(
        replay.action_replay_status().unwrap().available,
        "no clip: {:?} phase={:?}",
        replay.action_replay_status().unwrap(),
        replay.live_core().turn.phase
    );
    let ctx = w2_ui::Context::default();
    let opened = std::time::Instant::now();
    replay.action_replay_command(ReplayCommand::View).unwrap();
    while replay.action_replay_status().unwrap().preparing {
        assert!(
            opened.elapsed().as_secs() < 300,
            "preparation never finished"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        replay.logic(&ctx);
    }
    let status = replay.action_replay_status().unwrap();
    eprintln!(
        "replay prepared in {:?} (viewing={} message={:?})",
        opened.elapsed(),
        status.viewing,
        status.message
    );
    assert!(status.viewing, "{}", status.message);
    assert!(
        opened.elapsed() < std::time::Duration::from_secs(5),
        "replay preparation took {:?}",
        opened.elapsed()
    );
}

/// A viewed action replay plays the clip's own cues while the live match is
/// frozen, then hands audio back to the live match.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn action_replay_plays_its_own_sound() {
    use crate::action_replay::{ActionReplayRuntime, ReplayCommand};
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut live = runtime(&root);
    live.network_bind_source(std::sync::Arc::new(NativeDirectory::open(&root).unwrap()))
        .unwrap();
    let mut replay = ActionReplayRuntime::new(live);
    let sounds = |replay: &mut ActionReplayRuntime| {
        let mut sounds = 0;
        replay.drain_audio(&mut |commit| sounds += commit.caption_events().count());
        sounds
    };
    while replay.live_core().turn.phase != TurnPhase::Active {
        replay.advance_test_ticks(1).unwrap();
    }
    replay
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(1).unwrap()))
        .unwrap();
    replay.advance_test_ticks(5).unwrap();
    replay.action(HotseatAction::BeginCharge).unwrap();
    replay.advance_test_ticks(10).unwrap();
    replay.action(HotseatAction::ReleaseFire).unwrap();
    for _ in 0..3000 {
        replay.advance_test_ticks(1).unwrap();
        if replay.action_replay_status().unwrap().available {
            break;
        }
    }
    assert!(replay.action_replay_status().unwrap().available);
    assert_ne!(sounds(&mut replay), 0, "the live shot was heard");
    let ctx = w2_ui::Context::default();
    let opened = std::time::Instant::now();
    replay.action_replay_command(ReplayCommand::View).unwrap();
    let mut heard = 0;
    while replay.action_replay_status().unwrap().viewing {
        assert!(
            opened.elapsed().as_secs() < 120,
            "the replay never finished"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        replay.logic(&ctx);
        if replay.action_replay_status().unwrap().viewing {
            assert_eq!(replay.audio_paused(), Some(false), "replay cues are held");
        }
        heard += sounds(&mut replay);
    }
    assert_ne!(
        heard,
        0,
        "{}",
        replay.action_replay_status().unwrap().message
    );
    assert_eq!(replay.audio_paused(), Some(false));
}

/// The worm that just played gets its name/health label back during the
/// next team's turn, however its own turn ended.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn the_previous_worm_keeps_its_label_on_the_next_turn() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    for ending in ["skip", "fire", "timeout"] {
        let mut runtime = runtime(&root);
        let owner = settle_turn(&mut runtime);
        let slot = crate::hotseat_match::controls::physical_slot(owner);
        runtime
            .action(HotseatAction::SelectWeapon(GameWeaponId::new(1).unwrap()))
            .unwrap();
        runtime.advance_test_ticks(2).unwrap();
        runtime.action(HotseatAction::AimUp).unwrap();
        runtime.advance_test_ticks(2).unwrap();
        let draw = |runtime: &NormalHotseatRuntime| runtime.core().controls.actor_draw[slot];
        assert_eq!(draw(&runtime).target_label_308, 0, "input hides the label");
        match ending {
            "skip" => runtime.action(HotseatAction::Skip).unwrap(),
            "fire" => {
                runtime.action(HotseatAction::BeginCharge).unwrap();
                runtime.advance_test_ticks(10).unwrap();
                runtime.action(HotseatAction::ReleaseFire).unwrap();
            }
            _ => {}
        }
        let mut next = None;
        for _ in 0..6000 {
            runtime.advance_test_ticks(1).unwrap();
            let turn = &runtime.core().turn;
            if turn.phase == TurnPhase::Active && turn.active.is_some_and(|active| active != owner)
            {
                next = turn.active;
                break;
            }
        }
        assert!(
            next.is_some(),
            "{ending}: no next turn: {}",
            state(&runtime)
        );
        runtime.advance_test_ticks(100).unwrap();
        let draw = draw(&runtime);
        assert_eq!(
            (draw.target_label_308, draw.label_304),
            (0x10000, 0x10000),
            "{ending}: previous worm's label after the next turn began"
        );
    }
}

/// While a Teleport materialises at its destination the camera spotlight is
/// that destination, and it ends with the Teleport.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn the_camera_spotlights_a_teleport_destination() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut runtime = runtime(&root);
    let owner = settle_turn(&mut runtime);
    let slot = crate::hotseat_match::controls::physical_slot(owner);
    let start = runtime.core().movement().actors()[slot]
        .unwrap()
        .words()
        .body
        .contact
        .landing
        .position;
    runtime
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(32).unwrap()))
        .unwrap();
    runtime.advance_test_ticks(5).unwrap();
    // Search for an accepted destination well away from the worm.
    let target = (1..30)
        .flat_map(|step| [-1, 1].map(|side| (step, side)))
        .find_map(|(step, side)| {
            let point = w2_sim::ground_step::GroundPosition::new(
                start.x.wrapping_add(side * step * (40 << 16)),
                start.y.wrapping_sub(60 << 16),
            );
            let request = runtime.clicked_target_request(point).ok()?;
            runtime.action_clicked_target_request(request).ok()?;
            Some(point)
        })
        .expect("a Teleport destination");
    runtime.advance_test_ticks(1).unwrap();
    runtime.action(HotseatAction::BeginCharge).unwrap();
    runtime.advance_test_ticks(1).unwrap();
    runtime.action(HotseatAction::ReleaseFire).unwrap();
    let mut seen = false;
    for _ in 0..400 {
        runtime.advance_test_ticks(1).unwrap();
        let core = runtime.core();
        let actor = core.movement().actors()[slot].unwrap();
        let words = actor.words();
        let spotlight = core.camera_spotlight();
        if words.body.contact.landing.entry.word_8c == 0x6f
            && core.controls.mobility[slot].teleport.clock_180 >= 0x8000
        {
            let position = words.body.contact.landing.position;
            assert_eq!(spotlight[0], 1);
            assert_eq!(
                [spotlight[1] as i32, spotlight[2] as i32],
                [position.x, position.y]
            );
            assert!((position.x - start.x).abs() > 20 << 16, "the worm moved");
            seen = true;
        } else if seen {
            assert_eq!(spotlight[0], 0, "the spotlight ends with the Teleport");
            let _ = target;
            return;
        }
    }
    panic!(
        "the Teleport never materialised (seen={seen}): {}",
        state(&runtime)
    );
}

/// A map click with the Teleport out teleports the worm: the original
/// follows a clicked target with Fire (412e74), so no Space is needed (#96).
/// Before the worm holds the Teleport, a click only chooses the target.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn a_map_click_teleports_once_the_teleport_is_out() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut runtime = runtime(&root);
    let owner = settle_turn(&mut runtime);
    let slot = crate::hotseat_match::controls::physical_slot(owner);
    let words = |runtime: &NormalHotseatRuntime| {
        runtime.core().movement().actors()[slot]
            .unwrap()
            .words()
            .body
            .contact
            .landing
    };
    let start = words(&runtime).position;
    runtime
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(32).unwrap()))
        .unwrap();
    runtime.advance_test_ticks(1).unwrap();
    // 422c20 pulls Teleport out immediately on human weapon selection.
    assert_eq!(words(&runtime).entry.word_8c, 0x67, "{}", state(&runtime));
    assert!(runtime.clicked_target_fires());
    // Walking returns the worm to idle (0x65), where clicks wait for 0x67 again.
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
    assert_eq!(words(&runtime).entry.word_8c, 0x65);
    assert!(
        !runtime.clicked_target_fires(),
        "the Teleport is not out yet after walking"
    );
    for _ in 0..200 {
        if words(&runtime).entry.word_8c == 0x67 {
            break;
        }
        runtime.advance_test_ticks(1).unwrap();
    }
    assert_eq!(words(&runtime).entry.word_8c, 0x67, "{}", state(&runtime));
    assert!(runtime.clicked_target_fires());
    let point = (1..30)
        .flat_map(|step| [-1, 1].map(|side| (step, side)))
        .find_map(|(step, side)| {
            let point = w2_sim::ground_step::GroundPosition::new(
                start.x.wrapping_add(side * step * (40 << 16)),
                start.y.wrapping_sub(60 << 16),
            );
            runtime.core().clicked_teleport_target(point).ok().flatten()
        })
        .expect("a Teleport destination");
    runtime.action_clicked_target(point).unwrap();
    for _ in 0..300 {
        runtime.advance_test_ticks(1).unwrap();
        if (words(&runtime).position.x - start.x).abs() > 20 << 16 {
            return;
        }
    }
    panic!("the click never teleported the worm: {}", state(&runtime));
}

/// A crate parachuting in is the camera spotlight until it lands.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn the_camera_spotlights_a_crate_delivery() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    // The frontend defaults drop crates; the preview rules turn them off.
    let mut runtime = runtime_with(
        &NativeDirectory::open(&root).unwrap(),
        w2_formats::option_rules::ImportedOptions::frontend_defaults().unwrap(),
    );
    for _ in 0..60 {
        let owner = settle_turn(&mut runtime);
        runtime.action(HotseatAction::Skip).unwrap();
        for _ in 0..2000 {
            runtime.advance_test_ticks(1).unwrap();
            let core = runtime.core();
            let falling: Vec<_> = core
                .projectiles()
                .iter()
                .flatten()
                .filter(|entry| {
                    matches!(
                        entry.world,
                        Some(crate::hotseat_match::engine::world_objects::WorldObjectState::Crate(state))
                            if state.mode == 0x65
                    ) && !entry.body.removed
                })
                .map(|entry| entry.body.position)
                .collect();
            if let [crate_position] = falling[..] {
                let spotlight = core.camera_spotlight();
                assert_eq!(spotlight[0], 1);
                assert_eq!(
                    [spotlight[1] as i32, spotlight[2] as i32],
                    [crate_position.x, crate_position.y]
                );
                return;
            }
            if core.turn.phase == TurnPhase::Active && core.turn.active != Some(owner) {
                break;
            }
        }
    }
    panic!("no crate was delivered in 60 turns");
}

/// A Petrol Bomb leaves its thrower and bursts into fire where it lands,
/// instead of detonating on the worm that throws it.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn a_petrol_bomb_is_thrown_clear_of_its_thrower() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let source = NativeDirectory::open(&root).unwrap();
    let mut scheme = w2_formats::weapon_scheme::OwnedWeaponScheme::parse(
        &w2_assets::AssetSource::read(&source, "Weapons/Worms.wep")
            .unwrap()
            .bytes,
    )
    .unwrap();
    use w2_formats::weapon_scheme::{WeaponControlField, weapon_controls};
    let word = |field| weapon_controls().find(|c| c.field == field).unwrap().word;
    let row = GameWeaponId::new(37).unwrap().metadata().wep_row().unwrap();
    scheme.set_word(row, word(WeaponControlField::InitialStock), 3);
    scheme.set_word(row, word(WeaponControlField::WeaponDelay), 0);
    let mut runtime = runtime_with_weapons(
        &source,
        SupportedMatchOptions::preview_rules(100).unwrap(),
        scheme.raw_bytes(),
    );
    let owner = settle_turn(&mut runtime);
    let slot = crate::hotseat_match::controls::physical_slot(owner);
    let thrower = runtime.core().movement().actors()[slot]
        .unwrap()
        .words()
        .body
        .contact
        .landing
        .position;
    runtime
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(37).unwrap()))
        .unwrap();
    runtime.advance_test_ticks(5).unwrap();
    runtime.action(HotseatAction::BeginCharge).unwrap();
    runtime.advance_test_ticks(20).unwrap();
    runtime.action(HotseatAction::ReleaseFire).unwrap();
    let mut flight = 0;
    for _ in 0..600 {
        runtime.advance_test_ticks(1).unwrap();
        let core = runtime.core();
        let flying = core.projectiles().iter().flatten().any(|entry| {
            entry.flame.is_none() && entry.fire_spark.is_none() && entry.common_debris.is_none()
        });
        if let Some(flame) = core
            .projectiles()
            .iter()
            .flatten()
            .find_map(|entry| entry.flame)
        {
            assert!(flight >= 3, "the bomb burst after {flight} ticks of flight");
            assert!(
                (flame.position.x - thrower.x).abs() > 16 << 16,
                "the fire started on the thrower"
            );
            return;
        }
        flight += usize::from(flying);
    }
    panic!("the Petrol Bomb never burst: {}", state(&runtime));
}

/// Fire the rope until it catches, then return the attached runtime.
fn attached_rope_runtime(root: &str) -> (NormalHotseatRuntime, (u8, u8), u64) {
    use crate::desktop::{Control, GameInput, InputCommand};
    for aim_ticks in [60, 40, 80, 20, 100, 10] {
        let mut runtime = runtime(root);
        let owner = settle_turn(&mut runtime);
        let slot = crate::hotseat_match::controls::physical_slot(owner);
        let mut ordinal = 0;
        let mut input = |runtime: &mut NormalHotseatRuntime, input: GameInput| {
            ordinal += 1;
            let context = runtime.input_context();
            runtime
                .submit_input(InputCommand {
                    tick: context.tick,
                    epoch: context.epoch,
                    ordinal,
                    input,
                })
                .unwrap();
        };
        runtime
            .action(HotseatAction::SelectWeapon(GameWeaponId::new(29).unwrap()))
            .unwrap();
        runtime.advance_test_ticks(20).unwrap();
        input(&mut runtime, GameInput::Press(Control::AimUp));
        runtime.advance_test_ticks(aim_ticks).unwrap();
        input(&mut runtime, GameInput::Release(Control::AimUp));
        runtime.advance_test_ticks(2).unwrap();
        input(&mut runtime, GameInput::Press(Control::Fire));
        runtime.advance_test_ticks(1).unwrap();
        input(&mut runtime, GameInput::Release(Control::Fire));
        for _ in 0..200 {
            runtime.advance_test_ticks(1).unwrap();
            let entry = runtime.core().movement().actors()[slot]
                .unwrap()
                .words()
                .body
                .contact
                .landing
                .entry;
            if entry.word_104 != 0 {
                return (runtime, owner, ordinal);
            }
        }
    }
    panic!("the rope never caught");
}

/// The turn timer running out while the worm hangs on the rope drops the
/// worm (41bc30: actor416 enters 7d) instead of faulting the match.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn timer_expiry_on_the_rope_starts_the_next_turn() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let (mut runtime, owner, _) = attached_rope_runtime(&root);
    for _ in 0..4000 {
        runtime
            .advance_test_ticks(1)
            .unwrap_or_else(|error| panic!("{error}\n{}", state(&runtime)));
        if runtime.core().turn.phase == TurnPhase::Active
            && runtime.core().turn.active != Some(owner)
        {
            return;
        }
    }
    panic!("the next turn never began: {}", state(&runtime));
}

/// Skip while hanging on the rope takes the same actor416 drop.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn skip_on_the_rope_starts_the_next_turn() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let (mut runtime, owner, _) = attached_rope_runtime(&root);
    runtime.action(HotseatAction::Skip).unwrap();
    for _ in 0..2000 {
        runtime
            .advance_test_ticks(1)
            .unwrap_or_else(|error| panic!("{error}\n{}", state(&runtime)));
        if runtime.core().turn.phase == TurnPhase::Active
            && runtime.core().turn.active != Some(owner)
        {
            return;
        }
    }
    panic!("the next turn never began: {}", state(&runtime));
}

/// After its first attachment the rope's use is spent (419480 clears 168).
/// Jumping off and landing, the original ignores Fire (4234d8) until the
/// rope is selected again; then it fires and catches as usual. Modern
/// controls send that selection in the same tick as the Fire press.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn a_spent_rope_fires_again_once_selected() {
    use crate::desktop::{Control, GameInput, InputCommand};
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let (mut runtime, owner, mut ordinal) = attached_rope_runtime(&root);
    let slot = crate::hotseat_match::controls::physical_slot(owner);
    let mut input = |runtime: &mut NormalHotseatRuntime, input: GameInput| {
        ordinal += 1;
        let context = runtime.input_context();
        runtime
            .submit_input(InputCommand {
                tick: context.tick,
                epoch: context.epoch,
                ordinal,
                input,
            })
            .unwrap();
    };
    let entry = |runtime: &NormalHotseatRuntime| {
        runtime.core().movement().actors()[slot]
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .entry
    };
    input(&mut runtime, GameInput::Press(Control::Jump));
    runtime.advance_test_ticks(1).unwrap();
    input(&mut runtime, GameInput::Release(Control::Jump));
    runtime.advance_test_ticks(200).unwrap();
    assert_eq!(entry(&runtime).word_8c, 0x65, "{}", state(&runtime));
    let rope = GameWeaponId::new(29).unwrap();
    assert_eq!(runtime.spent_rope(), Some(rope));

    input(&mut runtime, GameInput::Press(Control::Fire));
    runtime.advance_test_ticks(1).unwrap();
    input(&mut runtime, GameInput::Release(Control::Fire));
    for _ in 0..50 {
        runtime.advance_test_ticks(1).unwrap();
        assert_eq!(entry(&runtime).word_8c, 0x65, "a spent rope fired");
    }

    runtime.action(HotseatAction::SelectWeapon(rope)).unwrap();
    input(&mut runtime, GameInput::Press(Control::Fire));
    assert_eq!(runtime.spent_rope(), None);
    runtime.advance_test_ticks(1).unwrap();
    input(&mut runtime, GameInput::Release(Control::Fire));
    for _ in 0..200 {
        runtime.advance_test_ticks(1).unwrap();
        if entry(&runtime).word_104 != 0 {
            return;
        }
    }
    panic!("the re-selected rope never caught: {}", state(&runtime));
}

/// Two CPU teams of `worms` worms with only the Shotgun (GAME weapon 9).
fn cpu_shotgun_runtime(root: &str, worms: u8) -> NormalHotseatRuntime {
    let source = OpenLandscape(NativeDirectory::open(root).unwrap());
    let mut weapons = w2_assets::AssetSource::read(&source, "Weapons/Worms.wep")
        .unwrap()
        .bytes;
    let shotgun_row = 8;
    for row in (0..38).filter(|row| *row != shotgun_row) {
        weapons[24 + row * 140..28 + row * 140].copy_from_slice(&0_u32.to_le_bytes());
    }
    let files = super::files();
    let mut teams = files
        .iter()
        .find(|(path, _)| *path == "Teams/Local.st1")
        .unwrap()
        .1
        .clone();
    for team in 0..2 {
        let cpu = team * w2_formats::team::TEAM_RECORD_BYTES + 0x180;
        teams[cpu..cpu + 4].copy_from_slice(&3_i32.to_le_bytes());
    }
    let mut shell = Shell::default();
    shell.enter(Destination::Play).unwrap();
    shell.hotseat().unwrap();
    shell
        .import_teams(
            crate::team_import::TeamImport::from_bytes(&teams).unwrap(),
            [0, 1, -1, -1, -1, -1],
        )
        .unwrap();
    shell
        .import_options(SupportedMatchOptions::preview_rules(100).unwrap())
        .unwrap();
    shell.import_weapons(&weapons).unwrap();
    shell.edit_seed("123").unwrap();
    let setup = crate::network_lobby::NetworkSetup::from_host_with_terrain(
        &shell,
        None,
        SupportedMatchOptions {
            worms_per_team: [worms, worms, 0, 0, 0, 0],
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

/// Shotgun shots of the first CPU turn, and the worms that fired them.
fn first_cpu_shotgun_turn(worms: u8) -> (u32, Vec<usize>) {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let mut runtime = cpu_shotgun_runtime(&root, worms);
    let mut finishing = false;
    let mut shots = 0;
    let mut shooters = Vec::new();
    for _ in 0..6000 {
        runtime.advance_test_ticks(1).unwrap();
        let core = runtime.core();
        if core.turn.active.is_some_and(|(team, _)| team != 1) {
            return (shots, shooters);
        }
        let slot = core
            .turn
            .active
            .map(crate::hotseat_match::controls::physical_slot);
        let firing = slot.is_some_and(|slot| {
            core.controls.firearms[slot].phase == w2_sim::firearms::FirearmPhase::Finishing
        });
        if firing && !finishing {
            shots += 1;
            let slot = slot.unwrap();
            if !shooters.contains(&slot) {
                shooters.push(slot);
            }
        }
        finishing = firing;
    }
    panic!(
        "the first CPU turn never ended after {shots} shots: {}",
        state(&runtime)
    );
}

/// A lone CPU worm has no other worm to plan for, so it fires the Shotgun's
/// second shot, which ends the turn rather than firing until the timer.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn a_lone_cpu_worm_fires_both_shotgun_shots() {
    let (shots, shooters) = first_cpu_shotgun_turn(1);
    assert_eq!((shots, shooters.len()), (2, 1), "shooters {shooters:?}");
}

/// A CPU team with other worms still fires the Shotgun's second shot with
/// the worm that fired the first: it plans that shot without stepping through
/// its team, so no other worm takes over or fires a fresh pair (#106).
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn a_cpu_team_fires_both_shotgun_shots_with_one_worm() {
    for worms in [2, 4] {
        let (shots, shooters) = first_cpu_shotgun_turn(worms);
        assert_eq!(
            (shots, shooters.len()),
            (2, 1),
            "{worms} worms, shooters {shooters:?}"
        );
    }
}

/// Mission 12 (#106): one CPU team of six worms against the player's eight,
/// armed with Shotgun, Handgun, Uzi, Minigun and Teleport. Within each CPU
/// turn at most one worm uses a weapon; another worm never takes a second
/// attack before the human team's turn.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn mission_12_cpu_turns_attack_with_one_worm() {
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let source = std::sync::Arc::new(NativeDirectory::open(&root).unwrap());
    let id = crate::missions::MissionId::new(12).unwrap();
    let bundle = crate::missions::MissionBundle::load(source.as_ref(), id).unwrap();
    let border = u32::from(bundle.landscape().record().modes[1] == 2);
    let request = crate::terrain_generation::mission_generation_request(
        source.as_ref(),
        bundle.landscape(),
        0,
        border,
        &mut || Ok(()),
    )
    .unwrap();
    let generation =
        crate::terrain_generation::prepare_generation(source.as_ref(), request, || Ok(())).unwrap();
    let teams = crate::team_library::TeamLibrary::starter_teams();
    let setup = bundle
        .prepare_setup_from(&Shell::default(), teams.teams()[0].record())
        .unwrap();
    let mut runtime = crate::hotseat_match::NormalHotseatFactory::prepare_runtime_for_mission(
        crate::desktop::hotseat::HotseatLaunch {
            setup: &setup.shell,
            draft: setup.shell.app().draft(),
            data: Some(&source),
            scene: None,
            resources: MatchResourceSelection {
                landscape_path: "MissionTerrain/12.lnd".into(),
                sprite_archive_path: "Data/Gfx/Gfx.dir".into(),
            },
            choices: setup.choices,
            start_order: None,
            new_seed: id.seed(),
        },
        generation.landscape.as_ref().unwrap(),
        &setup,
    )
    .unwrap();
    // The CPU team is team 1 (worm slots 0..8) and the player's team 2.
    // A worm attacks when its action count rises; the count is retired to 0
    // once the action ends, so watch it tick by tick, not at turn end.
    let cpu = 0..8;
    let used = |core: &crate::hotseat_match::MatchCore, slot: usize| {
        core.controls.firearms[slot].actions_used
            + core.controls.melee[slot].actions_used
            + core.controls.terrain_tools[slot].actions_used
    };
    let mut counts = [0; 8];
    let mut users: Vec<usize> = Vec::new();
    let mut cpu_turns = 0;
    let mut attacks = 0;
    let mut previous = None;
    for _ in 0..80_000 {
        runtime.advance_test_ticks(1).unwrap();
        let core = runtime.core();
        for slot in cpu.clone() {
            let now = used(core, slot);
            if now > counts[slot] && previous == Some(1) && !users.contains(&slot) {
                users.push(slot);
            }
            counts[slot] = now;
        }
        let Some((team, _)) = core.turn.active else {
            continue;
        };
        if previous == Some(1) && team != 1 {
            assert!(
                users.len() <= 1,
                "CPU turn {cpu_turns} attacked with {users:?}"
            );
            attacks += users.len();
            users.clear();
            cpu_turns += 1;
            if cpu_turns == 3 {
                assert!(attacks > 0, "the CPU never attacked in {cpu_turns} turns");
                return;
            }
        }
        previous = Some(team);
    }
    panic!("only {cpu_turns} CPU turns ended: {}", state(&runtime));
}

/// The install, with exactly two worm placements `gap` pixels apart.
struct Neighbours(NativeDirectory, i32);
impl w2_assets::AssetSource for Neighbours {
    fn read(&self, path: &str) -> Result<w2_assets::AssetData, w2_assets::AssetError> {
        let mut data = self.0.read(path)?;
        if path == "Data/land.dat" {
            let count = u32::from_le_bytes(data.bytes[20..24].try_into().unwrap()) as usize;
            let placements = [487_i32, 560, 487 + self.1, 560]
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect::<Vec<_>>();
            data.bytes.splice(24..24 + count * 8, placements);
            data.bytes[20..24].copy_from_slice(&2_u32.to_le_bytes());
            let len = data.bytes.len() as u32;
            data.bytes[4..8].copy_from_slice(&len.to_le_bytes());
        }
        Ok(data)
    }
}

/// The match-ending kill opens its automatic replay. If the live match has
/// stopped with an error meanwhile, the replay must close and show it rather
/// than sit on "Preparing replay…" forever.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn a_replay_over_a_stopped_match_closes_with_its_error() {
    use crate::action_replay::ActionReplayRuntime;
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let source = Neighbours(NativeDirectory::open(&root).unwrap(), -20);
    let mut live = runtime_with(&source, SupportedMatchOptions::preview_rules(1).unwrap());
    live.action_history
        .configure(crate::action_replay::ReplaySettings {
            enabled: true,
            kills: 1,
            damage: 50,
        });
    let mut replay = ActionReplayRuntime::new(live);
    settle_turn_replay(&mut replay);
    replay
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(13).unwrap()))
        .unwrap();
    replay.advance_test_ticks(5).unwrap();
    replay.action(HotseatAction::BeginCharge).unwrap();
    replay.advance_test_ticks(1).unwrap();
    replay.action(HotseatAction::ReleaseFire).unwrap();
    for _ in 0..2000 {
        replay.advance_test_ticks(1).unwrap();
        if replay.action_replay_status().unwrap().viewing {
            break;
        }
    }
    let status = replay.action_replay_status().unwrap();
    assert!(
        status.viewing && status.preparing,
        "the final kill replay opened"
    );
    replay.inject_live_fault("synthetic live failure");
    let ctx = w2_ui::Context::default();
    let started = std::time::Instant::now();
    while replay.action_replay_status().unwrap().viewing {
        assert!(
            started.elapsed().as_secs() < 10,
            "the replay never closed: {:?}",
            replay.action_replay_status().unwrap()
        );
        replay.logic(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let status = replay.action_replay_status().unwrap();
    assert!(!status.preparing);
    assert!(
        status.message.contains("synthetic live failure"),
        "{}",
        status.message
    );
}

fn settle_turn_replay(replay: &mut crate::action_replay::ActionReplayRuntime) {
    for _ in 0..2000 {
        replay.advance_test_ticks(1).unwrap();
        if replay.live_core().turn.phase == TurnPhase::Active {
            return;
        }
    }
    panic!("no turn began");
}

/// The match-ending kill: the automatic replay of that shot prepares, plays,
/// hands back, and the match then reaches its result.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn the_final_kill_replay_prepares_and_returns() {
    use crate::action_replay::ActionReplayRuntime;
    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let source = Neighbours(NativeDirectory::open(&root).unwrap(), -20);
    let mut live = runtime_with(&source, SupportedMatchOptions::preview_rules(1).unwrap());
    live.action_history
        .configure(crate::action_replay::ReplaySettings {
            enabled: true,
            kills: 1,
            damage: 50,
        });
    let mut replay = ActionReplayRuntime::new(live);
    settle_turn_replay(&mut replay);
    replay
        .action(HotseatAction::SelectWeapon(GameWeaponId::new(13).unwrap()))
        .unwrap();
    replay.advance_test_ticks(5).unwrap();
    replay.action(HotseatAction::BeginCharge).unwrap();
    replay.advance_test_ticks(1).unwrap();
    replay.action(HotseatAction::ReleaseFire).unwrap();
    let ctx = w2_ui::Context::default();
    let started = std::time::Instant::now();
    let mut replays = 0;
    while replay.result().is_none() {
        assert!(
            started.elapsed().as_secs() < 60,
            "the match never finished: {:?}",
            replay.action_replay_status().unwrap()
        );
        if replay.action_replay_status().unwrap().viewing {
            replay.logic(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(2));
            if !replay.action_replay_status().unwrap().viewing {
                replays += 1;
            }
        } else {
            replay.advance_test_ticks(1).unwrap();
        }
    }
    let status = replay.action_replay_status().unwrap();
    assert!(replays >= 1, "no automatic replay of the final kill");
    assert!(
        !status.viewing && replay.live_fault().is_none(),
        "{}",
        status.message
    );
}

/// Selecting Napalm Strike and clicking the landscape launches the strike
/// immediately once the radio is out (and on Fire if clicked while still idle)
/// without requiring a separate Left/Right direction press first, while an
/// explicit Left choice still flies from the right.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn napalm_strike_launches_without_requiring_a_direction_press() {
    use w2_formats::weapon_scheme::{OwnedWeaponScheme, WeaponControlField, weapon_controls};

    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let source = OpenLandscape(NativeDirectory::open(&root).unwrap());
    let mut scheme = OwnedWeaponScheme::parse(
        &w2_assets::AssetSource::read(&source, "Weapons/Worms.wep")
            .unwrap()
            .bytes,
    )
    .unwrap();
    let napalm = GameWeaponId::new(23).unwrap();
    let row = napalm.metadata().wep_row().unwrap();
    for (field, value) in [
        (WeaponControlField::InitialStock, 3),
        (WeaponControlField::WeaponDelay, 0),
    ] {
        let word = weapon_controls().find(|c| c.field == field).unwrap().word;
        scheme.set_word(row, word, value);
    }

    let setup = |walk_to_idle: bool| {
        let mut runtime = runtime_with_weapons(
            &source,
            SupportedMatchOptions::preview_rules(100).unwrap(),
            scheme.raw_bytes(),
        );
        let owner = settle_turn(&mut runtime);
        let slot = crate::hotseat_match::controls::physical_slot(owner);
        runtime.action(HotseatAction::SelectWeapon(napalm)).unwrap();
        runtime.advance_test_ticks(1).unwrap();
        assert!(runtime.clicked_target_fires(), "{}", state(&runtime));
        if walk_to_idle {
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
        }
        let target = (0..runtime.core().movement().actors().len())
            .filter(|&other| other != slot)
            .find_map(|other| runtime.core().movement().actors()[other])
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .position;
        (runtime, target)
    };

    let verify_strike = |runtime: &mut NormalHotseatRuntime, expected_dir: i32| {
        let mut saw_carrier = false;
        let mut saw_flame = false;
        for _ in 0..800 {
            runtime.advance_test_ticks(1).unwrap();
            for entry in runtime.core().projectiles().iter().flatten() {
                if let Some(carrier) = entry.strike_carrier {
                    assert_eq!(carrier.parent[4] as i32, expected_dir << 16);
                    saw_carrier = true;
                }
                if entry.flame.is_some() {
                    saw_flame = true;
                }
            }
            if saw_carrier && saw_flame {
                return;
            }
        }
        panic!(
            "Napalm Strike never completed (carrier={saw_carrier}, flame={saw_flame}): {}",
            state(runtime)
        );
    };

    // 1. Immediately after selecting: a single click launches left-to-right and bursts into fire.
    let (mut runtime, target) = setup(false);
    runtime.action_clicked_target(target).unwrap();
    verify_strike(&mut runtime, 1);

    // 2. Clicked while in idle (0x65) after walking: places target, then Fire launches.
    let (mut runtime, target) = setup(true);
    assert!(!runtime.clicked_target_fires());
    runtime.action_clicked_target(target).unwrap();
    runtime.advance_test_ticks(1).unwrap();
    runtime.action(HotseatAction::BeginCharge).unwrap();
    runtime.advance_test_ticks(1).unwrap();
    runtime.action(HotseatAction::ReleaseFire).unwrap();
    verify_strike(&mut runtime, 1);

    // 3. Explicit Left direction before clicking launches right-to-left.
    let (mut runtime, target) = setup(false);
    runtime
        .action(HotseatAction::SetStrikeDirection(-1))
        .unwrap();
    runtime.action_clicked_target(target).unwrap();
    verify_strike(&mut runtime, -1);
}

/// Girder validates blocked/out-of-range clicks before closing the cursor,
/// places on valid free points immediately upon selection, and releases
/// Left/Right walk controls once the turn enters Retreat.
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn girder_validates_clicks_and_releases_direction_keys_in_retreat() {
    use crate::desktop::hotseat::HotseatRuntime;
    use w2_formats::weapon_scheme::{OwnedWeaponScheme, WeaponControlField, weapon_controls};

    let root = std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT");
    let source = OpenLandscape(NativeDirectory::open(&root).unwrap());
    let mut scheme = OwnedWeaponScheme::parse(
        &w2_assets::AssetSource::read(&source, "Weapons/Worms.wep")
            .unwrap()
            .bytes,
    )
    .unwrap();
    let girder = GameWeaponId::new(27).unwrap();
    let row = girder.metadata().wep_row().unwrap();
    for (field, value) in [
        (WeaponControlField::InitialStock, 1),
        (WeaponControlField::WeaponDelay, 0),
    ] {
        let word = weapon_controls().find(|c| c.field == field).unwrap().word;
        scheme.set_word(row, word, value);
    }

    let mut runtime = runtime_with_weapons(
        &source,
        SupportedMatchOptions::preview_rules(100).unwrap(),
        scheme.raw_bytes(),
    );
    let owner = settle_turn(&mut runtime);
    let slot = crate::hotseat_match::controls::physical_slot(owner);
    let worm_pos = runtime.core().movement().actors()[slot]
        .unwrap()
        .words()
        .body
        .contact
        .landing
        .position;

    runtime.action(HotseatAction::SelectWeapon(girder)).unwrap();
    runtime.advance_test_ticks(1).unwrap();
    assert!(runtime.clicked_target_fires());
    assert!(HotseatRuntime::classic_direction_available(&runtime));

    // Clicking directly on top of the active worm must be rejected as blocked.
    assert_eq!(
        runtime.core().clicked_girder_target(worm_pos).unwrap(),
        None
    );

    // Find a valid nearby free spot and place the Girder on a single click.
    let valid = (1..30)
        .flat_map(|step| [-1, 1].map(|side| (step, side)))
        .find_map(|(step, side)| {
            let candidate = w2_sim::ground_step::GroundPosition::new(
                worm_pos.x.wrapping_add(side * step * (24 << 16)),
                worm_pos.y.wrapping_sub(64 << 16),
            );
            runtime
                .core()
                .clicked_girder_target(candidate)
                .ok()
                .flatten()
        })
        .expect("a valid nearby Girder placement");

    runtime.action_clicked_target(valid).unwrap();
    for _ in 0..200 {
        runtime.advance_test_ticks(1).unwrap();
        if runtime.core().turn.phase == w2_sim::hotseat_match::TurnPhase::Retreat {
            break;
        }
    }
    assert_eq!(
        runtime.core().turn.phase,
        w2_sim::hotseat_match::TurnPhase::Retreat,
        "{}",
        state(&runtime)
    );
    // Retreat must not hijack Left/Right for Girder rotation.
    assert!(!HotseatRuntime::classic_direction_available(&runtime));
}
