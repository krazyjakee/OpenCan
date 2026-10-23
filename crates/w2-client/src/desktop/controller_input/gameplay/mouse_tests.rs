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
fn the_pointer_steers_the_crosshair_with_aim_presses() {
    let mut input = modern(WorldPointer::new(true, false, Some(5)));
    // The crosshair follows only once the pointer moves over the world.
    assert_eq!(route(&mut input, Vec::new()).0, []);
    let moved = vec![ui::Event::PointerMoved(ui::pos2(5.0, 5.0))];
    assert_eq!(
        route(&mut input, moved).0,
        [GameInput::Press(Control::AimUp)]
    );
    assert_eq!(route(&mut input, Vec::new()).0, []);
    input.pointer = Some(WorldPointer::new(true, false, Some(1)));
    assert_eq!(
        route(&mut input, Vec::new()).0,
        [GameInput::Release(Control::AimUp)]
    );
    input.pointer = Some(WorldPointer::new(true, false, Some(-3)));
    assert_eq!(
        route(&mut input, Vec::new()).0,
        [GameInput::Press(Control::AimDown)]
    );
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
        [
            GameInput::Press(Control::AimUp),
            GameInput::Release(Control::AimDown)
        ]
    );

    let mut classic = modern(WorldPointer::new(true, false, Some(5)));
    classic.applied = Bindings::classic();
    let moved = vec![ui::Event::PointerMoved(ui::pos2(5.0, 5.0))];
    assert_eq!(route(&mut classic, moved).0, []);
}

#[test]
fn left_click_fires_unless_it_picks_a_target_or_misses_the_world() {
    let mut input = modern(WorldPointer::new(true, false, None));
    let (commands, events) = route(&mut input, vec![click(true)]);
    assert_eq!(commands, [GameInput::ClassicFire(true)]);
    assert!(events.is_empty());
    assert_eq!(
        route(&mut input, vec![click(false)]).0,
        [GameInput::ClassicFire(false)]
    );

    for pointer in [
        WorldPointer::new(true, true, None),
        WorldPointer::new(false, false, None),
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
    let mut input = modern(WorldPointer::new(true, false, None));
    for y in [1.0, -1.0] {
        let (commands, events) = route(&mut input, vec![wheel(y)]);
        assert_eq!(commands, [GameInput::Shortcut(Shortcut::CycleWorm)]);
        assert!(events.is_empty());
    }
    let mut off_world = modern(WorldPointer::new(false, false, None));
    assert_eq!(route(&mut off_world, vec![wheel(1.0)]).1.len(), 1);
    let mut classic = modern(WorldPointer::new(true, false, None));
    classic.applied = Bindings::classic();
    assert_eq!(route(&mut classic, vec![wheel(1.0)]).0, []);
}
