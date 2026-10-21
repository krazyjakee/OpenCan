use super::*;
use crate::fire_hazards::{FireBlast, FireCandidate, FireHit, FireMaskTier, FlameSeed, FlameState};
use crate::test_support::Trace as Log;

#[derive(Clone, Debug, PartialEq, Eq)]
struct World {
    force_y: i32,
    line: i32,
    solid: Result<bool, &'static str>,
    queries: Log<[i32; 2]>,
    draws: Log<(GameRandomStream, u32)>,
    consumed: usize,
    particles: Log<FireParticle>,
    retained_particles: Log<FireParticle>,
    ring_particles: Log<FireParticle>,
    spark_quota_full: bool,
    effects: Log<FireEffect>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            force_y: 0,
            line: i32::MAX,
            solid: Ok(false),
            queries: Log::new(),
            draws: Log::new(),
            consumed: 0,
            particles: Log::new(),
            retained_particles: Log::new(),
            ring_particles: Log::new(),
            spark_quota_full: false,
            effects: Log::new(),
        }
    }
}

impl FireWorld for World {
    type Error = &'static str;
    fn random(&mut self, stream: GameRandomStream) -> u32 {
        let (expected, word) = self.draws[self.consumed];
        assert_eq!(stream, expected);
        self.consumed += 1;
        word
    }
    fn gravity(&self) -> i32 {
        self.force_y
    }
    fn retirement_line(&self) -> i32 {
        self.line
    }
    fn retirement_solid(&mut self, x: i32, y: i32) -> Result<bool, Self::Error> {
        self.queries.push([x, y]);
        self.solid
    }
    fn particle(&mut self, particle: FireParticle) {
        self.particles.push(particle);
        if !self.spark_quota_full {
            self.retained_particles.push(particle);
        }
    }
    fn effect(&mut self, effect: FireEffect) {
        self.effects.push(effect);
    }
    fn ring_particle(&mut self, particle: FireParticle) {
        self.ring_particles.push(particle);
        self.retained_particles.push(particle);
    }
    fn wind(&self) -> i32 {
        panic!("debris does not query wind")
    }
    fn ground_solid(&mut self, _: i32, _: i32) -> Result<bool, Self::Error> {
        panic!("debris requires4175b0, not417590")
    }
    fn frame_counter(&self) -> i32 {
        panic!("debris has no external frame clock")
    }
    fn live_flames(&self) -> i32 {
        panic!("debris does not own flame quota")
    }
    fn candidate_count(&self) -> usize {
        panic!("debris has no contact scan")
    }
    fn candidate(&self, _: usize) -> Option<FireCandidate> {
        panic!("debris has no contact scan")
    }
    fn contact(&mut self, _: &mut FlameState, _: usize, _: FireHit) -> Result<(), Self::Error> {
        panic!("debris has no contact dispatch")
    }
    fn construct(&mut self, _: FlameSeed) -> Result<bool, Self::Error> {
        panic!("debris does not construct flames")
    }
    fn blast(&mut self, _: Option<&mut FlameState>, _: FireBlast) -> Result<(), Self::Error> {
        panic!("debris has no damage blast")
    }
    fn stamp(&mut self, _: FireMaskTier, _: i32, _: i32) -> Result<(), Self::Error> {
        panic!("debris does not mutate terrain")
    }
    fn activity(&mut self) {
        panic!("debris does not set flame activity")
    }
    fn position_notice(&mut self, _: u32, _: GroundPosition) {
        panic!("debris has no position notice")
    }
}

#[test]
fn constructor_and_repeated_draw_packets_preserve_every_retained_word() {
    let state = CommonDebris::construct([1, -2, 3, -4, 0x40251, 0x8000_0001_u32 as i32]);
    let before = state;
    assert_eq!(
        state.canonical_words(),
        [
            0,
            0x8000_000f,
            0,
            0x8000_0001,
            0x40251,
            1,
            (-2_i32) as u32,
            3,
            (-4_i32) as u32
        ]
    );
    for _ in 0..144 {
        assert_eq!(state.presentation_words(), [0x70000, 1, -2, 0, 0x840251, 0]);
    }
    assert_eq!(state, before);
}

