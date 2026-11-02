//! The match menu's Options page, driven through the real menu: Escape
//! opens the menu, Options shows the sound rows, a click changes the stored
//! choice, and Back returns to the menu with the match menu still open.

use super::*;
use crate::desktop::frontend_ui::tests::{Harness, key_events};

const OWNER: SessionId = SessionId(7);

fn frame(harness: &mut Harness, desktop: &mut DesktopShell, events: Vec<ui::Event>) {
    harness.frame_with(desktop, events, |desktop, ui| {
        let request = desktop.modern_match_menu(ui, OWNER, true, true, true, None);
        assert_eq!(request, None, "Options never sends a match command");
    });
}

fn click(harness: &mut Harness, desktop: &mut DesktopShell, id: Id) {
    let position = harness
        .ctx
        .read_response(id)
        .unwrap_or_else(|| panic!("{id:?} is drawn"))
        .rect
        .center();
    frame(harness, desktop, vec![ui::Event::PointerMoved(position)]);
    for pressed in [true, false] {
        frame(
            harness,
            desktop,
            vec![ui::Event::PointerButton {
                pos: position,
                button: ui::PointerButton::Primary,
                pressed,
                modifiers: ui::Modifiers::NONE,
            }],
        );
    }
    frame(harness, desktop, vec![]);
}

#[test]
fn options_change_sound_and_return_to_the_match_menu() {
    let mut desktop = DesktopShell::with_preferences(None, Ok(None));
    desktop.menu.reduce_motion = true;
    let mut harness = Harness::new();

    frame(
        &mut harness,
        &mut desktop,
        key_events(ui::Key::Escape, ui::Modifiers::NONE),
    );
    assert!(match_ui::match_menu_is_open(&harness.ctx, OWNER));
    frame(&mut harness, &mut desktop, vec![]);

    click(&mut harness, &mut desktop, Id::new(OPTIONS));
    assert!(desktop.menu.match_menu.options);
    frame(&mut harness, &mut desktop, vec![]);

    let channel = AudioChannel::Effects;
    let muted = desktop.audio_draft.channel(channel).muted();
    click(
        &mut harness,
        &mut desktop,
        Id::new(("menu-settings-mute", channel.index())),
    );
    assert_eq!(desktop.audio_draft.channel(channel).muted(), !muted);
    assert_eq!(desktop.audio.settings(), desktop.audio_draft);

    // Back (Escape) leaves Options for the menu, which stays open, with
    // Options focused (the pointer is moved off so hover takes nothing).
    frame(&mut harness, &mut desktop, vec![ui::Event::PointerGone]);
    frame(
        &mut harness,
        &mut desktop,
        key_events(ui::Key::Escape, ui::Modifiers::NONE),
    );
    frame(&mut harness, &mut desktop, vec![]);
    assert!(!desktop.menu.match_menu.options);
    assert!(match_ui::match_menu_is_open(&harness.ctx, OWNER));
    assert_eq!(desktop.menu.core.nav.focused(), Some(Id::new(OPTIONS)));

    // The Back button on the page does the same.
    click(&mut harness, &mut desktop, Id::new(OPTIONS));
    assert!(desktop.menu.match_menu.options);
    frame(&mut harness, &mut desktop, vec![]);
    click(
        &mut harness,
        &mut desktop,
        Id::new(crate::desktop::menu::settings::match_options::DONE),
    );
    assert!(!desktop.menu.match_menu.options);
    assert!(match_ui::match_menu_is_open(&harness.ctx, OWNER));

    // Leaving a command's confirmation also puts focus back on its button.
    frame(&mut harness, &mut desktop, vec![ui::Event::PointerGone]);
    click(
        &mut harness,
        &mut desktop,
        choice_id(MatchMenuCommand::Draw),
    );
    assert_eq!(
        desktop.menu.match_menu.pending,
        Some(MatchMenuCommand::Draw)
    );
    frame(&mut harness, &mut desktop, vec![ui::Event::PointerGone]);
    frame(
        &mut harness,
        &mut desktop,
        key_events(ui::Key::Escape, ui::Modifiers::NONE),
    );
    frame(&mut harness, &mut desktop, vec![]);
    assert_eq!(desktop.menu.match_menu.pending, None);
    assert_eq!(
        desktop.menu.core.nav.focused(),
        Some(choice_id(MatchMenuCommand::Draw))
    );
}
