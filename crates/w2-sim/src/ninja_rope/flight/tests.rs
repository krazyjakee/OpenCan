use super::*;
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Solid(i32, i32),
    Position(GroundPosition),
    Attach(GroundPosition),
    Sound(u32),
    RosterActive(u32),
    RosterRegister(u32),
    Enter(u32),
    Uses(u32),
    Command([u32; 8]),
    Reset,
}

struct World {
    actor: RopeActorView,
    velocity: MotionVelocity,
    calls: Trace<Call, 1024>,
    solid_y: i32,
    accepted_target: Option<GroundPosition>,
    accept_on_attempt: usize,
    target_visits: usize,
    usage: RopeUseWords,
    fail_command: bool,
    fc_accept: bool,
    c8_failure_position: Option<GroundPosition>,
    live: RopeWords,
    entry_224: Option<i32>,
    active_228: Option<i32>,
}
impl World {
    fn new() -> Self {
        Self {
            actor: RopeActorView {
                position: GroundPosition::new(3 << 16, 10 << 16),
                word_13c: 0,
                word_140: 0,
                mode_8c: 0x70,
            },
            velocity: MotionVelocity { x: 0, y: 0 },
            calls: Trace::new(),
            solid_y: 14,
            accepted_target: Some(GroundPosition::new(3 << 16, 14 << 16)),
            accept_on_attempt: 1,
            target_visits: 0,
            usage: RopeUseWords {
                identity: [6, 7],
                uses_258: u32::MAX,
                word_25c: 2,
                word_264: 3,
                word_268: 4,
                selected_168: 5,
            },
            fail_command: false,
            fc_accept: false,
            c8_failure_position: None,
            live: RopeWords::new(),
            entry_224: None,
            active_228: None,
        }
    }
}
impl RopeFlightWorld for World {
    type Error = &'static str;
    fn view(&self, _: usize) -> Result<RopeActorView, Self::Error> {
        Ok(self.actor)
    }
    fn try_position(&mut self, _: usize, target: GroundPosition) -> Result<bool, Self::Error> {
        self.calls.push(Call::Position(target));
        if self.fc_accept {
            self.actor.position = target;
        }
        Ok(self.fc_accept)
    }
    fn attach_c8(&mut self, _: usize, target: GroundPosition) -> Result<bool, Self::Error> {
        self.calls.push(Call::Attach(target));
        let allowed = if self.accepted_target == Some(target) {
            self.target_visits += 1;
            self.target_visits == self.accept_on_attempt
        } else {
            false
        };
        if !allowed && let Some(position) = self.c8_failure_position {
            self.actor.position = position;
        }
        Ok(allowed)
    }
    fn enter(&mut self, _: usize, mode: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Enter(mode));
        self.actor.mode_8c = mode;
        if let Some(value) = self.entry_224 {
            self.live.word_224 = value;
        }
        Ok(())
    }
    fn publish_word(&mut self, _: usize, field: RopeField, value: i32) -> Result<(), Self::Error> {
        match field {
            RopeField::Word224 => self.live.word_224 = value,
            RopeField::Word228 => self.live.word_228 = value,
            RopeField::Word22c => self.live.word_22c = value,
            RopeField::Word230 => self.live.word_230 = value,
            RopeField::Word238 => self.live.word_238 = value,
            RopeField::Word23c => self.live.word_23c = value,
        }
        Ok(())
    }
    fn current_word(&self, _: usize, field: RopeField) -> Result<i32, Self::Error> {
        Ok(match field {
            RopeField::Word224 => self.live.word_224,
            RopeField::Word228 => self.live.word_228,
            _ => panic!("unexpected live field read"),
        })
    }
    fn velocity(&self, _: usize) -> Result<MotionVelocity, Self::Error> {
        Ok(self.velocity)
    }
    fn terrain_solid(&mut self, x: i32, y: i32) -> Result<bool, Self::Error> {
        self.calls.push(Call::Solid(x, y));
        Ok(y >= self.solid_y)
    }
    fn sound(&mut self, _: usize, cue: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Sound(cue));
        Ok(())
    }
    fn roster_415f80(&mut self, _: usize, value: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::RosterActive(value));
        if let Some(value) = self.active_228 {
            self.live.word_228 = value;
        }
        Ok(())
    }
    fn roster_415f00(&mut self, _: usize, value: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::RosterRegister(value));
        Ok(())
    }
    fn use_words(&self, _: usize) -> Result<RopeUseWords, Self::Error> {
        Ok(self.usage)
    }
    fn uses_258(&mut self, _: usize, value: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Uses(value));
        self.usage.uses_258 = value;
        Ok(())
    }
    fn command_424(&mut self, _: usize, words: [u32; 8]) -> Result<(), Self::Error> {
        self.calls.push(Call::Command(words));
        if self.fail_command {
            Err("receiver failed")
        } else {
            Ok(())
        }
    }
    fn reset_419480(&mut self, _: usize) -> Result<(), Self::Error> {
        self.calls.push(Call::Reset);
        Ok(())
    }
}
fn flying() -> RopeWords {
    RopeWords {
        word_22c: 1,
        word_228: 5,
        ..RopeWords::new()
    }
}

