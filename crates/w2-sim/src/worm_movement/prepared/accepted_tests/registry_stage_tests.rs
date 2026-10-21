//! Registry motion has already published its provisional window before the
//! synchronous match stage can drain it. Its successor window starts at zero.
use super::*;
use crate::random::GameRandomStream;
use crate::worm_movement::MovementRequest;
use core::cell::RefCell;

type Voices = ([(usize, [u32; 3]); 8], usize);

fn observe(voices: &RefCell<Voices>, slot: usize, requests: &[Option<MovementRequest>]) {
    for request in requests.iter().flatten().filter(|request| request.tag == 9) {
        let mut values = voices.borrow_mut();
        let index = values.1;
        values.0[index] = (slot, request.words);
        values.1 += 1;
    }
}

fn ceiling_actor(x: i32, identity: u32) -> PreparedControl {
    //The existing accepted registry-before-control fixture proves that this
    //real ceiling contact consumes the shared1138 stream per actor: this
    //two-actor profile emits voice27 then voice26 in physical visit order.
    let mut value = actor(x, identity);
    value.movement.words.body.contact.landing.entry.word_8c = 0x7b;
    value.movement.words.body.contact.landing.entry.velocity_y = -3 * ONE;
    value.movement.words.provider.current.resource_8 = 0x2e;
    value
}

#[test]
fn registry_stage_drain_starts_only_its_new_suffix_at_zero_without_repeating_other_old_windows() {
    for emit_after_drain in [false, true] {
        let mut rows = [0; 32];
        rows[8..12].fill(0xff);
        let mut owner = session([
            Some(ceiling_actor(4 * ONE, 7)),
            None,
            Some(ceiling_actor(10 * ONE, 9)),
        ]);
        let voices = RefCell::new(([(0, [0; 3]); 8], 0));
        let retained_prefix = RefCell::new(None);
        let report = owner
            .tick_service_stages(
                floor(&rows),
                &[],
                |services| {
                    //Both genuine registry windows were observed before this
                    //stage. Retain the old first window before releasing it.
                    assert_eq!(
                        &voices.borrow().0[..voices.borrow().1],
                        &[(0, [7, 0x27, 1]), (2, [9, 0x26, 1]),]
                    );
                    services.drain_match_requests(0, |requests, health| {
                        assert!(!requests.is_empty());
                        assert!(health.iter().all(Option::is_none));
                        let voice = requests
                            .iter()
                            .flatten()
                            .find(|request| request.tag == 9)
                            .unwrap();
                        *retained_prefix.borrow_mut() = Some(*voice);
                        Ok(())
                    })?;
                    assert!(services.actor(0)?.movement().requests().is_empty());
                    if emit_after_drain {
                        services.emit_match_voice(0, 0x41)?;
                    }
                    //The other actor is NOT drained. Its original prefix must
                    //remain excluded from this stage's observed suffix.
                    services.emit_match_voice(2, 0x42)?;
                    Ok(())
                },
                |_, _| Ok(true),
                |slot, requests| observe(&voices, slot, requests),
            )
            .unwrap();
        assert_eq!(report.actor_visits, 2);
        assert_eq!(report.control_visits, 2);
        assert!(owner.actors()[1].is_none());
        let retained = retained_prefix.borrow().unwrap();
        assert_eq!(retained.tag, 9);
        assert_eq!(retained.words, [7, 0x27, 1]);
        let values = voices.borrow();
        if emit_after_drain {
            assert_eq!(
                &values.0[..values.1],
                &[
                    (0, [7, 0x27, 1]),
                    (2, [9, 0x26, 1]),
                    (0, [7, 0x41, 1]),
                    (2, [9, 0x42, 1]),
                ]
            );
        } else {
            assert_eq!(
                &values.0[..values.1],
                &[(0, [7, 0x27, 1]), (2, [9, 0x26, 1]), (2, [9, 0x42, 1]),]
            );
            assert!(
                owner.actors()[0]
                    .as_ref()
                    .unwrap()
                    .movement()
                    .requests()
                    .is_empty()
            );
        }
    }
}

#[test]
fn registry_stage_drain_and_late_actor_error_keep_full_canonical_rng_and_previous_windows() {
    for fail_in_registry in [false, true] {
        let mut rows = [0; 32];
        rows[8..12].fill(0xff);
        let mut owner = session([
            Some(ceiling_actor(4 * ONE, 7)),
            None,
            Some(ceiling_actor(10 * ONE, 9)),
        ]);
        //A failed tick must retain even the previously committed immutable
        //request window, despite the next tick's staged prefix reset/drain.
        owner
            .transact_match(|services| services.emit_match_voice(0, 0x43))
            .unwrap();
        let initial = owner;
        let before = canonical(&owner);
        let voices = RefCell::new(([(0, [0; 3]); 8], 0));
        let result = owner.tick_service_stages(
            floor(&rows),
            &[],
            |services| {
                services.drain_match_requests(0, |requests, _| {
                    assert_eq!(
                        requests
                            .iter()
                            .flatten()
                            .filter(|request| request.tag == 9)
                            .count(),
                        1
                    );
                    assert!(
                        requests
                            .iter()
                            .flatten()
                            .any(|request| request.words == [7, 0x27, 1])
                    );
                    Ok(())
                })?;
                services.emit_match_voice(0, 0x41)?;
                services.emit_match_voice(2, 0x42)?;
                services.with_random(|random| {
                    random.next_u32(GameRandomStream::State1138);
                    random.next_u32(GameRandomStream::State113c);
                    Ok::<_, MovementSessionError>(())
                })?;
                if fail_in_registry {
                    return Err(MovementSessionError::Bounds("late registry consumer"));
                }
                Ok(())
            },
            |slot, _| {
                if slot == 2 {
                    return Err(MovementSessionError::Bounds("late actor consumer"));
                }
                Ok(true)
            },
            |slot, requests| observe(&voices, slot, requests),
        );
        assert_eq!(
            result.unwrap_err(),
            MovementSessionError::Bounds(if fail_in_registry {
                "late registry consumer"
            } else {
                "late actor consumer"
            },)
        );
        let values = voices.borrow();
        let expected = [
            (0, [7, 0x27, 1]),
            (2, [9, 0x26, 1]),
            (0, [7, 0x41, 1]),
            (2, [9, 0x42, 1]),
        ];
        assert_eq!(
            &values.0[..values.1],
            &expected[..if fail_in_registry { 2 } else { 4 }],
            "these exact provisional observations are discarded by the enclosing rejected tick"
        );
        assert_eq!(owner, initial);
        assert_eq!(canonical(&owner), before);
        assert_eq!(owner.random(), RNG);
        assert_eq!(owner.next_tick(), TickIndex(17));
    }
}
