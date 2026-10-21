mod water_tests;
use super::*;
use crate::body_contact::BodyContactParameters;
use crate::worm_landing::{WormLandingServices, WormLandingWords};
use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Observation {
    Prepare(DryMotionWords),
    Query(DryMotionWords, GroundPosition),
    Accept(WormLandingWords, GroundPosition),
    Water(WaterMotionEvent, DryMotionWords),
}

struct Services {
    observations: [Option<Observation>; 256],
    count: usize,
    query_count: usize,
    answers: [Option<u8>; 8],
    acceptance: [Result<u32, &'static str>; 4],
    acceptance_count: usize,
    prepare_error: bool,
    query_error: Option<usize>,
    entry_count: usize,
    pair_velocity: Option<i32>,
    contact_velocities: [MotionVelocity; 2],
    stores: usize,
}

impl Services {
    fn new() -> Self {
        Self {
            observations: [None; 256],
            count: 0,
            query_count: 0,
            answers: [None; 8],
            acceptance: [Ok(1); 4],
            acceptance_count: 0,
            prepare_error: false,
            query_error: None,
            entry_count: 0,
            pair_velocity: None,
            contact_velocities: [
                MotionVelocity { x: 0x6665, y: 0 },
                MotionVelocity::new(ONE as i32, 0),
            ],
            stores: 0,
        }
    }

    fn record(&mut self, observation: Observation) {
        self.observations[self.count] = Some(observation);
        self.count += 1;
    }

    fn at(&self, index: usize) -> Observation {
        self.observations[index].unwrap()
    }

    fn entry(&mut self) -> Result<(), &'static str> {
        self.entry_count += 1;
        Ok(())
    }
}

impl WormStateEntryServices for Services {
    type Error = &'static str;
    fn get_sprite_pair(&mut self, actor: &WormStateEntryWords) -> Result<[u32; 2], Self::Error> {
        self.pair_velocity = Some(actor.velocity_y);
        self.entry_count += 1;
        Ok([0, u32::MAX])
    }
    fn clear_sprite(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.entry()
    }
    fn push_sprite(&mut self, _: &WormStateEntryWords, _: u32) -> Result<(), Self::Error> {
        self.entry()
    }
    fn remove_registry(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.entry()
    }
    fn insert_registry(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.entry()
    }
    fn free_word(&mut self, _: &WormStateEntryWords, _: u32) -> Result<(), Self::Error> {
        self.entry()
    }
    fn register_state(
        &mut self,
        _: &WormStateEntryWords,
        _: [u32; 2],
        _: u32,
    ) -> Result<(), Self::Error> {
        self.entry()
    }
    fn state_flag(
        &mut self,
        _: &WormStateEntryWords,
        _: [u32; 2],
        _: u32,
    ) -> Result<u32, Self::Error> {
        self.entry_count += 1;
        Ok(0xdead_beef)
    }
}

impl WormLandingServices for Services {
    fn accept_position(
        &mut self,
        actor: &WormLandingWords,
        requested: GroundPosition,
    ) -> Result<u32, Self::Error> {
        self.record(Observation::Accept(*actor, requested));
        let index = self.acceptance_count;
        self.acceptance_count += 1;
        self.acceptance[index]
    }
}

impl DryMotionServices for Services {
    type Contact = u8;
    fn prepare_contacts(&mut self, actor: &DryMotionWords) -> Result<(), Self::Error> {
        self.record(Observation::Prepare(*actor));
        if self.prepare_error {
            Err("prepare stopped")
        } else {
            Ok(())
        }
    }
    fn query_contact(
        &mut self,
        actor: &DryMotionWords,
        requested: GroundPosition,
    ) -> Result<Option<u8>, Self::Error> {
        self.record(Observation::Query(*actor, requested));
        let index = self.query_count;
        self.query_count += 1;
        if self.query_error == Some(index) {
            Err("query stopped")
        } else {
            Ok(self.answers.get(index).copied().flatten())
        }
    }
    fn contact_velocity(&self, contact: u8) -> MotionVelocity {
        self.contact_velocities[usize::from(contact)]
    }
    fn set_contact_velocity(&mut self, contact: u8, velocity: MotionVelocity) {
        self.contact_velocities[usize::from(contact)] = velocity;
        self.stores += 1;
    }
}

