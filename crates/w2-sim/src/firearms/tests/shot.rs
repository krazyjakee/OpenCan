use super::*;
use crate::ground_step::GroundPosition;
use crate::test_support::Trace;

#[derive(Clone)]
struct World {
    random: GameRandomStreams,
    candidates: [Option<FirearmCandidate>; 4],
    wall: Option<i32>,
    clear_on_impact: bool,
    impact: [Option<FirearmImpact>; 4],
    misses: [Option<FirearmMiss>; 4],
    log: Trace<u8, 64>,
    fail_impact: bool,
}

impl World {
    fn empty() -> Self {
        Self {
            random: GameRandomStreams::new(123),
            candidates: [None; 4],
            wall: None,
            clear_on_impact: false,
            impact: [None; 4],
            misses: [None; 4],
            log: Trace::new(),
            fail_impact: false,
        }
    }
    fn event(&mut self, event: u8) {
        self.log.push(event);
    }
}

impl FirearmWorld for World {
    type Error = &'static str;
    fn draw(&mut self, stream: GameRandomStream) -> u32 {
        self.event(if stream == GameRandomStream::State1138 {
            1
        } else {
            6
        });
        self.random.next_u32(stream)
    }
    fn varied_damage(&mut self, base: i32, percent: i32) -> i32 {
        self.event(3);
        self.random.percentage_variation(base, percent)
    }
    fn candidate_count(&self) -> usize {
        self.candidates.len()
    }
    fn candidate(&self, index: usize) -> Option<FirearmCandidate> {
        self.candidates[index]
    }
    fn terrain_solid(&mut self, x: i32, _y: i32) -> Result<bool, Self::Error> {
        Ok(self.wall == Some(x))
    }
    fn impact(&mut self, impact: FirearmImpact) -> Result<(), Self::Error> {
        self.event(4);
        if self.fail_impact {
            return Err("missing checked426 receiver resource");
        }
        let next = self.impact.iter_mut().find(|i| i.is_none()).unwrap();
        *next = Some(impact);
        if self.clear_on_impact {
            self.wall = None;
        }
        // A recipient's observed gameplay draw belongs before next ray spread.
        self.random.next_u32(GameRandomStream::State1138);
        Ok(())
    }
    fn miss(&mut self, miss: FirearmMiss) -> Result<(), Self::Error> {
        self.event(5);
        *self.misses.iter_mut().find(|m| m.is_none()).unwrap() = Some(miss);
        Ok(())
    }
}

fn shot(ordinal: i32, total: i32) -> FirearmShot {
    FirearmShot::checked(0, GroundPosition { x: 0, y: 0 }, 0x8000, 1, ordinal, total).unwrap()
}

#[test]
fn no_hit_consumes_trigger_ray_damage_and_y_then_x_miss_draws_even_with_zero_spread() {
    let mut world = World::empty();
    let mut expected = world.random;
    for _ in 0..5 {
        expected.next_u32(GameRandomStream::State1138);
    }
    for _ in 0..10 {
        expected.next_u32(GameRandomStream::State113c);
    }
    let profile = FirearmProfile::initialized(FirearmId::Shotgun);
    let receipt = fire_shot(profile, shot(1, 1), &mut world, |world| {
        world.event(2);
        Ok(())
    })
    .unwrap();
    assert_eq!(
        receipt,
        FirearmShotReceipt {
            rays: 1,
            impacts: 0,
            last_distance: None
        }
    );
    assert_eq!(
        &world.log[..],
        &[1, 2, 1, 3, 1, 1, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 5]
    );
    assert_eq!(world.random, expected);
    assert_eq!(world.misses[0].unwrap().effect_word, 2);
    assert_eq!(world.misses[0].unwrap().position.y, 0);
}

#[test]
fn nearer_terrain_wins_and_its_immediate_clear_is_visible_to_the_next_ray() {
    let mut world = World::empty();
    world.wall = Some(20);
    world.clear_on_impact = true;
    world.candidates[0] = Some(FirearmCandidate {
        physical_slot: 8,
        category: 9,
        position: GroundPosition { x: 40 << 16, y: 0 },
    });
    let profile = FirearmProfile {
        rays: 2,
        trigger_spread_degrees: 0,
        ..FirearmProfile::initialized(FirearmId::Uzi)
    };
    let receipt = fire_shot(profile, shot(2, 10), &mut world, |world| {
        world.event(2);
        Ok(())
    })
    .unwrap();
    assert_eq!(
        receipt,
        FirearmShotReceipt {
            rays: 2,
            impacts: 2,
            last_distance: Some(40)
        }
    );
    assert_eq!(world.impact[0].unwrap().contact.position.x, 20 << 16);
    assert_eq!(world.impact[1].unwrap().contact.position.x, 40 << 16);
    assert_eq!(world.log, [1, 2, 1, 3, 4, 1, 3, 4]);
    let mut expected = GameRandomStreams::new(123);
    for _ in 0..7 {
        expected.next_u32(GameRandomStream::State1138);
    }
    assert_eq!(
        world.random, expected,
        "impact receiver draws interleave with subsequent ray draws"
    );
}

#[test]
fn each_physical_id_keeps_its_damage_effect_word_and_current_burst_ordinal_impulse() {
    for (id, damage, effect, total, impulse_percent) in [
        (FirearmId::Shotgun, 25, 2, 1, 100),
        (FirearmId::Handgun, 5, 4, 3, 100),
        (FirearmId::Uzi, 5, 5, 10, 200),
        (FirearmId::Minigun, 5, 3, 20, 200),
    ] {
        let mut world = World::empty();
        world.wall = Some(20);
        let profile = FirearmProfile {
            trigger_spread_degrees: 0,
            ..FirearmProfile::initialized(id)
        };
        fire_shot(profile, shot(1, total), &mut world, |_| Ok(())).unwrap();
        let impact = world.impact[0].unwrap();
        assert_eq!(
            (
                impact.contact.damage,
                impact.terrain_power,
                impact.effect_word
            ),
            (damage, damage, effect)
        );
        assert_eq!(
            impact.contact.impulse,
            MotionVelocity::new((65536 * impulse_percent / 30) / total, 0)
        );
        assert_eq!(impact.contact.half_extent, damage.max(16) << 16);
    }
}

#[test]
fn synchronous_receiver_failure_stops_before_later_ray_draws_and_invalid_shot_is_diagnostic() {
    let mut world = World::empty();
    world.wall = Some(20);
    world.fail_impact = true;
    let profile = FirearmProfile {
        rays: 3,
        ..FirearmProfile::initialized(FirearmId::Shotgun)
    };
    assert_eq!(
        fire_shot(profile, shot(1, 1), &mut world, |_| Ok(())),
        Err("missing checked426 receiver resource")
    );
    let mut expected = GameRandomStreams::new(123);
    for _ in 0..3 {
        expected.next_u32(GameRandomStream::State1138);
    }
    assert_eq!(world.random, expected);
    for (aim, facing, ordinal, total) in
        [(0x10001, 1, 1, 1), (0, 0, 1, 1), (0, 1, 1, 0), (0, 1, 4, 3)]
    {
        assert_eq!(
            FirearmShot::checked(
                0,
                GroundPosition { x: 0, y: 0 },
                aim,
                facing,
                ordinal,
                total
            ),
            None
        );
    }
}
