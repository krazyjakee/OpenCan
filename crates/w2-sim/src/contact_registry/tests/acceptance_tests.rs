//! Synthetic acceptance of immutable contact ordering composed with the real
//! full-word holder and clipped CPU-mask predicates. No category meaning or
//! movement/ceiling response is inferred; all observations remain caller-owned.

use super::*;
use crate::holder_overlap::{WordOverlapError, WordOverlapImage, overlap_words};
use crate::overlap::{MonoStamp, nonzero_overlap};
use crate::terrain::{ClipRect, MaskLayout, MonoMask};

fn word_contact(
    target: MonoMask<'_>,
    actor_mask: MonoMask<'_>,
    dx: i32,
    dy: i32,
) -> Result<bool, WordOverlapError> {
    // Registry deltas are bodyWhole-queryWhole. Actor source placement in the
    // target body's local image is the opposite, with native wrapping negation.
    overlap_words(target, actor_mask, dx.wrapping_neg(), dy.wrapping_neg())
}

fn pixel_contact(
    target: MonoMask<'_>,
    actor_stamp: &MonoStamp<'_>,
    dx: i32,
    dy: i32,
) -> Result<bool, WordOverlapError> {
    Ok(nonzero_overlap(
        &target,
        actor_stamp,
        dx.wrapping_neg(),
        dy.wrapping_neg(),
    ))
}

#[test]
fn physical_holes_category_and_slot_order_choose_first_real_holder_hit() {
    let layout = MaskLayout::aligned(32, 1).unwrap();
    let actor_rows = [1, 0, 0, 0];
    let hit_rows = [1, 0, 0, 0];
    let hole_rows = [2, 0, 0, 0];
    let footprint = MonoMask::new(layout, &actor_rows).unwrap();
    let masks = [
        MonoMask::new(layout, &hole_rows).unwrap(),
        MonoMask::new(layout, &hit_rows).unwrap(),
        MonoMask::new(layout, &hit_rows).unwrap(),
    ];
    assert_eq!((masks[0].get(0, 0), masks[0].get(1, 0)), (0, 1));
    assert_eq!(word_contact(masks[0], footprint, 0, 0), Ok(false));
    assert_eq!(word_contact(masks[1], footprint, 0, 0), Ok(true));
    assert_eq!(word_contact(masks[2], footprint, 0, 0), Ok(true));
    let bodies = [
        body(1, true, 0, 0),
        body(2, true, 0, 0),
        body(3, true, 0, 0),
    ];
    let bodies_before = bodies;
    let first = [None, Some(0), None, Some(2), Some(1)];
    let later = [None, Some(1)];
    let mut table = buckets(&first);
    table[31] = &later;
    let prepared = PreparedContacts::prepare(
        actor(0),
        &bodies,
        &table,
        &[false; 3],
        |_, _, _| -> Result<bool, WordOverlapError> { panic!("No selected baseline category") },
    )
    .unwrap();
    let mut observed = [(usize::MAX, false); 3];
    let mut calls = 0;
    let hit = prepared
        .first_contact(
            GroundPosition { x: 0, y: 0 },
            0x8000_0001,
            |index, dx, dy| {
                let result = word_contact(masks[index], footprint, dx, dy)?;
                observed[calls] = (index, result);
                calls += 1;
                Ok::<_, WordOverlapError>(result)
            },
        )
        .unwrap();
    assert_eq!(hit, Some(2));
    assert_eq!(calls, 2);
    assert_eq!(&observed[..calls], &[(0, false), (2, true)]);
    // A physically lower body index in category31 cannot beat a category0 hit.
    // Within category0, slot3 beats later slot4 although both really overlap.
    calls = 0;
    assert_eq!(
        prepared
            .first_contact(
                GroundPosition { x: 0, y: 0 },
                0x8000_0000,
                |index, dx, dy| {
                    let result = word_contact(masks[index], footprint, dx, dy)?;
                    observed[calls] = (index, result);
                    calls += 1;
                    Ok::<_, WordOverlapError>(result)
                }
            )
            .unwrap(),
        Some(1)
    );
    assert_eq!(calls, 1);
    assert_eq!(observed[0], (1, true));
    assert_eq!(prepared.exclusion_flags(), [false; 3]);
    assert_eq!(bodies, bodies_before);
    assert_eq!(first, [None, Some(0), None, Some(2), Some(1)]);
    assert_eq!(later, [None, Some(1)]);
    assert_eq!(actor_rows, [1, 0, 0, 0]);
    assert_eq!(hit_rows, [1, 0, 0, 0]);
    assert_eq!(hole_rows, [2, 0, 0, 0]);
}

