//! Typed cheat words beside the letter-bound modern controls (#58).
use super::*;
use w2_sim::cheat_codes::CheatCode;

fn context() -> Option<InputContext> {
    Some(InputContext {
        tick: TickIndex(10),
        epoch: 1,
        paused: false,
    })
}

fn key(key: ui::Key, pressed: bool, modifiers: ui::Modifiers) -> ui::Event {
    ui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

/// One frame per character, queued as the native layer does: the key press,
/// its text, then the release. `*` is Shift+8.
fn typed(text: &str) -> Vec<Vec<ui::Event>> {
    text.chars()
        .map(|c| {
            let (k, modifiers) = match c {
                '*' => (ui::Key::Num8, ui::Modifiers::SHIFT),
                c => (
                    ui::Key::from_name(&c.to_string()).unwrap(),
                    ui::Modifiers::NONE,
                ),
            };
            vec![
                key(k, true, modifiers),
                ui::Event::Text(c.to_string()),
                key(k, false, modifiers),
            ]
        })
        .collect()
}

fn backspace() -> Vec<ui::Event> {
    vec![
        key(ui::Key::Backspace, true, ui::Modifiers::NONE),
        key(ui::Key::Backspace, false, ui::Modifiers::NONE),
    ]
}

/// The recogniser, then the router, as `begin_game_input` runs them.
fn frame(input: &mut GameplayInput, events: Vec<ui::Event>) -> (Vec<CheatCode>, Vec<GameInput>) {
    let mut raw = ui::RawInput {
        focused: true,
        events,
        ..Default::default()
    };
    let codes = input.observe_cheat_typing(&mut raw.events);
    let commands = input.route(&mut raw, context(), true);
    (
        codes,
        commands.into_iter().map(|command| command.input).collect(),
    )
}

fn modern() -> GameplayInput {
    let mut input = GameplayInput::new();
    input.applied = Bindings::modern();
    frame(&mut input, Vec::new());
    input
}

#[test]
fn letters_in_an_open_word_reach_no_control_and_backspace_completes_it() {
    let words = [
        ("**suicidebomber**", CheatCode::One),
        ("**supershopper**", CheatCode::Two),
        ("**sheepheaven**", CheatCode::Three),
        ("**redblood**", CheatCode::Four),
        ("**highjump**", CheatCode::Five),
        ("**backflip**", CheatCode::Six),
        ("**godmode**", CheatCode::Seven),
    ];
    for (word, code) in words {
        let mut input = modern();
        for events in typed(word) {
            // P would pause, A/D/S walk or jump, E/Q/F/X change weapon, fuse
            // or skip: none of them fires inside the word.
            assert_eq!(frame(&mut input, events), (vec![], vec![]), "{word}");
        }
        let (codes, commands) = frame(&mut input, backspace());
        assert_eq!(codes, [code], "{word}");
        // Backspace keeps its own vertical jump, as typing it did originally.
        assert!(
            commands.iter().all(|command| matches!(
                command,
                GameInput::Press(Control::Backflip) | GameInput::Release(Control::Backflip)
            )),
            "{word}: {commands:?}"
        );
        // Once the word ends, letters are controls again.
        let (_, commands) = frame(&mut input, typed("p").remove(0));
        assert!(
            commands.contains(&GameInput::Press(Control::Pause)),
            "{word}"
        );
    }
}

#[test]
fn letters_used_as_controls_before_a_word_do_not_spoil_it() {
    let mut input = modern();
    let (codes, commands) = frame(&mut input, typed("a").remove(0));
    assert_eq!(codes, []);
    assert!(commands.contains(&GameInput::Press(Control::WalkLeft)));
    for events in typed("**redblood**") {
        frame(&mut input, events);
    }
    assert_eq!(frame(&mut input, backspace()).0, [CheatCode::Four]);
    // A space ends an open word; the letters after it are controls.
    for events in typed("**god") {
        frame(&mut input, events);
    }
    frame(
        &mut input,
        vec![
            key(ui::Key::Space, true, ui::Modifiers::NONE),
            ui::Event::Text(" ".into()),
        ],
    );
    let (_, commands) = frame(&mut input, typed("d").remove(0));
    assert!(commands.contains(&GameInput::Press(Control::WalkRight)));
}
