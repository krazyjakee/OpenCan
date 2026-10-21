//! Actual accepted owner: provisional splash notifications and rollback.
use super::*;

fn wet_session(vx: i32, vy: i32) -> PreparedMovementSession<3> {
    let mut falling = actor(4 * ONE, 7);
    falling.movement.words.body.contact.landing.velocity_x = vx;
    falling.movement.words.body.contact.landing.entry.velocity_y = vy;
    let mut held = actor(10 * ONE, 9);
    held.movement.words.body.word_90 = 1;
    let mut owner = session([Some(falling), None, Some(held)]);
    owner.environment.waterline = 3;
    owner.environment.force_y = 0x3d70;
    owner
}

#[test]
fn later_match_stage_failure_discards_wet_motion_splash_and_counters_then_retry_emits_once() {
    let mut owner = wet_session(0, ONE);
    let rows = [0; 32];
    let terrain = floor(&rows);
    let before = canonical(&owner);
    let mut provisional = 0;
    let result = owner.tick_actor_stages(
        true,
        terrain,
        &[],
        |services| {
            assert_eq!(services.actor(0)?.words().body.word_f8, 1);
            Err(MovementSessionError::Bounds("later match event"))
        },
        |_, _, _| panic!("control must follow the successful match stage"),
        |_, requests| {
            provisional += requests
                .iter()
                .flatten()
                .filter(|row| row.tag == 11)
                .count();
        },
    );
    assert_eq!(
        result,
        Err(MovementSessionError::Bounds("later match event"))
    );
    assert_eq!(provisional, 1);
    assert_eq!(canonical(&owner), before);

    let dragged = crate::fixed_word::fixed_mul(ONE, 0xcccc) + 0x3d70;
    let expected = super::super::MovementRequest {
        tag: 11,
        words: [7, 0x19, (dragged / 5 + 0x8000) as u32],
    };
    let mut committed = 0;
    let report = owner
        .tick_actor_stages(
            true,
            terrain,
            &[],
            |_| Ok(()),
            // The enclosing MatchCore supplies its drowning principal at this
            // existing callback. This group selects only the real registry stage.
            |_, _, _| Ok(true),
            |slot, requests| {
                for row in requests.iter().flatten().filter(|row| row.tag == 11) {
                    assert_eq!(slot, 0);
                    assert_eq!(*row, expected);
                    committed += 1;
                }
            },
        )
        .unwrap();
    assert_eq!(committed, 1);
    assert_eq!((report.actor_visits, report.control_visits), (2, 2));
    assert_eq!(report.tick, TickIndex(17));
    assert_eq!(owner.next_tick(), TickIndex(18));
    assert_eq!(owner.random(), RNG);
    assert!(owner.actors()[1].is_none());
    assert_eq!(owner.actors()[0].unwrap().words().body.word_f8, 1);
}

#[test]
fn missing_skip_pose_rejects_the_complete_owner_before_publishing_motion() {
    let mut owner = wet_session(7 * ONE, ONE);
    let before = canonical(&owner);
    let rows = [0; 32];
    let mut observed = 0;
    let error = owner
        .tick_actor_stages(
            true,
            floor(&rows),
            &[],
            |_| panic!("missing skip metadata must fail first"),
            |_, _, _| panic!("missing skip metadata must fail first"),
            |_, requests| observed += requests.iter().flatten().count(),
        )
        .unwrap_err();
    assert!(matches!(error, MovementSessionError::Actor { slot: 0, .. }));
    assert_eq!(observed, 0);
    assert_eq!(canonical(&owner), before);
}

#[test]
fn actual_skip_enters_recovery_before_dry_forces_and_commits_splish_once_without_rng() {
    let mut owner = wet_session(7 * ONE, ONE);
    let actor = owner.actors[0].as_mut().unwrap();
    actor.movement.resources = MovementResources::new(&[MovementResourceRecord {
        resource: 0x12,
        rate: 0,
        loop_word: 1,
        divisor: 1,
    }])
    .unwrap();
    let rows = [0; 32];
    let mut effect = None;
    owner
        .tick_actor_stages(
            true,
            floor(&rows),
            &[],
            |_| Ok(()),
            |slot, actor, _| {
                if slot == 0 {
                    assert_eq!(actor.words().body.word_f8, 0);
                    assert_eq!(actor.words().body.contact.landing.entry.word_8c, 0x7e);
                    assert_eq!(actor.words().provider.current.resource_8, 0x12);
                    assert!(actor.words().body.contact.landing.entry.velocity_y < 0);
                }
                Ok(true)
            },
            |_, requests| {
                for request in requests
                    .iter()
                    .flatten()
                    .filter(|request| request.tag == 11)
                {
                    assert!(effect.replace(*request).is_none());
                }
            },
        )
        .unwrap();
    assert_eq!(
        effect,
        Some(super::super::MovementRequest {
            tag: 11,
            words: [7, 0x1a, 0x10000],
        })
    );
    assert_eq!(owner.random(), RNG);
}

#[test]
fn split_match_prefix_and_principal_preserve_the_complete_ordinary_dry_owner() {
    let mut ordinary = session([Some(actor(4 * ONE, 7)), None, Some(actor(10 * ONE, 9))]);
    let mut matched = ordinary;
    let rows = floor_rows();
    let terrain = floor(&rows);
    for _ in 0..3 {
        let commands = [cmd(0, 0x403), cmd(0, 0x3ff)];
        ordinary.tick(terrain, &commands).unwrap();
        matched
            .tick_actor_stages(
                true,
                terrain,
                &commands,
                |_| Ok(()),
                |slot, actor, random| {
                    actor
                        .advance_match_prefix(terrain)
                        .map_err(|error| MovementSessionError::Actor { slot, error })?;
                    actor
                        .finish_match_control_observed(terrain, random, |_| {})
                        .map_err(|error| MovementSessionError::Actor { slot, error })?;
                    Ok(true)
                },
                |_, _| {},
            )
            .unwrap();
        assert_eq!(canonical(&matched), canonical(&ordinary));
    }
}

#[test]
fn action_and_water_prefixes_reuse_actual_fall_health_decay_and_wet_reset() {
    for wet in [false, true] {
        let mut control = actor(4 * ONE, 7);
        control.movement.words.body.contact.landing.entry.word_8c = if wet { 0x83 } else { 0x67 };
        control.movement.words.body.word_f8 = u32::from(wet);
        let initial = MovementHealth {
            current: 100,
            pending: 0,
            word_178: 0,
            word_17c: 0,
            word_190: 2,
            word_1fc: 0,
            word_200: 0x10000,
            context_1150: 0,
            context_1154: 0,
        };
        control = control.with_health(initial);
        let rows = floor_rows();
        control.advance_match_prefix(floor(&rows)).unwrap();
        let health = control.health().unwrap();
        assert_eq!(health.word_190, 1);
        assert_eq!(health.word_1fc, if wet { 0 } else { 0x4000 });
        assert_eq!(
            health.word_200,
            if wet { 0x10000 } else { 0x10000 - 0x1999 }
        );
        assert_eq!((health.current, health.pending), (100, 0));
    }
}
