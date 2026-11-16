use super::*;
use crate::fire_hazards::FireParticle;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::random::{GameRandomStream, GameRandomStreams};
use crate::test_support::Trace;

const POSITION: GroundPosition = GroundPosition::new(100 << 16, 200 << 16);

fn profile() -> MineProfile {
    MineProfile {
        trigger_radius: 48,
        arming_ms: 0,
        proximity_mask: 0x1e00,
        fuse_ms: 20,
        retained_y_bias: 77,
        retained_impulse: 3,
        blast_power: 50,
        retained_variation: 90,
    }
}

fn environment() -> MineEnvironment {
    MineEnvironment {
        position: POSITION,
        velocity: MotionVelocity { x: 0, y: 0 },
        wet: false,
        touching: false,
        detonation_requested: false,
        registry_counter: 0,
        deletion_boundary: 1000,
        duds_enabled: false,
    }
}

struct Host {
    random: GameRandomStreams,
    deck: MineDudDeck,
    probes: [bool; 8],
    probe_count: usize,
    last_radius: i32,
    last_mask: u32,
    log: Trace<u8, 64>,
    active: bool,
    collision_mask: u32,
    blast_draws: u8,
    last_blast: Option<(GroundPosition, i32, i32)>,
    failure: u8,
    sounds: Trace<[u32; 5], 16>,
    particles: Trace<FireParticle, 16>,
}

impl Host {
    fn new(ticket: u32) -> Self {
        Self {
            random: GameRandomStreams::new(123),
            deck: MineDudDeck::new(&[ticket]).unwrap(),
            probes: [true; 8],
            probe_count: 0,
            last_radius: 0,
            last_mask: 0,
            log: Trace::new(),
            active: false,
            collision_mask: 0xe44200,
            blast_draws: 0,
            last_blast: None,
            failure: 0,
            sounds: Trace::new(),
            particles: Trace::new(),
        }
    }
}

impl MineHost for Host {
    type Error = &'static str;
    fn proximity(&mut self, radius: i32, category_mask: u32) -> Result<bool, Self::Error> {
        self.log.push(1);
        self.last_radius = radius;
        self.last_mask = category_mask;
        if self.failure == 1 {
            return Err("probe failed");
        }
        let result = self.probes[self.probe_count];
        self.probe_count += 1;
        Ok(result)
    }
    fn dud_ticket(&mut self) -> Result<u32, Self::Error> {
        self.log.push(2);
        Ok(self.deck.draw(&mut self.random))
    }
    fn with_random<R>(
        &mut self,
        consume: impl FnOnce(&mut GameRandomStreams) -> Result<R, Self::Error>,
    ) -> Result<R, Self::Error> {
        let mut staged = self.random;
        let result = consume(&mut staged)?;
        self.random = staged;
        Ok(result)
    }
    fn finish_arming(&mut self) {
        self.log.push(4);
        self.active = true;
    }
    fn physically_active(&self) -> bool {
        self.active
    }
    fn refresh_physical_order(&mut self, _wet: bool) {
        self.log.push(5);
    }
    fn set_collision_mask(&mut self, mask: u32) {
        self.log.push(6);
        self.collision_mask = mask;
    }
    fn request_turn_busy(&mut self) {
        self.log.push(7);
    }
    fn sound(&mut self, words: [u32; 5]) -> Result<(), Self::Error> {
        self.log.push(words[0] as u8);
        self.sounds.push(words);
        if self.failure == 8 {
            Err("sound failed")
        } else {
            Ok(())
        }
    }
    fn particle(&mut self, particle: FireParticle) -> Result<(), Self::Error> {
        self.log.push(9);
        self.particles.push(particle);
        Ok(())
    }
    fn blast(
        &mut self,
        position: GroundPosition,
        power: i32,
        impulse_percent: i32,
    ) -> Result<(), Self::Error> {
        self.log.push(3);
        if self.failure == 3 {
            return Err("blast failed");
        }
        self.last_blast = Some((position, power, impulse_percent));
        for _ in 0..self.blast_draws {
            self.random.next_u32(GameRandomStream::State1138);
        }
        Ok(())
    }
}

