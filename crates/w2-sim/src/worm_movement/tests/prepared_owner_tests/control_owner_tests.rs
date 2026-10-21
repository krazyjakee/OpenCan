//! Synthetic selected-control owner checks; not full event-prefix/tick traces.
//! Geometry is the explicit prepared pixel profile, not an original holder.

use super::*;
use crate::control_reconcile::ReconcileWords;
use crate::movement_common::{CommonControlError, CommonControlWords};
use crate::provider_phase::ProviderPhaseError;
use crate::test_support::ZERO_RECONCILE;
use crate::worm_movement::prepared::{PreparedControl, PreparedControlError};

const CONTROL_BYTES: usize = 2316 + (516 + crate::worm_movement::MatchToolWords::WORDS) * 4;

fn common_words() -> CommonControlWords {
    CommonControlWords {
        word_1a8: 3,
        word_1ac: 4,
        word_1c4: 0,
        word_1c8: 0,
        word_1d0: 0,
    }
}

fn raw_common_words() -> CommonControlWords {
    CommonControlWords {
        word_1a8: i32::MIN,
        word_1ac: i32::MAX,
        word_1c4: u32::MAX,
        word_1c8: 0x10000,
        word_1d0: 0x87654321,
    }
}

fn reconcile_words() -> ReconcileWords {
    ReconcileWords {
        word_188: 0x547b,
        word_1a4: 1,
    }
}

fn bytes(control: &PreparedControl) -> [u8; CONTROL_BYTES] {
    let mut output = [0; CONTROL_BYTES];
    assert_eq!(control.canonical_len(), CONTROL_BYTES);
    assert_eq!(
        control.encode_canonical(&mut output).unwrap(),
        CONTROL_BYTES
    );
    assert_eq!(&output[..8], b"W2PC\x05\0\0\0");
    output
}

fn assert_retained(
    after: &PreparedControl,
    before: PreparedControl,
    encoded: &[u8; CONTROL_BYTES],
) {
    assert_eq!(*after, before);
    assert_eq!(after.words(), before.words());
    assert_eq!(after.common(), before.common());
    assert_eq!(after.reconcile(), before.reconcile());
    assert_eq!(after.movement().requests(), before.movement().requests());
    assert_eq!(&bytes(after), encoded);
}

fn flat_rows() -> [u8; 64] {
    let mut rows = [0; 64];
    //32 pixels,4 bytes per row; the floor starts at whole-pixel y5.
    rows[20..].fill(0xff);
    rows
}

fn flat_terrain(rows: &[u8; 64]) -> MovementTerrain<'_> {
    MovementTerrain::new(
        MonoMask::new(MaskLayout::packed(32, 16).unwrap(), rows).unwrap(),
        pixel_mask(),
        0,
        0,
    )
}

fn flat_control() -> PreparedControl {
    let mut words = zero_velocity();
    words.body.contact.landing.position.x = 16 * ONE;
    words.control.word_1e4 = 16 * ONE;
    words.control.word_214 = i32::MIN;
    words.control.word_218 = i32::MAX;
    PreparedControl::new(
        owner(words, resources(&[0x25]), 0),
        common_words(),
        reconcile_words(),
    )
}

#[test]
fn opposite_inputs_then_actual_walk_and_no_input_idle_have_exact_phase_and_flat_slope() {
    let rows = flat_rows();
    let terrain = flat_terrain(&rows);
    let mut control = flat_control();
    let initial_pose = control.words().body.contact.landing.position;

    control.step(terrain, &[0x3ff, 0x400]).unwrap();
    assert_eq!(control.words().body.contact.landing.position, initial_pose);
    assert_eq!(control.words().body.contact.landing.entry.word_8c, 0x65);
    assert_eq!(control.words().provider.current.phase_c, 0x51e);
    assert_eq!(control.words().control.word_1e0, 0);
    assert_eq!(
        (control.common().word_1a8, control.common().word_1ac),
        (2, 3)
    );
    assert_eq!(
        (control.words().control.word_1cc, control.common().word_1d0),
        (0, 0)
    );
    assert!(control.movement().requests().is_empty());

    control.step(terrain, &[0x400]).unwrap();
    let walked_pose = GroundPosition::new(16 * ONE + 0x8000, 4 * ONE);
    assert_eq!(control.words().body.contact.landing.position, walked_pose);
    assert_eq!(control.words().body.contact.landing.entry.word_8c, 0x66);
    assert_eq!(control.words().provider.current.resource_8, 0x25);
    assert_eq!(control.words().provider.current.phase_c, 0);
    assert_eq!(control.words().provider.entries[0].phase_c, 0);
    assert_eq!(control.words().control.word_1e0, 0xf5c);
    assert_eq!(control.words().control.word_1e4, 16 * ONE);
    assert_eq!(control.words().body.contact.landing.entry.word_18c, 0);
    assert_eq!(control.reconcile(), &ZERO_RECONCILE);
    assert_eq!(
        (control.common().word_1a8, control.common().word_1ac),
        (1, 2)
    );
    assert_eq!(control.movement().requests().len(), 5);
    assert_eq!(
        control.movement().requests()[2],
        Some(MovementRequest {
            tag: 3,
            words: [0x25, 0, 0]
        })
    );

    control.step(terrain, &[]).unwrap();
    assert_eq!(control.words().body.contact.landing.position, walked_pose);
    assert_eq!(control.words().body.contact.landing.entry.word_8c, 0x65);
    assert_eq!(control.words().provider.current.phase_c, 0x51e);
    assert_eq!(control.words().provider.entries[0].phase_c, 0);
    assert_eq!(control.words().control.word_1e0, 0xf5c);
    assert_eq!(
        (
            control.words().control.word_214,
            control.words().control.word_218
        ),
        (0, 0)
    );
    assert_eq!(control.reconcile(), &ZERO_RECONCILE);
    assert_eq!(
        (control.common().word_1a8, control.common().word_1ac),
        (0, 1)
    );
    assert_eq!(control.movement().requests().len(), 9);
    assert_eq!(
        control.movement().requests()[6],
        Some(MovementRequest {
            tag: 10,
            words: [2, 0, 0]
        })
    );
    assert_eq!(terrain.terrain().rows(), &rows);
    bytes(&control);
}

