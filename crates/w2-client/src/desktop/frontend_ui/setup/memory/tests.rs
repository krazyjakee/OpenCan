use super::*;
use crate::desktop::frontend_ui::setup::modern::TURN_WORD;
use crate::team_library::TeamLibrary;
use crate::test_support::TestDirectory;
use std::time::{Duration, Instant};
use w2_formats::weapon_scheme::{OwnedWeaponScheme, WeaponRowId, WeaponWordId};

fn record() -> PlaySetup {
    PlaySetup {
        teams: vec![4, 1],
        worms: [3, 3, 0, 0, 0, 0],
        wins: 5,
        options: Some(SavedScheme {
            file: None,
            bytes: vec![1, 2, 0xff],
        }),
        weapons: Some(SavedScheme {
            file: Some("Weapons/Worms.wep".to_owned()),
            bytes: vec![0; 40],
        }),
        terrain: Some(SavedTerrain {
            settings: TerrainSettings {
                shape_seed: 0x1234,
                kind: TerrainKind::Cavern,
                decoration_seed: 77,
                object_amount: 50,
                roughness: [10, 90],
                border_scalar: 1,
                use_drawing: false,
                theme: "Data/Level/Forest".to_owned(),
                water: "Data/Water/Blue".to_owned(),
            },
            preference: Some(2),
        }),
    }
}

#[test]
fn record_round_trips_and_refuses_bad_records() {
    let setup = record();
    assert_eq!(decode(&encode(&setup).unwrap()).unwrap(), setup);
    let empty = PlaySetup {
        teams: Vec::new(),
        options: None,
        weapons: None,
        terrain: None,
        ..record()
    };
    assert_eq!(decode(&encode(&empty).unwrap()).unwrap(), empty);
    let good = String::from_utf8(encode(&setup).unwrap()).unwrap();
    for bad in [
        good.replace("version=1", "version=2"),
        good.replace("wins=5", "wins=10"),
        good.replace("wins=5", "wins=05"),
        good.replace("worms=3,3,0,0,0,0", "worms=3,3,0,0,0"),
        good.replace("worms=3,3,0,0,0,0", "worms=9,3,0,0,0,0"),
        good.replace("teams=4,1", "teams=0"),
        good.replace("options=0102ff", "options=0102FF"),
        good.replace("options=0102ff", "options=0102f"),
        good.replace(",cavern,", ",sideways,"),
        format!("{good}extra=1\n"),
    ] {
        assert!(decode(bad.as_bytes()).is_err(), "{bad}");
    }
    // A drawn landscape has no generator to replay.
    let mut drawn = record();
    drawn.terrain.as_mut().unwrap().settings.use_drawing = true;
    assert!(encode(&drawn).is_err());
}

/// One launch: user settings in `user`, game data in `data`, as
/// `DesktopShell::new` configures them.
fn launch(user: &Path, data: &Path) -> DesktopShell {
    let store = crate::preview_preferences::PreviewPreferencesStore::new(user).unwrap();
    let mut desktop = DesktopShell::with_preferences(None, Ok(Some(store)));
    desktop.source = Some(Arc::new(NativeDirectory::open(data).unwrap()));
    desktop.selected_root = Some(data.to_path_buf());
    desktop.configure_play_setup(Ok(Some(user.to_path_buf())));
    desktop
}

/// Open the Play screen's Setup and run its upkeep until the worker rests.
fn open_setup(desktop: &mut DesktopShell, ctx: &ui::Context) {
    if desktop.shell.view() != View::Setup {
        desktop.shell.enter(Destination::Play).unwrap();
        desktop.shell.hotseat().unwrap();
    }
    settle(desktop, ctx);
}