#[test]
fn physical_selectors_keep_primary_ming_deployment_distinct_from_fragment_family() {
    for (raw, family, dispatch) in [
        (17, PlacedFamily::Dynamite, [2, 0, 2]),
        (18, PlacedFamily::DeployableMine, [2, 0, 1]),
        (34, PlacedFamily::HolyGrenade, [1, 2, 2]),
    ] {
        assert_eq!(PlacedFamily::from_raw(raw), Some(family));
        assert_eq!(family.physical_id(), raw);
        assert_eq!(family.discriminators(), dispatch);
    }
    for raw in [0, 5, 7, 15, 16, 19, 0x10012, u32::MAX] {
        assert_eq!(PlacedFamily::from_raw(raw), None);
    }
}

#[test]
fn mine_trigger_beep_dud_and_first_downward_contact_emit_exact_ordered_sound_words() {
    let mut mine = MineState::new(profile(), 1);
    let mut host = Host::new(0);
    assert_eq!(
        mine.advance_event(environment(), &mut host),
        Ok(MineEvent::Triggered)
    );
    assert_eq!(&host.log[..3], &[1, 7, 0x38]);
    assert_eq!(host.sounds[0], [0x38, 5, 65536, 65536, 0]);

    let mut mine = MineState::new(profile(), 1);
    mine.triggered = 1;
    mine.fuse_ms = 251;
    mine.beep_bucket = 1;
    let mut host = Host::new(0);
    assert_eq!(
        mine.advance_event(environment(), &mut host),
        Ok(MineEvent::Beep)
    );
    assert_eq!(host.sounds[0], [0x39, 5, 65536, 65536, 0]);

    let mut mine = MineState::new(profile(), 0);
    mine.triggered = 1;
    let mut host = Host::new(1);
    let mut observation = environment();
    observation.duds_enabled = true;
    assert_eq!(
        mine.advance_event(observation, &mut host),
        Ok(MineEvent::Dud)
    );
    assert_eq!(&host.log[..3], &[2, 1, 0x3a]);
    assert_eq!(host.sounds[0], [0x3a, 5, 131072, 65536, 0]);

    for vy in [-65537, -65536, 65536, 65537] {
        let mut mine = MineState::new(profile(), 1);
        let mut host = Host::new(0);
        host.probes[0] = false;
        let mut observation = environment();
        observation.touching = true;
        observation.velocity.y = vy;
        observation.registry_counter = 1;
        mine.advance_event(observation, &mut host).unwrap();
        assert_eq!(host.sounds.len(), usize::from(vy > 65536));
        if vy > 65536 {
            assert_eq!(host.sounds[0], [0x19, 5, 65536, 65536, 0]);
        }
        mine.advance_event(observation, &mut host).unwrap();
        assert_eq!(
            host.sounds.len(),
            usize::from(vy > 65536),
            "latched contact does not repeat audio"
        );
    }
}

#[test]
fn class_two_deployment_uses_explicit_fixed_charge_and_retains_packet_origin_and_metadata() {
    let base = DeploymentInput {
        family: PlacedFamily::DeployableMine,
        position: POSITION,
        facing: 1,
        identity: [2, 7],
        auxiliary: [0x80000000, 99],
        fixed_power_percent: 5000,
        fuse_selector: 4,
        bounce_selector: 1,
    };
    assert_eq!(
        deployment_charge(PlacedFamily::DeployableMine, 5000),
        Some(0xccc)
    );
    assert_eq!(deployment_charge(PlacedFamily::Dynamite, 5), Some(0xccc));
    assert_eq!(deployment_charge(PlacedFamily::MingVase, 5), Some(0xccc));
    assert_eq!(deployment_charge(PlacedFamily::HolyGrenade, 5), None);
    let right = deployment_packet(base).unwrap();
    let left = deployment_packet(DeploymentInput { facing: -1, ..base }).unwrap();
    for packet in [left, right] {
        assert_eq!(packet[..4], [2, 7, POSITION.x as u32, POSITION.y as u32]);
        assert_eq!(packet[6..], [0x80000000, 99, 0, 60, 5000]);
    }
    assert!((right[4] as i32) > 0 && (left[4] as i32) < 0);
    let zero = deployment_packet(DeploymentInput {
        family: PlacedFamily::Dynamite,
        fixed_power_percent: 0,
        ..base
    })
    .unwrap();
    assert_eq!(zero[4..6], [0, 0]);
    assert!(
        deployment_packet(DeploymentInput {
            family: PlacedFamily::HolyGrenade,
            ..base
        })
        .is_none()
    );
}