fn actor() -> DryMotionWords {
    DryMotionWords {
        contact: WormContactWords {
            landing: WormLandingWords {
                entry: WormStateEntryWords {
                    word_78: 9,
                    word_8c: 0x7b,
                    word_a0: ONE,
                    word_104: 0,
                    word_130: u32::MAX,
                    word_134: 0x1234_5678,
                    word_138: 0x9abc_def0,
                    word_154: 0x8000_0000,
                    word_18c: 0x7654_3210,
                    word_210: 0x8765_4321,
                    word_22c: u32::MAX,
                    word_2a0: 0,
                    velocity_y: 0,
                },
                position: GroundPosition { x: 0, y: 0 },
                velocity_x: 0,
                angle_d4: 0xfedc_ba98,
                angular_velocity_e0: 42,
                wake_f4: 0,
                word_224: 0x8000_0000,
                word_228: 0xdead_beef,
            },
            parameters: BodyContactParameters {
                horizontal_scale: ONE as i32,
                vertical_scale: ONE as i32,
                tangent_scale: ONE as i32,
            },
            response_word_88: 1,
            contact_velocity: MotionVelocity { x: 123, y: -456 },
            word_19c: 0,
            word_1a0: 0x8000_0000,
        },
        word_84: 0x8000_0001,
        word_90: 0,
        word_98: 0,
        word_a4: ONE as i32,
        word_a8: ONE as i32,
        word_7c: 0x100,
        word_128: 0x8000_1234,
        word_f8: 0,
        word_fc: 0,
        word_100: 0,
    }
}

fn registry() -> DryMotionRegistryWords {
    DryMotionRegistryWords {
        word_330: 1,
        waterline_334: 64,
        word_338: 0,
        word_33c: 0,
        slot_index: 0,
        accepted_counter_268: 100,
        context_9d1d: 0x85,
    }
}

#[test]
fn kamikaze_disabled_and_held_bodies_skip_the_shared_physics_without_clearing_words() {
    for disabled in [true, false] {
        let mut words = actor();
        words.contact.landing.entry.word_8c = 0x6d;
        words.word_84 = if disabled { 0 } else { 1 };
        words.word_90 = 1;
        words.word_fc = 0x12345678;
        words.word_100 = 0x87654321;
        words.contact.landing.wake_f4 = 0x10000;
        let before = words;
        let mut services = Services::new();
        let result = motion_update_routed(
            &mut words,
            registry(),
            &mut services,
            None,
            None,
            |_, _, _, _| panic!("disabled/held Kami cannot enter a contact callback"),
        )
        .unwrap();
        assert_eq!(
            result,
            DryMotionOutcome::Skipped(if disabled {
                DryMotionSkip::Disabled
            } else {
                DryMotionSkip::Held
            })
        );
        assert_eq!(words, before);
        assert_eq!(services.count, 0);
    }
}