fn run(
    world: &mut World,
    source: usize,
    words: &mut RopeWords,
) -> Result<RopeFlightOutcome, &'static str> {
    world.live = *words;
    advance_flying_head(world, source, words)
}

#[test]
fn actual_ray_primitive_and_first_attachment_keep_full_synchronous_call_order() {
    let mut world = World::new();
    let mut words = flying();
    assert_eq!(
        run(&mut world, 0, &mut words),
        Ok(RopeFlightOutcome::Attached)
    );
    assert_eq!(
        (
            words.word_22c,
            words.word_230,
            words.word_228,
            words.word_224
        ),
        (0, 20, 4, 1)
    );
    assert_eq!(
        &world.calls[..5],
        &[
            Call::Solid(3, 10),
            Call::Solid(3, 11),
            Call::Solid(3, 12),
            Call::Solid(3, 13),
            Call::Solid(3, 14)
        ]
    );
    assert_eq!(
        &world.calls[5..],
        &[
            Call::Sound(0x37),
            Call::Position(GroundPosition::new(2 << 16, 9 << 16)),
            Call::Attach(GroundPosition::new(3 << 16, 14 << 16)),
            Call::RosterActive(1),
            Call::RosterRegister(0),
            Call::Enter(0x78),
            Call::Uses(0),
            Call::Command([6, 7, 0, 2, 3, 4, 0, 5]),
            Call::Reset
        ]
    );
}

#[test]
fn failed_corner_candidates_try_y_then_x_and_restore_only_after_all_nine() {
    let mut world = World::new();
    world.accept_on_attempt = 10;
    let origin = world.actor.position;
    let target = world.accepted_target.unwrap();
    let mut words = flying();
    assert_eq!(
        run(&mut world, 0, &mut words),
        Ok(RopeFlightOutcome::Blocked)
    );
    let mut expected: Trace<Call, 32> = Trace::new();
    for dy in [-65536_i32, 0, 65536] {
        for dx in [-65536_i32, 0, 65536] {
            expected.push(Call::Position(GroundPosition::new(
                origin.x + dx,
                origin.y + dy,
            )));
            expected.push(Call::Attach(target));
        }
    }
    expected.push(Call::Position(origin));
    assert_eq!(&world.calls[6..], &expected[..]);
    assert_eq!((words.word_22c, words.word_224, words.word_228), (0, 0, 5));
}

#[test]
fn all_nine_corner_success_positions_stop_at_the_actual_accepted_attempt() {
    for attempt in 1..=9 {
        let mut world = World::new();
        world.accept_on_attempt = attempt;
        let mut words = flying();
        assert_eq!(
            run(&mut world, 0, &mut words),
            Ok(RopeFlightOutcome::Attached)
        );
        assert_eq!(world.target_visits, attempt);
        assert_eq!(
            world
                .calls
                .iter()
                .filter(|call| matches!(call, Call::Position(_)))
                .count(),
            attempt
        );
        assert_eq!(
            world
                .calls
                .iter()
                .filter(|call| matches!(call, Call::Attach(_)))
                .count(),
            attempt
        );
    }
}

