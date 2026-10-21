//! One root application performs the original frontend,
//! Landgen, BankEditor and game workflows with checked synthetic files. Every
//! step uses actual root widgets, the shared worker and the installed normal
//! factory; no original executable, fabricated worker result or engine is used.
use super::harness::Frame;
use super::*;
use crate::bank_library::tests::{catalogue, pcm};
use crate::terrain_editor::fixture;

struct Workspace {
    root: crate::test_support::TestDirectory,
    names: [String; 2],
}

impl Workspace {
    fn new() -> Self {
        let root = crate::test_support::TestDirectory::new("w2-journey81");
        let mut original: Vec<(String, Vec<u8>)> = crate::hotseat_match::synthetic_hotseat_files()
            .into_iter()
            .map(|(path, bytes)| (path.to_owned(), bytes))
            .collect();
        let (_, pool) = original
            .iter()
            .find(|(name, _)| name == "Teams/Local.st1")
            .unwrap();
        let pool = crate::team_import::TeamImport::from_bytes(pool).unwrap();
        let names = core::array::from_fn(|index| {
            String::from_utf8(
                pool.pool()
                    .record(index)
                    .unwrap()
                    .team_name()
                    .unwrap()
                    .to_vec(),
            )
            .unwrap()
        });
        // Landgen inputs: the checked synthetic landscape, themes and start codes.
        original.retain(|(name, _)| name != "Data/land.dat");
        original.push(("Data/land.dat".to_owned(), fixture::landscape().to_vec()));
        let water = original
            .iter()
            .find(|(name, _)| name == "Water/Water.dir")
            .unwrap()
            .1
            .clone();
        for name in ["Synthetic", "Other"] {
            original.push((format!("Data/Level/{name}/Level.dir"), fixture::theme()));
            original.push((format!("Data/Water/{name}/Water.dir"), water.clone()));
        }
        original.push((
            "Levels/start.dat".to_owned(),
            fixture::start_library(Some(4)),
        ));
        // BankEditor inputs: one synthetic speech cue and its catalogue.
        original.push(("Data/Wav/Speech/Jump1.wav".to_owned(), pcm(1111)));
        original.push((
            "Data/Wav/names.wdb".to_owned(),
            catalogue().raw_bytes().to_vec(),
        ));
        crate::test_support::write_files(&root.join("original"), &original);
        std::fs::create_dir(root.join("sounds")).unwrap();
        std::fs::write(root.join("sounds/Voice.wav"), pcm(3456)).unwrap();
        std::fs::write(root.join("sounds/Broken.wav"), b"bad WAV").unwrap();
        Self { root, names }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn desktop(&self) -> DesktopShell {
        let store = PreviewPreferencesStore::new(self.path("user")).unwrap();
        let mut desktop = DesktopShell::with_preferences(None, Ok(Some(store)));
        desktop
            .install_hotseat_factory(Box::new(crate::hotseat_match::NormalHotseatFactory))
            .unwrap();
        desktop.teams_path = "Teams/Local.st1".to_owned();
        desktop.options_path = "Options/Local.opt".to_owned();
        desktop.weapon_path = "Weapons/Worms.wep".to_owned();
        desktop
    }
}

fn idle(harness: &mut Harness, desktop: &mut DesktopShell) -> Frame {
    finish(harness, desktop, |_| true);
    harness.settle(desktop)
}

fn edit(harness: &mut Harness, desktop: &mut DesktopShell, field: &str, text: &str) {
    harness.named(desktop, field);
    harness.replace(desktop, text);
    harness.key(desktop, ui::Key::Enter);
}

/// Option and weapon scheme editors: a failed load, history, Apply, and the
/// unsaved-edit prompt's Continue and Discard choices with focus restored.
fn schemes(harness: &mut Harness, desktop: &mut DesktopShell) {
    eprintln!("JOURNEY81_STEP=schemes");
    let applied = desktop
        .shell
        .imported_options()
        .unwrap()
        .raw_bytes()
        .to_vec();
    let caller = harness.named(desktop, "Options schemes").focus;
    harness.activate(desktop, "Options schemes");
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::Options));
    harness.named(desktop, "Option scheme filename");
    harness.replace(desktop, "Options/missing.opt");
    harness.activate(desktop, "Load option scheme");
    idle(harness, desktop);
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::Options));
    assert_eq!(
        desktop.shell.imported_options().unwrap().raw_bytes(),
        applied,
        "a failed import keeps the accepted scheme"
    );
    edit(harness, desktop, "Initial worm health", "137");
    harness.activate(desktop, "Undo");
    harness.activate(desktop, "Redo");
    harness.activate(desktop, "Apply option changes");
    assert_eq!(desktop.shell.view(), View::Setup);
    assert_eq!(harness.named(desktop, "Options schemes").focus, caller);
    assert_ne!(
        desktop.shell.imported_options().unwrap().raw_bytes(),
        applied
    );

    let weapons = desktop
        .shell
        .imported_weapons()
        .unwrap()
        .raw_bytes()
        .to_vec();
    harness.activate(desktop, "Weapon schemes");
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::Weapons));
    edit(harness, desktop, "Initial stock", "4");
    harness.key(desktop, ui::Key::Escape);
    assert!(
        desktop.weapon_back.is_some(),
        "unsaved edits ask before leaving"
    );
    harness.activate(desktop, "Continue editing");
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::Weapons));
    harness.key(desktop, ui::Key::Escape);
    harness.activate(desktop, "Discard and return");
    assert_eq!(desktop.shell.view(), View::Setup);
    assert_eq!(
        desktop.shell.imported_weapons().unwrap().raw_bytes(),
        weapons,
        "Discard keeps the applied weapons"
    );
}