#[test]
fn input_call_counts_as_first_of_fifty_one_provider_steps_and_launch_uses_actual_coefficients() {
    for (events, vx, vy, resource, cue, banked) in [
        (&[0x405][..], 147469, -255388, 0x1b, 0x19, 1),
        (&[0x406, 0x406][..], -27802, -441490, 0x1e, 0x1f, 0),
    ] {
        let mut control = PreparedControl::new(
            owner(zero_velocity(), all_resources(), 0),
            common_words(),
            reconcile_words(),
        );
        control.step(clear_terrain(), events).unwrap();
        assert_eq!(control.words().body.contact.landing.entry.word_8c, 0x75);
        assert_eq!(control.words().provider.current.phase_c, 0x51e);
        assert_eq!(control.movement().requests().len(), 5);
        for step in 2..=50 {
            control.step(clear_terrain(), &[]).unwrap();
            assert_eq!(control.words().provider.current.phase_c, step * 0x51e);
            assert_eq!(control.words().body.contact.landing.entry.word_8c, 0x75);
        }
        assert_eq!(control.words().provider.current.phase_c, 65500);
        assert_eq!(control.words().body.contact.landing.velocity_x, 0);
        assert_eq!(control.words().body.contact.landing.entry.velocity_y, 0);
        control.step(clear_terrain(), &[]).unwrap();
        assert_eq!(control.words().body.contact.landing.entry.word_8c, 0x76);
        assert_eq!(control.words().body.contact.landing.velocity_x, vx);
        assert_eq!(control.words().body.contact.landing.entry.velocity_y, vy);
        assert_eq!(control.words().provider.current.resource_8, resource);
        assert_eq!(control.words().provider.current.phase_c, 0);
        assert_eq!(control.words().body.contact.response_word_88, 0);
        assert_eq!(control.movement().requests().len(), 13);
        assert_eq!(
            control.movement().requests()[10],
            Some(MovementRequest {
                tag: 9,
                words: [2, cue, banked]
            })
        );
        control.step(clear_terrain(), &[]).unwrap();
        assert_eq!(control.words().provider.current.phase_c, 0x51e);
        assert_eq!(control.words().body.contact.landing.velocity_x, vx);
        assert_eq!(control.words().body.contact.landing.entry.velocity_y, vy);
        assert_eq!(control.movement().requests().len(), 13);
        bytes(&control);
    }
}

