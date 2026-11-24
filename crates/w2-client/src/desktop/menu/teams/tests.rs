use super::*;

#[test]
fn meta_names_controller_skill_and_voice() {
    assert_eq!(team_meta(0, "French"), "Human · French");
    assert_eq!(team_meta(50, "Stifflip"), "Computer · skill 50 · Stifflip");
    assert_eq!(team_meta(0, ""), "Human");
}

#[test]
fn skill_stays_in_range() {
    assert_eq!(editor::step_skill(50, 1), 51);
    assert_eq!(editor::step_skill(1, -1), 1);
    assert_eq!(editor::step_skill(100, 1), 100);
    // Imported words outside 1–100 come back into range on a step.
    assert_eq!(editor::step_skill(250, -1), 100);
    assert_eq!(editor::step_skill(i32::MAX, 1), 100);
}

#[test]
fn voices_wrap_and_match_case_insensitively() {
    let voices: Vec<String> = ["Australian", "Default", "French"]
        .iter()
        .map(|v| v.to_string())
        .collect();
    assert_eq!(editor::step_voice(&voices, "default", 1), Some("French"));
    assert_eq!(editor::step_voice(&voices, "French", 1), Some("Australian"));
    assert_eq!(
        editor::step_voice(&voices, "Australian", -1),
        Some("French")
    );
    assert_eq!(
        editor::step_voice(&voices, "Missing", 1),
        Some("Australian")
    );
    assert_eq!(editor::step_voice(&voices, "Missing", -1), Some("French"));
    assert_eq!(editor::step_voice(&[], "French", 1), None);
}

#[test]
fn play_pool_follows_the_library_by_identity() {
    let (a, b, stale) = (vec![1u8; 4], vec![2u8; 4], vec![9u8; 4]);
    let library = [(7, a.as_slice()), (8, b.as_slice()), (9, a.as_slice())];
    // Identical records pair with distinct library teams.
    let pool = [b.clone(), a.clone(), stale, a.clone(), a.clone()];
    let ids = play_link::pool_ids(&pool, &library);
    assert_eq!(ids, [Some(8), Some(7), None, Some(9), None]);
    // Team 8 was renamed and 7 deleted; 10 was added. Selected: 8, the
    // unknown record, then 7.
    let (extras, selection) = play_link::rebuild_pool(&[8, 9, 10], &ids, &[(0, 4), (2, 3), (1, 2)]);
    assert_eq!(extras, [2, 4]);
    assert_eq!(selection, [(0, 4), (3, 3)]);
}

#[test]
fn reveal_scrolls_just_enough() {
    assert_eq!(reveal(0.0, 10.0, 20.0, 100.0), 0.0);
    assert_eq!(reveal(50.0, 10.0, 20.0, 100.0), 10.0);
    assert_eq!(reveal(0.0, 90.0, 130.0, 100.0), 30.0);
}
