//! The common4194f0 old6f exit also runs for ordinary recovery7e.
use super::*;
use crate::random::GameRandomStream;
use crate::worm_movement::{MovementMatchServices, ToolEntryPlan};

const TELEPORT_POSE: ProviderPhaseEntry = ProviderPhaseEntry {
    resource_8: 0x18,
    phase_c: 0x1234,
    rate_10: ONE,
    loop_14: 1,
    divisor_18: 1,
};
const RECOVERY_POSE: ProviderPhaseEntry = ProviderPhaseEntry {
    resource_8: 0x1b,
    phase_c: 0x2345,
    rate_10: ONE,
    loop_14: 1,
    divisor_18: 1,
};
const INCOMING: MotionVelocity = MotionVelocity::new(-45464, -443312);

fn enter_teleport(services: &mut MovementMatchServices<'_, 3>) -> Result<(), MovementSessionError> {
    //Metadata is resolved by this synthetic prepared fixture's checked
    //MovementResources; these numeric transition tests claim no original art.
    services.enter_match_tool_pose(
        0,
        &ToolEntryPlan {
            mode: 0x6f,
            clear: true,
            poses: &[TELEPORT_POSE],
            roster_before_provider: Some(1),
            coefficient_c8_after_provider: None,
            parachute_6c: 0,
        },
    )
}

fn teleport_owner() -> PreparedMovementSession<3> {
    teleport_owner_with_low_recovery(false)
}

fn teleport_owner_with_low_recovery(prepare_low_recovery: bool) -> PreparedMovementSession<3> {
    let mut first = actor(4 * ONE, 7);
    if prepare_low_recovery {
        let rows = [0x18, 0x1b, 0x1e, 0x25, 0x2e, 0x1d, 0x1c, 0x17].map(|resource| {
            MovementResourceRecord {
                resource,
                rate: ONE,
                loop_word: 1,
                divisor: 1,
            }
        });
        first.movement.resources = MovementResources::new(&rows).unwrap();
    }
    let mut owner = session([Some(first), None, Some(actor(10 * ONE, 9))]);
    owner
        .transact_match(|services| {
            enter_teleport(services)?;
            let body = &services.actor(0)?.words().body;
            assert_eq!((body.word_84, body.word_90), (0, 1));
            assert_eq!(body.contact.landing.velocity_x, 0);
            assert_eq!(body.contact.landing.entry.velocity_y, 0);
            //The same borrowed normal service receives a recovered blast's
            //computed motion before recovery entry; this is not an impulse
            //that held90 would reject or a guessed exit velocity reset.
            services.set_motion(0, INCOMING, 0x12345678)?;
            services.drain_match_requests(0, |_, _| Ok(()))
        })
        .unwrap();
    owner
}

#[test]
fn ordinary_old_teleport_exit_restores_flags_before_principal_without_resetting_motion() {
    for mode in [0x65, 0x7e, 0x81] {
        let mut owner = teleport_owner();
        let before = owner;
        owner
            .transact_match(|services| services.enter_match_pose(0, mode, true, &[RECOVERY_POSE]))
            .unwrap();
        let current = owner.actors()[0].as_ref().unwrap();
        let words = current.words();
        let previous = before.actors()[0].as_ref().unwrap();
        assert_eq!(words.body.word_84, 1, "ordinary exit enables stepping");
        //Death entry follows the shared restore and deliberately holds again.
        assert_eq!(words.body.word_90, u32::from(mode == 0x81));
        assert_eq!(words.body.contact.landing.entry.word_8c, mode);
        assert_eq!(
            words.body.contact.landing.entry.word_78,
            if mode == 0x65 { 9 } else { 10 }
        );
        assert_eq!(words.body.contact.landing.entry.word_a0, ONE as u32);
        let expected_motion = if mode == 0x81 {
            MotionVelocity { x: 0, y: 0 }
        } else {
            INCOMING
        };
        assert_eq!(words.body.contact.landing.velocity_x, expected_motion.x);
        assert_eq!(
            words.body.contact.landing.entry.velocity_y,
            expected_motion.y
        );
        assert_eq!(
            words.body.contact.landing.position,
            previous.words().body.contact.landing.position
        );
        assert_eq!(words.body.contact.landing.wake_f4, 0x12345678);
        assert_eq!(words.body.word_7c, previous.words().body.word_7c);
        assert_eq!(current.common(), previous.common());
        assert_eq!(current.reconcile(), previous.reconcile());
        assert_eq!(current.health(), previous.health());
        assert_eq!(words.provider.current, RECOVERY_POSE);
        assert_eq!(current.tools().roster_f00, 0);
        let tags: &[u32] = if mode == 0x65 {
            &[1, 2, 3, 7, 8]
        } else {
            &[1, 4, 5, 2, 3, 7, 8]
        };
        assert!(
            current
                .movement()
                .requests()
                .iter()
                .flatten()
                .map(|row| row.tag)
                .eq(tags.iter().copied())
        );
        assert_eq!(owner.actors()[1..], before.actors()[1..]);
        assert_eq!(owner.random(), before.random());
        assert_eq!(owner.next_tick(), before.next_tick());
        //On the recovery arm, the actual virtual114 service must now admit
        //an impulse. The exit itself has preserved both incoming words.
        if mode == 0x7e {
            owner
                .transact_match(|services| {
                    assert!(services.add_match_impulse(0, MotionVelocity { x: ONE, y: 0 })?);
                    Ok::<(), MovementSessionError>(())
                })
                .unwrap();
            assert_eq!(
                owner.actors()[0]
                    .as_ref()
                    .unwrap()
                    .words()
                    .body
                    .contact
                    .landing
                    .velocity_x,
                INCOMING.x + ONE
            );
        }
    }
}