fn settle(desktop: &mut DesktopShell, ctx: &ui::Context) {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut idle = 0;
    while idle < 3 {
        desktop.poll_worker(ctx);
        desktop.maintain_modern_setup();
        idle = if desktop.worker.busy() { 0 } else { idle + 1 };
        assert!(Instant::now() < deadline, "{}", desktop.data_message);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(desktop.setup_teams_settled());
}

/// Four library teams: the two starters and the fixture's two.
fn library(data: &Path) -> TeamLibrary {
    let mut library = TeamLibrary::starter_teams();
    library
        .import(&std::fs::read(data.join("Teams/Local.st1")).unwrap())
        .unwrap();
    library
}

fn roster(desktop: &DesktopShell) -> Vec<(usize, u8)> {
    desktop
        .modern_setup_roster()
        .into_iter()
        .map(|(team, worms)| (team.index, worms))
        .collect()
}

fn cycle(desktop: &mut DesktopShell, ctx: &ui::Context, kind: SchemeKind) {
    desktop.modern_cycle_scheme(kind, 1).unwrap();
    settle(desktop, ctx);
}

#[test]
fn play_setup_survives_a_restart() {
    let data = TestDirectory::with_files(
        "w2-play-memory-data",
        &crate::hotseat_match::synthetic_hotseat_files(),
    );
    let user = TestDirectory::new("w2-play-memory-user");
    let library = library(&data);
    std::fs::write(user.join(crate::team_library::FILE_NAME), library.encode()).unwrap();
    let ctx = ui::Context::default();

    let mut first = launch(&user, &data);
    open_setup(&mut first, &ctx);
    assert_eq!(
        roster(&first),
        [(0, 4), (1, 4)],
        "Setup's own default teams"
    );
    // The Play screen's own calls: teams, worms, wins, schemes, a rule edit.
    for index in [0, 1, 3, 0] {
        first.modern_toggle_team(index).unwrap();
    }
    first.modern_set_worms(3);
    first.modern_set_victories(5);
    cycle(&mut first, &ctx, SchemeKind::Options);
    cycle(&mut first, &ctx, SchemeKind::Weapons);
    assert_eq!(first.modern_scheme_label(SchemeKind::Options), "Local");
    first.modern_set_option_word(TURN_WORD, 45).unwrap();
    settle(&mut first, &ctx);
    let expected = (
        roster(&first),
        first.modern_victories(),
        first.shell.imported_options().unwrap().raw_bytes().to_vec(),
        first.shell.imported_weapons().unwrap().raw_bytes().to_vec(),
    );
    assert_eq!(expected.0, [(3, 3), (0, 3)]);
    assert!(user.join("play-setup-v1.conf").is_file());
    assert!(!data.join("play-setup-v1.conf").exists());
    drop(first);

    let mut second = launch(&user, &data);
    open_setup(&mut second, &ctx);
    assert_eq!(roster(&second), expected.0);
    assert_eq!(second.modern_victories(), expected.1);
    assert_eq!(second.modern_option_word(TURN_WORD), Some(45));
    assert_eq!(
        second.shell.imported_options().unwrap().raw_bytes(),
        expected.2
    );
    assert_eq!(
        second.shell.imported_weapons().unwrap().raw_bytes(),
        expected.3
    );
    // The edited rules return as Custom; the game file under its own name.
    assert_eq!(second.modern_scheme_label(SchemeKind::Options), "Custom");
    assert_eq!(second.modern_scheme_label(SchemeKind::Weapons), "Worms");

    // A deleted team is skipped; the rest of the roster returns.
    let mut fewer = library.clone();
    let ids: Vec<u64> = fewer.teams().iter().map(|team| team.id()).collect();
    let mut editor = crate::team_library::TeamEditor::new(fewer);
    editor.delete(ids[3]).unwrap();
    fewer = editor.library().clone();
    std::fs::write(user.join(crate::team_library::FILE_NAME), fewer.encode()).unwrap();
    let mut third = launch(&user, &data);
    open_setup(&mut third, &ctx);
    assert_eq!(roster(&third), [(0, 3)]);
}

#[test]
fn workshop_apply_selects_and_remembers_the_scheme() {
    let data = TestDirectory::with_files(
        "w2-play-memory-data",
        &crate::hotseat_match::synthetic_hotseat_files(),
    );
    let user = TestDirectory::new("w2-play-memory-user");
    let ctx = ui::Context::default();
    let mut edited =
        OwnedWeaponScheme::parse(&std::fs::read(data.join("Weapons/Worms.wep")).unwrap()).unwrap();
    edited.set_word(
        WeaponRowId::iter().next().unwrap(),
        WeaponWordId::new(0).unwrap(),
        7,
    );

    // The Workshop's weapons editor, from Home, Applied before Play opens.
    let mut first = launch(&user, &data);
    first.shell.enter(Destination::Library).unwrap();
    first.open_frontend_editor(EditorKind::Weapons);
    assert_eq!(
        first.shell.view(),
        View::LibraryFeature(EditorKind::Weapons)
    );
    first.weapon_editor = Some(Box::new(
        WeaponEditor::from_bytes(edited.raw_bytes()).unwrap(),
    ));
    first.modern_scheme_apply(SchemeKind::Weapons);
    assert_eq!(first.shell.view(), View::Library);
    first.back();
    // This run's next battle uses it…
    open_setup(&mut first, &ctx);
    assert_eq!(
        first.shell.imported_weapons().unwrap().raw_bytes(),
        edited.raw_bytes()
    );
    assert_eq!(first.modern_scheme_label(SchemeKind::Weapons), "Custom");
    drop(first);

    // …and so does the next launch's.
    let mut second = launch(&user, &data);
    open_setup(&mut second, &ctx);
    assert_eq!(
        second.shell.imported_weapons().unwrap().raw_bytes(),
        edited.raw_bytes()
    );
    assert_eq!(second.modern_scheme_label(SchemeKind::Weapons), "Custom");
}

#[test]
fn setup_is_never_remembered_inside_game_data() {
    let data = TestDirectory::with_files(
        "w2-play-memory-data",
        &crate::hotseat_match::synthetic_hotseat_files(),
    );
    let user = TestDirectory::new("w2-play-memory-user");
    let mut desktop = launch(&user, &data);
    desktop.menu_panel.setup.memory = PlayMemory::default();
    desktop.configure_play_setup(Ok(Some(data.join("Settings"))));
    assert!(desktop.menu_panel.setup.memory.store.is_none());
    assert!(!desktop.menu_panel.setup.message.is_empty());
}

/// Real game data: the landscape regenerates exactly at the next launch.
/// `W2_MENU_ART_ROOT=/path/to/game cargo test --profile ci -p w2-client
/// landscape_survives -- --ignored`
#[test]
#[ignore = "needs an original install in W2_MENU_ART_ROOT"]
fn landscape_survives_a_restart() {
    let data = PathBuf::from(std::env::var("W2_MENU_ART_ROOT").expect("W2_MENU_ART_ROOT"));
    let user = TestDirectory::new("w2-play-memory-user");
    let ctx = ui::Context::default();
    let mut first = launch(&user, &data);
    open_setup(&mut first, &ctx);
    first
        .modern_change_setup_terrain(
            crate::desktop::terrain_editor::modern_setup::SetupTerrainChange::Kind(
                TerrainKind::Cavern,
            ),
        )
        .unwrap();
    settle(&mut first, &ctx);
    let (settings, preference) = first.setup_terrain_memory().unwrap().unwrap();
    assert_eq!(settings.kind, TerrainKind::Cavern);
    let landscape = first.applied_terrain().unwrap().landscape().clone();
    drop(first);

    let mut second = launch(&user, &data);
    open_setup(&mut second, &ctx);
    let (restored, restored_preference) = second.setup_terrain_memory().unwrap().unwrap();
    assert_eq!((restored, restored_preference), (settings, preference));
    assert_eq!(second.applied_terrain().unwrap().landscape(), &landscape);
}

#[test]
fn adding_a_team_past_the_worm_limit_keeps_a_uniform_startable_count() {
    use crate::desktop::frontend_ui::setup::modern::SetupStart;
    let data = TestDirectory::with_files(
        "w2-play-memory-data",
        &crate::hotseat_match::synthetic_hotseat_files(),
    );
    let user = TestDirectory::new("w2-play-memory-user");
    std::fs::write(
        user.join(crate::team_library::FILE_NAME),
        library(&data).encode(),
    )
    .unwrap();
    let ctx = ui::Context::default();
    let mut desktop = launch(&user, &data);
    open_setup(&mut desktop, &ctx);
    let worms_blocked = |desktop: &DesktopShell| {
        matches!(desktop.modern_start_state(true),
            SetupStart::Blocked(reason) if reason.contains("at most 18 total"))
    };

    // #49: two teams of eight, then a third. Three teams allow six each.
    desktop.modern_set_worms(8);
    assert_eq!(roster(&desktop), [(0, 8), (1, 8)]);
    desktop.modern_toggle_team(2).unwrap();
    assert_eq!(roster(&desktop), [(0, 6), (1, 6), (2, 6)]);
    assert_eq!(desktop.modern_worms(), (6, 6, false), "uniform, not Mixed");
    assert!(!worms_blocked(&desktop));
    // Removing a team keeps the remaining counts.
    desktop.modern_toggle_team(2).unwrap();
    assert_eq!(roster(&desktop), [(0, 6), (1, 6)]);

    // Counts that still break the limits (a restored record or the
    // per-team editor) are refused before Start, with the reason.
    desktop.modern_toggle_team(2).unwrap();
    desktop.hotseat_options.worms_per_team = [8, 8, 6, 0, 0, 0];
    assert_eq!(desktop.modern_worms(), (8, 6, true));
    assert!(worms_blocked(&desktop));
}
