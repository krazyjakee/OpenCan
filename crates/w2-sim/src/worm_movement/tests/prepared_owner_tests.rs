//! Actual prepared services with synthetic immutable geometry/resource metadata.
use super::*;
use crate::terrain::{MaskLayout, MonoMask};

mod physics_owner_tests;

const PREPARED_BYTES: usize = 2248;

fn clear_terrain() -> MovementTerrain<'static> {
    MovementTerrain::new(
        MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &[0]).unwrap(),
        pixel_mask(),
        0,
        0,
    )
}
fn resources(ids: &[u32]) -> MovementResources {
    let mut rows = [MovementResourceRecord {
        resource: 1,
        rate: ONE,
        loop_word: 1,
        divisor: 1,
    }; 16];
    for (row, id) in rows.iter_mut().zip(ids) {
        row.resource = *id;
    }
    MovementResources::new(&rows[..ids.len()]).unwrap()
}
fn all_resources() -> MovementResources {
    resources(&[0x18, 0x1b, 0x1e, 0x25, 0x2e, 0x1d, 0x1c])
}
fn owner(
    words: WormMovementWords,
    resources: MovementResources,
    idle_gate: u32,
) -> PreparedMovement {
    PreparedMovement::new(words, resources, context(), 0x85, 0xdeadbeef, idle_gate)
}
fn prepared_bytes(owner: &PreparedMovement) -> [u8; PREPARED_BYTES] {
    let mut output = [0; PREPARED_BYTES];
    assert_eq!(owner.canonical_len(), PREPARED_BYTES);
    assert_eq!(owner.encode_canonical(&mut output).unwrap(), PREPARED_BYTES);
    output
}
fn zero_velocity() -> WormMovementWords {
    let mut words = fixture();
    words.body.contact.landing.velocity_x = 0;
    words.body.contact.landing.entry.velocity_y = 0;
    words
}

#[test]
fn enclosing_actor_transaction_observes_latest_pose_and_retains_both_owners_on_late_failure() {
    let original = zero_velocity();
    let mut prepared = owner(original, resources(&[0x18]), 0);
    let mut live = original;
    live.body.contact.landing.position.x = 0x12345678;
    live.body.contact.landing.entry.velocity_y = -123;
    prepared
        .transact(&mut live, clear_terrain(), |words, services| {
            worm_movement_event(words, context(), 0x405, services)
        })
        .unwrap();
    assert_eq!(prepared.words(), &live);
    assert_eq!(live.body.contact.landing.position.x, 0x12345678);
    assert_eq!(live.body.contact.landing.entry.velocity_y, -123);
    assert_eq!(prepared.requests().len(), 5);
    // Motion may update the enclosing actor while retained service storage
    // still records the previous accepted control snapshot.
    live.body.contact.landing.position.y = -456;
    live.provider.current.phase_c = 0x10000;
    let before_owner = prepared;
    let before_actor = live;
    let bytes = prepared_bytes(&prepared);
    let result = prepared.transact(&mut live, clear_terrain(), |words, services| {
        worm_movement_event(words, context(), 0x403, services)?;
        worm_movement_control(words, context(), services)
    });
    assert_eq!(
        result,
        Err(WormMovementError::Service(MovementPreparedError::Resource(
            MovementResourceError::MissingResource { resource: 0x1b }
        )))
    );
    assert_eq!(prepared, before_owner);
    assert_eq!(live, before_actor);
    assert_eq!(prepared_bytes(&prepared), bytes);
}
fn windup(owner: &mut PreparedMovement, inputs: &[MovementAction]) {
    owner.execute(clear_terrain(), inputs).unwrap();
    assert_eq!(owner.words().body.contact.landing.entry.word_8c, 0x75);
    assert_eq!(owner.words().provider.current.resource_8, 0x18);
    owner
        .execute(clear_terrain(), &[MovementAction::Control; 32])
        .unwrap();
    owner
        .execute(clear_terrain(), &[MovementAction::Control; 18])
        .unwrap();
    assert_eq!(owner.words().provider.current.phase_c, 65500);
    assert_eq!(owner.words().body.contact.landing.entry.word_8c, 0x75);
}