#[test]
fn phase_retirement_precedes_water_query_effect_and_random_but_keeps_motion() {
    let mut state = CommonDebris::construct([i32::MAX, -7, 1, 9, 0x251, 1]);
    state.phase = 0xffff;
    let mut world = World {
        force_y: i32::MAX,
        line: -100,
        solid: Err("must not query"),
        ..World::default()
    };
    assert_eq!(state.advance(&mut world), Ok(true));
    assert_eq!(state.position, GroundPosition { x: i32::MIN, y: 2 });
    assert_eq!(state.velocity.y, i32::MIN + 8);
    assert_eq!(state.phase, 0x10000);
    assert!(world.queries.is_empty());
    assert!(world.effects.is_empty());
    assert!(world.particles.is_empty());
    assert_eq!(world.consumed, 0);
}

#[test]
fn signed_phase_mask_keeps_negative_phase_and_wrapping_phase_active() {
    for (phase, delta, expected) in [
        (i32::MAX, 1, i32::MIN),
        (-2, 1, -1),
        (-1, 1, 0),
        (0xfffe, 1, 0xffff),
    ] {
        let mut state = CommonDebris::construct([0, 0, 0, 0, 0x251, delta]);
        state.phase = phase;
        let mut world = World::default();
        assert_eq!(state.advance(&mut world), Ok(false));
        assert_eq!(state.phase, expected);
        assert_eq!(world.queries, [[0, 0]]);
        assert!(world.effects.is_empty());
        assert_eq!(world.consumed, 0);
    }
}

#[test]
fn water_equality_short_circuits_query_and_selected_solid_uses_integer_new_pose() {
    for (line, solid, expected_queries) in [
        (2, Err("water must short circuit"), Log::new()),
        (3, Ok(true), Log::from([[-2, 2]])),
    ] {
        let mut state = CommonDebris::construct([-0x1_0001, 0x1_ffff, 0, 1, 0x251, 0]);
        let mut world = World {
            line,
            solid,
            ..World::default()
        };
        assert_eq!(state.advance(&mut world), Ok(true));
        assert_eq!(world.queries, expected_queries);
        assert_eq!(
            world.effects,
            [FireEffect {
                position: GroundPosition::new(-0x1_0001, 0x2_0000),
                words: [0x17, 1, 0x20000, 0x10000, 0],
            }]
        );
        assert_eq!(world.consumed, 0);
        assert!(world.particles.is_empty());
    }
}

#[test]
fn speed_uses_updated_vertical_force_signed_wrapping_and_exact_emission_equality() {
    let mut state = CommonDebris::construct([0, 0, 20 * 0x10000 - 20, 0, 0x251, 1]);
    let mut world = World {
        force_y: -20,
        draws: Log::from([(GameRandomStream::State30c8, 0xabcd_ffff)]),
        ..World::default()
    };
    assert_eq!(state.advance(&mut world), Ok(false));
    assert_eq!(state.position, GroundPosition::new(20 * 0x10000 - 20, 0));
    assert_eq!(state.velocity.y, -20);
    assert_eq!((state.spark_delta, state.spark_accumulator), (0x10000, 0));
    assert_eq!(
        world.particles,
        [FireParticle {
            words: [0x60065, 20 * 0x10000 - 20, 0, 0, 0, 0x281, 0x8f5],
        }]
    );
    assert_eq!(world.consumed, 1);

    let mut wrapped = CommonDebris::construct([0, 0, i32::MIN, 1, 0x251, 0]);
    let mut world = World::default();
    assert_eq!(wrapped.advance(&mut world), Ok(false));
    assert_eq!(wrapped.spark_delta, (i32::MIN + 1) / 20);
    assert_eq!(wrapped.spark_accumulator, (i32::MIN + 1) / 20);
    assert_eq!(world.consumed, 0);
}