#[test]
fn ray_reuses_fractional_floor_exclusive_endpoint_and_constructor_limit() {
    let mut world = World::new();
    world.solid_y = 30;
    let mut words = flying();
    assert_eq!(
        run(&mut world, 0, &mut words),
        Ok(RopeFlightOutcome::Extending)
    );
    assert_eq!(world.calls.len(), 20, "distance20 endpoint is excluded");
    world.calls.clear();
    words.word_230 = 400;
    assert_eq!(words.word_234, 420);
    assert_eq!(
        run(&mut world, 0, &mut words),
        Ok(RopeFlightOutcome::Cancelled)
    );
    assert!(world.calls.is_empty());
    let mut world = World::new();
    world.actor.position.x += 32768;
    world.actor.position.y += 16384;
    world.accepted_target = Some(GroundPosition::new((3 << 16) + 32768, (14 << 16) + 16384));
    assert_eq!(
        run(&mut world, 0, &mut flying()),
        Ok(RopeFlightOutcome::Attached)
    );
}

#[test]
fn mode_remap_and_full_guard_words_keep_the_native_signed_abs_boundary() {
    for mode in 0x65..=0x83 {
        let mut world = World::new();
        world.actor.mode_8c = mode;
        let mut words = flying();
        let result = run(&mut world, 0, &mut words).unwrap();
        assert_eq!(
            result == RopeFlightOutcome::Attached,
            matches!(mode, 0x70 | 0x72 | 0x75 | 0x76 | 0x77 | 0x7b),
            "mode{mode:x}"
        );
    }
    for vy in [-0x80000_i32, -0x7ffff, 0x7ffff, 0x80000, i32::MIN] {
        let mut world = World::new();
        world.actor.mode_8c = 0x78;
        world.actor.word_13c = u32::MAX;
        world.velocity.y = vy;
        let result = run(&mut world, 0, &mut flying()).unwrap();
        assert_eq!(
            result == RopeFlightOutcome::Attached,
            vy.wrapping_abs() < 0x80000
        );
    }
}

#[test]
fn repeated_attachment_keeps_negative_shots_and_never_repeats_first_use_ack() {
    for count in [-1, i32::MIN, 0, 1] {
        let mut world = World::new();
        let mut words = flying();
        words.word_224 = -1;
        words.word_228 = count;
        assert_eq!(
            run(&mut world, 0, &mut words),
            Ok(RopeFlightOutcome::Attached)
        );
        assert_eq!(words.word_228, if count > 0 { count - 1 } else { count });
        assert!(
            !world
                .calls
                .iter()
                .any(|call| matches!(call, Call::Uses(_) | Call::Command(_) | Call::Reset))
        );
    }
}

#[test]
fn late_ack_failure_retains_projected_words_and_leaves_host_changes_for_outer_rollback() {
    let mut world = World::new();
    world.fail_command = true;
    let mut words = flying();
    let before = words;
    assert_eq!(run(&mut world, 0, &mut words), Err("receiver failed"));
    assert_eq!(words, before);
    assert_eq!(
        world.actor.mode_8c, 0x78,
        "provisional common effects require outer rollback"
    );
    assert!(!world.calls.contains(&Call::Reset));
}

#[test]
fn false_c8_retains_common_partial_writes_and_final_fc_rejection_does_not_fake_a_restore() {
    let mut world = World::new();
    world.accept_on_attempt = 10;
    let origin = world.actor.position;
    let partial = GroundPosition::new(12345, -67890);
    world.c8_failure_position = Some(partial);
    let mut words = flying();
    assert_eq!(
        run(&mut world, 0, &mut words),
        Ok(RopeFlightOutcome::Blocked)
    );
    assert_eq!(world.target_visits, 9);
    assert_eq!(world.calls.last(), Some(&Call::Position(origin)));
    assert_eq!(
        world.actor.position, partial,
        "false is not an error or a common-state rollback"
    );
    assert_eq!(words.word_224, 0);
}

#[test]
fn synchronous_roster_and_mode_entry_changes_are_reread_before_shot_and_first_use_branches() {
    let mut world = World::new();
    world.active_228 = Some(100);
    world.entry_224 = Some(-1);
    let mut words = flying();
    assert_eq!(
        run(&mut world, 0, &mut words),
        Ok(RopeFlightOutcome::Attached)
    );
    assert_eq!(world.live.word_228, 99);
    assert_eq!(world.live.word_224, 1);
    assert!(
        !world
            .calls
            .iter()
            .any(|call| matches!(call, Call::Uses(_) | Call::Command(_) | Call::Reset))
    );
}
