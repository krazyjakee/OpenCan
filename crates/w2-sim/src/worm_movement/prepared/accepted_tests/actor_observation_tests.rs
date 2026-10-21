//! Read-only completion at the actual physical control visit, not a later scan.
use super::*;
use crate::random::GameRandomStream;
use crate::worm_movement::{MovementMatchServices, MovementRequest};
use core::cell::RefCell;

type Trace = ([u32; 16], usize);
type Requests = ([Option<(usize, MovementRequest)>; 64], usize);

fn mark(trace: &RefCell<Trace>, event: u32) {
    let mut trace = trace.borrow_mut();
    let index = trace.1;
    trace.0[index] = event;
    trace.1 += 1;
}

fn collect(requests: &RefCell<Requests>, slot: usize, window: &[Option<MovementRequest>]) {
    for request in window.iter().flatten() {
        let mut requests = requests.borrow_mut();
        let index = requests.1;
        requests.0[index] = Some((slot, *request));
        requests.1 += 1;
    }
}

fn registry(services: &mut MovementMatchServices<'_, 3>) -> Result<(), MovementSessionError> {
    services.emit_match_voice(0, 0x40)?;
    services.with_random(|random| {
        random.next_u32(GameRandomStream::State113c);
        Ok(())
    })
}

fn principal(
    slot: usize,
    services: &mut MovementMatchServices<'_, 3>,
) -> Result<bool, MovementSessionError> {
    services.with_random(|random| {
        random.next_u32(GameRandomStream::State1138);
        Ok::<_, MovementSessionError>(())
    })?;
    if slot == 0 {
        // A real external principal changes the same staged actor/provider.
        // The observer must see this completed pose without advancing it again.
        services.enter_match_pose(
            slot,
            0x67,
            true,
            &[ProviderPhaseEntry {
                resource_8: 0x18,
                phase_c: 0x3333,
                rate_10: ONE,
                loop_14: 1,
                divisor_18: 1,
            }],
        )?;
        services.set_position(slot, GroundPosition::new(5 * ONE, 4 * ONE))?;
    }
    services.emit_match_voice(slot, if slot == 0 { 0x41 } else { 0x42 })?;
    Ok(slot == 0)
}

#[test]
fn completed_actor_observation_sees_each_current_principal_before_requests_and_next_slot() {
    let initial = session([Some(actor(4 * ONE, 7)), None, Some(actor(10 * ONE, 9))]);
    let mut reference = initial;
    let mut observed = initial;
    let rows = floor_rows();
    // FIFO input reaches the ordinary second principal; the hole stays sparse.
    let commands = [cmd(2, 0x400), cmd(0, 0x403)];
    let reference_requests = RefCell::new(([None; 64], 0));
    let expected = reference
        .tick_service_stages(
            floor(&rows),
            &commands,
            registry,
            principal,
            |slot, window| collect(&reference_requests, slot, window),
        )
        .unwrap();
    let trace = RefCell::new(([0; 16], 0));
    let observed_requests = RefCell::new(([None; 64], 0));
    let completions = RefCell::new([None; 3]);
    let received = RefCell::new(([None; 2], 0));
    let report = observed
        .tick_observed_stages(
            floor(&rows),
            &commands,
            |services| {
                mark(&trace, 0x100);
                registry(services)
            },
            |slot, services| {
                mark(&trace, 0x200 + slot as u32);
                principal(slot, services)
            },
            (
                |slot, window| {
                    collect(&observed_requests, slot, window);
                    for request in window.iter().flatten() {
                        if request.tag == 9 && (0x40..=0x42).contains(&request.words[1]) {
                            mark(&trace, request.words[1] + 0x400);
                        }
                    }
                },
                |slot, tag, actor| {
                    mark(&trace, 0x500 + slot as u32);
                    let mut received = received.borrow_mut();
                    let index = received.1;
                    received.0[index] = Some((slot, tag));
                    received.1 += 1;
                    let words = actor.words();
                    assert_eq!(words.body.contact.landing.entry.word_8c, 0x65);
                    assert_eq!(words.provider.current.resource_8, 0x25);
                    assert_eq!(words.provider.current.phase_c, 0);
                    assert_eq!(words.body.contact.word_1a0, 1);
                    assert_eq!(
                        words.body.contact.landing.entry.word_134,
                        if slot == 0 { 7 } else { 9 }
                    );
                    assert_eq!(
                        words.body.contact.landing.position.x,
                        if slot == 0 { 4 * ONE } else { 10 * ONE }
                    );
                },
                |slot, actor| {
                    mark(&trace, 0x300 + slot as u32);
                    assert!(
                        completions.borrow()[slot].is_none(),
                        "one completion per occupied visit"
                    );
                    completions.borrow_mut()[slot] = actor.copied();
                    let actor = actor.expect("both principals retain their physical owner");
                    let words = actor.words();
                    let entry = words.body.contact.landing.entry;
                    assert_eq!(entry.word_134, if slot == 0 { 7 } else { 9 });
                    assert_eq!(entry.word_138, 3);
                    assert_eq!(entry.word_8c, if slot == 0 { 0x67 } else { 0x66 });
                    assert_eq!(words.body.contact.landing.position.y, 4 * ONE);
                    if slot == 0 {
                        assert_eq!(words.body.contact.landing.position.x, 5 * ONE);
                        assert_eq!(words.provider.current.resource_8, 0x18);
                        assert_eq!(words.provider.current.phase_c, 0x3333);
                    } else {
                        assert_eq!(words.body.contact.landing.position.x, 10 * ONE + ONE / 2);
                        assert_eq!(words.provider.current.resource_8, 0x25);
                    }
                },
            ),
        )
        .unwrap();
    assert_eq!(report, expected);
    assert_eq!((report.actor_visits, report.control_visits), (2, 2));
    assert_eq!(observed, reference);
    assert_eq!(canonical(&observed), canonical(&reference));
    assert_eq!(observed.random(), reference.random());
    assert_ne!(
        observed.random(),
        RNG,
        "the same real principals consumed their shared draws"
    );
    assert_eq!(*observed_requests.borrow(), *reference_requests.borrow());
    assert_eq!(*completions.borrow(), *observed.actors());
    assert_eq!(
        *received.borrow(),
        ([Some((2, 0x400)), Some((0, 0x403))], 2)
    );
    let trace = trace.borrow();
    assert_eq!(
        &trace.0[..trace.1],
        &[
            0x100, 0x440, 0x502, 0x500, 0x200, 0x300, 0x441, 0x202, 0x302, 0x442
        ]
    );
}