#[test]
fn actual_fifty_first_control_launches_forward_backward_and_special_with_native_coefficients() {
    for (input, secondary, vx, vy, resource, cue, banked) in [
        (0x405, None, 147469, -255388, 0x1b, 0x19, 1),
        (0x405, Some(0x405), -51223, -290425, 0x1b, 0x1a, 1),
        (0x406, Some(0x406), -27802, -441490, 0x1e, 0x1f, 0),
    ] {
        let mut prepared = owner(zero_velocity(), all_resources(), 0);
        let inputs = [
            MovementAction::Event(input),
            MovementAction::Event(secondary.unwrap_or(input)),
        ];
        windup(
            &mut prepared,
            &inputs[..if secondary.is_some() { 2 } else { 1 }],
        );
        assert_eq!(prepared.words().body.contact.landing.velocity_x, 0);
        assert_eq!(prepared.words().body.contact.landing.entry.velocity_y, 0);
        prepared
            .execute(clear_terrain(), &[MovementAction::Control])
            .unwrap();
        let words = prepared.words();
        assert_eq!(words.body.contact.landing.entry.word_8c, 0x76);
        assert_eq!(words.body.contact.landing.velocity_x, vx);
        assert_eq!(words.body.contact.landing.entry.velocity_y, vy);
        assert_eq!(words.provider.current.resource_8, resource);
        assert_eq!(words.provider.current.phase_c, 0);
        assert_eq!(words.body.contact.response_word_88, 0);
        assert_eq!(words.body.contact.landing.entry.word_78, 11);
        assert_eq!(prepared.requests().len(), 13);
        assert_eq!(
            prepared.requests()[10],
            Some(MovementRequest {
                tag: 9,
                words: [2, cue, banked]
            })
        );
        let complete = prepared_bytes(&prepared);
        assert_eq!(&complete[..8], b"W2PM\x03\0\0\0");
    }
    let mut missing = owner(zero_velocity(), resources(&[0x18]), 0);
    windup(&mut missing, &[MovementAction::Event(0x405)]);
    let before = missing;
    let bytes = prepared_bytes(&before);
    assert_eq!(
        missing.execute(clear_terrain(), &[MovementAction::Control]),
        Err(WormMovementError::Service(MovementPreparedError::Resource(
            MovementResourceError::MissingResource { resource: 0x1b }
        )))
    );
    assert_eq!(missing, before);
    assert_eq!(prepared_bytes(&missing), bytes);
}

#[test]
fn real_flat_walk_enters_before_commit_and_control_owns_phase_progression() {
    let mut rows = [0; 32];
    rows[10..].fill(0xff);
    let ground = MovementTerrain::new(
        MonoMask::new(MaskLayout::packed(16, 16).unwrap(), &rows).unwrap(),
        pixel_mask(),
        0,
        0,
    );
    let mut words = zero_velocity();
    words.control.word_14c = u32::MAX;
    let original = words;
    let mut prepared = owner(words, resources(&[0x25]), 0);
    prepared
        .execute(
            ground,
            &[MovementAction::Walk(WalkInput {
                left: false,
                right: true,
                sprite_id: 0x25,
            })],
        )
        .unwrap();
    assert_eq!(
        prepared.words().body.contact.landing.position,
        GroundPosition::new(ONE + 0x8000, 4 * ONE)
    );
    assert_eq!(prepared.words().body.contact.landing.entry.word_8c, 0x66);
    assert_eq!(prepared.words().body.contact.landing.entry.word_18c, 1);
    assert_eq!(prepared.words().body.contact.landing.wake_f4, 0);
    assert_eq!(prepared.words().control.word_14c, 0);
    assert_eq!(prepared.words().control.word_1e0, 0);
    assert_eq!(prepared.words().provider.current.resource_8, 0x25);
    assert_eq!(
        prepared.requests()[0],
        Some(MovementRequest {
            tag: 1,
            words: [
                original.provider.current.resource_8,
                original.provider.current.phase_c,
                0
            ]
        })
    );
    assert_eq!(
        prepared.requests()[2],
        Some(MovementRequest {
            tag: 3,
            words: [0x25, 0, 0]
        })
    );
    let pose = prepared.words().body.contact.landing.position;
    prepared
        .execute(ground, &[MovementAction::Control])
        .unwrap();
    assert_eq!(prepared.words().body.contact.landing.position, pose);
    assert_eq!(prepared.words().control.word_1e0, 0xf5c);
    assert_eq!(prepared.words().provider.current.phase_c, 0x51e);
    assert_eq!(prepared.words().control.word_1e4, ONE);
    assert_eq!(prepared.requests().len(), 5);
    assert_eq!(ground.terrain().rows(), &rows);
    prepared_bytes(&prepared);
}

#[test]
fn empty_terrain_double_unsupported_runs_actual_air_entry_then_idle_retaining_resource_and_gate() {
    for idle_gate in [0, 1, 0x80000000, u32::MAX] {
        let mut words = zero_velocity();
        words.control.word_214 = 0x12345678;
        words.control.word_218 = 0x9abcdef0_u32 as i32;
        words.body.contact.landing.entry.word_154 = 0xff;
        let mut prepared = owner(words, resources(&[0x2e]), idle_gate);
        prepared
            .execute(
                clear_terrain(),
                &[MovementAction::Walk(WalkInput {
                    left: false,
                    right: true,
                    sprite_id: 0x25,
                })],
            )
            .unwrap();
        assert_eq!(prepared.words().body.contact.landing.entry.word_8c, 0x65);
        assert_eq!(prepared.words().provider.current.resource_8, 0x2e);
        assert_eq!(prepared.words().provider.current.phase_c, 0);
        assert_eq!(
            (
                prepared.words().control.word_214,
                prepared.words().control.word_218,
                prepared.words().body.contact.landing.entry.word_154
            ),
            (0, 0, 0)
        );
        assert_eq!(prepared.words().body.contact.landing.entry.word_18c, 1);
        let mut pushes = 0;
        let mut gates = 0;
        let mut air = 0;
        let mut idle = 0;
        for request in prepared.requests().iter().flatten() {
            if request.tag == 3 {
                assert_eq!(request.words, [0x2e, 0, 0]);
                pushes += 1;
            }
            if request.tag == 10 {
                assert_eq!(request.words, [2, 0, 0]);
                gates += 1;
            }
            if request.tag == 7 && request.words[2] == 0x7b {
                air += 1;
            }
            if request.tag == 7 && request.words[2] == 0x65 {
                idle += 1;
            }
        }
        assert_eq!((pushes, gates, air, idle), (1, 1, 1, 1));
        prepared_bytes(&prepared);
    }
}