/// Team editor: rename and save to the user library, then an interrupted
/// save (non-regular destination) keeps the edit open instead of losing it.
fn teams(harness: &mut Harness, desktop: &mut DesktopShell, files: &Workspace) {
    eprintln!("JOURNEY81_STEP=teams");
    harness.activate(desktop, "Teams");
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::Teams));
    idle(harness, desktop);
    edit(
        harness,
        desktop,
        "Team name (up to 16 bytes)",
        "Journey team",
    );
    harness.activate(desktop, "Save team library");
    idle(harness, desktop);
    let library = files.path("user").join(crate::team_library::FILE_NAME);
    assert!(
        library.is_file(),
        "the user library is saved outside game data"
    );
    let saved = std::fs::read(&library).unwrap();
    std::fs::remove_file(&library).unwrap();
    std::fs::create_dir(&library).unwrap();
    edit(
        harness,
        desktop,
        "Team name (up to 16 bytes)",
        "Kept after fail",
    );
    harness.activate(desktop, "Save team library");
    idle(harness, desktop);
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::Teams));
    assert!(
        harness.settle(desktop).has_text("Kept after fail"),
        "a failed save keeps the pending edit"
    );
    std::fs::remove_dir(&library).unwrap();
    std::fs::write(&library, &saved).unwrap();
    harness.activate(desktop, "Save team library");
    idle(harness, desktop);
    assert!(library.is_file());
    harness.key(desktop, ui::Key::Escape);
    idle(harness, desktop);
    assert_eq!(desktop.shell.view(), View::Setup);
}

/// BankEditor workflow: catalogue, user bank, a rejected WAV, replacement,
/// durable save and the unsaved-change prompt.
fn banks(harness: &mut Harness, desktop: &mut DesktopShell, files: &Workspace) {
    eprintln!("JOURNEY81_STEP=banks");
    harness.activate(desktop, "Sound banks");
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::SoundBanks));
    idle(harness, desktop);
    harness.activate(desktop, "Load speech cue catalogue");
    idle(harness, desktop);
    assert!(desktop.bank_catalogue.is_some(), "{}", desktop.data_message);
    edit(
        harness,
        desktop,
        "User bank name (1–32 ASCII bytes)",
        "Journey bank",
    );
    harness.activate(desktop, "Create user bank from catalogue");
    idle(harness, desktop);
    harness.named(desktop, "User sound folder (outside game data)");
    harness.replace(desktop, files.path("sounds").to_str().unwrap());
    harness.activate(desktop, "Inspect user sound folder");
    idle(harness, desktop);
    harness.named(desktop, "User WAV filename relative to that folder");
    harness.replace(desktop, "Voice.wav");
    harness.activate(desktop, "Preview candidate user WAV");
    idle(harness, desktop);
    harness.activate(desktop, "Stop user bank preview");
    harness.activate(desktop, "Replace phrase with user WAV");
    idle(harness, desktop);
    harness.activate(desktop, "Save sound bank library");
    idle(harness, desktop);
    let library = files.path("user").join(crate::bank_library::FILE_NAME);
    assert!(library.is_file(), "the user bank library is saved");
    let saved = std::fs::read(&library).unwrap();
    harness.named(desktop, "User WAV filename relative to that folder");
    harness.replace(desktop, "Broken.wav");
    harness.activate(desktop, "Replace phrase with user WAV");
    assert!(
        idle(harness, desktop).has_text("retained") || desktop.data_message.contains("retained"),
        "a broken WAV is rejected and the accepted bank retained"
    );
    edit(harness, desktop, "Phrase description", "never saved");
    harness.activate(desktop, "Keep bank metadata edits");
    desktop.back();
    harness.activate(desktop, "Continue bank editing");
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::SoundBanks));
    desktop.back();
    harness.activate(desktop, "Discard bank changes and return");
    assert_eq!(desktop.shell.view(), View::Setup);
    assert_eq!(std::fs::read(&library).unwrap(), saved);
}

