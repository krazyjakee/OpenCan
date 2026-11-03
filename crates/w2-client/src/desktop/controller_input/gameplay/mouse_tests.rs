//! The modern and classic presets, their saved form, and pointer play.
use super::*;
use crate::world_pointer::WorldPointer;

fn context() -> Option<InputContext> {
    Some(InputContext {
        tick: TickIndex(10),
        epoch: 1,
        paused: false,
    })
}

fn route(input: &mut GameplayInput, events: Vec<ui::Event>) -> (Vec<GameInput>, Vec<ui::Event>) {
    let mut raw = ui::RawInput {
        focused: true,
        events,
        ..Default::default()
    };
    let commands = input.route(&mut raw, context(), true);
    (
        commands.into_iter().map(|command| command.input).collect(),
        raw.events,
    )
}

/// A modern-controls input that already owns the world.
fn modern(pointer: WorldPointer) -> GameplayInput {
    let mut input = GameplayInput::new();
    input.applied = Bindings::modern();
    input.pointer = Some(pointer);
    route(&mut input, Vec::new());
    input
}

fn click(pressed: bool) -> ui::Event {
    ui::Event::PointerButton {
        pos: ui::pos2(10.0, 10.0),
        button: ui::PointerButton::Primary,
        pressed,
        modifiers: ui::Modifiers::NONE,
    }
}

#[test]
fn presets_merge_keyboards_and_classic_keeps_the_original() {
    let modern = Bindings::modern();
    let classic = Bindings::classic();
    assert_eq!(Bindings::default(), modern);
    modern.validate().unwrap();
    classic.validate().unwrap();
    for (key, control) in [
        (ui::Key::ArrowLeft, Control::WalkLeft),
        (ui::Key::A, Control::WalkLeft),
        (ui::Key::D, Control::WalkRight),
        (ui::Key::S, Control::Backflip),
        (ui::Key::Backspace, Control::Backflip),
        (ui::Key::Space, Control::Fire),
    ] {
        assert_eq!(modern.lookup(Binding::Key(key)), Some(control));
    }
    assert_eq!(
        modern.lookup(Binding::Mouse(ui::PointerButton::Primary)),
        Some(Control::Fire)
    );
    assert_eq!(modern.shortcuts, classic.shortcuts);
    assert_eq!(modern.mouse_play, MousePlay::ON);
    assert_eq!(classic.lookup(Binding::Key(ui::Key::A)), None);
    assert_eq!(
        classic.lookup(Binding::Mouse(ui::PointerButton::Primary)),
        None
    );
    assert_eq!(classic.mouse_play, MousePlay::default());

    let mut edited = modern.clone();
    assert!(edited.bind_alt_key(Control::Jump, ui::Key::D).is_err());
    edited.bind_alt_key(Control::Jump, ui::Key::J).unwrap();
    assert_eq!(edited.lookup(Binding::Key(ui::Key::J)), Some(Control::Jump));
    assert_eq!(
        edited.keys[Control::Jump as usize],
        modern.keys[Control::Jump as usize]
    );
}

#[test]
fn saved_controls_round_trip_and_older_records_keep_their_layout() {
    let mut custom = Bindings::modern();
    custom.mouse_play.edge_pan = false;
    for bindings in [Bindings::modern(), Bindings::classic(), custom] {
        assert_eq!(store::decode(&store::encode(&bindings)).unwrap(), bindings);
    }
    // The same classic layout as a version 4 record: no second keys and no
    // pointer play, exactly as it was saved.
    let text = String::from_utf8(store::encode(&Bindings::classic())).unwrap();
    let old: String = text
        .lines()
        .filter(|line| !line.starts_with("mouse_play="))
        .map(|line| {
            let line = line.replace("version=5", "version=4");
            match line.matches(',').count() {
                3 => line.rsplit_once(',').unwrap().0.to_owned(),
                _ => line,
            }
        })
        .map(|line| line + "\n")
        .collect();
    assert_eq!(store::decode(old.as_bytes()).unwrap(), Bindings::classic());
}