#[test]
fn profile_guards_reject_full_word_aliases_and_wet_positions_before_effects() {
    for (offset, word) in [
        (0x8c, 0x1_007b),
        (0x88, 0),
        (0x88, 0x1_0001),
        (0x104, 1),
        (0x2a0, u32::MAX),
        (0xf8, 0x8000_0000),
    ] {
        let mut words = actor();
        match offset {
            0x8c => words.contact.landing.entry.word_8c = word,
            0x88 => words.contact.response_word_88 = word,
            0x104 => words.contact.landing.entry.word_104 = word,
            0x2a0 => words.contact.landing.entry.word_2a0 = word,
            0xf8 => words.word_f8 = word,
            _ => unreachable!(),
        }
        let original = words;
        let mut services = Services::new();
        assert_eq!(
            dry_motion_update(&mut words, registry(), &mut services),
            Err(DryMotionError::UnsupportedWord { offset, word })
        );
        assert_eq!(words, original);
        assert_eq!(services.count, 0);
    }
    for (y, line, accepted) in [
        (-1, -1, true),
        (0xffff, 0, true),
        (0x1_ffff, 0, false),
        (i32::MIN, -32768, true),
        (i32::MAX, 32766, false),
    ] {
        let mut words = actor();
        words.word_7c |= 0x40_0000;
        words.contact.landing.position.y = y;
        words.word_84 = 0;
        let original = words;
        let mut services = Services::new();
        let result = dry_motion_update(
            &mut words,
            DryMotionRegistryWords {
                waterline_334: line,
                ..registry()
            },
            &mut services,
        );
        if accepted {
            assert_eq!(
                result,
                Ok(DryMotionOutcome::Skipped(DryMotionSkip::Disabled))
            );
        } else {
            assert!(matches!(
                result,
                Err(DryMotionError::UnsupportedWaterProfile { .. })
            ));
        }
        assert_eq!(words, original);
        assert_eq!(services.count, 0);
    }
}

#[test]
fn disabled_held_and_sleeping_filters_precede_preparation_and_delta_clears() {
    for skip in [
        DryMotionSkip::Disabled,
        DryMotionSkip::Held,
        DryMotionSkip::Sleeping,
    ] {
        let mut words = actor();
        words.contact.landing.wake_f4 = 0x8000_0000;
        match skip {
            DryMotionSkip::Disabled => {
                words.word_84 = 0;
                words.word_fc = 1;
            }
            DryMotionSkip::Held => {
                words.word_90 = u32::MAX;
                words.word_100 = 1;
            }
            DryMotionSkip::Sleeping => {}
        }
        let original = words;
        let mut services = Services::new();
        assert_eq!(
            dry_motion_update(&mut words, registry(), &mut services),
            Ok(DryMotionOutcome::Skipped(skip))
        );
        assert_eq!(words, original);
        assert_eq!(services.count, 0);
    }
}

#[test]
fn signed_wrapped_periodic_wake_and_old_predicate_words_are_observed_before_clear() {
    let mut words = actor();
    words.contact.landing.wake_f4 = u32::MAX;
    let mut services = Services::new();
    let signed_wrap = DryMotionRegistryWords {
        word_330: i32::MAX,
        slot_index: i32::MAX - 11,
        ..registry()
    };
    dry_motion_update(&mut words, signed_wrap, &mut services).unwrap();
    let Observation::Prepare(prepared) = services.at(0) else {
        panic!("prepare expected")
    };
    assert_eq!(prepared.contact.landing.wake_f4, 0);
    // The wrapped sum is -13; interpreting it as unsigned would not wake.
    assert_eq!(
        signed_wrap.word_330.wrapping_add(signed_wrap.slot_index),
        -13
    );
    for field in 0..3 {
        let mut words = actor();
        words.contact.landing.wake_f4 = 0x8000_0000;
        match field {
            0 => words.word_fc = u32::MAX,
            1 => words.word_100 = 0x8000_0000,
            _ => words.contact.landing.velocity_x = 1,
        }
        let original = words;
        let mut services = Services::new();
        dry_motion_update(&mut words, registry(), &mut services).unwrap();
        let Observation::Prepare(prepared) = services.at(0) else {
            panic!("prepare expected")
        };
        assert_eq!(prepared.contact.landing.wake_f4, 0);
        assert_eq!(prepared.word_fc, original.word_fc);
        assert_eq!(prepared.word_100, original.word_100);
        assert_eq!(words.word_fc, 0);
        assert_eq!(words.word_100, 0);
    }
}

