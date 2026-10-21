use super::*;

#[test]
fn midair_direction_and_held_control_preserve_the_actual_wind_gravity_body_motion() {
    let mut airborne = healthy(actor(8 * ONE, 7));
    airborne.movement.words.body.contact.landing.entry.word_8c = 0x7b;
    airborne.movement.words.body.contact.landing.velocity_x = ONE;
    airborne
        .movement
        .words
        .body
        .contact
        .landing
        .entry
        .velocity_y = ONE;
    airborne.movement.words.provider.current.resource_8 = 0x2e;
    let mut owner = new_session(
        [Some(airborne), None, None],
        GameRandomStreams::from_states(RNG),
        0,
        (0, 0),
        (200, 0x2000, 0x4000),
    )
    .unwrap();
    let rows = [0; 768];
    owner
        .tick(deep_terrain(&rows), &[cmd(0, 0x403), cmd(0, 0x3ff)])
        .unwrap();
    let actor = owner.actors()[0].unwrap();
    assert_eq!(actor.words().body.contact.word_1a0, u32::MAX);
    assert_eq!(actor.words().body.contact.landing.velocity_x, ONE + 0x2000);
    assert_eq!(
        actor.words().body.contact.landing.entry.velocity_y,
        ONE + 0x4000
    );
    assert_eq!(
        actor.words().body.contact.landing.position,
        GroundPosition::new(9 * ONE + 0x2000, 5 * ONE + 0x4000)
    );
    assert_eq!(actor.words().control.word_1cc, 0);
    assert_eq!(actor.words().body.contact.landing.entry.word_8c, 0x7b);
    assert_eq!(owner.random(), RNG);
}

#[test]
fn manual_walking_phase_requires_the_original_zero_rate_provider_gate() {
    let rows = floor_rows();
    for rate in [0, ONE, -ONE] {
        let mut control = actor(4 * ONE, 7);
        control.movement.resources = MovementResources::new(&[MovementResourceRecord {
            resource: 0x25,
            rate,
            loop_word: 1,
            divisor: 1,
        }])
        .unwrap();
        control.step(floor(&rows), &[0x400]).unwrap();
        assert_eq!(control.words().control.word_1e0, 0xf5c);
        assert_eq!(
            control.words().provider.current.phase_c,
            if rate == 0 { 0xf5c } else { 0 }
        );
        control.step(floor(&rows), &[0x400]).unwrap();
        assert_eq!(control.words().control.word_1e0, 2 * 0xf5c);
        assert_eq!(
            control.words().provider.current.phase_c,
            if rate == 0 {
                2 * 0xf5c
            } else {
                (rate / ONE * 0x51e) as u32
            }
        );
    }
}

#[test]
fn positive_fall_scalar_keeps_blocked_roster_cells_and_still_emits_impact_effect() {
    let mut falling = healthy(actor(8 * ONE, 7));
    falling.movement.words.body.contact.landing.position.y = 148 * ONE;
    falling.movement.words.body.contact.landing.entry.word_8c = 0x7d;
    falling.movement.words.body.contact.landing.entry.velocity_y = 12 * ONE;
    falling.movement.words.provider.current.resource_8 = 0x17;
    falling.movement.words.body.contact.landing.entry.word_78 = 10;
    falling.health.as_mut().unwrap().context_1150 = 1;
    let before = falling.health.unwrap();
    let mut owner = deep_session([Some(falling), None, None]);
    let rows = deep_rows();
    owner.tick(deep_terrain(&rows), &[]).unwrap();
    let actor = owner.actors()[0].unwrap();
    let health = actor.health().unwrap();
    assert_eq!(
        (health.current, health.pending, health.word_178),
        (before.current, before.pending, before.word_178)
    );
    assert!(actor.health_requests().iter().all(Option::is_none));
    assert_eq!(actor.words().body.contact.landing.entry.word_8c, 0x74);
    assert_eq!(actor.movement().requests()[0].unwrap().tag, 23);
    assert_eq!(actor.movement().requests()[0].unwrap().words[2], 0x297);
    assert_eq!(actor.movement().requests()[1].unwrap().tag, 24);
    assert_eq!(
        actor.movement().requests()[1].unwrap().words,
        [0xc0000, 0x10000, 0x1999]
    );
}

fn healthy(mut actor: PreparedControl) -> PreparedControl {
    actor.movement.resources = MovementResources::new(
        &[
            0x18, 0x1b, 0x1e, 0x25, 0x2e, 0x1d, 0x1c, 0x17, 0x1ad, 0x1b6, 0x1b0, 0x1b3, 0x1f, 0x22,
        ]
        .map(|resource| MovementResourceRecord {
            resource,
            rate: ONE,
            loop_word: 0,
            divisor: 1,
        }),
    )
    .unwrap();
    actor.with_health(MovementHealth {
        current: 100,
        pending: 7,
        word_178: 0xabcdef,
        word_17c: 1,
        word_190: 0,
        word_1fc: 0,
        word_200: 0,
        context_1150: 0,
        context_1154: 0,
    })
}

fn deep_rows() -> [u8; 768] {
    let mut rows = [0; 768];
    rows[5 * 4] = 0x1f;
    rows[160 * 4..].fill(0xff);
    rows
}

fn deep_terrain(rows: &[u8; 768]) -> MovementTerrain<'_> {
    MovementTerrain::new(
        MonoMask::new(MaskLayout::packed(32, 192).unwrap(), rows).unwrap(),
        pixel_mask(),
        0,
        0,
    )
}

fn deep_session(actors: [Option<PreparedControl>; 3]) -> PreparedMovementSession<3> {
    new_session(
        actors,
        GameRandomStreams::from_states(RNG),
        0,
        (0, 0),
        (200, 0, 0x4000),
    )
    .unwrap()
}

