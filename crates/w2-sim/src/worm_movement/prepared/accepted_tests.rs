//! Selected drain integration against actual CPU geometry and owned services.
mod actor_observation_tests;
mod actor_suffix_tests;
mod capacity_tests;
mod fall_tests;
mod registry_stage_tests;
mod teleport_exit_tests;
mod water_tests;
use super::*;
use crate::TickIndex;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::movement_common::CommonControlWords;
use crate::provider_phase::ProviderPhaseEntry;
use crate::random::{GameRandomStates, GameRandomStreams};
use crate::terrain::{MaskLayout, MonoMask};
use crate::test_support::{
    UNIT_CONTACT, ZERO_CONTEXT, ZERO_RECONCILE, cmd, pixel_mask, worm_words,
};
use crate::worm_movement::{
    MovementCommand, MovementEnvironment, MovementResourceRecord, PreparedMovementSession,
};

pub(super) const ONE: i32 = 0x10000;
const SESSION_BYTES: usize = 4716 + 2 * (516 + crate::worm_movement::MatchToolWords::WORDS) * 4;
pub(super) const RNG: GameRandomStates = GameRandomStates {
    state_1138: 0xdeadbeef,
    state_113c: 0x87654321,
    state_30c8: 0x12345678,
};

pub(super) fn resources() -> MovementResources {
    let rows = [0x18, 0x1b, 0x1e, 0x25, 0x2e, 0x1d, 0x1c].map(|resource| MovementResourceRecord {
        resource,
        rate: ONE,
        loop_word: 1,
        divisor: 1,
    });
    MovementResources::new(&rows).unwrap()
}
pub(super) fn actor(x: i32, identity: u32) -> PreparedControl {
    let opaque = ProviderPhaseEntry {
        resource_8: 0,
        phase_c: 0xfeedbeef,
        rate_10: -7,
        loop_14: u32::MAX,
        divisor_18: 0,
    };
    let mut words = worm_words();
    let landing = &mut words.body.contact.landing;
    landing.entry.word_134 = identity;
    landing.entry.word_210 = 0;
    landing.entry.velocity_y = 0;
    landing.position.x = x;
    landing.velocity_x = 0;
    landing.angle_d4 = 0;
    landing.angular_velocity_e0 = 0;
    landing.wake_f4 = 0;
    words.body.contact.parameters = UNIT_CONTACT;
    words.body.contact.word_19c = 0;
    words.body.word_98 = 0;
    words.body.word_a4 = ONE;
    words.control.word_1e4 = x;
    words.control.word_270 = 0;
    words.control.word_274 = 0;
    words.provider.entries = [opaque; 16];
    PreparedControl::new(
        PreparedMovement::new(words, resources(), ZERO_CONTEXT, 0x85, 0xdeadbeef, 0),
        CommonControlWords {
            word_1a8: 3,
            word_1ac: 4,
            word_1c4: 0,
            word_1c8: 0,
            word_1d0: 0,
        },
        ZERO_RECONCILE,
    )
}
type Services<'a, const N: usize> = super::match_services::MovementMatchServices<'a, N>;
type Report = Result<super::MovementTickReport, crate::worm_movement::MovementSessionError>;