#[test]
fn control_removal_reports_none_once_while_registry_removal_has_no_control_completion() {
    for registry_removes_later_actor in [false, true] {
        let mut owner = session([Some(actor(4 * ONE, 7)), None, Some(actor(10 * ONE, 9))]);
        let rows = floor_rows();
        let mut completions = [None; 3];
        let mut count = 0;
        let report = owner
            .tick_observed_stages(
                floor(&rows),
                &[],
                |services| {
                    if registry_removes_later_actor {
                        services.remove_actor(2)?;
                    }
                    Ok(())
                },
                |slot, services| {
                    if slot == 0 && !registry_removes_later_actor {
                        services.remove_actor(slot)?;
                        Ok(true)
                    } else {
                        Ok(false)
                    }
                },
                (
                    |_, _| {},
                    |_, _, _| panic!("no FIFO input was submitted"),
                    |slot, actor| {
                        completions[count] = Some((slot, actor.is_some()));
                        count += 1;
                    },
                ),
            )
            .unwrap();
        assert_eq!(report.actor_visits, 2);
        if registry_removes_later_actor {
            assert_eq!(&completions[..count], &[Some((0, true))]);
            assert_eq!(report.control_visits, 1);
            assert!(owner.actors()[2].is_none());
        } else {
            assert_eq!(&completions[..count], &[Some((0, false)), Some((2, true))]);
            assert_eq!(report.control_visits, 2);
            assert!(owner.actors()[0].is_none());
        }
        assert!(owner.actors()[1].is_none());
    }
}

#[test]
fn late_actor_failure_retains_complete_owner_and_requires_discarding_provisional_completions() {
    let mut owner = session([Some(actor(4 * ONE, 7)), None, Some(actor(10 * ONE, 9))]);
    owner
        .transact_match(|services| services.emit_match_voice(0, 0x43))
        .unwrap();
    let initial = owner;
    let before = canonical(&owner);
    let rows = floor_rows();
    let mut provisional = [None; 3];
    let mut provisional_input = None;
    let result = owner.tick_observed_stages(
        floor(&rows),
        &[cmd(2, 0x400)],
        registry,
        |slot, services| {
            if slot == 2 {
                return Err(MovementSessionError::Bounds("late physical principal"));
            }
            principal(slot, services)
        },
        (
            |_, _| {},
            |slot, tag, actor| provisional_input = Some((slot, tag, *actor)),
            |slot, actor| provisional[slot] = actor.copied(),
        ),
    );
    assert_eq!(
        result,
        Err(MovementSessionError::Bounds("late physical principal"))
    );
    assert_eq!(owner, initial);
    assert_eq!(canonical(&owner), before);
    assert_eq!(owner.random(), RNG);
    assert_eq!(owner.next_tick(), TickIndex(17));
    // The first real visit finished before the error. External observations
    // remain provisional: the enclosing match commits none of this view data.
    let observed_first = provisional[0].unwrap();
    assert_eq!(
        observed_first.words().body.contact.landing.entry.word_8c,
        0x67
    );
    assert_eq!(observed_first.words().provider.current.resource_8, 0x18);
    assert!(provisional[1].is_none() && provisional[2].is_none());
    let (slot, tag, input_actor) = provisional_input.unwrap();
    assert_eq!((slot, tag), (2, 0x400));
    assert_eq!(input_actor.words().body.contact.landing.entry.word_8c, 0x65);
    assert_eq!(
        input_actor.words().body.contact.landing.position.x,
        10 * ONE
    );
    let mut committed = [None; 3];
    if result.is_ok() {
        committed = provisional;
    }
    assert_eq!(committed, [None; 3]);
}