#[test]
fn every_spark_attempt_consumes_shared30c8_even_when_existing_quota_refuses_all() {
    let state = CommonDebris::construct([0, 0, 40 * 0x10000, 0, 0x251, 0x8000]);
    let mut accepted = World {
        draws: Log::from([
            (GameRandomStream::State30c8, 0),
            (GameRandomStream::State30c8, 100),
        ]),
        ..World::default()
    };
    let mut refused = accepted.clone();
    refused.spark_quota_full = true;
    let mut first = state;
    let mut second = state;
    assert_eq!(first.advance(&mut accepted), Ok(false));
    assert_eq!(second.advance(&mut refused), Ok(false));
    assert_eq!(first, second);
    assert_eq!(first.spark_accumulator, 0);
    assert_eq!(accepted.consumed, 2);
    assert_eq!(refused.consumed, 2);
    assert_eq!(accepted.particles, refused.particles);
    assert_eq!(accepted.retained_particles.len(), 2);
    assert!(refused.retained_particles.is_empty());
    assert_eq!(
        accepted.particles[0].words,
        [0x60065, 40 * 0x10000, 0, 0, 0, 0x280, 0x666]
    );
    assert_eq!(accepted.particles[1].words[6], 0x667);
}

#[test]
fn failed_selected_query_propagates_before_effect_draw_or_emission() {
    let mut state = CommonDebris::construct([1, 2, 3, 4, 0x251, 5]);
    let mut world = World {
        solid: Err("selected query failed"),
        ..World::default()
    };
    assert_eq!(state.advance(&mut world), Err("selected query failed"));
    assert_eq!(world.queries, [[0, 0]]);
    assert!(world.effects.is_empty());
    assert!(world.particles.is_empty());
    assert_eq!(world.consumed, 0);
}

#[test]
fn four113c_draws_precede_each_quota_decision_and_use_unsigned_phase_quotient() {
    let draws = [0x8000, 0xffff, 0x7fff, 39, 0xffff, 0, 0x8000, 0xffff]
        .map(|word| (GameRandomStream::State113c, word));
    for admit in [true, false] {
        let mut world = World {
            draws: draws.into(),
            ..World::default()
        };
        let mut constructed: Log<_> = Log::new();
        let count = emit_debris(
            GroundPosition { x: 7, y: -9 },
            0x10000,
            2,
            &mut world,
            |world, debris| {
                assert_eq!(world.consumed, (constructed.len() + 1) * 4);
                constructed.push(debris);
                Ok(admit)
            },
        )
        .unwrap();
        assert_eq!(count, if admit { 2 } else { 0 });
        assert_eq!(world.consumed, 8);
        assert_eq!(
            constructed,
            [
                CommonDebris::construct([7, -9, 0, -0x8001, 0x40251, 0x28f]),
                CommonDebris::construct([7, -9, 0x7fff, -0x18000, 0x251, 0x8f5]),
            ]
        );
        assert!(world.queries.is_empty());
        assert!(world.particles.is_empty());
    }
}

#[test]
fn nonpositive_attempts_consume_nothing_and_failed_insertion_keeps_its_four_draws() {
    for attempts in [0, -1, i32::MIN] {
        let mut world = World::default();
        assert_eq!(
            emit_debris(
                GroundPosition { x: 0, y: 0 },
                1,
                attempts,
                &mut world,
                |_, _| { panic!("nonpositive count must not attempt insertion") }
            ),
            Ok(0)
        );
        assert_eq!(world.consumed, 0);
    }
    let mut world = World {
        draws: Log::from([(GameRandomStream::State113c, 0); 4]),
        ..World::default()
    };
    assert_eq!(
        emit_debris(GroundPosition { x: 0, y: 0 }, 0, 2, &mut world, |_, _| {
            Err("registry rejected")
        }),
        Err("registry rejected")
    );
    assert_eq!(world.consumed, 4);
}

mod death_labels;
mod terrain_burst;
