//! Whole-owner synthetic tests for the explicitly supported worm-control profile.
//! No unavailable jump, ground, entry or full gameplay fidelity is implied.

use super::*;
use crate::provider_phase::{ProviderPhaseEntry, ProviderPhaseError, ProviderPhaseState};
use crate::session_encoding::EncodingError;
use crate::test_support::{ZERO_CONTEXT, ZERO_ROW};
use crate::worm_movement::{WormControlWords, WormMovementError};

const DELTA: u32 = 0x51e;
fn movement_initial() -> SessionInitial {
    let mut state = initial();
    state.profile = SessionProfile::OriginalCoreWormControlV1;
    let mut children = [None; MAX_ACTOR_SLOTS];
    children[0] = Some(2);
    children[2] = Some(1);
    state.movement = Some(SessionMovementContext {
        words: ZERO_CONTEXT,
        child_count: 3,
        children,
    });
    for actor in state.actors.iter_mut().flatten() {
        let mut entries = [ZERO_ROW; 16];
        for (index, entry) in entries.iter_mut().enumerate() {
            entry.phase_c = 0x80000000 | index as u32;
            entry.rate_10 = i32::MIN + index as i32;
            entry.loop_14 = 0xde000000 | index as u32;
            entry.divisor_18 = -1 - index as i32;
        }
        actor.movement = Some(SessionActorMovement {
            control: WormControlWords {
                word_94: 0x10000,
                word_13c: 0,
                word_14c: 0,
                word_144: 0,
                word_1cc: 0,
                word_1dc: 0,
                word_1e0: 0,
                word_1e4: actor.words.contact.landing.position.x,
                word_214: 0,
                word_218: 0,
                word_270: 0,
                word_274: 0,
            },
            provider: ProviderPhaseState {
                current: ProviderPhaseEntry {
                    phase_c: actor.id * 100,
                    resource_8: 0x18,
                    rate_10: 0x10000,
                    loop_14: 1,
                    divisor_18: 1,
                },
                pending_tail_1c: 0,
                cursor_20: 0,
                entries,
            },
        });
    }
    state
}
fn actor_event(ordinal: u64, tag: u32, id: u32) -> SessionEvent {
    SessionEvent {
        parameter: id,
        ..event(ordinal, tag)
    }
}
fn expect_stages(report: &SessionStepReport, expected: &[SessionStage]) {
    assert_eq!(report.ordered_stages().len(), expected.len());
    for (observed, expected) in report.ordered_stages().iter().zip(expected) {
        assert_eq!(*observed, Some(*expected));
    }
}

#[test]
fn repeated_multitick_movement_preserves_every_byte_hole_and_independent_effect_stream() {
    let original = movement_initial();
    let mut reconstructed = original;
    reconstructed.actors = [None; MAX_ACTOR_SLOTS];
    reconstructed.effects = [None; MAX_EFFECT_SLOTS];
    for index in (0..MAX_ACTOR_SLOTS).rev() {
        reconstructed.actors[index] = original.actors[index];
    }
    for index in (0..MAX_EFFECT_SLOTS).rev() {
        reconstructed.effects[index] = original.effects[index];
    }
    let mut first = SupportedSession::new(original).unwrap();
    let mut second = SupportedSession::new(reconstructed).unwrap();
    assert_eq!(canonical(&first), canonical(&second));
    let commands = [
        actor_event(0, 0x403, 2),
        actor_event(1, 0x404, 1),
        event(2, 0x3ed),
        event(3, 0x3ea),
        actor_event(4, 0x403, 1),
    ];
    let following = [event(5, 0x3ed), event(6, 0x3ea)];
    let mut expected_effects = original.effects;
    let mut rng = original.random.state_30c8;
    for (step, events) in [commands.as_slice(), following.as_slice(), &[], &[]]
        .into_iter()
        .enumerate()
    {
        let command = SessionCommand {
            tick: TickIndex(7 + step as u64),
            events,
        };
        assert_eq!(first.step(command).unwrap(), second.step(command).unwrap());
        if step < 2 {
            for effect in expected_effects.iter_mut().flatten() {
                effect.words = expected_effect_step(effect.words, &mut rng);
            }
        }
        let state = first.state();
        assert_eq!(state.effects, expected_effects);
        assert_eq!(state.random.state_30c8, rng);
        assert_eq!(state.random.state_1138, original.random.state_1138);
        assert_eq!(state.random.state_113c, original.random.state_113c);
        assert_eq!(state.context.accepted_counter_268, 101 + step as u32);
        assert_eq!(state.registry.counter_330, 12 + step as i32);
        assert_eq!(
            state.actors[0].unwrap().words.contact.landing.position.x,
            (3 + step as i32) * 65536
        );
        assert_eq!(
            state.actors[2].unwrap().words.contact.landing.position.y,
            (6 + step as i32) * 65536
        );
        assert!(state.actors[1].is_none());
        assert!(state.effects[0].is_none());
        assert!(state.effects[2].is_none());
        assert_eq!(state.movement, original.movement);
        for index in [0, 2] {
            let actor = state.actors[index].unwrap();
            let movement = actor.movement.unwrap();
            assert_eq!(
                movement.provider.current.phase_c,
                actor.id * 100 + (step as u32 + 1) * DELTA
            );
            assert_eq!(
                movement.provider.entries,
                original.actors[index]
                    .unwrap()
                    .movement
                    .unwrap()
                    .provider
                    .entries
            );
            assert_eq!(
                (
                    movement.provider.pending_tail_1c,
                    movement.provider.cursor_20
                ),
                (0, 0)
            );
        }
        assert_eq!(canonical(&first), canonical(&second));
        assert_eq!(first.state(), second.state());
    }
    assert_eq!(
        first.state().actors[0].unwrap().words.contact.word_1a0,
        u32::MAX
    );
    assert_eq!(
        first.state().actors[2].unwrap().words.contact.word_1a0,
        u32::MAX
    );
}