#[test]
fn real_pixel_baseline_self_disabled_and_repeated_slots_share_exclusions() {
    let layout = MaskLayout::packed(2, 1).unwrap();
    let actor_rows = [1];
    let ordinary_rows = [1];
    let baseline_rows = [3];
    let footprint = MonoMask::new(layout, &actor_rows).unwrap();
    let stamp = MonoStamp::new(footprint, 2, 1, 0, 0).unwrap();
    let ordinary = MonoMask::new(layout, &ordinary_rows).unwrap();
    let masks = [
        ordinary,
        ordinary,
        MonoMask::new(layout, &baseline_rows).unwrap(),
        ordinary,
        ordinary,
    ];
    let bodies = [
        body(0, true, 1 << 16, 0),
        body(1, false, 1 << 16, 0),
        body(2, true, 0, 0),
        body(3, true, 1 << 16, 0),
        body(4, true, 2 << 16, 0),
    ];
    let initial = [true; 5];
    let slots = [
        None,
        Some(0),
        Some(1),
        Some(2),
        Some(4),
        None,
        Some(4),
        Some(3),
        Some(3),
    ];
    let table = buckets(&slots);
    let mut baseline_observed = [(usize::MAX, false); 5];
    let mut baseline_calls = 0;
    let prepared =
        PreparedContacts::prepare(actor(1), &bodies, &table, &initial, |index, dx, dy| {
            let result = pixel_contact(masks[index], &stamp, dx, dy)?;
            baseline_observed[baseline_calls] = (index, result);
            baseline_calls += 1;
            Ok::<_, WordOverlapError>(result)
        })
        .unwrap();
    assert_eq!(baseline_calls, 5);
    assert_eq!(
        baseline_observed,
        [(2, true), (4, false), (4, false), (3, false), (3, false)]
    );
    assert_eq!(
        prepared.exclusion_flags(),
        [false, false, true, false, false]
    );
    // Every excluded record would really hit the proposed actor position:
    // self/disabled at x1, and the baseline body's second solid pixel at x1.
    assert_eq!(pixel_contact(masks[0], &stamp, 0, 0), Ok(true));
    assert_eq!(pixel_contact(masks[1], &stamp, 0, 0), Ok(true));
    assert_eq!(pixel_contact(masks[2], &stamp, -1, 0), Ok(true));
    let mut proposed_observed = [(usize::MAX, false); 3];
    let mut proposed_calls = 0;
    let hit = prepared
        .first_contact(GroundPosition { x: 1 << 16, y: 0 }, 1, |index, dx, dy| {
            let result = pixel_contact(masks[index], &stamp, dx, dy)?;
            proposed_observed[proposed_calls] = (index, result);
            proposed_calls += 1;
            Ok::<_, WordOverlapError>(result)
        })
        .unwrap();
    assert_eq!(hit, Some(3));
    assert_eq!(proposed_calls, 3);
    assert_eq!(proposed_observed, [(4, false), (4, false), (3, true)]);
    assert_eq!(initial, [true; 5]);
    assert_eq!(
        prepared.exclusion_flags(),
        [false, false, true, false, false]
    );
    assert_eq!(actor_rows, [1]);
    assert_eq!(ordinary_rows, [1]);
    assert_eq!(baseline_rows, [3]);
}