#[test]
fn force_horizontal_query_observes_added_y_but_unscaled_x_and_cleared_deltas() {
    let mut words = actor();
    words.contact.landing.velocity_x = ONE as i32;
    words.word_fc = 17;
    words.word_100 = 9;
    let mut services = Services::new();
    let supplied = DryMotionRegistryWords {
        word_338: ONE as i32,
        word_33c: ONE as i32,
        ..registry()
    };
    dry_motion_update(&mut words, supplied, &mut services).unwrap();
    let Observation::Prepare(prepared) = services.at(0) else {
        panic!("prepare expected")
    };
    assert_eq!((prepared.word_fc, prepared.word_100), (17, 9));
    let Observation::Query(queried, position) = services.at(1) else {
        panic!("horizontal query expected")
    };
    assert_eq!(position, GroundPosition::new(ONE as i32, 0));
    assert_eq!(
        velocity(&queried),
        MotionVelocity::new(ONE as i32, ONE as i32)
    );
    assert_eq!(
        (queried.word_f8, queried.word_fc, queried.word_100),
        (0, 0, 0)
    );
    assert_eq!((queried.word_128, queried.word_7c), (0x8000_1234, 0x100));
    assert_eq!(
        words.contact.landing.position,
        GroundPosition::new(2 * ONE as i32, ONE as i32)
    );
    assert_eq!(words.word_100, 1);
}

#[test]
fn rest_support_query_precedes_y_store_and_blocked_force_still_reaches_tail() {
    let mut words = actor();
    words.word_7c |= 0x40_0000;
    let mut services = Services::new();
    let supplied = DryMotionRegistryWords {
        word_338: ONE as i32,
        waterline_334: 0,
        ..registry()
    };
    dry_motion_update(&mut words, supplied, &mut services).unwrap();
    // Only the initial pose selects 450700's no-op branch. Crossing the
    // supplied line later in this update does not invoke its wet path.
    assert_eq!(words.contact.landing.position.y, ONE as i32);
    let Observation::Query(first, position) = services.at(1) else {
        panic!("support query expected")
    };
    assert_eq!(velocity(&first), MotionVelocity { x: 0, y: 0 });
    assert_eq!(position, GroundPosition::new(0, ONE as i32));
    let Observation::Query(second, position) = services.at(2) else {
        panic!("horizontal query expected")
    };
    assert_eq!(velocity(&second), MotionVelocity::new(0, ONE as i32));
    assert_eq!(position, GroundPosition::new(-(ONE as i32), 0));
    let mut words = actor();
    let mut services = Services::new();
    services.answers[0] = Some(0);
    services.answers[1] = Some(0);
    dry_motion_update(&mut words, supplied, &mut services).unwrap();
    assert_eq!(services.query_count, 2);
    assert_eq!(words.contact.landing.wake_f4, 1);
    assert_eq!(services.stores, 0);
}

#[test]
fn two_edge_three_responses_commit_contacts_and_preserve_unconsumed_fraction() {
    let mut words = actor();
    words.contact.landing.entry.velocity_y = 2 * ONE as i32;
    words.contact.parameters.vertical_scale = -(ONE as i32);
    let mut services = Services::new();
    services.answers[0] = Some(0);
    services.answers[1] = Some(1);
    let outcome = dry_motion_update(&mut words, registry(), &mut services).unwrap();
    assert_eq!(
        outcome,
        DryMotionOutcome::Updated(DryMotionProgress {
            sweeps: 2,
            responses: 2,
            remaining: ONE
        })
    );
    assert_eq!(services.query_count, 2);
    assert_eq!(services.acceptance_count, 4);
    assert_eq!(services.stores, 2);
    assert_eq!(
        services.contact_velocities[0],
        MotionVelocity { x: 0, y: 0 }
    );
    assert_eq!(
        services.contact_velocities[1],
        MotionVelocity::new(ONE as i32, 0)
    );
    assert_eq!(words.contact.landing.entry.word_8c, 0x7b);
    assert_eq!(words.contact.landing.entry.velocity_y, 2 * ONE as i32);
    let Observation::Accept(first, _) = services.at(2) else {
        panic!("landing query expected")
    };
    assert_eq!(first.position.y, 0xffff);
    assert_eq!(first.wake_f4, 0);
}