/// Landgen workflow: generate a complete terrain from a numeric code, paint,
/// undo/redo, and apply it to Setup.
fn terrain(harness: &mut Harness, desktop: &mut DesktopShell) {
    eprintln!("JOURNEY81_STEP=terrain");
    let before = desktop.shell.app().draft().clone();
    harness.activate(desktop, "Terrain");
    assert_eq!(desktop.shell.view(), View::Editor(EditorKind::Terrain));
    // Load the selected original landscape, edit it, then undo and redo.
    idle(harness, desktop);
    harness.activate(desktop, "Load selected terrain or drawing");
    idle(harness, desktop);
    harness.activate(desktop, "Use brush at cursor");
    harness.activate(desktop, "Invert terrain");
    harness.activate(desktop, "Undo terrain change");
    harness.activate(desktop, "Redo terrain change");
    // Landgen: replace it with a complete terrain generated from a code.
    edit(harness, desktop, "Numeric shape code", "1");
    edit(harness, desktop, "Decoration seed", "90210");
    harness.activate(desktop, "Generate complete terrain from code");
    idle(harness, desktop);
    assert_eq!(
        desktop.shell.app().draft(),
        &before,
        "Setup changes only on Apply"
    );
    harness.activate(desktop, "Apply terrain to setup");
    idle(harness, desktop);
    assert_eq!(desktop.shell.view(), View::Setup);
    assert_ne!(desktop.shell.app().draft().terrain, before.terrain);
    assert_eq!(desktop.shell.app().draft().teams, before.teams);
}

/// Launch → asset selection through Settings, then Setup's real imports.
fn launch_and_setup(harness: &mut Harness, desktop: &mut DesktopShell, files: &Workspace) {
    eprintln!("JOURNEY81_STEP=launch_and_setup");
    // Without game data, Home asks only for the game's executable.
    assert!(idle(harness, desktop).has_text("Set up game data"));
    harness.activate(desktop, "Locate game…");
    assert!(desktop.game_pick_pending);
    let exe = files.path("original").join("FRONTEND.EXE");
    harness.answer_file_dialog(ui::FileDialogResult::Chosen(exe));
    finish(harness, desktop, |d| d.source.is_some());
    assert_eq!(desktop.selected_root, Some(files.path("original")));
    assert_eq!(desktop.shell.view(), View::Home);
    harness.activate(desktop, "Play");
    harness.activate(desktop, "Local hotseat setup");
    harness.named(desktop, "Seed (optional decimal 32-bit value)");
    harness.replace(desktop, "123");
    harness.named(desktop, "Setup notes (kept for this run)");
    harness.replace(desktop, NOTES);
    harness.activate(desktop, "Teams and schemes");
    harness.activate(desktop, "Import team pool");
    finish(harness, desktop, |d| d.shell.imported_teams().is_some());
    for (index, name) in files.names.iter().enumerate() {
        harness.named(desktop, &format!("Team slot {}", index + 1));
        harness.key(desktop, ui::Key::Enter);
        harness.named(desktop, name);
        harness.key(desktop, ui::Key::Enter);
    }
    harness.activate(desktop, "Apply selected teams");
    harness.activate(desktop, "Import option scheme");
    finish(harness, desktop, |d| d.shell.imported_options().is_some());
    harness.activate(desktop, "Import weapon scheme for setup");
    finish(harness, desktop, |d| d.shell.imported_weapons().is_some());
    for team in 1..=2 {
        harness.named(desktop, &format!("Team {team} worms"));
        harness.replace(desktop, "1");
        harness.key(desktop, ui::Key::Enter);
    }
    assert_eq!(desktop.shell.app().draft().teams.len(), 2);
    assert_eq!(desktop.shell.app().draft().seed, Some(123));
}

