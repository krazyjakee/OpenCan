//! Synthetic scalar receipt fixtures; normal gameplay producers remain in the
//! client. Tag20 here is an internal output, never a replay/input command.
use super::*;
use crate::worm_movement::{MAX_MOVEMENT_REQUESTS, MovementRequest};

#[test]
fn queued_fixed_unity_calls_keep_full_priority_fifo_and_source_without_advancing_owner() {
    let mut session = owner();
    let initial = session;
    let canonical = encoded(&session);
    session
        .transact_match(|services| {
            services.emit_match_queued_cue(0, 5, 3, true)?;
            services.emit_match_voice(0, 0x34)?;
            services.emit_match_queued_cue(0, 0xffff1234, u32::MAX, false)?;
            // Exercise the actor API as well as its slot-qualified forwarding
            // path. This existing physical slot has distinct raw identity9.
            services.with_actor(2, |actor, _| {
                actor
                    .emit_match_queued_cue(0x21, 3, true)
                    .map_err(|error| MovementSessionError::Actor { slot: 2, error })
            })?;
            assert_eq!(
                services
                    .actor(0)?
                    .words()
                    .body
                    .contact
                    .landing
                    .entry
                    .word_134,
                7
            );
            assert_eq!(
                services
                    .actor(2)?
                    .words()
                    .body
                    .contact
                    .landing
                    .entry
                    .word_134,
                9
            );
            assert!(services.actor(1).is_err());
            services.drain_match_requests(0, |requests, health| {
                assert_eq!(
                    requests,
                    &[
                        Some(MovementRequest {
                            tag: 20,
                            words: [5, 3, 1]
                        }),
                        Some(MovementRequest {
                            tag: 9,
                            words: [7, 0x34, 1]
                        }),
                        Some(MovementRequest {
                            tag: 20,
                            words: [0xffff1234, u32::MAX, 0]
                        }),
                    ]
                );
                assert!(health.iter().all(Option::is_none));
                Ok(())
            })?;
            services.drain_match_requests(2, |requests, health| {
                assert_eq!(
                    requests,
                    &[Some(MovementRequest {
                        tag: 20,
                        words: [0x21, 3, 1]
                    }),]
                );
                assert!(health.iter().all(Option::is_none));
                Ok(())
            })?;
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
    assert_eq!(
        session, initial,
        "emission and drain change no pose/provider/health/selection/RNG/counter/tick state"
    );
    assert_eq!(encoded(&session), canonical);
}

#[test]
fn queued_call_requires_actual_physical_slot_and_late_rejection_rolls_back_prior_receipts() {
    for slot in [1, 3, usize::MAX] {
        let mut session = owner();
        let initial = session;
        assert!(
            session
                .transact_match(|services| {
                    services.emit_match_queued_cue(0, 5, 3, true)?;
                    services.emit_match_queued_cue(slot, 6, 3, false)
                })
                .is_err()
        );
        assert_eq!(
            session, initial,
            "hole/out-of-range slot{slot} cannot borrow another actor or commit an earlier cue"
        );
        assert_eq!(encoded(&session), encoded(&initial));
    }
}

#[test]
fn queued_buffer_exhaustion_preserves_full_window_and_enclosing_health_rng_transaction() {
    let mut source = actor(4 * ONE, 7).with_health(health());
    for index in 0..MAX_MOVEMENT_REQUESTS {
        source
            .emit_match_queued_cue(index as u32, u32::MAX, index % 2 == 0)
            .unwrap();
    }
    let full = source;
    assert!(source.emit_match_queued_cue(0x21, 3, true).is_err());
    assert_eq!(
        source, full,
        "failed append cannot overwrite or drop the complete request window"
    );
    assert_eq!(source.movement().requests().len(), MAX_MOVEMENT_REQUESTS);
    for (index, request) in source.movement().requests().iter().enumerate() {
        assert_eq!(
            *request,
            Some(MovementRequest {
                tag: 20,
                words: [index as u32, u32::MAX, u32::from(index % 2 == 0)],
            })
        );
    }

    let mut session = owner();
    let initial = session;
    let result = session.transact_match(|services| {
        services.damage(0, 11, 0)?;
        services.with_random(|random| {
            random.next_u32(GameRandomStream::State1138);
            Ok::<_, MovementSessionError>(())
        })?;
        // The real damage request already occupies one cell. Fill the rest,
        // then reject the next cue in the same enclosing match transaction.
        for index in 1..MAX_MOVEMENT_REQUESTS {
            services.emit_match_queued_cue(0, index as u32, 3, false)?;
        }
        services.emit_match_queued_cue(0, 0x21, 3, true)
    });
    assert!(result.is_err());
    assert_eq!(
        session, initial,
        "failed cue append rolls back real damage, every staged receipt and the shared1138 draw"
    );
    assert_eq!(encoded(&session), encoded(&initial));
}
