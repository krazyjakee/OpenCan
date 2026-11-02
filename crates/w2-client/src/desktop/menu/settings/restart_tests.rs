//! Every Settings choice, changed through the same calls the Settings screen
//! makes, comes back in a second launch over the same user directory, loaded
//! by the startup path `DesktopShell::new` uses; and the first-run controls
//! choice is asked only once.
use super::*;
use crate::preview_preferences::PreviewPreferencesStore;
use crate::ui_display::{Comfort, UiSize, WorldZoom};
use w2_platform::audio_settings::ChannelSettings;

fn launch(user: &Path) -> DesktopShell {
    let store = PreviewPreferencesStore::new(user).unwrap();
    let mut desktop = DesktopShell::with_preferences(None, Ok(Some(store)));
    desktop.configure_user_storage(Ok(Some(user.to_path_buf())));
    // Saved controls load with the first input frame.
    desktop.begin_game_input(&ui::Context::default(), &mut ui::RawInput::default());
    desktop
}

#[test]
fn settings_survive_a_restart() {
    let user = crate::test_support::TestDirectory::new("w2-settings-restart");
    let ctx = ui::Context::default();
    let mut first = launch(&user);

    // Audio: a level and a mute, saved as the slider and switch do.
    first.audio_draft = first
        .audio_draft
        .with_channel(AudioChannel::Music, ChannelSettings::new(37, true).unwrap())
        .with_channel(
            AudioChannel::Speech,
            ChannelSettings::new(64, false).unwrap(),
        );
    first.menu.settings.audio_unsaved = true;
    first.leave_settings_page();
    // Display.
    first.menu.settings.prefs.size = 125;
    first.menu.settings.prefs.live_background = false;
    first.menu.settings.prefs.fullscreen = true;
    first.save_menu_prefs();
    first
        .apply_display_preferences(UiSize::Integer(2), WorldZoom::Wide)
        .unwrap();
    // Censoring, changed on the original Video page, follows into the record.
    first.set_censor_chat(false);
    first.sync_menu_preferences(&ctx);
    // Accessibility.
    first
        .apply_comfort(Comfort {
            reduced_motion: true,
            high_contrast: true,
            captions: !first.comfort.captions,
            text_percent: 150,
            ..first.comfort
        })
        .unwrap();
    // Controls: the other preset.
    let classic = first.game_input.applied != controller_input::gameplay::Bindings::classic();
    first.game_input.choose_preset(classic);
    first.commit_game_controls().unwrap();
    // Online identity (the profile chip).
    first.set_player_identity("Tester", 7);
    // Classic menus last: it leaves the modern menu.
    first.set_classic_menus(true);
    assert!(
        first.menu.settings.message.is_empty(),
        "{}",
        first.menu.settings.message
    );
    let audio = first.audio_draft;
    let comfort = first.comfort;
    let bindings = first.game_input.applied.clone();
    drop(first);

    let second = launch(&user);
    assert_eq!(second.audio_draft, audio);
    assert_eq!(second.audio.settings(), audio);
    assert_eq!(second.menu.menu_size, 1.25);
    assert!(!second.menu.live_background);
    assert!(second.menu.settings.prefs.fullscreen);
    assert!(second.menu.settings.fullscreen_pending);
    assert_eq!(second.display_preferences.ui_size(), UiSize::Integer(2));
    assert_eq!(second.display_preferences.world_zoom(), WorldZoom::Wide);
    assert!(!second.censor_chat());
    assert_eq!(
        (
            second.comfort.reduced_motion,
            second.comfort.high_contrast,
            second.comfort.captions,
            second.comfort.text_percent,
        ),
        (true, true, comfort.captions, 150)
    );
    assert_eq!(second.text_scale, 1.5);
    assert_eq!(second.game_input.applied, bindings);
    assert_eq!(second.multiplayer.identity(), ("Tester", 7));
    assert!(!second.menu.enabled, "classic menus");
}

#[test]
fn onboarding_asks_once_and_keeps_the_choice() {
    let user = crate::test_support::TestDirectory::new("w2-onboarding-once");
    let mut first = launch(&user);
    assert_eq!(first.menu_after_title(), Screen::Onboarding);
    first.choose_onboarding_controls(true).unwrap();
    assert_eq!(
        first.game_input.applied,
        controller_input::gameplay::Bindings::classic()
    );
    assert_eq!(first.menu_after_title(), Screen::Hub);
    drop(first);

    let mut second = launch(&user);
    assert!(second.menu.settings.prefs.onboarded);
    assert_eq!(
        second.game_input.applied,
        controller_input::gameplay::Bindings::classic()
    );
    assert_eq!(second.menu_after_title(), Screen::Hub);
}