/// Start a normal match, surrender, rematch with the same seed and return to Setup.
fn match_results_rematch(harness: &mut Harness, desktop: &mut DesktopShell) {
    eprintln!("JOURNEY81_STEP=match_results_rematch");
    let draft = desktop.shell.app().draft().clone();
    harness.activate(desktop, "Start match");
    assert_eq!(desktop.shell.view(), View::Match);
    assert!(desktop.has_active_hotseat());
    // A real local Surrender on the first human turn ends the round.
    let mut surrendered = false;
    for _ in 0..3000 {
        surrendered = desktop
            .with_hotseat_test_runtime(|runtime| {
                runtime
                    .input_context()
                    .is_some_and(|context| !context.paused)
                    && runtime
                        .action(crate::desktop::hotseat::HotseatAction::Surrender)
                        .is_ok()
            })
            .unwrap();
        if surrendered {
            break;
        }
        desktop.advance_hotseat_test_ticks(1).unwrap();
    }
    assert!(surrendered, "{}", desktop.hotseat.message);
    for _ in 0..3000 {
        if desktop.shell.view() == View::Results {
            break;
        }
        desktop.advance_hotseat_test_ticks(1).unwrap();
    }
    assert_eq!(desktop.shell.view(), View::Results);
    harness.activate(desktop, "Statistics and rematch options");
    harness.activate(desktop, "Rematch with same seed");
    assert_eq!(desktop.shell.view(), View::Match);
    assert_eq!(desktop.shell.app().session().unwrap().draft(), &draft);
    harness.activate(desktop, "Pause");
    harness.activate(desktop, "End match and return to setup");
    assert_eq!(desktop.shell.view(), View::Setup);
    assert_eq!(desktop.shell.app().draft(), &draft);
}

#[test]
fn desktop_workflow() {
    let files = Workspace::new();
    let mut desktop = files.desktop();
    let mut harness = Harness::new((800.0, 600.0), 1.0, Route::Keyboard);
    launch_and_setup(&mut harness, &mut desktop, &files);
    schemes(&mut harness, &mut desktop);
    teams(&mut harness, &mut desktop, &files);
    banks(&mut harness, &mut desktop, &files);
    terrain(&mut harness, &mut desktop);
    match_results_rematch(&mut harness, &mut desktop);
    //A new application must recover saved user content from disk, rather than
    //reusing the editor objects that survived the match in this application.
    let team_library = files.path("user").join(crate::team_library::FILE_NAME);
    let bank_library = files.path("user").join(crate::bank_library::FILE_NAME);
    let saved_teams = std::fs::read(&team_library).unwrap();
    let saved_banks = std::fs::read(&bank_library).unwrap();
    drop(harness);
    drop(desktop);
    let mut restarted = files.desktop();
    let mut harness = Harness::new((800.0, 600.0), 1.0, Route::Controller);
    launch_and_setup(&mut harness, &mut restarted, &files);
    harness.activate(&mut restarted, "Teams");
    assert!(idle(&mut harness, &mut restarted).has_text("Kept after fail"));
    harness.key(&mut restarted, ui::Key::Escape);
    idle(&mut harness, &mut restarted);
    harness.activate(&mut restarted, "Sound banks");
    assert!(idle(&mut harness, &mut restarted).has_text("Journey bank"));
    assert_eq!(std::fs::read(team_library).unwrap(), saved_teams);
    assert_eq!(std::fs::read(bank_library).unwrap(), saved_banks);
    // Original data stays read-only: every generated or saved byte lives in
    // the user directory, and no original executable was ever needed.
    for (name, bytes) in crate::hotseat_match::synthetic_hotseat_files() {
        if name != "Data/land.dat" {
            assert_eq!(
                std::fs::read(files.path("original").join(name)).unwrap(),
                bytes,
                "{name}"
            );
        }
    }
}