#[test]
fn physical_registry_order_precedes_input_and_explicit_reversed_controller_child_order() {
    let mut session = SupportedSession::new(movement_initial()).unwrap();
    let events = [actor_event(0, 0x404, 1), event(1, 0x3ea)];
    let report = session
        .step(SessionCommand {
            tick: TickIndex(7),
            events: &events,
        })
        .unwrap();
    expect_stages(
        &report,
        &[
            SessionStage::Begin,
            SessionStage::Pre3e9,
            SessionStage::Actor(0),
            SessionStage::Actor(2),
            SessionStage::RegistryIncrement,
            SessionStage::ActorInput(0, 1, 0x404),
            SessionStage::Event3ea(Some(1)),
            SessionStage::WormControl(2),
            SessionStage::WormControl(1),
            SessionStage::ControllerFinalizer,
            SessionStage::RegistryFinalizer,
            SessionStage::AcceptedIncrement,
            SessionStage::Tail,
        ],
    );
    assert_eq!(session.state().actors[0].unwrap().words.contact.word_1a0, 1);
    assert_eq!(
        session.state().actors[0]
            .unwrap()
            .movement
            .unwrap()
            .provider
            .current
            .phase_c,
        100 + DELTA
    );
    assert_eq!(
        session.state().actors[2]
            .unwrap()
            .movement
            .unwrap()
            .provider
            .current
            .phase_c,
        200 + DELTA
    );
    let report = session
        .step(SessionCommand {
            tick: TickIndex(8),
            events: &[],
        })
        .unwrap();
    assert!(
        report
            .ordered_stages()
            .contains(&Some(SessionStage::Event3ea(None)))
    );
    let mut controls = report.ordered_stages().iter().filter_map(|stage| {
        if let Some(SessionStage::WormControl(id)) = stage {
            Some(*id)
        } else {
            None
        }
    });
    assert_eq!(controls.next(), Some(2));
    assert_eq!(controls.next(), Some(1));
    assert_eq!(controls.next(), None);
}

#[test]
fn unknown_actor_late_jump_late_provider_and_fastfall_failures_retain_complete_owner() {
    let mut session = SupportedSession::new(movement_initial()).unwrap();
    let invalid = [actor_event(0, 0x404, 1), actor_event(1, 0x403, 999)];
    assert_rejected_unchanged(
        &mut session,
        SessionCommand {
            tick: TickIndex(7),
            events: &invalid,
        },
    );
    let jump = [
        actor_event(0, 0x403, 2),
        event(1, 0x3ed),
        actor_event(2, 0x405, 1),
    ];
    //Prepared worm control now owns the late-jump mode0x7b continuation,
    //so this is an admitted step rather than an unsupported-mode diagnostic.
    let bytes = canonical(&session);
    let report = session
        .step(SessionCommand {
            tick: TickIndex(7),
            events: &jump,
        })
        .unwrap();
    assert!(
        report
            .ordered_stages()
            .contains(&Some(SessionStage::WormControl(1)))
    );
    assert_ne!(canonical(&session), bytes);
    let mut state = movement_initial();
    let movement = state.actors[0].as_mut().unwrap().movement.as_mut().unwrap();
    movement.provider.current.phase_c = 0xfff0;
    movement.provider.pending_tail_1c = 1;
    movement.provider.entries[0] = ProviderPhaseEntry {
        phase_c: 0,
        resource_8: 0x18,
        rate_10: 0x10000,
        loop_14: 1,
        divisor_18: 0,
    };
    let mut session = SupportedSession::new(state).unwrap();
    let before = session;
    let bytes = canonical(&session);
    assert_eq!(
        session.step(SessionCommand {
            tick: TickIndex(7),
            events: &[]
        }),
        Err(SessionError::WormControl {
            actor_id: 1,
            error: WormMovementError::Provider(ProviderPhaseError::IntegerDivideByZero)
        })
    );
    assert_eq!(session, before);
    assert_eq!(canonical(&session), bytes);
    let mut state = movement_initial();
    // A supported held body isolates the later control continuation diagnostic.
    state.actors[0].as_mut().unwrap().words.word_90 = 1;
    state.actors[0]
        .as_mut()
        .unwrap()
        .words
        .contact
        .landing
        .entry
        .velocity_y = 0x80000;
    let mut session = SupportedSession::new(state).unwrap();
    let before = session;
    let bytes = canonical(&session);
    assert_eq!(
        session.step(SessionCommand {
            tick: TickIndex(7),
            events: &[]
        }),
        Err(SessionError::WormControl {
            actor_id: 1,
            error: WormMovementError::FastFallContinuation
        })
    );
    assert_eq!(session, before);
    assert_eq!(canonical(&session), bytes);
}