#[test]
fn the_pointer_steers_the_crosshair_with_pointer_aim() {
    let mut input = modern(WorldPointer::new(true, false, Some(5), 0));
    // The crosshair follows only once the pointer moves over the world.
    assert_eq!(route(&mut input, Vec::new()).0, []);
    let moved = vec![ui::Event::PointerMoved(ui::pos2(5.0, 5.0))];
    assert_eq!(route(&mut input, moved).0, [GameInput::PointerAim(1)]);
    assert_eq!(route(&mut input, Vec::new()).0, []);
    input.pointer = Some(WorldPointer::new(true, false, Some(1), 0));
    assert_eq!(route(&mut input, Vec::new()).0, [GameInput::PointerAim(0)]);
    input.pointer = Some(WorldPointer::new(true, false, Some(-3), 0));
    assert_eq!(route(&mut input, Vec::new()).0, [GameInput::PointerAim(-1)]);
    // A key takes the aim back until the pointer moves again.
    let key = ui::Event::Key {
        key: ui::Key::ArrowUp,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: ui::Modifiers::NONE,
    };
    assert_eq!(
        route(&mut input, vec![key]).0,
        [GameInput::Press(Control::AimUp), GameInput::PointerAim(0)]
    );

    let mut classic = modern(WorldPointer::new(true, false, Some(5), 0));
    classic.applied = Bindings::classic();
    let moved = vec![ui::Event::PointerMoved(ui::pos2(5.0, 5.0))];
    assert_eq!(route(&mut classic, moved).0, []);
}

#[test]
fn a_pointer_behind_the_worm_walks_it_round() {
    let mut input = modern(WorldPointer::new(true, false, Some(30), -1));
    let moved = vec![ui::Event::PointerMoved(ui::pos2(5.0, 5.0))];
    // Turning comes first; the aim follows once the worm faces the pointer.
    assert_eq!(
        route(&mut input, moved).0,
        [GameInput::Press(Control::WalkLeft)]
    );
    input.pointer = Some(WorldPointer::new(true, false, Some(30), 0));
    assert_eq!(
        route(&mut input, Vec::new()).0,
        [
            GameInput::Release(Control::WalkLeft),
            GameInput::PointerAim(1)
        ]
    );
    // A walk key hands the worm back to the keyboard.
    input.pointer = Some(WorldPointer::new(true, false, Some(0), 1));
    let key = |pressed| ui::Event::Key {
        key: ui::Key::D,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: ui::Modifiers::NONE,
    };
    assert_eq!(
        route(&mut input, vec![key(true)]).0,
        [
            GameInput::Press(Control::WalkRight),
            GameInput::PointerAim(0)
        ]
    );
    assert_eq!(
        route(&mut input, vec![key(false)]).0,
        [GameInput::Release(Control::WalkRight)]
    );
}

#[test]
fn while_a_worm_can_be_chosen_the_pointer_aims_but_does_not_walk() {
    let choosing = WorldPointer::new(true, false, Some(30), -1).with_worm_choice(true);
    let mut input = modern(choosing);
    let moved = vec![ui::Event::PointerMoved(ui::pos2(5.0, 5.0))];
    // Pointer aim keeps the next worm open; walking would commit to this one.
    assert_eq!(route(&mut input, moved).0, [GameInput::PointerAim(1)]);
    // With the pointer behind the worm, the first left click takes the worm
    // so it turns round: no fire, and its release is kept from the interface.
    let (commands, events) = route(&mut input, vec![click(true)]);
    assert_eq!(
        commands,
        [
            GameInput::Press(Control::WalkLeft),
            GameInput::PointerAim(0)
        ]
    );
    assert!(events.is_empty());
    let (commands, events) = route(&mut input, vec![click(false)]);
    assert_eq!(commands, []);
    assert!(events.is_empty());
    // The next click fires as usual.
    assert_eq!(
        route(&mut input, vec![click(true)]).0,
        [GameInput::ClassicFire(true)]
    );

    // With the pointer ahead, the first click fires straight away.
    let ahead = WorldPointer::new(true, false, Some(30), 0).with_worm_choice(true);
    let mut input = modern(ahead);
    route(
        &mut input,
        vec![ui::Event::PointerMoved(ui::pos2(5.0, 5.0))],
    );
    assert_eq!(
        route(&mut input, vec![click(true)]).0,
        [GameInput::ClassicFire(true)]
    );
}