#[test]
fn hard_landing_finishes_local_second_sweep_and_tail_in_new_mode() {
    let mut words = actor();
    words.contact.landing.entry.velocity_y = ONE as i32;
    let angle = words.contact.landing.angle_d4;
    let mut services = Services::new();
    services.answers[0] = Some(0);
    services.answers[1] = Some(0);
    services.acceptance[0] = Ok(0);
    let target = services.contact_velocities[0];
    let outcome = dry_motion_update(&mut words, registry(), &mut services).unwrap();
    assert_eq!(
        outcome,
        DryMotionOutcome::Updated(DryMotionProgress {
            sweeps: 2,
            responses: 1,
            remaining: 0
        })
    );
    assert_eq!(services.pair_velocity, Some(ONE as i32));
    assert_eq!(services.query_count, 2);
    assert_eq!(services.acceptance_count, 1);
    assert_eq!(services.contact_velocities[0], target);
    assert_eq!(services.stores, 0);
    let Observation::Query(tail, _) = services.at(3) else {
        panic!("tail query expected")
    };
    assert_eq!(tail.contact.landing.entry.word_8c, 0x77);
    assert_eq!(velocity(&tail), MotionVelocity { x: 0, y: 0 });
    assert_eq!(tail.contact.landing.angular_velocity_e0, 0);
    assert_eq!(words.contact.landing.angle_d4, angle);
    assert_eq!(words.contact.landing.wake_f4, 1);
}

#[test]
fn side_contact_yields_after_direct_pose_commit_without_static_fallback() {
    let mut words = actor();
    words.contact.landing.velocity_x = 2 * ONE as i32;
    let original = words;
    let mut services = Services::new();
    services.answers[0] = Some(0);
    let outcome = dry_motion_update(&mut words, registry(), &mut services).unwrap();
    assert_eq!(
        outcome,
        DryMotionOutcome::UnsupportedContact {
            contact: 0,
            raw_edge: 2,
            progress: DryMotionProgress {
                sweeps: 1,
                responses: 0,
                remaining: ONE
            },
        }
    );
    assert_eq!(words.contact.landing.position.x, 0xffff);
    assert_eq!(
        words.contact.landing.word_224,
        original.contact.landing.word_224
    );
    assert_eq!(velocity(&words), velocity(&original));
    assert_eq!(
        words.contact.landing.angular_velocity_e0,
        original.contact.landing.angular_velocity_e0
    );
    assert_eq!(services.acceptance_count, 0);
    assert_eq!(services.entry_count, 0);
    assert_eq!(services.stores, 0);
}

#[test]
fn angular_uses_unclamped_velocity_and_clamp_does_not_change_swept_pose() {
    let mut words = actor();
    words.contact.landing.velocity_x = 33 * ONE as i32;
    words.word_98 = ONE as i32;
    let original = words;
    let expected = angular_motion_words(AngularMotionInput {
        velocity: velocity(&original),
        coefficient_98: original.word_98,
        previous_e0: original.contact.landing.angular_velocity_e0,
        previous_d4: original.contact.landing.angle_d4 as i32,
    })
    .unwrap();
    let clamped = angular_motion_words(AngularMotionInput {
        velocity: MotionVelocity::new(VELOCITY_LIMIT, 0),
        coefficient_98: original.word_98,
        previous_e0: original.contact.landing.angular_velocity_e0,
        previous_d4: original.contact.landing.angle_d4 as i32,
    })
    .unwrap();
    assert_ne!(expected, clamped);
    let mut services = Services::new();
    dry_motion_update(&mut words, registry(), &mut services).unwrap();
    assert_eq!(words.contact.landing.angular_velocity_e0, expected.word_e0);
    assert_eq!(words.contact.landing.angle_d4, expected.word_d4 as u32);
    assert_eq!(words.contact.landing.velocity_x, VELOCITY_LIMIT);
    assert_eq!(words.contact.landing.position.x, 33 * ONE as i32);
    assert_eq!(services.query_count, 33);
}

