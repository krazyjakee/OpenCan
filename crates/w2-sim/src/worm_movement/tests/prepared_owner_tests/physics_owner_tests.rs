//! Real immutable pixel contacts through the prepared registry/control owner.
//! Synthetic supplied words/geometry do not establish original match cadence,
//! a banked holder profile, physical key input or default force coefficients.

use super::*;
use crate::control_reconcile::ReconcileWords;
use crate::dry_motion_update::{
    DryMotionError, DryMotionOutcome, DryMotionProgress, DryMotionRegistryWords, DryMotionSkip,
};
use crate::movement_common::CommonControlWords;
use crate::movement_contact::MovementContactError;
use crate::random::{GameRandomStates, GameRandomStreams};
use crate::test_support::ZERO_RECONCILE;
use crate::worm_movement::prepared::{MovementTerrainBody, PreparedControl, PreparedControlError};

const PHYSICS_OWNER_BYTES: usize = 2316 + (516 + crate::worm_movement::MatchToolWords::WORDS) * 4;

fn canonical_owner(control: &PreparedControl) -> [u8; PHYSICS_OWNER_BYTES] {
    let mut output = [0; PHYSICS_OWNER_BYTES];
    assert_eq!(control.canonical_len(), PHYSICS_OWNER_BYTES);
    assert_eq!(
        control.encode_canonical(&mut output).unwrap(),
        PHYSICS_OWNER_BYTES
    );
    output
}

fn input_words() -> CommonControlWords {
    CommonControlWords {
        word_1a8: 3,
        word_1ac: 4,
        word_1c4: 0,
        word_1c8: 0,
        word_1d0: 0,
    }
}

fn raw_input_words() -> CommonControlWords {
    CommonControlWords {
        word_1a8: i32::MIN,
        word_1ac: i32::MAX,
        word_1c4: u32::MAX,
        word_1c8: 0x10000,
        word_1d0: 0x87654321,
    }
}

fn explicit_random() -> GameRandomStreams {
    GameRandomStreams::from_states(GameRandomStates {
        state_30c8: 0xfeedbeef,
        state_113c: 0x87654321,
        state_1138: 0,
    })
}

fn terrain_body() -> MovementTerrainBody {
    // Separate supplied domains happen to have the same number in this fixture.
    MovementTerrainBody {
        category: 18,
        class_word_50: 18,
        velocity: MotionVelocity { x: 0, y: 0 },
    }
}

fn registry(visit: i32) -> DryMotionRegistryWords {
    DryMotionRegistryWords {
        word_330: visit,
        waterline_334: 100,
        word_338: 0,
        word_33c: 0,
        slot_index: 0,
        accepted_counter_268: visit as u32,
        context_9d1d: 0x85,
    }
}

fn pixel_terrain(rows: &[u8; 64]) -> MovementTerrain<'_> {
    MovementTerrain::new(
        MonoMask::new(MaskLayout::packed(32, 16).unwrap(), rows).unwrap(),
        pixel_mask(),
        0,
        0,
    )
}

fn collision_words(mode: u32, vy: i32) -> WormMovementWords {
    let mut words = zero_velocity();
    words.body.contact.landing.entry.word_8c = mode;
    words.body.contact.landing.entry.word_78 = if mode == 0x76 { 11 } else { 9 };
    words.body.contact.response_word_88 = if mode == 0x76 { 0 } else { 1 };
    words.body.contact.landing.position = GroundPosition::new(16 * ONE, 4 * ONE);
    words.body.contact.landing.entry.velocity_y = vy;
    words.body.contact.landing.angular_velocity_e0 = 0;
    words.body.contact.landing.wake_f4 = 0;
    words.body.contact.landing.word_224 = 0x12345678;
    words.body.contact.landing.word_228 = u32::MAX;
    words.body.contact.landing.entry.word_22c = 0x80000000;
    // Explicit zero angular coupling isolates the contact/control composition;
    // it is a supported raw input, not an inferred live coefficient/default.
    words.body.word_98 = 0;
    words.provider.current.resource_8 = if mode == 0x76 { 0x1b } else { 0x2e };
    words.control.word_214 = 0x12345678;
    words.control.word_218 = 0x87654321_u32 as i32;
    words
}