#[test]
fn full_ring_skips_missing_metadata_and_late_request_capacity_failure_retains_whole_owner() {
    let mut words = fixture();
    words.body.contact.landing.entry.word_8c = 0x76;
    words.provider.current.resource_8 = 0x1b;
    words.provider.current.phase_c = 0;
    words.provider.pending_tail_1c = 15;
    words.provider.cursor_20 = 0;
    words.provider.entries[3] = ProviderPhaseEntry {
        resource_8: 0,
        phase_c: 0xfeedbeef,
        rate_10: -7,
        loop_14: u32::MAX,
        divisor_18: 0,
    };
    let before_rows = words.provider.entries;
    let mut full = owner(words, resources(&[]), 0);
    full.execute(clear_terrain(), &[MovementAction::Control; 32])
        .unwrap();
    assert_eq!(full.requests().len(), 64);
    assert_eq!(full.words().provider.current.phase_c, 32 * 0x51e);
    assert_eq!(full.words().provider.entries, before_rows);
    for (index, request) in full.requests().iter().enumerate() {
        assert_eq!(
            *request,
            Some(MovementRequest {
                tag: 3,
                words: [if index % 2 == 0 { 0x1d } else { 0x1c }, 0, 0]
            })
        );
    }
    let before = full;
    let bytes = prepared_bytes(&before);
    assert_eq!(
        full.execute(
            clear_terrain(),
            &[MovementAction::Event(0x403), MovementAction::Control]
        ),
        Err(WormMovementError::Service(
            MovementPreparedError::RequestsFull
        ))
    );
    assert_eq!(full, before);
    assert_eq!(prepared_bytes(&full), bytes);

    // Five windup + eight launch requests leave an odd count; twenty-five
    // descent controls reach63. The next firstappend succeeds, then its second
    // append fails, rolling back that append AND earlier facing/provider work.
    let mut words = zero_velocity();
    words.body.contact.landing.entry.velocity_y = 0x70000;
    let mut late = owner(words, all_resources(), 0);
    windup(&mut late, &[MovementAction::Event(0x405)]);
    late.execute(clear_terrain(), &[MovementAction::Control])
        .unwrap();
    assert_eq!(late.words().body.contact.landing.entry.velocity_y, 203364);
    late.execute(clear_terrain(), &[MovementAction::Control; 25])
        .unwrap();
    assert_eq!(late.requests().len(), 63);
    let before = late;
    let bytes = prepared_bytes(&before);
    assert_eq!(
        late.execute(
            clear_terrain(),
            &[MovementAction::Event(0x403), MovementAction::Control]
        ),
        Err(WormMovementError::Service(
            MovementPreparedError::RequestsFull
        ))
    );
    assert_eq!(late, before);
    assert_eq!(prepared_bytes(&late), bytes);
    let mut short = [0xa5; PREPARED_BYTES - 1];
    assert!(late.encode_canonical(&mut short).is_err());
    assert_eq!(short, [0xa5; PREPARED_BYTES - 1]);
}

mod control_owner_tests;

#[test]
fn prepared_actor_reads_its_existing_canonical_gate_and_late_failure_retains_both_owners() {
    for gate in [1, 255] {
        let initial = zero_velocity();
        let mut owner = PreparedMovement::new(
            initial,
            all_resources(),
            WormControlContext {
                input_gate_9d3a: gate,
                boost_1148: 0,
            },
            0x85,
            0xdeadbeef,
            0,
        );
        let mut actor = initial;
        let before = owner;
        let result = owner.transact(&mut actor, clear_terrain(), |words, services| {
            assert_eq!(services.input_gate_9d3a(), gate);
            worm_movement_walk(
                words,
                WalkInput {
                    left: true,
                    right: false,
                    sprite_id: 0x25,
                },
                services,
            )?;
            Err::<(), _>(WormMovementError::Service(
                MovementPreparedError::UnsupportedAngle(0xdead),
            ))
        });
        assert_eq!(
            result,
            Err(WormMovementError::Service(
                MovementPreparedError::UnsupportedAngle(0xdead)
            ))
        );
        assert_eq!(actor, initial);
        assert_eq!(owner, before);
    }
}
