use super::*;
use crate::desktop::menu::art::MenuArt;

const VIEW: Rect = Rect {
    min: pos2(100.0, 100.0),
    max: pos2(400.0, 300.0),
};

/// Everything one frame of the test region keeps between frames.
#[derive(Default)]
struct Region {
    ctx: ui::Context,
    nav: Nav,
    anim: Anim,
    scroll: Scroll,
}

impl Region {
    /// One frame of `events` over a region of `content` points holding a
    /// stepper row near its top. Returns the stepper's step.
    fn frame(&mut self, content: f32, events: Vec<ui::Event>) -> i32 {
        let art = MenuArt::default();
        let raw = ui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events,
            ..ui::RawInput::default()
        };
        let (nav, anim, scroll) = (&mut self.nav, &mut self.anim, &mut self.scroll);
        let mut step = 0;
        let _ = self.ctx.run_ui(raw, |ui| {
            nav.begin(ui.ctx());
            let mut cues = Vec::new();
            let mut toast = None;
            let mut kit = Kit {
                ui,
                nav: &mut *nav,
                art: &art,
                anim: &mut *anim,
                cues: &mut cues,
                rem: 10.0,
                toast: &mut toast,
            };
            let offset = scroll.begin(&mut kit, VIEW);
            let row = Rect::from_min_size(
                pos2(VIEW.left(), VIEW.top() + 20.0 - offset),
                vec2(VIEW.width(), 30.0),
            );
            step = kit.stepper(Id::new("test-stepper"), row, "Value", "5", true);
            scroll.end(&kit, VIEW, content);
        });
        step
    }
}

fn moved(pos: Pos2) -> ui::Event {
    ui::Event::PointerMoved(pos)
}

fn button(pos: Pos2, pressed: bool) -> ui::Event {
    ui::Event::PointerButton {
        pos,
        button: ui::PointerButton::Primary,
        pressed,
        modifiers: ui::Modifiers::NONE,
    }
}

fn wheel(delta_y: f32) -> ui::Event {
    ui::Event::MouseWheel {
        unit: ui::MouseWheelUnit::Point,
        delta: vec2(0.0, delta_y),
        modifiers: ui::Modifiers::NONE,
        phase: ui::TouchPhase::Move,
    }
}

#[test]
fn the_wheel_scrolls_past_a_stepper_without_changing_it() {
    let over = pos2(200.0, 135.0);
    // A long region: the wheel scrolls it.
    let mut region = Region::default();
    region.frame(1000.0, vec![moved(over)]);
    for delta in [-40.0, 40.0, -40.0] {
        assert_eq!(region.frame(1000.0, vec![moved(over), wheel(delta)]), 0);
    }
    assert_eq!(region.scroll.offset, 40.0);
    // A region that fits: nothing scrolls, and the stepper still ignores it.
    let mut region = Region::default();
    region.frame(150.0, vec![moved(over)]);
    for delta in [-40.0, 40.0] {
        assert_eq!(region.frame(150.0, vec![moved(over), wheel(delta)]), 0);
    }
    assert_eq!(region.scroll.offset, 0.0);
}

#[test]
fn the_bar_can_be_held_and_dragged() {
    // 1000 points in a 200-point view: a 40-point thumb over 160 points
    // of travel for 800 points of offset.
    let mut region = Region::default();
    region.frame(1000.0, Vec::new());
    let thumb = pos2(VIEW.right() + 4.0, VIEW.top() + 5.0);
    region.frame(1000.0, vec![moved(thumb), button(thumb, true)]);
    assert_eq!(region.scroll.offset, 0.0);
    let held = thumb + vec2(-30.0, 80.0);
    region.frame(1000.0, vec![moved(held)]);
    assert_eq!(region.scroll.offset, 400.0);
    region.frame(1000.0, vec![button(held, false)]);
    region.frame(1000.0, vec![moved(held + vec2(0.0, 60.0))]);
    assert_eq!(region.scroll.offset, 400.0, "released");
    // Pressing the track below the thumb brings the thumb's middle there.
    let track = pos2(VIEW.right() + 4.0, VIEW.bottom() - 50.0);
    region.frame(1000.0, vec![moved(track), button(track, true)]);
    assert_eq!(region.scroll.offset, 650.0);
    region.frame(1000.0, vec![button(track, false)]);
}

#[test]
fn steps_stay_on_a_round_grid() {
    assert_eq!(range_step(0, 10), 1);
    assert_eq!(range_step(10, 200), 1);
    assert_eq!(range_step(0, 2000), 20);
    assert_eq!(range_step(0, 2500), 25);
    assert_eq!(range_step(0, 8000), 100);
    assert_eq!(stepped(5, 1, 0, 10), 6);
    assert_eq!(stepped(0, -1, 0, 10), 0);
    assert_eq!(stepped(7, 1, 0, 2000), 20);
    assert_eq!(stepped(27, -1, 0, 2000), 20);
    assert_eq!(stepped(20, -1, 0, 2000), 0);
    assert_eq!(stepped(7990, 1, 0, 8000), 8000);
}

#[test]
fn imported_values_outside_the_range_step_back_inside() {
    assert_eq!(stepped(-1, 1, 0, 10), 0);
    assert_eq!(stepped(99, -1, 0, 10), 10);
    assert_eq!(stepped(99, 1, 0, 10), 10);
}