#[test]
fn pixel_ceiling_draws_once_then_real_control_idle_retains_provider_across_followup_visit() {
    let mut rows = [0_u8; 64];
    rows[8..12].fill(0xff); // Full-width ceiling at y2.
    let terrain = pixel_terrain(&rows);
    for mode in [0x76, 0x7b] {
        let words = collision_words(mode, -3 * ONE);
        let resource = words.provider.current.resource_8;
        let mut control = PreparedControl::new(
            owner(words, resources(&[resource]), 0),
            input_words(),
            ReconcileWords {
                word_188: 0x547b,
                word_1a4: 0,
            },
        );
        let mut random = explicit_random();
        let initial_random = random.states();
        assert_eq!(
            terrain.contact(words.body.contact.landing.position),
            Ok(false)
        );
        assert_eq!(
            terrain.contact(GroundPosition::new(16 * ONE, 2 * ONE)),
            Ok(true)
        );
        assert_eq!(
            control.registry_step(terrain, terrain_body(), registry(0), &mut random),
            Ok(DryMotionOutcome::Updated(DryMotionProgress {
                sweeps: 2,
                responses: 1,
                remaining: 0
            }))
        );
        assert_eq!(
            control.words().body.contact.landing.position,
            GroundPosition::new(16 * ONE, 3 * ONE)
        );
        assert_eq!(
            (
                control.words().body.contact.landing.velocity_x,
                control.words().body.contact.landing.entry.velocity_y
            ),
            (0, 0)
        );
        assert_eq!(control.words().body.contact.landing.entry.word_8c, mode);
        assert_eq!(control.words().body.contact.landing.wake_f4, 1);
        assert_eq!(control.words().provider.current.phase_c, 0);
        assert_eq!(
            control.movement().requests(),
            &[Some(MovementRequest {
                tag: 9,
                words: [2, 0x28, 1]
            })]
        );
        assert_eq!(
            random.states(),
            GameRandomStates {
                state_1138: 0x3c6ef35f,
                ..initial_random
            }
        );

        control.step(terrain, &[]).unwrap();
        assert_eq!(control.words().body.contact.landing.entry.word_8c, 0x65);
        assert_eq!(control.words().body.contact.response_word_88, 1);
        assert_eq!(control.words().provider.current.resource_8, resource);
        assert_eq!(control.words().provider.current.phase_c, 0x51e);
        assert_eq!(
            (
                control.words().control.word_214,
                control.words().control.word_218
            ),
            (0, 0)
        );
        assert_eq!(
            (control.common().word_1a8, control.common().word_1ac),
            (2, 3)
        );
        // Leaving76 also removes/reinserts category11 as category9. The7b
        // fixture already has category9 and skips those two real requests.
        let category_requests = if mode == 0x76 { 2 } else { 0 };
        assert_eq!(control.movement().requests().len(), 5 + category_requests);
        assert_eq!(
            control.movement().requests()[2 + category_requests],
            Some(MovementRequest {
                tag: 10,
                words: [2, 0, 0]
            })
        );
        let before_visit = control;
        let encoded = canonical_owner(&before_visit);
        let before_random = random;
        assert_eq!(
            control.registry_step(terrain, terrain_body(), registry(1), &mut random),
            Ok(DryMotionOutcome::Skipped(DryMotionSkip::Sleeping))
        );
        assert_eq!(control, before_visit);
        assert_eq!(canonical_owner(&control), encoded);
        assert_eq!(random, before_random);
        control.step(terrain, &[]).unwrap();
        assert_eq!(control.words().provider.current.phase_c, 0xa3c);
        assert_eq!(
            control.words().body.contact.landing.position,
            GroundPosition::new(16 * ONE, 3 * ONE)
        );
        assert_eq!(control.movement().requests().len(), 5 + category_requests);
        assert_eq!(random, before_random);
    }
    assert_eq!(terrain.terrain().rows(), &rows);
}

#[test]
fn real_floor_landing_keeps_impact_snap_and_control_owns_fifty_one_animation_visits() {
    let mut rows = [0_u8; 64];
    rows[32..].fill(0xff); // Floor starts at y8.
    let terrain = pixel_terrain(&rows);
    let words = collision_words(0x76, 4 * ONE);
    let mut control = PreparedControl::new(
        owner(words, resources(&[0x1b, 0x1f]), 0),
        input_words(),
        ReconcileWords {
            word_188: 0x547b,
            word_1a4: 1,
        },
    );
    let mut random = explicit_random();
    let initial_random = random;
    assert_eq!(
        terrain.contact(words.body.contact.landing.position),
        Ok(false)
    );
    assert_eq!(
        control.registry_step(terrain, terrain_body(), registry(0), &mut random),
        Ok(DryMotionOutcome::Updated(DryMotionProgress {
            sweeps: 2,
            responses: 1,
            remaining: 0
        }))
    );
    let landing_pose = GroundPosition::new(16 * ONE, 7 * ONE + 0xffff);
    assert_eq!(control.words().body.contact.landing.position, landing_pose);
    assert_eq!(
        terrain.contact(GroundPosition {
            y: landing_pose.y + ONE,
            ..landing_pose
        }),
        Ok(true)
    );
    assert_eq!(control.words().body.contact.landing.entry.word_8c, 0x77);
    assert_eq!(control.words().body.contact.response_word_88, 1);
    assert_eq!(control.words().provider.current.resource_8, 0x1f);
    assert_eq!(control.words().provider.current.phase_c, 0);
    assert_eq!(
        (
            control.words().provider.pending_tail_1c,
            control.words().provider.cursor_20
        ),
        (1, 1)
    );
    assert_eq!(control.movement().requests().len(), 7);
    assert_eq!(control.words().body.contact.landing.wake_f4, 1);
    assert_eq!(random, initial_random);
    for visit in 1..=51 {
        let outcome = control
            .registry_step(terrain, terrain_body(), registry(visit), &mut random)
            .unwrap();
        if visit % 13 == 0 {
            assert_eq!(
                outcome,
                DryMotionOutcome::Updated(DryMotionProgress {
                    sweeps: 1,
                    responses: 0,
                    remaining: 0
                })
            );
        } else {
            assert_eq!(outcome, DryMotionOutcome::Skipped(DryMotionSkip::Sleeping));
        }
        assert_eq!(
            control.words().provider.current.phase_c,
            (visit as u32 - 1) * 0x51e
        );
        control.step(terrain, &[]).unwrap();
        assert_eq!(
            control.words().provider.current.phase_c,
            visit as u32 * 0x51e
        );
        assert_eq!(control.words().body.contact.landing.position, landing_pose);
        assert_eq!(
            control.words().body.contact.landing.entry.word_8c,
            if visit == 51 { 0x65 } else { 0x77 }
        );
        assert_eq!(control.reconcile(), &ZERO_RECONCILE);
        assert_eq!(control.words().body.contact.landing.entry.word_18c, 0);
        assert_eq!(random, initial_random);
    }
    assert_eq!(control.words().provider.current.phase_c, 66810);
    assert_eq!(control.movement().requests().len(), 11);
    assert_eq!(
        (
            control.words().control.word_214,
            control.words().control.word_218
        ),
        (0, 0)
    );
    assert_eq!(terrain.terrain().rows(), &rows);
    canonical_owner(&control);
}