#[test]
fn same_teleport_mode_reenters_held_with_original_zero_velocity_and_no_random_draw() {
    let mut owner = teleport_owner();
    let before = owner;
    owner.transact_match(enter_teleport).unwrap();
    let body = &owner.actors()[0].as_ref().unwrap().words().body;
    assert_eq!((body.word_84, body.word_90), (0, 1));
    assert_eq!(body.contact.landing.entry.word_8c, 0x6f);
    assert_eq!(body.contact.landing.velocity_x, 0);
    assert_eq!(body.contact.landing.entry.velocity_y, 0);
    assert_eq!(
        body.contact.landing.position,
        before.actors()[0]
            .as_ref()
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .position
    );
    assert_eq!(owner.random(), before.random());
    assert_eq!(owner.next_tick(), before.next_tick());
    assert_eq!(owner.actors()[1..], before.actors()[1..]);
}

#[test]
fn late_recovery_provider_refusal_restores_complete_teleport_owner_rng_and_retry_order() {
    let mut owner = teleport_owner();
    //The first loaded row leaves cursor=tail=1. Fourteen actual checked
    //appends leave room for one more: a two-row recovery fails only AFTER
    //its first append and the staged old6f/category/flag writes.
    for _ in 0..14 {
        owner
            .transact_match(|services| {
                services.set_match_provider(0, false, &[TELEPORT_POSE])?;
                services.drain_match_requests(0, |_, _| Ok(()))
            })
            .unwrap();
    }
    let before = owner;
    let before_bytes = canonical(&owner);
    let result = owner.transact_match(|services| {
        services.with_random(|random| {
            random.next_u32(GameRandomStream::State1138);
            Ok::<_, MovementSessionError>(())
        })?;
        services.enter_match_pose(0, 0x7e, false, &[RECOVERY_POSE, RECOVERY_POSE])
    });
    assert_eq!(
        result,
        Err(MovementSessionError::Actor {
            slot: 0,
            error: PreparedControlError::Movement(WormMovementError::Service(
                MovementPreparedError::UnsupportedProfile("ordinary match provider queue full"),
            )),
        })
    );
    assert_eq!(owner, before);
    assert_eq!(canonical(&owner), before_bytes);
    assert_eq!(owner.random(), before.random());
    assert_eq!(owner.next_tick(), before.next_tick());
    owner
        .transact_match(|services| services.enter_match_pose(0, 0x7e, true, &[RECOVERY_POSE]))
        .unwrap();
    let current = owner.actors()[0].as_ref().unwrap();
    assert_eq!(
        (current.words().body.word_84, current.words().body.word_90),
        (1, 0)
    );
    assert_eq!(current.words().body.contact.landing.velocity_x, INCOMING.x);
    assert_eq!(
        current.words().body.contact.landing.entry.velocity_y,
        INCOMING.y
    );
    assert_eq!(current.words().provider.current, RECOVERY_POSE);
    assert!(
        current
            .movement()
            .requests()
            .iter()
            .flatten()
            .map(|row| row.tag)
            .eq([1, 4, 5, 2, 3, 7, 8])
    );
    assert_eq!(owner.random(), before.random());
    assert_eq!(owner.actors()[1..], before.actors()[1..]);
}

#[test]
fn low_impulse_teleport_exit_uses_checked_recovery_metadata_and_rolls_back_missing_resource() {
    let rows = floor_rows();
    let mut missing = teleport_owner();
    let before = missing;
    let bytes = canonical(&missing);
    let rejected = missing.transact_match(|services| {
        services.with_random(|random| {
            random.next_u32(GameRandomStream::State1138);
            Ok::<_, MovementSessionError>(())
        })?;
        services.enter_mode(0, floor(&rows), 0x7d)
    });
    assert!(matches!(
        rejected,
        Err(MovementSessionError::Actor {
            slot: 0,
            error: PreparedControlError::Movement(WormMovementError::Service(
                MovementPreparedError::Resource(_),
            )),
        })
    ));
    assert_eq!(missing, before);
    assert_eq!(canonical(&missing), bytes);
    assert_eq!(missing.random(), before.random());
    let mut prepared = teleport_owner_with_low_recovery(true);
    let before = prepared;
    prepared
        .transact_match(|services| services.enter_mode(0, floor(&rows), 0x7d))
        .unwrap();
    let words = prepared.actors()[0].as_ref().unwrap().words();
    assert_eq!((words.body.word_84, words.body.word_90), (1, 0));
    assert_eq!(words.body.contact.landing.entry.word_8c, 0x7d);
    assert_eq!(words.body.contact.landing.entry.word_78, 10);
    assert_eq!(words.provider.current.resource_8, 0x17);
    assert_eq!(words.body.contact.landing.velocity_x, INCOMING.x);
    assert_eq!(words.body.contact.landing.entry.velocity_y, INCOMING.y);
    assert_eq!(
        words.body.contact.landing.position,
        before.actors()[0]
            .as_ref()
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .position
    );
    assert_eq!(words.body.contact.landing.wake_f4, 0x12345678);
    assert_eq!(prepared.random(), before.random());
    assert_eq!(prepared.next_tick(), before.next_tick());
    assert_eq!(prepared.actors()[1..], before.actors()[1..]);
}