#[test]
fn missing_metadata_vertical_fast_provider_and_late_request_errors_retain_complete_owner_bytes() {
    let mut missing = PreparedControl::new(
        owner(zero_velocity(), resources(&[0x18]), 0),
        common_words(),
        reconcile_words(),
    );
    missing.step(clear_terrain(), &[0x405]).unwrap();
    for _ in 2..=50 {
        missing.step(clear_terrain(), &[]).unwrap();
    }
    let raw_reconcile = ReconcileWords {
        word_188: i32::MIN,
        word_1a4: 0x87654321_u32 as i32,
    };
    missing = PreparedControl::new(*missing.movement(), raw_common_words(), raw_reconcile);
    let before = missing;
    let encoded = bytes(&before);
    assert_eq!(
        missing.step(clear_terrain(), &[0x403]),
        Err(PreparedControlError::Movement(WormMovementError::Service(
            MovementPreparedError::Resource(MovementResourceError::MissingResource {
                resource: 0x1b
            })
        )))
    );
    assert_retained(&missing, before, &encoded);

    let mut vertical = PreparedControl::new(
        owner(zero_velocity(), all_resources(), 0),
        common_words(),
        raw_reconcile,
    );
    let before = vertical;
    let encoded = bytes(&before);
    assert_eq!(
        vertical.step(clear_terrain(), &[0x403, 0x401]),
        Err(PreparedControlError::Common(
            CommonControlError::VerticalControlUnavailable { mode: 0x65 }
        ))
    );
    assert_retained(&vertical, before, &encoded);

    let mut words = zero_velocity();
    words.body.contact.landing.entry.word_8c = 0x76;
    words.body.contact.landing.entry.velocity_y = 0x80000;
    words.provider.current.resource_8 = 0x1b;
    let mut fast = PreparedControl::new(
        owner(words, all_resources(), 0),
        raw_common_words(),
        raw_reconcile,
    );
    let before = fast;
    let encoded = bytes(&before);
    assert_eq!(
        fast.step(clear_terrain(), &[0x403]),
        Err(PreparedControlError::Movement(
            WormMovementError::FastFallContinuation
        ))
    );
    assert_retained(&fast, before, &encoded);

    let mut words = zero_velocity();
    words.provider.current.divisor_18 = 0;
    let mut provider = PreparedControl::new(
        owner(words, all_resources(), 0),
        raw_common_words(),
        raw_reconcile,
    );
    let before = provider;
    let encoded = bytes(&before);
    assert_eq!(
        provider.step(clear_terrain(), &[0x403]),
        Err(PreparedControlError::Provider(
            ProviderPhaseError::IntegerDivideByZero
        ))
    );
    assert_retained(&provider, before, &encoded);

    let mut words = zero_velocity();
    words.body.contact.landing.entry.velocity_y = 0x70000;
    let mut requests = owner(words, all_resources(), 0);
    windup(&mut requests, &[MovementAction::Event(0x405)]);
    requests
        .execute(clear_terrain(), &[MovementAction::Control])
        .unwrap();
    requests
        .execute(clear_terrain(), &[MovementAction::Control; 25])
        .unwrap();
    assert_eq!(requests.requests().len(), 63);
    assert_eq!(
        requests.words().body.contact.landing.entry.velocity_y,
        203364
    );
    let mut full = PreparedControl::new(requests, raw_common_words(), raw_reconcile);
    let before = full;
    let encoded = bytes(&before);
    assert_eq!(
        full.step(clear_terrain(), &[0x403]),
        Err(PreparedControlError::Movement(WormMovementError::Service(
            MovementPreparedError::RequestsFull
        )))
    );
    assert_retained(&full, before, &encoded);
}

#[test]
fn identical_owned_inputs_encode_equal_bytes_with_explicit_final_values_and_atomic_short_output() {
    let rows = flat_rows();
    let terrain = flat_terrain(&rows);
    let initial = flat_control();
    let mut first = initial;
    let mut second = initial;
    for events in [&[0x3ff, 0x400][..], &[0x400][..], &[][..]] {
        first.step(terrain, events).unwrap();
        second.step(terrain, events).unwrap();
        assert_eq!(bytes(&first), bytes(&second));
    }
    assert_eq!(first.words().body.contact.landing.entry.word_8c, 0x65);
    assert_eq!(first.words().provider.current.phase_c, 0x51e);
    assert_eq!(
        first.words().body.contact.landing.position,
        GroundPosition::new(16 * ONE + 0x8000, 4 * ONE)
    );
    assert_eq!(first.movement().requests().len(), 9);
    let encoded = bytes(&first);
    let expected_tail = [0_u32, 1, 0, 0, 0, 0, 0];
    for (index, value) in expected_tail.into_iter().enumerate() {
        let start = CONTROL_BYTES - (516 + crate::worm_movement::MatchToolWords::WORDS) * 4 - 60
            + index * 4;
        assert_eq!(&encoded[start..start + 4], &value.to_le_bytes());
    }
    // Seven combat words follow the seven common/reconcile words in W2PC5;
    // the retained constraint and tool words precede health, whose final word records the absent health payload.
    for (index, value) in first.combat().words().into_iter().enumerate() {
        let start = CONTROL_BYTES - (516 + crate::worm_movement::MatchToolWords::WORDS) * 4 - 32
            + index * 4;
        assert_eq!(&encoded[start..start + 4], &value.to_le_bytes());
    }
    assert_eq!(&encoded[CONTROL_BYTES - 4..], &0_u32.to_le_bytes());
    let mut short = [0xa5; CONTROL_BYTES - 1];
    assert!(first.encode_canonical(&mut short).is_err());
    assert_eq!(short, [0xa5; CONTROL_BYTES - 1]);
    assert_eq!(first, second);
    assert_eq!(terrain.terrain().rows(), &rows);
}