#[test]
fn errors_preserve_prior_wake_force_sweep_and_prefix_effects() {
    let mut words = actor();
    words.word_fc = 1;
    words.word_100 = 9;
    words.contact.landing.wake_f4 = u32::MAX;
    let mut services = Services::new();
    services.prepare_error = true;
    assert_eq!(
        dry_motion_update(&mut words, registry(), &mut services),
        Err(DryMotionError::Service("prepare stopped"))
    );
    assert_eq!(words.contact.landing.wake_f4, 0);
    assert_eq!((words.word_fc, words.word_100), (1, 9));

    let mut words = actor();
    words.contact.landing.velocity_x = ONE as i32;
    words.contact.landing.entry.velocity_y = 2;
    let mut services = Services::new();
    services.query_error = Some(0);
    assert_eq!(
        dry_motion_update(
            &mut words,
            DryMotionRegistryWords {
                word_338: ONE as i32,
                ..registry()
            },
            &mut services
        ),
        Err(DryMotionError::Service("query stopped"))
    );
    assert_eq!(
        velocity(&words),
        MotionVelocity::new(ONE as i32, ONE as i32 + 2)
    );
    assert_eq!(words.word_100, 0);

    let mut words = actor();
    words.contact.landing.velocity_x = i32::MAX;
    words.contact.landing.position.x = 1;
    let mut services = Services::new();
    assert_eq!(
        dry_motion_update(&mut words, registry(), &mut services),
        Err(DryMotionError::Sweep(MotionStepError::CoordinateOverflow))
    );
    assert_eq!(services.query_count, 0);
    assert_eq!(
        words.contact.landing.position,
        GroundPosition { x: 1, y: 0 }
    );

    let mut words = actor();
    words.word_98 = 1;
    words.contact.landing.velocity_x = 4 * ONE as i32;
    let angular = (
        words.contact.landing.angular_velocity_e0,
        words.contact.landing.angle_d4,
    );
    let mut services = Services::new();
    assert_eq!(
        dry_motion_update(&mut words, registry(), &mut services),
        Err(DryMotionError::Angular(FixedDivError::QuotientOverflow))
    );
    assert_eq!(words.contact.landing.position.x, 4 * ONE as i32);
    assert_eq!(
        (
            words.contact.landing.angular_velocity_e0,
            words.contact.landing.angle_d4
        ),
        angular
    );

    let mut words = actor();
    words.contact.landing.entry.velocity_y = ONE as i32;
    let mut services = Services::new();
    services.answers[0] = Some(0);
    services.acceptance[0] = Err("position stopped");
    assert!(matches!(
        dry_motion_update(&mut words, registry(), &mut services),
        Err(DryMotionError::Contact(_))
    ));
    assert_eq!(words.contact.landing.position.y, 0xffff);
    assert_eq!(words.contact.landing.word_224, 0);
    assert_eq!(words.contact.landing.entry.word_22c, 0);
    assert_eq!(words.contact.landing.entry.velocity_y, ONE as i32);
    assert_eq!(services.stores, 0);

    let mut words = actor();
    let mut services = Services::new();
    services.query_error = Some(0);
    assert_eq!(
        dry_motion_update(&mut words, registry(), &mut services),
        Err(DryMotionError::Service("query stopped"))
    );
    let Observation::Query(tail, _) = services.at(1) else {
        panic!("tail query expected")
    };
    assert_eq!(velocity(&tail), MotionVelocity { x: 0, y: 0 });
    assert_eq!(words.contact.landing.wake_f4, 0);
}