#[test]
fn holy_secondary_fuse_waits_for_a_real_stop_and_expiry_uses_a_later_visit() {
    let policy = SharedFusePolicy {
        secondary_requires_stop: 1,
    };
    let first = advance_shared_fuses(20, 1800, false, true, policy);
    assert_eq!(
        (
            first.primary_ms,
            first.secondary_ms,
            first.request_detonation
        ),
        (0, 1800, false)
    );
    let moving = advance_shared_fuses(0, 1800, false, true, policy);
    assert_eq!(moving.secondary_ms, 1800);
    assert!(!moving.secondary_visited);
    let stopped = advance_shared_fuses(0, 20, false, false, policy);
    assert_eq!(stopped.secondary_ms, 0);
    assert!(!stopped.request_detonation);
    assert!(advance_shared_fuses(0, 0, false, false, policy).request_detonation);
    assert!(!advance_shared_fuses(0, 0, true, false, policy).request_detonation);
}

#[test]
fn fuse_policy_tests_full_words_and_retains_wrapped_signed_timer_arithmetic() {
    for flag in [1, 0x100, u32::MAX] {
        let held = advance_shared_fuses(
            0,
            1,
            false,
            true,
            SharedFusePolicy {
                secondary_requires_stop: flag,
            },
        );
        assert_eq!(held.secondary_ms, 1);
    }
    for value in [1, 19, 20, 21, -1, i32::MIN, i32::MAX] {
        let advanced = advance_shared_fuses(value, 17, false, true, SharedFusePolicy::default());
        assert_eq!(advanced.primary_ms, value.wrapping_sub(20).max(0));
        assert_eq!(advanced.secondary_ms, 17);
        assert!(!advanced.request_detonation);
    }
    let ungated = advance_shared_fuses(0, 21, false, true, SharedFusePolicy::default());
    assert_eq!(ungated.secondary_ms, 1);
    let wet = advance_shared_fuses(20, 17, true, false, SharedFusePolicy::default());
    assert_eq!((wet.primary_ms, wet.secondary_ms), (20, 17));
}

#[test]
fn mine_arming_expiry_selects_response88_before_triggering_on_a_later_visit() {
    let mut mine = MineState::new(
        MineProfile {
            arming_ms: 40,
            ..profile()
        },
        1,
    );
    let mut host = Host::new(0);
    assert_eq!(
        mine.advance_event(environment(), &mut host),
        Ok(MineEvent::None)
    );
    assert_eq!(mine.arming_ms, 20);
    assert_eq!(mine.response_88, 0);
    assert_eq!(host.probe_count, 0);
    assert_eq!(
        mine.advance_event(environment(), &mut host),
        Ok(MineEvent::Armed)
    );
    assert_eq!(mine.arming_ms, 0);
    assert_eq!(mine.response_88, 1);
    assert!(host.active);
    assert_eq!(host.probe_count, 0);
    assert_eq!(
        mine.advance_event(environment(), &mut host),
        Ok(MineEvent::Triggered)
    );
    assert_eq!(mine.fuse_ms, 20);
    assert_eq!((host.last_radius, host.last_mask), (48, 0x1e00));
    assert_eq!(host.last_blast, None);
}

