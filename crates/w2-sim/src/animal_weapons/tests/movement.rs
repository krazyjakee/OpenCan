use super::*;
use crate::ground_step::{GroundPosition, GroundStep, GroundStepStatus};
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Step(i32, i32),
    Accept(GroundPosition, u32),
    Mask(u32),
    Add(MotionVelocity),
    Detonate,
    Draw(GameRandomStream),
    Cue(u32),
}

struct World {
    position: GroundPosition,
    step: GroundStep,
    mask: u32,
    answers: [Option<Result<bool, &'static str>>; 8],
    next_answer: usize,
    events: Trace<Event, 16>,
    random: GameRandomStreams,
}
impl World {
    fn new(status: GroundStepStatus) -> Self {
        Self {
            position: GroundPosition { x: 0, y: 0 },
            step: GroundStep {
                position: GroundPosition { x: 2 << 16, y: 0 },
                status,
            },
            mask: 0xe45e00,
            answers: [None; 8],
            next_answer: 0,
            events: Trace::new(),
            random: GameRandomStreams::new(123),
        }
    }
    fn accept_answers(&mut self, answers: impl IntoIterator<Item = bool>) {
        self.set_answers(answers.into_iter().map(Ok));
    }
    fn set_answers(&mut self, answers: impl IntoIterator<Item = Result<bool, &'static str>>) {
        self.answers = [None; 8];
        self.next_answer = 0;
        for (index, answer) in answers.into_iter().enumerate() {
            assert!(
                index < self.answers.len(),
                "bounded movement answer fixture exhausted"
            );
            self.answers[index] = Some(answer);
        }
    }
}
impl AnimalMovementHost for World {
    type Error = &'static str;
    fn position(&self) -> GroundPosition {
        self.position
    }
    fn ground_step(&mut self, x: i32, limit: i32) -> Result<GroundStep, Self::Error> {
        self.events.push(Event::Step(x, limit));
        Ok(self.step)
    }
    fn accept_position(&mut self, position: GroundPosition) -> Result<bool, Self::Error> {
        self.events.push(Event::Accept(position, self.mask));
        let answer = self
            .answers
            .get(self.next_answer)
            .copied()
            .flatten()
            .unwrap_or(Ok(true))?;
        self.next_answer += 1;
        if answer {
            self.position = position;
        }
        Ok(answer)
    }
    fn collision_mask(&self) -> u32 {
        self.mask
    }
    fn set_collision_mask(&mut self, mask: u32) {
        self.mask = mask;
        self.events.push(Event::Mask(mask));
    }
    fn add_velocity(&mut self, v: MotionVelocity) -> Result<(), Self::Error> {
        self.events.push(Event::Add(v));
        Ok(())
    }
    fn request_detonation(&mut self) -> Result<(), Self::Error> {
        self.events.push(Event::Detonate);
        Ok(())
    }
    fn next_random(&mut self, s: GameRandomStream) -> Result<u32, Self::Error> {
        self.events.push(Event::Draw(s));
        Ok(self.random.next_u32(s))
    }
    fn walking_cue(&mut self, c: u32) -> Result<(), Self::Error> {
        self.events.push(Event::Cue(c));
        Ok(())
    }
}
fn gait() -> AnimalGait {
    AnimalGait::from_words([100, 4, 0, 0, 0, 25, 100, 18, -10])
}
fn environment() -> AnimalWalkEnvironment {
    AnimalWalkEnvironment {
        guard_e8: false,
        wet: false,
        active: false,
        waterline: 696,
        tick: 100,
    }
}
fn state() -> AnimalState {
    AnimalState::new(MotionVelocity { x: 0, y: 0 }, 5000)
}

#[test]
fn guard_e8_water_and_active_body_skip_every_ground_query_and_draw() {
    for flags in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mut world = World::new(GroundStepStatus::Supported);
        let before = world.random;
        let mut env = environment();
        (env.guard_e8, env.wet, env.active) = flags;
        let mut animal = state();
        let retained = animal;
        animal.walk(gait(), env, &mut world).unwrap();
        assert_eq!(animal, retained);
        assert_eq!(world.random, before);
        assert!(world.events.is_empty());
    }
}

#[test]
fn flat_walk_commits_both_lookahead_positions_then_restores_actual_mask_and_pose() {
    let mut world = World::new(GroundStepStatus::Supported);
    let before = world.random;
    state().walk(gait(), environment(), &mut world).unwrap();
    assert_eq!(
        world.events,
        [
            Event::Step(2 << 16, 4),
            Event::Accept(GroundPosition { x: 2 << 16, y: 0 }, 0xe45e00),
            Event::Accept(GroundPosition::new(62 << 16, -8 << 16), 0xe45e00),
            Event::Accept(GroundPosition { x: 32 << 16, y: 0 }, 0xe45e00),
            Event::Mask(1 << 18),
            Event::Accept(GroundPosition { x: 2 << 16, y: 0 }, 1 << 18),
            Event::Mask(0xe45e00)
        ]
    );
    assert_eq!(world.position, world.step.position);
    assert_eq!(world.random, before);
}

#[test]
fn blocked_sheep_reverses_before_short_circuit_probe_and_adds_one_jump() {
    let mut world = World::new(GroundStepStatus::Blocked);
    world.step.position = world.position;
    world.accept_answers([false, true, true]);
    let mut animal = state();
    let mut expected = world.random;
    let draw = expected.next_u32(GameRandomStream::State1138);
    animal.walk(gait(), environment(), &mut world).unwrap();
    assert_eq!(animal.facing, -1);
    assert_eq!(animal.last_sound_tick, 100);
    assert_eq!(
        world.events,
        [
            Event::Step(2 << 16, 4),
            Event::Accept(GroundPosition::new(-60 << 16, -8 << 16), 0xe45e00),
            Event::Accept(GroundPosition { x: 0, y: -48 << 16 }, 0xe45e00),
            Event::Mask(1 << 18),
            Event::Accept(GroundPosition { x: 0, y: 0 }, 1 << 18),
            Event::Mask(0xe45e00),
            Event::Draw(GameRandomStream::State1138),
            Event::Add(animal_jump_velocity(25, 100, -1, draw)),
            Event::Cue(18)
        ]
    );
    assert_eq!(world.random, expected);
}