/// Test entry points over the staged tick without world contacts.
impl<const N: usize> PreparedMovementSession<N> {
    pub(super) fn tick_actor_stages(
        &mut self,
        with_water: bool,
        terrain: MovementTerrain<'_>,
        commands: &[MovementCommand],
        registry_stage: impl FnOnce(&mut Services<'_, N>) -> Result<(), MovementSessionError>,
        mut entity_control: impl FnMut(
            usize,
            &mut PreparedControl,
            &mut GameRandomStreams,
        ) -> Result<bool, MovementSessionError>,
        observed: impl FnMut(usize, &[Option<super::MovementRequest>]),
    ) -> Report {
        self.tick_staged(
            terrain,
            commands,
            with_water,
            None,
            registry_stage,
            |slot, services| {
                services.with_actor(slot, |actor, random| entity_control(slot, actor, random))
            },
            (observed, |_, _, _| {}, |_, _| {}),
        )
    }

    pub(super) fn tick_service_stages(
        &mut self,
        terrain: MovementTerrain<'_>,
        commands: &[MovementCommand],
        registry_stage: impl FnOnce(&mut Services<'_, N>) -> Result<(), MovementSessionError>,
        entity_control: impl FnMut(usize, &mut Services<'_, N>) -> Result<bool, MovementSessionError>,
        observed: impl FnMut(usize, &[Option<super::MovementRequest>]),
    ) -> Report {
        self.tick_observed_stages(
            terrain,
            commands,
            registry_stage,
            entity_control,
            (observed, |_, _, _| {}, |_, _| {}),
        )
    }

    pub(super) fn tick_observed_stages(
        &mut self,
        terrain: MovementTerrain<'_>,
        commands: &[MovementCommand],
        registry_stage: impl FnOnce(&mut Services<'_, N>) -> Result<(), MovementSessionError>,
        entity_control: impl FnMut(usize, &mut Services<'_, N>) -> Result<bool, MovementSessionError>,
        observations: (
            impl FnMut(usize, &[Option<super::MovementRequest>]),
            impl FnMut(usize, u32, &PreparedControl),
            impl FnMut(usize, Option<&PreparedControl>),
        ),
    ) -> Report {
        self.tick_staged(
            terrain,
            commands,
            true,
            None,
            registry_stage,
            entity_control,
            observations,
        )
    }
}

pub(super) fn new_session<const N: usize>(
    actors: [Option<PreparedControl>; N],
    random: GameRandomStreams,
    tick: u64,
    (accepted_counter, registry_counter): (u32, i32),
    (waterline, force_x, force_y): (i32, i32, i32),
) -> Result<PreparedMovementSession<N>, crate::worm_movement::MovementSessionError> {
    PreparedMovementSession::new(
        actors,
        random,
        TickIndex(tick),
        accepted_counter,
        registry_counter,
        MovementTerrainBody {
            category: 18,
            class_word_50: 18,
            velocity: MotionVelocity { x: 0, y: 0 },
        },
        MovementEnvironment {
            waterline,
            force_x,
            force_y,
            context: 0x85,
        },
    )
}
fn session(actors: [Option<PreparedControl>; 3]) -> PreparedMovementSession<3> {
    new_session(
        actors,
        GameRandomStreams::from_states(RNG),
        17,
        (u32::MAX - 1, i32::MAX - 1),
        (64, 0, 0),
    )
    .unwrap()
}
fn floor(rows: &[u8; 32]) -> MovementTerrain<'_> {
    MovementTerrain::new(
        MonoMask::new(MaskLayout::packed(32, 8).unwrap(), rows).unwrap(),
        pixel_mask(),
        0,
        0,
    )
}
fn floor_rows() -> [u8; 32] {
    let mut rows = [0; 32];
    rows[20..].fill(0xff);
    rows
}
fn canonical(owner: &PreparedMovementSession<3>) -> [u8; SESSION_BYTES] {
    let mut bytes = [0; SESSION_BYTES];
    assert_eq!(owner.canonical_len(), SESSION_BYTES);
    assert_eq!(owner.encode_canonical(&mut bytes).unwrap(), SESSION_BYTES);
    bytes
}

#[test]
fn three_active_walking_ticks_keep_complete_deterministic_physical_owners_and_wrap_counters() {
    let left = actor(4 * ONE, 7);
    let right = actor(10 * ONE, 9);
    let mut first = session([Some(left), None, Some(right)]);
    let mut differently_constructed = [None; 3];
    differently_constructed[2] = Some(right);
    differently_constructed[0] = Some(left);
    let mut second = session(differently_constructed);
    assert_eq!(canonical(&first), canonical(&second));
    let rows = floor_rows();
    let terrain = floor(&rows);
    let commands = [cmd(2, 0x400), cmd(0, 0x3ff)];
    for (index, displacement) in [0x8000, 0x8000, ONE].into_iter().enumerate() {
        let report = first.tick(terrain, &commands).unwrap();
        assert_eq!(second.tick(terrain, &commands).unwrap(), report);
        assert_eq!(report.tick, TickIndex(17 + index as u64));
        assert_eq!((report.actor_visits, report.control_visits), (2, 2));
        assert_eq!(
            report.accepted_counter,
            (u32::MAX - 1).wrapping_add(index as u32 + 1)
        );
        assert_eq!(
            report.registry_counter,
            (i32::MAX - 1).wrapping_add(index as i32 + 1)
        );
        assert_eq!(first.next_tick(), TickIndex(18 + index as u64));
        assert_eq!(first.accepted_counter(), report.accepted_counter);
        assert_eq!(first.registry_counter(), report.registry_counter);
        assert_eq!(first.random(), RNG);
        assert!(first.actors()[1].is_none());
        for (slot, x, direction, identity) in [
            (0, 4 * ONE - displacement, -1_i32, 7),
            (2, 10 * ONE + displacement, 1, 9),
        ] {
            let current = first.actors()[slot].unwrap();
            let words = current.words();
            assert_eq!(
                words.body.contact.landing.position,
                GroundPosition { x, y: 4 * ONE }
            );
            assert_eq!(words.body.contact.word_1a0, direction as u32);
            assert_eq!(words.body.contact.landing.entry.word_134, identity);
            assert_eq!(words.body.contact.landing.entry.word_8c, 0x66);
            assert_eq!(words.control.word_1e0, (index as u32 + 1) * 0xf5c);
            assert_eq!(words.provider.current.phase_c, index as u32 * 0x51e);
            assert_eq!(words.provider.current.resource_8, 0x25);
            assert_eq!(
                current.movement().requests().len(),
                if index == 0 { 5 } else { 0 }
            );
            if index == 0 {
                assert_eq!(
                    current.movement().requests()[0],
                    Some(MovementRequest {
                        tag: 1,
                        words: [0x25, 0x51e, 0]
                    })
                );
            }
        }
        let bytes = canonical(&first);
        assert_eq!(bytes, canonical(&second));
        assert_eq!(&bytes[..8], b"W2MS\x02\0\0\0");
        assert_eq!(&bytes[8..16], &first.next_tick().0.to_le_bytes());
        assert_eq!(&bytes[16..20], &report.accepted_counter.to_le_bytes());
        assert_eq!(
            &bytes[20..24],
            &(report.registry_counter as u32).to_le_bytes()
        );
        assert_eq!(&bytes[68..72], &3_u32.to_le_bytes());
        let hole = 72 + 4 + first.actors()[0].as_ref().unwrap().canonical_len();
        assert_eq!(&bytes[hole..hole + 4], &0_u32.to_le_bytes());
    }
    assert_eq!(terrain.terrain().rows(), &rows);
}

#[test]
fn invalid_targets_tags_and_late_actor_failures_retain_complete_committed_session_bytes() {
    let initial = session([Some(actor(4 * ONE, 7)), None, Some(actor(10 * ONE, 9))]);
    let rows = floor_rows();
    let terrain = floor(&rows);
    for command in [
        cmd(1, 0x403),
        cmd(3, 0x403),
        cmd(usize::MAX, 0x403),
        cmd(0, 0x407),
        cmd(2, 0x100403),
    ] {
        let mut owner = initial;
        let before = canonical(&owner);
        assert!(owner.tick(terrain, &[command]).is_err());
        assert_eq!(owner, initial);
        assert_eq!(canonical(&owner), before);
    }
    let mut owner = initial;
    assert!(owner.tick(terrain, &[cmd(0, 0x403); 33]).is_err());
    assert_eq!(owner, initial);
    for missing_metadata in [false, true] {
        let mut late = actor(10 * ONE, 9);
        if missing_metadata {
            late.movement.resources = MovementResources::new(&[]).unwrap();
        } else {
            late.movement.words.provider.current.divisor_18 = 0;
        }
        let mut owner = session([Some(actor(4 * ONE, 7)), None, Some(late)]);
        let before = owner;
        let bytes = canonical(&owner);
        assert!(matches!(
            owner.tick(terrain, &[cmd(0, 0x400), cmd(2, 0x400)]),
            Err(crate::worm_movement::MovementSessionError::Actor { slot: 2, .. })
        ));
        assert_eq!(owner, before);
        assert_eq!(canonical(&owner), bytes);
    }
    let exhausted = new_session(
        *initial.actors(),
        GameRandomStreams::from_states(RNG),
        u64::MAX,
        (1, 2),
        (64, 0, 0),
    )
    .unwrap();
    let mut owner = exhausted;
    assert!(owner.tick(terrain, &[]).is_err());
    assert_eq!(owner, exhausted);
    let mut short = [0xa5; SESSION_BYTES - 1];
    assert!(initial.encode_canonical(&mut short).is_err());
    assert_eq!(short, [0xa5; SESSION_BYTES - 1]);
}

#[test]
fn fifo_commands_target_physical_slot_two_without_compacting_or_advancing_phase_per_input() {
    let mut owner = session([Some(actor(4 * ONE, 7)), None, Some(actor(10 * ONE, 9))]);
    let rows = floor_rows();
    let commands = [cmd(2, 0x403), cmd(2, 0x404), cmd(2, 0x403)];
    let report = owner.tick(floor(&rows), &commands).unwrap();
    assert_eq!((report.actor_visits, report.control_visits), (2, 2));
    assert!(owner.actors()[1].is_none());
    for (slot, x, facing, identity) in [(0, 4 * ONE, 1_u32, 7), (2, 10 * ONE, u32::MAX, 9)] {
        let actor = owner.actors()[slot].unwrap();
        assert_eq!(
            actor.words().body.contact.landing.position,
            GroundPosition { x, y: 4 * ONE }
        );
        assert_eq!(actor.words().body.contact.word_1a0, facing);
        assert_eq!(actor.words().body.contact.landing.entry.word_134, identity);
        assert_eq!(actor.words().provider.current.phase_c, 0x51e);
        assert!(actor.movement().requests().is_empty());
    }
    assert_eq!(owner.random(), RNG);
    canonical(&owner);
}

#[test]
fn forward_and_backward_windup_launch_at_tick_fifty_and_physics_moves_on_following_tick() {
    let actors = [Some(actor(4 * ONE, 7)), None, Some(actor(10 * ONE, 9))];
    let mut owner = new_session(
        actors,
        GameRandomStreams::from_states(RNG),
        0,
        (0, 0),
        (64, 0, 0),
    )
    .unwrap();
    let rows = floor_rows();
    let terrain = floor(&rows);
    for index in 0..51 {
        let both = [cmd(0, 0x405), cmd(2, 0x405)];
        let backward = [cmd(2, 0x405)];
        let commands = if index == 0 {
            &both[..]
        } else if index == 1 {
            &backward[..]
        } else {
            &[]
        };
        let report = owner.tick(terrain, commands).unwrap();
        assert_eq!(report.tick, TickIndex(index));
        for (slot, x, vx, vy, cue) in [
            (0, 4 * ONE, 147469, -255388, 0x19),
            (2, 10 * ONE, -51223, -290425, 0x1a),
        ] {
            let current = owner.actors()[slot].unwrap();
            let words = current.words();
            assert_eq!(
                words.body.contact.landing.position,
                GroundPosition { x, y: 4 * ONE }
            );
            if index < 50 {
                assert_eq!(words.body.contact.landing.entry.word_8c, 0x75);
                assert_eq!(words.provider.current.phase_c, (index as u32 + 1) * 0x51e);
            } else {
                assert_eq!(words.body.contact.landing.entry.word_8c, 0x76);
                assert_eq!(words.body.contact.landing.velocity_x, vx);
                assert_eq!(words.body.contact.landing.entry.velocity_y, vy);
                assert_eq!(words.provider.current.phase_c, 0);
                assert_eq!(current.movement().requests().len(), 8);
                assert_eq!(
                    current.movement().requests()[5],
                    Some(MovementRequest {
                        tag: 9,
                        words: [if slot == 0 { 7 } else { 9 }, cue, 1]
                    })
                );
            }
        }
        canonical(&owner);
    }
    let report = owner.tick(terrain, &[]).unwrap();
    assert_eq!(report.tick, TickIndex(51));
    for (slot, x, vx, vy) in [
        (0, 4 * ONE, 147469, -255388),
        (2, 10 * ONE, -51223, -290425),
    ] {
        let current = owner.actors()[slot].unwrap();
        assert_eq!(
            current.words().body.contact.landing.position,
            GroundPosition::new(x + vx, 4 * ONE + vy)
        );
        assert_eq!(current.words().body.contact.landing.velocity_x, vx);
        assert_eq!(current.words().body.contact.landing.entry.velocity_y, vy);
        assert_eq!(current.words().provider.current.phase_c, 0x51e);
        assert!(current.movement().requests().is_empty());
    }
    assert_eq!(owner.random(), RNG);
    assert!(owner.actors()[1].is_none());
    canonical(&owner);
}

#[test]
fn physical_ceiling_draw_order_and_late_control_error_stage_all_actor_logs_and_rng() {
    let ceiling_actor = |x, identity| {
        let mut selected = actor(x, identity);
        selected.movement.words.body.contact.landing.entry.word_8c = 0x7b;
        selected
            .movement
            .words
            .body
            .contact
            .landing
            .entry
            .velocity_y = -3 * ONE;
        selected.movement.words.provider.current.resource_8 = 0x2e;
        selected
    };
    let initial = session([
        Some(ceiling_actor(4 * ONE, 7)),
        None,
        Some(ceiling_actor(10 * ONE, 9)),
    ]);
    let mut rows = [0; 32];
    rows[8..12].fill(0xff);
    let terrain = floor(&rows);
    let mut committed = initial;
    committed.tick(terrain, &[]).unwrap();
    // Two independently computed wrapping LCG updates of deadbeef:
    // 6aabdf82 then f5e918f9. Low bytes130/249 select cues27/26.
    assert_eq!(
        committed.random(),
        GameRandomStates {
            state_1138: 0xf5e918f9,
            ..RNG
        }
    );
    for (slot, identity, cue) in [(0, 7, 0x27), (2, 9, 0x26)] {
        let current = committed.actors()[slot].unwrap();
        assert_eq!(current.words().body.contact.landing.entry.word_8c, 0x65);
        assert_eq!(current.words().body.contact.landing.position.y, 3 * ONE);
        assert_eq!(
            current.movement().requests()[0],
            Some(MovementRequest {
                tag: 9,
                words: [identity, cue, 1]
            })
        );
    }
    let mut slots = *initial.actors();
    slots[2]
        .as_mut()
        .unwrap()
        .movement
        .words
        .provider
        .current
        .divisor_18 = 0;
    let mut failed = session(slots);
    let before = failed;
    let bytes = canonical(&before);
    assert!(matches!(
        failed.tick(terrain, &[]),
        Err(MovementSessionError::Actor {
            slot: 2,
            error: PreparedControlError::Provider(_)
        })
    ));
    assert_eq!(failed, before);
    assert_eq!(canonical(&failed), bytes);
    assert_eq!(failed.random(), RNG);
    assert_eq!(terrain.terrain().rows(), &rows);
}

#[test]
fn provisional_requests_keep_registry_before_control_order_and_rejection_publishes_no_tick() {
    let mut launch = actor(4 * ONE, 7);
    launch.movement.words.body.contact.landing.entry.word_8c = 0x75;
    launch.movement.words.control.word_270 = 1;
    launch.movement.words.provider.current.phase_c = 0xffff;
    let mut ceiling = actor(10 * ONE, 9);
    ceiling.movement.words.body.contact.landing.entry.word_8c = 0x7b;
    ceiling.movement.words.body.contact.landing.entry.velocity_y = -3 * ONE;
    ceiling.movement.words.provider.current.resource_8 = 0x2e;
    let mut rows = [0; 32];
    rows[8..12].fill(0xff);
    let initial = session([Some(launch), None, Some(ceiling)]);
    let mut owner = initial;
    let mut observed = [None; 4];
    let mut count = 0;
    owner
        .tick_with_requests(floor(&rows), &[], |slot, requests| {
            for request in requests.iter().flatten().filter(|r| r.tag == 9) {
                observed[count] = Some((slot, request.words));
                count += 1;
            }
        })
        .unwrap();
    assert_eq!(
        &observed[..count],
        &[Some((2, [9, 0x27, 1])), Some((0, [7, 0x19, 1]))]
    );
    let mut late = ceiling;
    late.movement.words.provider.current.divisor_18 = 0;
    let mut rejected = session([Some(launch), None, Some(late)]);
    let before = rejected;
    observed.fill(None);
    count = 0;
    assert!(
        rejected
            .tick_with_requests(floor(&rows), &[], |slot, requests| {
                for request in requests.iter().flatten().filter(|r| r.tag == 9) {
                    observed[count] = Some((slot, request.words));
                    count += 1;
                }
            })
            .is_err()
    );
    assert!(count > 0); // these provisional observations must be discarded
    assert_eq!(rejected, before);
}

#[test]
fn tool_accounting_receipts_cannot_alias_queued_voice_receipts() {
    let mut owner = session([Some(actor(0, 1)), None, None]);
    owner
        .transact_match(|services| {
            services.emit_dig_roster(0, true, 3)?;
            services.emit_dig_roster(0, false, 5)?;
            services.emit_match_queued_cue(0, 1, 1, true)?;
            services.drain_match_requests(0, |requests, _| {
                assert_eq!(requests.len(), 3);
                assert_eq!(requests[0].unwrap().tag, 27);
                assert_eq!(requests[1].unwrap().tag, 28);
                assert_eq!(requests[2].unwrap().tag, 20);
                Ok(())
            })?;
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
}
