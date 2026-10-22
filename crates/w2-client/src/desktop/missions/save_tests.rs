//! A won mission's save reaches the Missions screen however Results is left.
use super::*;
use std::time::Instant;

fn saving(directory: &crate::test_support::TestDirectory) -> (DesktopShell, MissionCredit) {
    let mut desktop = DesktopShell::with_preferences(None, Ok(None));
    let store = MissionProgressStore::new(directory.to_path_buf(), Vec::new()).unwrap();
    let credit = MissionCredit::fresh_win(MissionId::new(2).unwrap());
    desktop.missions.store = Some(store);
    desktop.missions.credit = Some(credit.clone());
    desktop.retry_mission_save();
    assert!(matches!(desktop.missions.pending, Some(Pending::Save)));
    (desktop, credit)
}

fn settle(desktop: &mut DesktopShell, mut poll: impl FnMut(&mut DesktopShell)) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while desktop.missions.pending.is_some() {
        poll(desktop);
        assert!(Instant::now() < deadline, "{}", desktop.missions.message);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn assert_saved(desktop: &DesktopShell, credit: &MissionCredit) {
    assert!(
        desktop.missions.credit.is_none(),
        "{}",
        desktop.missions.message
    );
    assert_eq!(&desktop.missions.progress, credit.progress());
    assert!(
        desktop
            .missions
            .progress
            .unlocked(MissionId::new(3).unwrap())
    );
}

/// Leaving Results changes the view and setup before the save is polled.
#[test]
fn leaving_results_keeps_a_finished_save() {
    let directory = crate::test_support::TestDirectory::new("w2-mission-save-leave");
    let (mut desktop, credit) = saving(&directory);
    desktop.shell.enter(Destination::Play).unwrap();
    desktop.text_scale += 0.25;
    let ctx = ui::Context::default();
    settle(&mut desktop, |desktop| desktop.poll_worker(&ctx));
    assert_saved(&desktop, &credit);
}

/// Results never runs the general worker poll; the save lands there anyway.
#[test]
fn the_results_page_receives_the_save() {
    let directory = crate::test_support::TestDirectory::new("w2-mission-save-results");
    let (mut desktop, credit) = saving(&directory);
    let ctx = ui::Context::default();
    settle(&mut desktop, |desktop| desktop.poll_mission_save(&ctx));
    assert_saved(&desktop, &credit);
}