#[test]
fn blast_displaced_actor_sweeps_observed_wide_vector_before_angular_and_tail_clamp() {
    // Actual first-divergent physical7/word9=200 actor displacement. Synthetic
    // contact services stay clear; no force, contact, damage or RNG is invented.
    for sign in [1, -1] {
        let incoming = MotionVelocity::new(sign * 396_668, sign * -4_500_641);
        let mut words = actor();
        words.contact.landing.set_velocity(incoming);
        words.word_98 = ONE as i32;
        let expected = angular_motion_words(AngularMotionInput {
            velocity: incoming,
            coefficient_98: words.word_98,
            previous_e0: words.contact.landing.angular_velocity_e0,
            previous_d4: words.contact.landing.angle_d4 as i32,
        })
        .unwrap();
        let clamped = MotionVelocity::new(
            incoming.x.clamp(-VELOCITY_LIMIT, VELOCITY_LIMIT),
            incoming.y.clamp(-VELOCITY_LIMIT, VELOCITY_LIMIT),
        );
        let wrongly_preclamped = angular_motion_words(AngularMotionInput {
            velocity: clamped,
            coefficient_98: words.word_98,
            previous_e0: words.contact.landing.angular_velocity_e0,
            previous_d4: words.contact.landing.angle_d4 as i32,
        })
        .unwrap();
        assert_ne!(expected, wrongly_preclamped);
        let mut services = Services::new();
        assert_eq!(
            dry_motion_update(&mut words, registry(), &mut services).unwrap(),
            DryMotionOutcome::Updated(DryMotionProgress {
                sweeps: 1,
                responses: 0,
                remaining: 0
            })
        );
        assert_eq!(
            words.contact.landing.position,
            GroundPosition::new(incoming.x, incoming.y)
        );
        assert_eq!(velocity(&words), clamped);
        assert_eq!(
            (
                words.contact.landing.angular_velocity_e0,
                words.contact.landing.angle_d4
            ),
            (expected.word_e0, expected.word_d4 as u32)
        );
        assert!(services.query_count > 64);
        assert!(services.query_count <= crate::motion_step::MAX_BALLISTIC_MOTION_QUERIES);
        let Observation::Query(first, position) = services.at(1) else {
            panic!("first sweep query")
        };
        assert_eq!(velocity(&first), incoming);
        assert_eq!(
            first.contact.landing.position,
            GroundPosition { x: 0, y: 0 }
        );
        assert_eq!(position, GroundPosition::new(0, -sign * ONE as i32));
        assert_eq!(
            (
                services.acceptance_count,
                services.entry_count,
                services.stores
            ),
            (0, 0, 0)
        );
        assert_eq!(words.contact.landing.entry.word_8c, 0x7b);
    }
}

#[test]
fn wide_actor_contact_error_retains_exact_prefix_without_committing_sweep_or_tail() {
    let mut words = actor();
    words.contact.landing.velocity_x = 396_668;
    words.contact.landing.entry.velocity_y = -4_500_641;
    let before = words;
    let mut services = Services::new();
    services.query_error = Some(65);
    assert_eq!(
        dry_motion_update(&mut words, registry(), &mut services),
        Err(DryMotionError::Sweep(MotionStepError::Contact(
            "query stopped"
        )))
    );
    assert_eq!(services.query_count, 66);
    assert_eq!(
        words.contact.landing.position,
        before.contact.landing.position
    );
    assert_eq!(velocity(&words), velocity(&before));
    assert_eq!(
        (
            words.contact.landing.angular_velocity_e0,
            words.contact.landing.angle_d4
        ),
        (
            before.contact.landing.angular_velocity_e0,
            before.contact.landing.angle_d4
        )
    );
    let Observation::Query(last, _) = services.at(66) else {
        panic!("late query retained")
    };
    assert_eq!(velocity(&last), velocity(&before));
    assert_eq!(
        (
            services.acceptance_count,
            services.entry_count,
            services.stores
        ),
        (0, 0, 0)
    );
}
