//! The saved team library still loads when Teams opens before Setup's load
//! was polled (the root journey's restart on slower Windows file I/O).
use super::menu_access::MenuTeamLibrary;
use super::*;
use std::time::Instant;

#[test]
fn opening_teams_before_setups_load_lands_still_restores_saved_teams() {
    let user = crate::test_support::TestDirectory::new("w2-team-load-retry");
    let preferences = crate::preview_preferences::PreviewPreferencesStore::new(&user).unwrap();
    let mut desktop = DesktopShell::with_preferences(None, Ok(Some(preferences)));
    let mut editor = TeamEditor::new(TeamLibrary::starter_teams());
    editor.create().unwrap();
    let saved = editor.library().clone();
    desktop
        .team_store()
        .unwrap()
        .content()
        .save(&saved.encode())
        .unwrap();

    // Setup starts the load; the player opens Teams before it is polled.
    desktop.shell.enter(Destination::Play).unwrap();
    desktop.shell.hotseat().unwrap();
    desktop.team_panel.initialized = true;
    desktop.load_team_library();
    assert!(matches!(
        desktop.team_panel.pending,
        Some(ContentOperation::Load)
    ));
    desktop.shell.open_editor(EditorKind::Teams).unwrap();

    let ctx = ui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        desktop.poll_worker(&ctx);
        match desktop.menu_team_library_status() {
            MenuTeamLibrary::Ready => break,
            MenuTeamLibrary::Loading => {}
            MenuTeamLibrary::Failed(error) => panic!("{error}"),
        }
        assert!(Instant::now() < deadline, "{}", desktop.team_panel.message);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        desktop.menu_team_library().teams().len(),
        saved.teams().len()
    );
}