fn bytes(
    owner: &PreparedMovementSession<3>,
) -> [u8; 4804 + 3 * (516 + crate::worm_movement::MatchToolWords::WORDS) * 4] {
    let mut bytes = [0; 4804 + 3 * (516 + crate::worm_movement::MatchToolWords::WORDS) * 4];
    owner.encode_canonical(&mut bytes).unwrap();
    bytes
}

#[test]
fn walking_off_ledge_retains_fast_mode_until_real_floor_damage_then_recovers_idle() {
    let mut owner = deep_session([
        Some(healthy(actor(4 * ONE, 7))),
        None,
        Some(healthy(actor(2 * ONE, 9))),
    ]);
    let mut repeated = owner;
    let rows = deep_rows();
    let terrain = deep_terrain(&rows);
    let mut saw_air = false;
    let mut saw_fast = false;
    let mut saw_damage = false;
    let mut damage_tick = None;
    for tick in 0..140 {
        let command = [cmd(0, 0x400)];
        let commands = if tick < 3 { &command[..] } else { &[] };
        let report = owner.tick(terrain, commands).unwrap();
        assert_eq!(repeated.tick(terrain, commands).unwrap(), report);
        assert_eq!(bytes(&owner), bytes(&repeated), "tick {tick}");
        let actor = owner.actors()[0].unwrap();
        let mode = actor.words().body.contact.landing.entry.word_8c;
        saw_air |= mode == 0x7b;
        saw_fast |= mode == 0x7d;
        if tick == 34 {
            assert_eq!(mode, 0x7d);
            assert_eq!(actor.health().unwrap().current, 100);
            assert_eq!(actor.words().body.contact.landing.entry.word_154, 0x85);
        }
        if actor.health().unwrap().current < 100 && !saw_damage {
            assert!(saw_air && saw_fast);
            assert_eq!(mode, 0x74);
            assert_eq!(actor.words().provider.current.resource_8, 0x1b6);
            assert_eq!(actor.words().body.contact.landing.position.y, 160 * ONE - 1);
            let health = actor.health().unwrap();
            assert_eq!((health.current, health.pending), (88, 19));
            assert_eq!(health.pending, 7 + 100 - health.current);
            assert_eq!(health.word_178, 0);
            let notification = actor.health_requests()[0].unwrap();
            assert_eq!(
                notification.notification.payload_words(),
                &[7, 3, (100 - health.current) as u32, 1]
            );
            assert_eq!(
                actor.movement().requests()[notification.request_index as usize]
                    .unwrap()
                    .tag,
                0x423
            );
            saw_damage = true;
            damage_tick = Some(tick);
        }
        assert!(owner.actors()[1].is_none());
        assert_eq!(owner.actors()[2].unwrap().health().unwrap().current, 100);
    }
    assert!(saw_damage, "fast fall must reach actual damageable contact");
    assert_eq!(damage_tick, Some(37));
    assert_eq!(
        owner.actors()[0]
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c,
        0x65
    );
    assert_eq!(terrain.terrain().rows(), &rows);
}

#[test]
fn late_control_failure_after_fall_health_and_rng_keeps_all_committed_bytes() {
    let mut falling = healthy(actor(8 * ONE, 7));
    falling.movement.words.body.contact.landing.position.y = 148 * ONE;
    falling.movement.words.body.contact.landing.entry.word_8c = 0x7d;
    falling.movement.words.body.contact.landing.entry.velocity_y = 12 * ONE;
    falling.movement.words.provider.current.resource_8 = 0x17;
    falling.movement.words.body.contact.landing.entry.word_78 = 10;
    let mut late = healthy(actor(2 * ONE, 9));
    late.movement.words.provider.current.divisor_18 = 0;
    let mut owner = deep_session([Some(falling), None, Some(late)]);
    let before = owner;
    let rows = deep_rows();
    assert!(matches!(
        owner.tick(deep_terrain(&rows), &[]),
        Err(MovementSessionError::Actor {
            slot: 2,
            error: PreparedControlError::Provider(_)
        })
    ));
    assert_eq!(owner, before);
    assert_eq!(bytes(&owner), bytes(&before));
    let mut repaired = late;
    repaired.movement.words.provider.current.divisor_18 = 1;
    let mut accepted = deep_session([Some(falling), None, Some(repaired)]);
    accepted.tick(deep_terrain(&rows), &[]).unwrap();
    assert!(accepted.actors()[0].unwrap().health().unwrap().current < 100);
    assert_ne!(accepted.random(), RNG);
}

#[test]
fn fast_fall_guard_copies_coefficient_before_signed_threshold_and_rejects_active_action() {
    let rows = [0; 768];
    for velocity in [0x7ffff, 0x80000, 0x80001, i32::MIN, -1] {
        let mut control = healthy(actor(8 * ONE, 7));
        control.movement.words.body.contact.landing.entry.word_8c = 0x7b;
        control.movement.words.body.contact.landing.entry.velocity_y = velocity;
        control.movement.words.provider.current.resource_8 = 0x2e;
        control.step(deep_terrain(&rows), &[]).unwrap();
        assert_eq!(control.words().body.contact.landing.entry.word_154, 0x85);
        assert_eq!(
            control.words().body.contact.landing.entry.word_8c,
            if velocity >= 0x80000 { 0x7d } else { 0x7b }
        );
        let mut rejected = control;
        rejected.movement.words.control.word_13c = 1;
        let before = rejected;
        assert!(rejected.step(deep_terrain(&rows), &[]).is_err());
        assert_eq!(rejected, before);
    }
}