#[test]
fn left_click_fires_unless_it_picks_a_target_or_misses_the_world() {
    let mut input = modern(WorldPointer::new(true, false, None, 0));
    let (commands, events) = route(&mut input, vec![click(true)]);
    assert_eq!(commands, [GameInput::ClassicFire(true)]);
    assert!(events.is_empty());
    assert_eq!(
        route(&mut input, vec![click(false)]).0,
        [GameInput::ClassicFire(false)]
    );

    for pointer in [
        WorldPointer::new(true, true, None, 0),
        WorldPointer::new(false, false, None, 0),
    ] {
        let mut input = modern(pointer);
        for pressed in [true, false] {
            let (commands, events) = route(&mut input, vec![click(pressed)]);
            assert_eq!(commands, []);
            assert_eq!(events.len(), 1, "the interface keeps the click");
        }
    }
}

#[test]
fn the_wheel_selects_the_next_worm_over_the_world() {
    let wheel = |y: f32| ui::Event::MouseWheel {
        unit: ui::MouseWheelUnit::Line,
        delta: ui::vec2(0.0, y),
        modifiers: ui::Modifiers::NONE,
        phase: ui::TouchPhase::Move,
    };
    let mut input = modern(WorldPointer::new(true, false, None, 0));
    for y in [1.0, -1.0] {
        let (commands, events) = route(&mut input, vec![wheel(y)]);
        assert_eq!(commands, [GameInput::Shortcut(Shortcut::CycleWorm)]);
        assert!(events.is_empty());
    }
    let mut off_world = modern(WorldPointer::new(false, false, None, 0));
    assert_eq!(route(&mut off_world, vec![wheel(1.0)]).1.len(), 1);
    let mut classic = modern(WorldPointer::new(true, false, None, 0));
    classic.applied = Bindings::classic();
    assert_eq!(route(&mut classic, vec![wheel(1.0)]).0, []);
}

#[test]
fn modern_w_and_s_climb_the_rope() {
    let key = |key, pressed| ui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: ui::Modifiers::NONE,
    };
    let rope = WorldPointer::new(true, false, None, 0).with_on_rope(true);
    let mut input = modern(rope);
    for (pressed_key, control) in [(ui::Key::W, Control::AimUp), (ui::Key::S, Control::AimDown)] {
        assert_eq!(
            route(&mut input, vec![key(pressed_key, true)]).0,
            [GameInput::Press(control)]
        );
        assert_eq!(
            route(&mut input, vec![key(pressed_key, false)]).0,
            [GameInput::Release(control)]
        );
    }

    // Leaving the rope mid-climb still releases the climb, not a jump.
    route(&mut input, vec![key(ui::Key::W, true)]);
    input.pointer = Some(WorldPointer::new(true, false, None, 0));
    assert_eq!(
        route(&mut input, vec![key(ui::Key::W, false)]).0,
        [GameInput::Release(Control::AimUp)]
    );

    // Off the rope W and S keep their jump and backflip.
    let off_rope = |pressed_key| {
        let mut input = modern(WorldPointer::new(true, false, None, 0));
        let mut roped = modern(rope);
        roped.applied = Bindings::classic();
        (
            route(&mut input, vec![key(pressed_key, true)]).0,
            route(&mut roped, vec![key(pressed_key, true)]).0,
        )
    };
    assert_eq!(
        off_rope(ui::Key::W),
        (
            vec![GameInput::Shortcut(Shortcut::AttachedWeapon)],
            vec![GameInput::Shortcut(Shortcut::AttachedWeapon)]
        )
    );
    assert_eq!(
        off_rope(ui::Key::S).0,
        [GameInput::Press(Control::Backflip)]
    );
}