#[test]
fn proximity_probe_cadence_uses_speed_and_original_registry_counter() {
    for (velocity, interval) in [(0, 10u32), (1 << 16, 6), (3 << 16, 1), (-3 << 16, 1)] {
        for counter in [0, 1, 6, 10, 60] {
            let mut mine = MineState::new(profile(), 1);
            let mut host = Host::new(0);
            let observation = MineEnvironment {
                velocity: MotionVelocity { x: velocity, y: 0 },
                registry_counter: counter,
                ..environment()
            };
            let _ = mine.advance_event(observation, &mut host).unwrap();
            assert_eq!(host.probe_count, usize::from(counter % interval == 0));
        }
    }
}

#[test]
fn deployed_mines_draw_a_ticket_but_cannot_become_duds() {
    for duds_enabled in [false, true] {
        let mut mine = MineState::new(profile(), 1);
        mine.triggered = 1;
        let mut host = Host::new(1);
        let mut expected = host.random;
        expected.next_u32(GameRandomStream::State1138);
        let observation = MineEnvironment {
            duds_enabled,
            ..environment()
        };
        let event = mine.advance_event(observation, &mut host).unwrap();
        assert!(matches!(
            event,
            MineEvent::Blast {
                power: 50,
                impulse_percent: 100,
                ..
            }
        ));
        assert_eq!(host.log, [2, 1, 3]);
        assert_eq!(host.random, expected); // No extra blast-variation draw.
        assert_eq!(
            host.last_blast,
            Some((
                GroundPosition::new(POSITION.x, POSITION.y + 0x100000),
                50,
                100
            ))
        );
        assert!(mine.removed);
    }
}

#[test]
fn unprotected_world_boundary_dud_emits_ten_smoke_sparks_from_thirty_113c_draws() {
    let mut mine = MineState::new(profile(), 0);
    mine.triggered = 1;
    let mut host = Host::new(1);
    let mut expected = host.random;
    expected.next_u32(GameRandomStream::State1138);
    //4526e9..742: each smkdrk40 packet is built from its own three draws.
    let mut particles = [FireParticle { words: [0; 7] }; 10];
    for particle in &mut particles {
        let mut draw = || (expected.next_u32(GameRandomStream::State113c) & 0xffff) as i32;
        let (x, y) = (draw() - 0x8000, draw() - 0x8000);
        let phase_delta = draw() / 200 + 0x20c;
        particle.words = [0x6ff00, POSITION.x, POSITION.y, x, y, 0x281, phase_delta];
    }
    assert_eq!(
        mine.advance_event(
            MineEnvironment {
                duds_enabled: true,
                ..environment()
            },
            &mut host
        ),
        Ok(MineEvent::Dud)
    );
    assert_eq!(
        (mine.fuse_ms, mine.triggered, mine.trigger_radius, mine.dud),
        (0, 0, 0, 1)
    );
    assert_eq!(host.last_radius, 110);
    assert_eq!(host.random, expected);
    assert_eq!(*host.particles, particles);
    assert!(
        host.particles
            .iter()
            .all(|p| (0x20c..0x20c + 328).contains(&p.words[6]))
    );
    assert_eq!(&host.log[..3], &[2, 1, 0x3a]);
    assert_eq!(&host.log[3..], &[9; 10]);
    assert_eq!(host.last_blast, None);
    assert!(!mine.removed);
}

#[test]
fn direct_hit_uses_only_exact_six_or_eight_without_inventing_a_trigger() {
    for kind in [0, 1, 5, 6, 8, 0x10006, u32::MAX] {
        let mut mine = MineState::new(profile(), 1);
        mine.after_direct_hit(kind);
        assert_eq!(mine.triggered, 0);
        assert_eq!(mine.forced, u32::from(matches!(kind, 6 | 8)));
        assert_eq!(mine.fuse_ms, if matches!(kind, 6 | 8) { 3000 } else { 20 });
    }
}