#[test]
fn edge_ceiling_clip_and_signed_fixed_translation_are_deterministic_and_read_only() {
    let body_rows = [2, 0, 2]; // Solid x1 above/below the empty middle row.
    let full = MonoMask::new(MaskLayout::packed(4, 3).unwrap(), &body_rows).unwrap();
    let clipped_layout = full
        .layout()
        .with_clip(ClipRect {
            left: 1,
            top: 1,
            right: 2,
            bottom: 3,
        })
        .unwrap();
    let clipped = MonoMask::new(clipped_layout, &body_rows).unwrap();
    let actor_rows = [1];
    let footprint = MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &actor_rows).unwrap();
    let stamp = MonoStamp::new(footprint, 1, 1, 0, 0).unwrap();
    let bodies = [body(1, true, 0, 0)];
    let slots = [Some(0)];
    let table = buckets(&slots);
    let prepared = PreparedContacts::prepare(
        actor(0),
        &bodies,
        &table,
        &[false],
        |_, _, _| -> Result<bool, WordOverlapError> { panic!("No baseline category") },
    )
    .unwrap();
    for _ in 0..2 {
        for (x, y, full_hit, clipped_hit) in [
            (1, 0, true, false),
            (1, 1, false, false),
            (1, 2, true, true),
            (1, 3, false, false),
            (4, 0, false, false),
            (-1, 0, false, false),
            (1, -1, false, false),
        ] {
            let position = GroundPosition::new(x << 16, y << 16);
            assert_eq!(
                prepared
                    .first_contact(position, 1, |_, dx, dy| pixel_contact(full, &stamp, dx, dy))
                    .unwrap(),
                full_hit.then_some(0)
            );
            assert_eq!(
                prepared
                    .first_contact(position, 1, |_, dx, dy| pixel_contact(
                        clipped, &stamp, dx, dy
                    ))
                    .unwrap(),
                clipped_hit.then_some(0)
            );
        }
    }
    // Aligned x32 is a real holder-word contact, x0 and touching x64 are not.
    let word_body_rows = [0, 0, 0, 0, 1, 0, 0, 0];
    let word_actor_rows = [1, 0, 0, 0];
    let word_target = MonoMask::new(MaskLayout::aligned(64, 1).unwrap(), &word_body_rows).unwrap();
    let word_actor = MonoMask::new(MaskLayout::aligned(32, 1).unwrap(), &word_actor_rows).unwrap();
    for (x, expected) in [(0, None), (32, Some(0)), (64, None), (-32, None)] {
        assert_eq!(
            prepared
                .first_contact(GroundPosition { x: x << 16, y: 0 }, 1, |_, dx, dy| {
                    word_contact(word_target, word_actor, dx, dy)
                })
                .unwrap(),
            expected
        );
    }
    // Shift each signed word before subtracting: -1 is whole -1 and 0x8000
    // is whole zero. Actor source pixel(1,1) then lands on body pixel(0,0).
    let fractional_body_rows = [1, 0];
    let fractional_actor_rows = [0, 2];
    let small_layout = MaskLayout::packed(2, 2).unwrap();
    let fractional_target = MonoMask::new(small_layout, &fractional_body_rows).unwrap();
    let fractional_stamp = MonoStamp::new(
        MonoMask::new(small_layout, &fractional_actor_rows).unwrap(),
        2,
        2,
        0,
        0,
    )
    .unwrap();
    let fractional_bodies = [body(1, true, 0x8000, 0x8000)];
    let fractional = PreparedContacts::prepare(
        actor(0),
        &fractional_bodies,
        &table,
        &[false],
        |_, _, _| -> Result<bool, WordOverlapError> { panic!("No baseline category") },
    )
    .unwrap();
    for _ in 0..2 {
        assert_eq!(
            fractional
                .first_contact(GroundPosition { x: -1, y: -1 }, 1, |_, dx, dy| {
                    assert_eq!((dx, dy), (1, 1));
                    pixel_contact(fractional_target, &fractional_stamp, dx, dy)
                })
                .unwrap(),
            Some(0)
        );
        assert_eq!(
            fractional
                .first_contact(GroundPosition::new(0x8000, 0x8000), 1, |_, dx, dy| {
                    pixel_contact(fractional_target, &fractional_stamp, dx, dy)
                })
                .unwrap(),
            None
        );
        assert_eq!(
            fractional
                .first_contact(GroundPosition::new(i32::MIN, i32::MAX), 1, |_, dx, dy| {
                    assert_eq!((dx, dy), (32768, -32767));
                    pixel_contact(fractional_target, &fractional_stamp, dx, dy)
                })
                .unwrap(),
            None
        );
    }
    assert_eq!(body_rows, [2, 0, 2]);
    assert_eq!(actor_rows, [1]);
    assert_eq!(word_body_rows, [0, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(word_actor_rows, [1, 0, 0, 0]);
    assert_eq!(fractional_body_rows, [1, 0]);
    assert_eq!(fractional_actor_rows, [0, 2]);
    assert_eq!(prepared.exclusion_flags(), [false]);
    assert_eq!(fractional.exclusion_flags(), [false]);
}

#[test]
fn invalid_capacity_and_real_mask_errors_preflight_and_retain_external_observations() {
    let rows = [1, 0, 0, 0];
    let full = MonoMask::new(MaskLayout::aligned(32, 1).unwrap(), &rows).unwrap();
    let clip = ClipRect {
        left: 1,
        top: 0,
        right: 32,
        bottom: 1,
    };
    let invalid_mask = MonoMask::new(full.layout().with_clip(clip).unwrap(), &rows).unwrap();
    let bodies = [
        body(1, true, 32 << 16, 0),
        body(2, true, 0, 0),
        body(3, true, 0, 0),
    ];
    let slots = [Some(0), Some(1), Some(2)];
    let table = buckets(&slots);
    let masks = [full, invalid_mask, full];
    let initial = [true; 3];
    let mut observed = [None; 3];
    let mut calls = 0;
    let failed = PreparedContacts::prepare(actor(1), &bodies, &table, &initial, |index, dx, dy| {
        let result = word_contact(masks[index], full, dx, dy);
        observed[calls] = Some((index, result));
        calls += 1;
        result
    });
    let mask_error = WordOverlapError::NonFullClip {
        image: WordOverlapImage::Target,
        clip,
    };
    assert!(matches!(failed, Err(ContactRegistryError::Overlap(error)) if error == mask_error));
    assert_eq!(calls, 2);
    assert_eq!(
        observed,
        [Some((0, Ok(false))), Some((1, Err(mask_error))), None]
    );
    assert_eq!(initial, [true; 3]);
    let prepared = PreparedContacts::prepare(
        actor(0),
        &bodies,
        &table,
        &[false; 3],
        |_, _, _| -> Result<bool, WordOverlapError> { panic!("No baseline category") },
    )
    .unwrap();
    observed = [None; 3];
    calls = 0;
    assert_eq!(
        prepared.first_contact(GroundPosition { x: 0, y: 0 }, 1, |index, dx, dy| {
            let result = word_contact(masks[index], full, dx, dy);
            observed[calls] = Some((index, result));
            calls += 1;
            result
        }),
        Err(ContactRegistryError::Overlap(mask_error))
    );
    assert_eq!(calls, 2);
    assert_eq!(
        observed,
        [Some((0, Ok(false))), Some((1, Err(mask_error))), None]
    );
    assert_eq!(prepared.exclusion_flags(), [false; 3]);
    assert_eq!(rows, [1, 0, 0, 0]);
    assert_eq!(
        bodies,
        [
            body(1, true, 32 << 16, 0),
            body(2, true, 0, 0),
            body(3, true, 0, 0)
        ]
    );
    // Even an unselected category and zero-query snapshot preflight all tables.
    let bad = [Some(3)];
    let mut invalid_table = [&[][..]; 32];
    invalid_table[31] = &bad;
    assert!(matches!(
        PreparedContacts::prepare_for_query::<WordOverlapError>(
            actor(0),
            &bodies,
            &invalid_table,
            &[false; 3],
            0,
            |_, _, _| panic!("Invalid reference must precede callbacks")
        ),
        Err(ContactRegistryError::InvalidBucketReference {
            category: 31,
            slot: 0,
            index: 3
        })
    ));
    assert!(matches!(
        PreparedContacts::prepare::<WordOverlapError>(
            actor(0),
            &bodies,
            &table,
            &[],
            |_, _, _| panic!("Flag mismatch must precede callbacks")
        ),
        Err(ContactRegistryError::InitialFlagsMismatch { .. })
    ));
    let duplicate = [bodies[0], bodies[0]];
    let empty_table = [&[][..]; 32];
    assert!(matches!(
        PreparedContacts::prepare::<WordOverlapError>(
            actor(0),
            &duplicate,
            &empty_table,
            &[false; 2],
            |_, _, _| panic!("Duplicate identities must precede callbacks")
        ),
        Err(ContactRegistryError::DuplicateBodyId { id: 1 })
    ));
    let excess_bodies = [bodies[0]; MAX_REGISTRY_BODIES + 1];
    assert!(matches!(
        PreparedContacts::prepare::<WordOverlapError>(
            actor(0),
            &excess_bodies,
            &empty_table,
            &[false; MAX_REGISTRY_BODIES + 1],
            |_, _, _| panic!("Body cap must precede callbacks")
        ),
        Err(ContactRegistryError::TooManyBodies { .. })
    ));
    let excess_slots = [None; MAX_REGISTRY_BUCKET_SLOTS + 1];
    let excess_table = buckets(&excess_slots);
    assert!(matches!(
        PreparedContacts::prepare::<WordOverlapError>(
            actor(0),
            &bodies,
            &excess_table,
            &[false; 3],
            |_, _, _| panic!("Slot cap must precede callbacks")
        ),
        Err(ContactRegistryError::TooManyBucketSlots { .. })
    ));
    // Both exact caps remain accepted with one real, final physical slot hit.
    let mut at_limit = [body(1, true, 0, 0); MAX_REGISTRY_BODIES];
    for (index, record) in at_limit.iter_mut().enumerate() {
        record.id = index as u32 + 1;
    }
    let mut limit_slots = [None; MAX_REGISTRY_BUCKET_SLOTS];
    limit_slots[MAX_REGISTRY_BUCKET_SLOTS - 1] = Some(MAX_REGISTRY_BODIES - 1);
    let limit_table = buckets(&limit_slots);
    let at_limit = PreparedContacts::prepare(
        actor(0),
        &at_limit,
        &limit_table,
        &[false; MAX_REGISTRY_BODIES],
        |_, _, _| -> Result<bool, WordOverlapError> { panic!("No baseline category") },
    )
    .unwrap();
    assert_eq!(
        at_limit
            .first_contact(GroundPosition { x: 0, y: 0 }, 1, |_, dx, dy| word_contact(
                full, full, dx, dy
            ))
            .unwrap(),
        Some(MAX_REGISTRY_BODIES - 1)
    );
}