#[test]
fn onboarding_skips_controls_already_chosen() {
    let user = crate::test_support::TestDirectory::new("w2-onboarding-chosen");
    let mut first = launch(&user);
    // An install from before onboarding: a menu record without the flag and
    // controls changed in Settings.
    first.save_menu_prefs();
    first.game_input.choose_preset(true);
    first.commit_game_controls().unwrap();
    drop(first);

    let mut second = launch(&user);
    assert!(!second.menu.settings.prefs.onboarded);
    assert_eq!(second.menu_after_title(), Screen::Hub);
    assert!(second.menu.settings.prefs.onboarded);
    assert_eq!(
        second.game_input.applied,
        controller_input::gameplay::Bindings::classic()
    );
}

#[test]
fn onboarding_and_settings_replace_the_entire_control_preset() {
    use controller_input::gameplay::{Bindings, MousePlay};

    for classic in [false, true] {
        let user = crate::test_support::TestDirectory::new("w2-control-presets");
        let mut desktop = launch(&user);
        desktop.choose_onboarding_controls(classic).unwrap();
        let expected = if classic {
            Bindings::classic()
        } else {
            Bindings::modern()
        };
        assert_eq!(desktop.game_input.applied, expected);
        drop(desktop);

        let mut desktop = launch(&user);
        assert_eq!(desktop.game_input.applied, expected);
        // Use the same draft/commit path as both Settings control pages.
        desktop.game_input.choose_preset(!classic);
        desktop.commit_game_controls().unwrap();
        let expected = if classic {
            Bindings::modern()
        } else {
            Bindings::classic()
        };
        assert_eq!(desktop.game_input.applied, expected);
        assert_eq!(desktop.game_input.draft, expected);
        drop(desktop);

        let desktop = launch(&user);
        assert_eq!(desktop.game_input.applied, expected);
        assert_eq!(
            desktop.game_input.applied.mouse_play,
            if classic {
                MousePlay::ON
            } else {
                MousePlay::default()
            }
        );
    }
}

#[test]
fn mouse_aim_can_be_enabled_and_saved_on_top_of_classic_controls() {
    use controller_input::gameplay::Bindings;

    let user = crate::test_support::TestDirectory::new("w2-custom-classic");
    let mut desktop = launch(&user);
    desktop.choose_onboarding_controls(true).unwrap();
    // Both Settings pages expose this independently of the preset.
    desktop.game_input.mouse_play().aim = true;
    desktop.commit_game_controls().unwrap();
    drop(desktop);

    let desktop = launch(&user);
    let mut expected = Bindings::classic();
    expected.mouse_play.aim = true;
    assert_eq!(desktop.game_input.applied, expected);
}

#[test]
fn clicking_modern_settings_after_classic_onboarding_replaces_and_saves_controls() {
    use crate::desktop::frontend_ui::tests::Harness;
    use controller_input::gameplay::Bindings;

    let user = crate::test_support::TestDirectory::new("w2-classic-to-modern-ui");
    let mut desktop = launch(&user);
    desktop.choose_onboarding_controls(true).unwrap();
    let mut harness = Harness::new();
    desktop.menu.settings.tab = 3;
    let frame = |harness: &mut Harness, desktop: &mut DesktopShell, events| {
        harness.frame_with(desktop, events, |desktop, ui| {
            desktop.menu_input(ui.ctx());
            let mut core = std::mem::take(&mut desktop.menu.core);
            let mut kit = core.kit(ui, 12.0);
            let area = kit.ui.available_rect_before_wrap();
            desktop.menu_settings(&mut kit, area);
            desktop.menu.core = core;
        });
    };
    for _ in 0..3 {
        frame(&mut harness, &mut desktop, vec![]);
    }
    let modern = ui::Id::new(("menu-settings-preset", false));
    let position = harness.ctx.read_response(modern).unwrap().rect.center();
    frame(
        &mut harness,
        &mut desktop,
        vec![ui::Event::PointerMoved(position)],
    );
    for pressed in [true, false] {
        frame(
            &mut harness,
            &mut desktop,
            vec![ui::Event::PointerButton {
                pos: position,
                button: ui::PointerButton::Primary,
                pressed,
                modifiers: ui::Modifiers::NONE,
            }],
        );
    }
    assert_eq!(desktop.game_input.applied, Bindings::modern());
    assert_eq!(desktop.game_input.draft, Bindings::modern());
    assert!(
        desktop.menu.settings.message.is_empty(),
        "{}",
        desktop.menu.settings.message
    );
    drop(desktop);
    assert_eq!(launch(&user).game_input.applied, Bindings::modern());
}