#[test]
fn forced_mine_expiry_still_spends_a_ticket_and_short_circuits_the_extra_probe() {
    let mut mine = MineState::new(profile(), 0);
    mine.triggered = 1;
    mine.forced = 1;
    let mut host = Host::new(1);
    assert!(matches!(
        mine.advance_event(
            MineEnvironment {
                duds_enabled: true,
                ..environment()
            },
            &mut host
        ),
        Ok(MineEvent::Blast { .. })
    ));
    assert_eq!(host.log, [2, 3]);
}

#[test]
fn expiry_blast_precedes_boundary_removal_but_late_requested_blast_does_not() {
    let below = MineEnvironment {
        position: GroundPosition::new(0, 1000 << 16),
        detonation_requested: true,
        ..environment()
    };
    let mut requested = MineState::new(profile(), 1);
    let mut host = Host::new(0);
    assert_eq!(
        requested.advance_event(below, &mut host),
        Ok(MineEvent::RemovedBelowBoundary)
    );
    assert_eq!(host.last_blast, None);
    let mut expired = MineState::new(profile(), 1);
    expired.triggered = 1;
    assert!(matches!(
        expired.advance_event(below, &mut host),
        Ok(MineEvent::Blast { .. })
    ));
}

#[test]
fn wet_mine_pauses_fuse_and_keeps_effect_draws_on_tick_visits_and_mask_latched_once() {
    let mut mine = MineState::new(profile(), 1);
    mine.triggered = 1;
    let mut host = Host::new(0);
    let mut expected = host.random;
    for step in 1..=8 {
        assert_eq!(
            mine.advance_event(
                MineEnvironment {
                    wet: true,
                    ..environment()
                },
                &mut host
            ),
            Ok(MineEvent::None)
        );
        if step % 4 == 0 {
            expected.next_u32(GameRandomStream::State113c);
        }
        assert_eq!(host.random, expected);
        assert_eq!(mine.fuse_ms, 20);
    }
    assert_eq!(host.collision_mask, 0x400000);
    assert_eq!(host.log.iter().filter(|&&call| call == 6).count(), 1);
}

#[test]
fn shared_dud_deck_draws_without_replacement_and_recycles_in_dealt_order() {
    assert!(MineDudDeck::new(&[]).is_none());
    assert!(MineDudDeck::new(&[0; 17]).is_none());
    let mut deck = MineDudDeck::new(&[0, 0, 0, 0, 0, 1]).unwrap();
    let mut random = GameRandomStreams::new(42);
    let mut expected = random;
    for _ in 0..3 {
        let mut duds = 0;
        for _ in 0..6 {
            duds += deck.draw(&mut random);
            expected.next_u32(GameRandomStream::State1138);
        }
        assert_eq!(duds, 1);
        assert_eq!(deck.available().1, 6);
        assert_eq!(deck.dealt().1, 0);
        assert_eq!(random, expected);
    }
}

#[test]
fn synchronous_blast_work_precedes_the_next_mines_ticket_draw() {
    let mut first = MineState::new(profile(), 1);
    first.triggered = 1;
    let mut second = first;
    let mut host = Host::new(0);
    host.blast_draws = 1;
    let mut expected = host.random;
    for _ in 0..4 {
        expected.next_u32(GameRandomStream::State1138);
    }
    assert!(matches!(
        first.advance_event(environment(), &mut host),
        Ok(MineEvent::Blast { .. })
    ));
    assert!(matches!(
        second.advance_event(environment(), &mut host),
        Ok(MineEvent::Blast { .. })
    ));
    assert_eq!(host.log, [2, 1, 3, 2, 1, 3]);
    assert_eq!(host.random, expected);
}

#[test]
fn fallible_candidate_and_blast_callbacks_propagate_to_the_owner_transaction() {
    for failure in [1, 3] {
        let mut mine = MineState::new(profile(), 1);
        mine.triggered = 1;
        let mut host = Host::new(0);
        host.failure = failure;
        assert!(mine.advance_event(environment(), &mut host).is_err());
        assert!(!mine.removed);
        assert_eq!(host.last_blast, None);
    }
}