#[test]
fn pixel_discovered_late_metadata_and_after_rng_voice_failures_retain_whole_owner() {
    let mut floor_rows = [0_u8; 64];
    floor_rows[32..].fill(0xff);
    let floor = pixel_terrain(&floor_rows);
    let raw_reconcile = ReconcileWords {
        word_188: i32::MIN,
        word_1a4: 0x87654321_u32 as i32,
    };
    let mut missing = PreparedControl::new(
        owner(collision_words(0x76, 4 * ONE), resources(&[0x1b]), 0),
        raw_input_words(),
        raw_reconcile,
    );
    let before = missing;
    let encoded = canonical_owner(&before);
    let mut random = explicit_random();
    let before_random = random;
    assert_eq!(
        missing.registry_step(floor, terrain_body(), registry(0), &mut random),
        Err(PreparedControlError::Physics(
            DryMotionError::MovementContact(MovementContactError::Entry(
                MovementPreparedError::Resource(MovementResourceError::MissingResource {
                    resource: 0x1f
                })
            ))
        ))
    );
    assert_eq!(missing, before);
    assert_eq!(canonical_owner(&missing), encoded);
    assert_eq!(random.states(), before_random.states());

    let mut ceiling_rows = [0_u8; 64];
    ceiling_rows[8..12].fill(0xff);
    let ceiling = pixel_terrain(&ceiling_rows);
    let mut words = zero_velocity();
    words.body.contact.landing.entry.word_8c = 0x76;
    words.body.contact.response_word_88 = 0;
    words.body.contact.landing.entry.velocity_y = ONE;
    words.provider.current.resource_8 = 0x1b;
    words.provider.pending_tail_1c = 15;
    words.provider.cursor_20 = 0;
    // Actual full-ring control skips metadata lookup, retaining64 real requests.
    let mut full = owner(words, resources(&[]), 0);
    full.execute(clear_terrain(), &[MovementAction::Control; 32])
        .unwrap();
    assert_eq!(full.requests().len(), 64);
    let mut supplied_actor = *full.words();
    supplied_actor.body.contact.landing.position = GroundPosition::new(16 * ONE, 4 * ONE);
    supplied_actor.body.contact.landing.entry.velocity_y = -3 * ONE;
    supplied_actor.body.contact.landing.wake_f4 = 0;
    supplied_actor.body.word_98 = 0;
    // Supply a new authoritative actor snapshot; discovery still uses pixels.
    full.transact(&mut supplied_actor, ceiling, |_, _| {
        Ok::<(), MovementPreparedError>(())
    })
    .unwrap();
    let mut failed_voice = PreparedControl::new(full, raw_input_words(), raw_reconcile);
    let before = failed_voice;
    let encoded = canonical_owner(&before);
    let mut random = explicit_random();
    let before_random = random;
    assert_eq!(
        failed_voice.registry_step(ceiling, terrain_body(), registry(0), &mut random),
        Err(PreparedControlError::Physics(
            DryMotionError::MovementContact(MovementContactError::Voice(
                MovementPreparedError::RequestsFull
            ))
        ))
    );
    assert_eq!(failed_voice, before);
    assert_eq!(failed_voice.movement().requests().len(), 64);
    assert_eq!(canonical_owner(&failed_voice), encoded);
    assert_eq!(random.states(), before_random.states());
    assert_eq!(floor.terrain().rows(), &floor_rows);
    assert_eq!(ceiling.terrain().rows(), &ceiling_rows);
}