#[test]
fn overhead_rejection_cancels_jump_after_turning_without_random_or_sound() {
    let mut world = World::new(GroundStepStatus::Blocked);
    let before = world.random;
    world.step.position = world.position;
    world.accept_answers([false, false, true]);
    let mut animal = state();
    animal.walk(gait(), environment(), &mut world).unwrap();
    assert_eq!(animal.facing, -1);
    assert_eq!(world.random, before);
    assert!(
        !world
            .events
            .iter()
            .any(|event| matches!(event, Event::Draw(_) | Event::Add(_) | Event::Cue(_)))
    );
}

#[test]
fn cow_wall_detonates_after_terrain_placement_without_reversal_or_jump_rng() {
    let mut world = World::new(GroundStepStatus::Blocked);
    let before = world.random;
    let mut gait = gait();
    gait.jump_angle = -1;
    let mut animal = state();
    animal.walk(gait, environment(), &mut world).unwrap();
    assert_eq!(animal.facing, 1);
    assert_eq!(world.random, before);
    assert_eq!(
        world.events,
        [
            Event::Step(2 << 16, 4),
            Event::Mask(1 << 18),
            Event::Accept(world.step.position, 1 << 18),
            Event::Mask(0xe45e00),
            Event::Detonate
        ]
    );
}

#[test]
fn unsupported_hop_returns_before_water_and_final_placement_with_unsigned_cue_cooldown() {
    for (last, tick, sounds) in [(0, 25, false), (0, 26, true), (u32::MAX - 10, 20, true)] {
        let mut world = World::new(GroundStepStatus::Unsupported);
        world.step.position.y = 700 << 16;
        let mut animal = state();
        animal.last_sound_tick = last;
        let mut gait = gait();
        gait.unsupported_angle = 45;
        gait.unsupported_power_percent = 25;
        gait.unsupported_cue = 17;
        gait.jump_angle = -1;
        let mut expected = world.random;
        let draw = expected.next_u32(GameRandomStream::State1138);
        let mut env = environment();
        env.tick = tick;
        animal.walk(gait, env, &mut world).unwrap();
        let mut events = Trace::<Event, 16>::from([
            Event::Step(2 << 16, 4),
            Event::Accept(world.step.position, 0xe45e00),
            Event::Draw(GameRandomStream::State1138),
            Event::Add(animal_jump_velocity(45, 25, 1, draw)),
        ]);
        if sounds {
            events.push(Event::Cue(17));
        }
        assert_eq!(world.events, events);
        assert_eq!(world.random, expected);
        assert_eq!(animal.last_sound_tick, if sounds { tick } else { last });
    }
}

#[test]
fn terrain_mask_restores_on_failed_final_acceptance_before_transaction_error() {
    let mut world = World::new(GroundStepStatus::Supported);
    world.set_answers([Ok(true), Ok(true), Ok(true), Err("contact-holder failure")]);
    assert_eq!(
        state().walk(gait(), environment(), &mut world),
        Err("contact-holder failure")
    );
    assert_eq!(world.mask, 0xe45e00);
    assert_eq!(world.events.last(), Some(&Event::Mask(0xe45e00)));
}

#[test]
fn water_clamp_is_last_dry_pixel_and_zero_jump_angle_remains_draw_free() {
    let mut world = World::new(GroundStepStatus::Supported);
    let before = world.random;
    world.step.position.y = 696 << 16;
    let mut gait = gait();
    gait.jump_angle = 0;
    state().walk(gait, environment(), &mut world).unwrap();
    assert_eq!(world.position.y, 695 << 16);
    assert_eq!(world.random, before);
}

#[test]
fn flight_particle_uses_four_low_words_in_reverse_push_order_and_candidate_not_committed_pose() {
    assert_eq!(
        animal_flight_particle(GroundPosition::new(i32::MAX, -65536), [0x10001, 2, 3, 4]),
        [
            0x60000,
            i32::MIN + 15,
            -65524,
            0,
            -32766,
            -32767,
            0,
            0,
            0x1f9,
            0,
            0x10000,
            0x51e
        ]
    );
    for (angle, expected) in [
        (0, MotionVelocity { x: 0, y: -8 << 16 }),
        (0x4000, MotionVelocity { x: 8 << 16, y: 0 }),
        (0x8000, MotionVelocity { x: 0, y: 8 << 16 }),
        (-0x4000, MotionVelocity { x: -8 << 16, y: 0 }),
    ] {
        assert_eq!(animal_flight_velocity(angle), expected);
    }
}

#[test]
fn jump_preserves_wrapped_product_unsigned_division_and_postmultiply_cosine_negation() {
    assert_eq!(
        animal_jump_velocity(0, 100, -1, 0),
        MotionVelocity { x: 0, y: -5 << 16 }
    );
    let draw = 0xffff;
    let speed = (0x50000_u32 + 2 * draw).wrapping_mul((-1_i32) as u32) / 100;
    assert_eq!(
        animal_jump_velocity(0, -1, 1, draw),
        MotionVelocity::new(0, (speed as i32).wrapping_neg())
    );
    assert_eq!(
        animal_walk_delta(i32::MAX, -1),
        (i32::MAX.wrapping_shl(17) / 100).wrapping_neg()
    );
}