#[test]
fn the_retired_detail_shortcut_is_never_bound_and_frees_a_saved_insert() {
    let classic = Bindings::classic();
    assert_eq!(classic.shortcuts.bindings(Shortcut::CycleDetail).count(), 0);
    assert!(!Shortcut::CycleDetail.remappable());
    // An older classic record still binds Insert to the retired shortcut.
    let text = String::from_utf8(store::encode(&classic)).unwrap();
    let (rest, last) = text.trim_end().rsplit_once('\n').unwrap();
    assert_eq!(
        last, "None,None,None",
        "CycleDetail is the last shortcut line"
    );
    let old = format!("{rest}\nInsert,None,None\n");
    let mut loaded = store::decode(old.as_bytes()).unwrap();
    assert_eq!(loaded, classic);
    assert_eq!(
        loaded
            .shortcuts
            .bind(Shortcut::CycleDetail, Binding::Key(ui::Key::Insert)),
        Err("Visual detail is fixed at the maximum.")
    );
    // Insert is free for another shortcut.
    loaded
        .shortcuts
        .bind(Shortcut::CenterWorm, Binding::Key(ui::Key::Insert))
        .unwrap();
}

/// A held walk key beats the pointer. Held pointer aim stops a walking worm,
/// and a pointer behind it would press the opposite walk, so once the mouse
/// moves while walking, the pointer must neither aim nor turn the worm.
#[test]
fn a_held_walk_key_beats_pointer_aim_and_turning() {
    let mut input = modern(WorldPointer::new(true, false, Some(0), 0));
    let key = |pressed| ui::Event::Key {
        key: ui::Key::ArrowLeft,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: ui::Modifiers::NONE,
    };
    assert_eq!(
        route(&mut input, vec![key(true)]).0,
        [GameInput::Press(Control::WalkLeft)]
    );
    // The crosshair is off the pointer, which now lies behind the worm, and
    // the mouse moves.
    input.pointer = Some(WorldPointer::new(true, false, Some(30), 1));
    let moved = vec![ui::Event::PointerMoved(ui::pos2(6.0, 5.0))];
    assert_eq!(route(&mut input, moved).0, []);
    assert_eq!(route(&mut input, Vec::new()).0, []);
    // Once the key is let go, the pointer turns the worm round again.
    assert_eq!(
        route(&mut input, vec![key(false)]).0,
        [
            GameInput::Release(Control::WalkLeft),
            GameInput::Press(Control::WalkRight)
        ]
    );
}

#[test]
fn the_equals_key_sets_high_bounce_with_or_without_shift_in_both_presets() {
    let key = |key, pressed, modifiers| ui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    for bindings in [Bindings::classic(), Bindings::modern()] {
        let mut input = GameplayInput::new();
        input.applied = bindings;
        route(&mut input, Vec::new());
        for (pressed_key, modifiers, control) in [
            (ui::Key::Equals, ui::Modifiers::NONE, Control::HighBounce),
            (ui::Key::Equals, ui::Modifiers::SHIFT, Control::HighBounce),
            (ui::Key::Plus, ui::Modifiers::SHIFT, Control::HighBounce),
            (ui::Key::Plus, ui::Modifiers::NONE, Control::HighBounce),
            (ui::Key::Minus, ui::Modifiers::NONE, Control::LowBounce),
        ] {
            assert_eq!(
                route(&mut input, vec![key(pressed_key, true, modifiers)]).0,
                [GameInput::Press(control)],
                "{pressed_key:?} {modifiers:?}"
            );
            // Bounce is a discrete choice: its release emits nothing.
            assert_eq!(
                route(&mut input, vec![key(pressed_key, false, modifiers)]).0,
                []
            );
        }
    }
}