#[test]
fn old_profile_keeps_schema_one_bytes_and_rejects_all_new_control_ownership_and_tags() {
    let old = SupportedSession::new(initial()).unwrap();
    let (old_bytes, old_len) = canonical(&old);
    assert_eq!(&old_bytes[..8], &[b'W', b'2', b'S', b'C', 1, 0, 0, 0]);
    assert_eq!(old_len, 1284);
    let mut stripped = movement_initial();
    stripped.profile = SessionProfile::OriginalCoreDryV1;
    stripped.movement = None;
    for actor in stripped.actors.iter_mut().flatten() {
        actor.movement = None;
    }
    assert_eq!(
        canonical(&SupportedSession::new(stripped).unwrap()),
        (old_bytes, old_len)
    );
    let mut old = old;
    for tag in 0x403..=0x406 {
        let events = [actor_event(0, tag, 1)];
        let before = old;
        assert_eq!(
            old.step(SessionCommand {
                tick: TickIndex(7),
                events: &events
            }),
            Err(SessionError::UnsupportedEvent(tag))
        );
        assert_eq!(old, before);
        assert_eq!(canonical(&old), (old_bytes, old_len));
    }
    let mut state = movement_initial();
    state.profile = SessionProfile::OriginalCoreDryV1;
    assert!(matches!(
        SupportedSession::new(state),
        Err(SessionError::Bounds(_))
    ));
    state.movement = None;
    assert!(matches!(
        SupportedSession::new(state),
        Err(SessionError::Bounds(_))
    ));
}

#[test]
fn movement_context_child_identity_count_and_provider_cursors_are_checked_before_publication() {
    for case in 0..8 {
        let mut state = movement_initial();
        match case {
            0 => state.movement = None,
            1 => state.actors[0].as_mut().unwrap().movement = None,
            2 => state.movement.as_mut().unwrap().children[2] = None,
            3 => state.movement.as_mut().unwrap().children[2] = Some(2),
            4 => state.movement.as_mut().unwrap().children[2] = Some(999),
            5 => state.movement.as_mut().unwrap().child_count = MAX_ACTOR_SLOTS as u32 + 1,
            6 => state.movement.as_mut().unwrap().children[3] = Some(1),
            7 => {
                state.actors[0]
                    .as_mut()
                    .unwrap()
                    .movement
                    .as_mut()
                    .unwrap()
                    .provider
                    .cursor_20 = 16
            }
            _ => unreachable!(),
        }
        let original = state;
        assert!(
            matches!(SupportedSession::new(state), Err(SessionError::Bounds(_))),
            "case{case}"
        );
        assert_eq!(state, original);
    }
}

#[test]
fn complete_schema_three_bytes_retain_opaque_physical_holes_and_preflight_capacity() {
    let state = movement_initial();
    let session = SupportedSession::new(state).unwrap();
    let (bytes, len) = canonical(&session);
    assert_eq!(&bytes[..8], &[b'W', b'2', b'S', b'C', 3, 0, 0, 0]);
    assert_eq!(len, 2216);
    let mut changed = state;
    changed.actors[2]
        .as_mut()
        .unwrap()
        .movement
        .as_mut()
        .unwrap()
        .provider
        .entries[15]
        .rate_10 ^= 1;
    assert_eq!(
        changed.actors[2]
            .unwrap()
            .movement
            .unwrap()
            .provider
            .entries[15]
            .resource_8,
        0
    );
    assert_ne!(
        canonical(&SupportedSession::new(changed).unwrap()),
        (bytes, len)
    );
    let mut reordered = state;
    reordered.movement.as_mut().unwrap().children.swap(0, 2);
    assert_ne!(
        canonical(&SupportedSession::new(reordered).unwrap()),
        (bytes, len)
    );
    for capacity in [0, len - 1] {
        let mut output = [0xa5; 4096];
        let original = output;
        assert_eq!(
            session.encode_canonical(&mut output[..capacity]),
            Err(EncodingError::Capacity {
                offset: 0,
                total_needed: len,
                capacity
            })
        );
        assert_eq!(output, original);
    }
    let mut output = [0xa5; 4096];
    assert_eq!(session.encode_canonical(&mut output).unwrap(), len);
    assert_eq!(&output[..len], &bytes[..len]);
    assert_eq!(&output[len..len + 3], &[0xa5; 3]);
}
