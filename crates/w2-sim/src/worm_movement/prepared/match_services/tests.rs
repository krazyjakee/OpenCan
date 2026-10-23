//! Synthetic fixtures reuse the selected accepted-movement regression profile.
//! Source only: the consuming coordinator runs validation after API adoption.
use super::super::MovementTerrainBody;
use super::super::accepted_tests::{ONE, RNG, actor, new_session};
use super::*;
use crate::TickIndex;
use crate::ground_step::GroundPosition;
use crate::random::GameRandomStream;
use crate::terrain::{MaskLayout, MonoMask};
use crate::test_support::{cmd, pixel_mask};

mod queued_audio;

#[test]
fn constraint_scalars_segments_and_fc_commit_share_one_transactional_actor() {
    use crate::mobility_tools::constraint::{ConstraintField as F, ConstraintSegmentField as S};
    let mut owner = owner();
    let initial = owner;
    let rejected = owner.transact_match(|services| {
        services.set_constraint_field(0, F::AnchorX108, 0xf1234567)?;
        services.set_constraint_field(0, F::Count114, 257)?;
        services.allocate_constraint_segments(0)?;
        services.set_constraint_segment(0, 255, S::Angle4, 0x87654321)?;
        services.commit_registry_position(0, GroundPosition { x: -7, y: 19 })?;
        Err::<(), _>(MovementSessionError::Bounds("late constraint receiver"))
    });
    assert!(rejected.is_err());
    assert_eq!(owner, initial);
    owner
        .transact_match(|services| {
            services.set_constraint_field(0, F::AnchorX108, 0xf1234567)?;
            services.set_constraint_field(0, F::Count114, 257)?;
            assert_eq!(services.constraint_field(0, F::Count114)?, 257);
            services.allocate_constraint_segments(0)?;
            services.set_constraint_segment(0, 255, S::Angle4, 0x87654321)?;
            //Synchronous common callbacks mutate the SAME current cells; another
            //scalar write must neither restore a held state nor erase this prefix.
            services.set_constraint_field(0, F::Length110, 0x30000)?;
            services.set_constraint_field(0, F::VelocityXd8, 0x12345)?;
            services.commit_registry_position(0, GroundPosition { x: -7, y: 19 })?;
            services.set_constraint_field(0, F::Count114, 257)?;
            assert_eq!(services.constraint_segment(0, 255, S::Angle4)?, 0x87654321);
            assert_eq!(services.constraint_field(0, F::Length110)?, 0x30000);
            assert_eq!(services.constraint_field(0, F::VelocityXd8)?, 0x12345);
            assert!(
                services
                    .set_constraint_segment(0, 256, S::Word0, 1)
                    .is_err()
            );
            services.release_constraint_segments(0)?;
            assert!(services.constraint_segment(0, 255, S::Angle4).is_err());
            //Reallocation changes presence only; it is the kernel, not storage,
            //that clears the live prefix in original order.
            services.allocate_constraint_segments(0)?;
            assert_eq!(services.constraint_segment(0, 255, S::Angle4)?, 0x87654321);
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
    let actor = owner.actors()[0].unwrap();
    assert_eq!(
        actor.words().body.contact.landing.position,
        GroundPosition { x: -7, y: 19 }
    );
    assert_eq!(actor.words().body.contact.landing.wake_f4, 0);
    assert_eq!(actor.constraint().count_114, 257);
    assert_eq!(owner.random(), initial.random());
    let mut short = [0xa5; 32];
    assert!(actor.encode_canonical(&mut short).is_err());
    assert_eq!(short, [0xa5; 32]);
}

#[test]
fn retained_tool_words_distinguish_unbound_from_zero_and_roll_back_with_actor() {
    use crate::worm_movement::ToolCoefficient;
    let mut owner = owner();
    let initial = owner;
    let original = encoded(&owner);
    owner
        .transact_match(|services| {
            services.set_tool_coefficient(0, ToolCoefficient::C0, 0)?;
            services.set_tool_coefficient(0, ToolCoefficient::C8, -328)?;
            services.set_tool_clearance(0, -12)?;
            services.set_tool_word_2ac(0, 0xfedc1234)?;
            services.set_roster_tool_word(0, 0xf00, 1)?;
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
    let actor = owner.actors()[0].unwrap();
    let retained = actor.tools();
    assert_eq!(retained.coefficient_c0, Some(0));
    assert_eq!(retained.coefficient_c8, Some(-328));
    assert_eq!(retained.clearance_198, Some(-12));
    assert_eq!(retained.word_2ac, 0xfedc1234);
    assert_eq!(retained.roster_f00, 1);
    assert_ne!(encoded(&owner), original);
    assert_eq!(owner.random(), initial.random());
    let before = owner;
    assert!(
        owner
            .transact_match(|services| {
                services.set_tool_coefficient(0, ToolCoefficient::C0, 12)?;
                services.set_roster_tool_word(0, 0xf80, 9)?;
                services.set_roster_tool_word(0, 0x60c0, 1)?;
                Err::<(), _>(MovementSessionError::Bounds("late tool receiver"))
            })
            .is_err()
    );
    assert_eq!(owner, before);
    assert_eq!(encoded(&owner), encoded(&before));
}

#[test]
fn post_principal_roster_tail_releases_a_herd_latch_only_outside_action_modes() {
    let mut owner = owner();
    owner
        .transact_match(|services| {
            //4194f0's65 entry while2a0 is retained latches415f00(1).
            services.set_match_herd_total(0, 3)?;
            services.enter_match_pose(0, 0x65, false, &[])?;
            assert_eq!(services.actor(0)?.tools().roster_f00, 1);
            assert!(!services.release_match_roster(0)?);
            assert_eq!(services.actor(0)?.tools().roster_f00, 1);
            //425520/419480 clear2a0 without a mode entry; 41a9a0 releases.
            services.set_match_herd_total(0, 0)?;
            assert!(services.release_match_roster(0)?);
            assert_eq!(services.actor(0)?.tools().roster_f00, 0);
            assert!(!services.release_match_roster(0)?);
            //An action mode keeps its own busy word.
            services.enter_match_pose(0, 0x6a, false, &[])?;
            assert_eq!(services.actor(0)?.tools().roster_f00, 1);
            assert!(!services.release_match_roster(0)?);
            assert_eq!(services.actor(0)?.tools().roster_f00, 1);
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
}

#[test]
fn attached_physical_sweep_uses_retained_segments_and_outer_rollback_without_another_tick() {
    use crate::mobility_tools::constraint::{ConstraintField as F, ConstraintSegmentField as S};
    use crate::worm_movement::ToolCoefficient;
    let mut owner = owner();
    let rows = [0; 256];
    let terrain = empty_terrain(&rows);
    let initial = owner;
    let run = |services: &mut MovementMatchServices<'_, 3>| -> Result<(), MovementSessionError> {
        //Explicit numeric attached-body fixture, not a fabricated human/tool
        //admission. The actual normal journey has its separate checked Start.
        let position = services.actor(0)?.words().body.contact.landing.position;
        services.set_constraint_field(0, F::AnchorX108, position.x as u32)?;
        services.set_constraint_field(
            0,
            F::AnchorY10c,
            position.y.wrapping_sub(12 * ONE) as u32,
        )?;
        services.set_constraint_field(0, F::Length110, (12 * ONE) as u32)?;
        services.set_constraint_field(0, F::Count114, 2)?;
        services.allocate_constraint_segments(0)?;
        services.set_constraint_segment(0, 0, S::Angle4, 0x8000)?;
        services.set_constraint_field(0, F::Active104, 1)?;
        services.set_motion(0, MotionVelocity { x: ONE, y: 0 }, 0)?;
        services.set_tool_coefficient(0, ToolCoefficient::C0, ONE)?;
        services.set_tool_coefficient(0, ToolCoefficient::C8, 0)?;
        let environment = services.environment();
        let registry = crate::dry_motion_update::DryMotionRegistryWords {
            word_330: 0,
            waterline_334: environment.waterline,
            word_338: 0,
            word_33c: 0,
            slot_index: 0,
            accepted_counter_268: services.accepted_counter(),
            context_9d1d: environment.context,
        };
        services.with_actor(0, |actor, random| {
            actor
                .registry_match_step(
                    terrain,
                    MovementTerrainBody {
                        category: 18,
                        class_word_50: 11,
                        velocity: MotionVelocity { x: 0, y: 0 },
                    },
                    registry,
                    random,
                )
                .map_err(|error| MovementSessionError::Actor { slot: 0, error })?;
            Ok(())
        })?;
        assert_ne!(
            services.actor(0)?.words().body.contact.landing.position,
            position
        );
        assert_ne!(
            services.actor(0)?.constraint().segments_130[0].angle_delta_4,
            0x8000
        );
        assert_eq!(services.actor(0)?.constraint().count_114, 2);
        Ok(())
    };
    assert!(
        owner
            .transact_match(|services| {
                run(services)?;
                Err::<(), _>(MovementSessionError::Bounds("late attached callback"))
            })
            .is_err()
    );
    assert_eq!(owner, initial);
    assert_eq!(encoded(&owner), encoded(&initial));
    owner.transact_match(run).unwrap();
    assert_eq!(owner.random(), initial.random());
    assert_eq!(owner.next_tick(), initial.next_tick());
    assert_eq!(
        owner.actors()[0]
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .entry
            .word_130,
        1
    );
}

fn health() -> MovementHealth {
    MovementHealth {
        current: 100,
        pending: 7,
        word_178: u32::MAX,
        word_17c: 1,
        word_190: 0,
        word_1fc: 0,
        word_200: 0,
        context_1150: 0,
        context_1154: 0,
    }
}

fn owner() -> PreparedMovementSession<3> {
    new_session(
        [
            Some(actor(4 * ONE, 7).with_health(health())),
            None,
            Some(actor(10 * ONE, 9).with_health(health())),
        ],
        GameRandomStreams::from_states(RNG),
        17,
        (91, 42),
        (64, 0, 0),
    )
    .unwrap()
}

fn empty_terrain(rows: &[u8; 256]) -> MovementTerrain<'_> {
    MovementTerrain::new(
        MonoMask::new(MaskLayout::packed(32, 64).unwrap(), rows).unwrap(),
        pixel_mask(),
        0,
        0,
    )
}

fn encoded(
    owner: &PreparedMovementSession<3>,
) -> [u8; 8192 + 3 * (516 + crate::worm_movement::MatchToolWords::WORDS) * 4] {
    let mut bytes = [0; 8192 + 3 * (516 + crate::worm_movement::MatchToolWords::WORDS) * 4];
    assert_eq!(
        owner.encode_canonical(&mut bytes).unwrap(),
        owner.canonical_len()
    );
    bytes
}

#[test]
fn shared_rng_and_environment_continue_into_the_existing_movement_tick() {
    let mut first = actor(4 * ONE, 7).with_health(health());
    first.movement.words.body.contact.landing.entry.word_8c = 0x7b;
    first.movement.words.body.contact.landing.velocity_x = ONE;
    first.movement.words.body.contact.landing.entry.velocity_y = ONE;
    let mut session = owner();
    // The fixture initialization is explicit; match APIs do not replace actors.
    session.actors[0] = Some(first);
    let mut expected = GameRandomStreams::from_states(RNG);
    let first_draw = expected.next_u32(GameRandomStream::State113c);
    let second_draw = expected.next_u32(GameRandomStream::State1138);
    session
        .transact_match(|services| {
            let observed = services.with_random(|random| {
                Ok::<_, MovementSessionError>((
                    random.next_u32(GameRandomStream::State113c),
                    random.next_u32(GameRandomStream::State1138),
                ))
            })?;
            assert_eq!(observed, (first_draw, second_draw));
            services.set_environment(MovementEnvironment {
                waterline: 64,
                force_x: 0x2000,
                force_y: 0x4000,
                context: 0x9a,
            });
            assert_eq!(services.actor(0)?.movement.context_9d1d, 0x9a);
            assert_eq!(services.actor(2)?.movement.context_9d1d, 0x9a);
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
    assert_eq!(session.random(), expected.states());
    assert_eq!(session.next_tick(), TickIndex(17));
    let rows = [0; 256];
    session.tick(empty_terrain(&rows), &[]).unwrap();
    let first = session.actors()[0].as_ref().unwrap();
    assert_eq!(first.words().body.contact.landing.velocity_x, 0x12000);
    assert_eq!(first.words().body.contact.landing.entry.velocity_y, 0x14000);
    assert_eq!(
        first.words().body.contact.landing.position,
        GroundPosition::new(4 * ONE + 0x12000, 4 * ONE + 0x14000)
    );
    assert_eq!(session.random(), expected.states());
    assert_eq!(session.next_tick(), TickIndex(18));
    // A subsequent match call continues those same already-advanced words.
    session
        .transact_match(|services| {
            services.with_random(|random| {
                assert_eq!(
                    random.next_u32(GameRandomStream::State113c),
                    expected.next_u32(GameRandomStream::State113c)
                );
                Ok::<_, MovementSessionError>(())
            })
        })
        .unwrap();
    assert_eq!(session.random(), expected.states());
}

#[test]
fn removal_preserves_holes_physical_identity_and_outgoing_requests() {
    let mut session = owner();
    for actor in session.actors.iter_mut().flatten() {
        actor.movement.emit(0x777, [11, 12, 13]).unwrap();
    }
    let original = session;
    let outgoing = session
        .transact_match(|services| services.remove_actor(0))
        .unwrap();
    assert_eq!(outgoing.words().body.contact.landing.entry.word_134, 7);
    assert_eq!(outgoing.movement().requests()[0].unwrap().tag, 0x777);
    assert!(session.actors()[0].is_none());
    assert!(session.actors()[1].is_none());
    assert_eq!(
        session.actors()[2]
            .as_ref()
            .unwrap()
            .words()
            .body
            .contact
            .landing
            .entry
            .word_134,
        9
    );
    assert_eq!(session.next_tick(), original.next_tick());
    assert_eq!(session.random(), original.random());
    let after_removal = session;
    let rows = [0; 256];
    assert!(
        session
            .tick(empty_terrain(&rows), &[cmd(0, 0x3ff)])
            .is_err()
    );
    assert_eq!(session, after_removal);
}

#[test]
fn late_failure_retains_the_complete_owner_encoding() {
    let mut session = owner();
    session.actors[0]
        .as_mut()
        .unwrap()
        .movement
        .emit(0x888, [1, 2, 3])
        .unwrap();
    let before = session;
    let bytes = encoded(&session);
    let context = WormControlContext {
        input_gate_9d3a: 1,
        boost_1148: 3,
    };
    assert!(
        session
            .transact_match(|services| {
                services.with_random(|random| {
                    random.next_u32(GameRandomStream::State30c8);
                    Ok::<_, MovementSessionError>(())
                })?;
                services.set_environment(MovementEnvironment {
                    waterline: -23,
                    force_x: -0x2000,
                    force_y: 0x1234,
                    context: 0x41,
                });
                services.set_motion(2, MotionVelocity::new(i32::MIN, i32::MAX), 9)?;
                services.damage(2, 12, 0)?;
                services.remove_actor(0)?;
                services.set_control_context(1, context)
            })
            .is_err()
    );
    assert_eq!(session, before);
    assert_eq!(encoded(&session), bytes);
}

#[test]
fn scalar_damage_keeps_full_payload_and_its_existing_ordered_request_index() {
    let mut session = owner();
    session.actors[2]
        .as_mut()
        .unwrap()
        .movement
        .emit(0x999, [4, 5, 6])
        .unwrap();
    let provider = session.actors()[2].as_ref().unwrap().words().provider;
    let removed = session
        .transact_match(|services| services.damage(2, 12, 0))
        .unwrap();
    assert_eq!(removed, 12);
    let actor = session.actors()[2].as_ref().unwrap();
    assert_eq!(actor.health().unwrap().current, 88);
    assert_eq!(actor.health().unwrap().pending, 19);
    assert_eq!(actor.health().unwrap().word_178, 0);
    let notification = actor.health_requests()[0].unwrap();
    assert_eq!(notification.request_index, 1);
    assert_eq!(notification.notification.payload_words(), &[9, 3, 12, 1]);
    assert_eq!(actor.movement().requests()[0].unwrap().tag, 0x999);
    assert_eq!(actor.movement().requests()[1].unwrap().tag, 0x423);
    assert_eq!(actor.movement().requests()[1].unwrap().words, [9, 3, 12]);
    assert_eq!(actor.words().provider, provider);
    session
        .transact_match(|services| services.damage(2, 1, 0))
        .unwrap();
    let before = session;
    // Even a handled per-operation failure cannot partially update this actor.
    session
        .transact_match(|services| {
            assert!(services.damage(2, 1, 0).is_err());
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
    assert_eq!(session, before);
    assert_eq!(encoded(&session), encoded(&before));
}

#[test]
fn failed_random_or_provider_entry_is_atomic_even_when_the_match_handles_the_error() {
    let mut session = owner();
    session.actors[0]
        .as_mut()
        .unwrap()
        .movement
        .words
        .body
        .contact
        .landing
        .entry
        .word_8c = 0x7d;
    session.actors[0]
        .as_mut()
        .unwrap()
        .movement
        .words
        .body
        .contact
        .landing
        .entry
        .word_210 = 1;
    let before = session;
    let rows = [0; 256];
    session
        .transact_match(|services| {
            let result = services.with_random(|random| {
                random.next_u32(GameRandomStream::State1138);
                Err::<(), _>(MovementSessionError::Bounds(
                    "synthetic projectile rejection",
                ))
            });
            assert!(result.is_err());
            // Actual74 entry draws a voice before discovering absent1b6 metadata.
            assert!(services.enter_mode(0, empty_terrain(&rows), 0x74).is_err());
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
    assert_eq!(session, before);
    assert_eq!(encoded(&session), encoded(&before));
}

#[test]
fn absent_health_or_out_of_range_update_cannot_create_an_actor_or_roster_binding() {
    let mut session = owner();
    session.actors[2].as_mut().unwrap().health = None;
    let before = session;
    session
        .transact_match(|services| {
            assert!(services.set_health(2, health()).is_err());
            assert!(services.damage(2, 1, 1).is_err());
            assert!(
                services
                    .set_motion(usize::MAX, MotionVelocity { x: 1, y: 2 }, 0)
                    .is_err()
            );
            assert!(services.remove_actor(1).is_err());
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
    assert_eq!(session, before);
    assert_eq!(encoded(&session), encoded(&before));
}

#[test]
fn synchronous_actor_service_mutations_precede_later_physical_visits_and_late_errors_rollback() {
    use core::cell::RefCell;
    let rows = [0; 256];
    let terrain = empty_terrain(&rows);
    let mut session = owner();
    let before = encoded(&session);
    let visited = RefCell::new([usize::MAX; 2]);
    let result = session.tick_service_stages(
        terrain,
        &[],
        |_| Ok(()),
        |slot, services| {
            visited.borrow_mut()[slot / 2] = slot;
            if slot == 0 {
                services.with_actor(slot, |actor, random| {
                    actor.combat.damage_1ec = 7;
                    random.next_u32(GameRandomStream::State1138);
                    Ok(())
                })?;
                services.damage(2, 17, 0)?;
            } else {
                assert_eq!(services.actor(slot)?.health().unwrap().current, 83);
                assert_eq!(services.actor(0)?.combat().damage_1ec, 7);
                return Err(MovementSessionError::Bounds("late synchronous contact"));
            }
            Ok(true)
        },
        |_, _| {},
    );
    assert!(result.is_err());
    assert_eq!(*visited.borrow(), [0, 2]);
    assert_eq!(encoded(&session), before);
    let report = session
        .tick_service_stages(
            terrain,
            &[],
            |_| Ok(()),
            |slot, services| {
                if slot == 0 {
                    services.damage(2, 17, 0)?;
                } else {
                    assert_eq!(services.actor(2)?.health().unwrap().current, 83);
                }
                Ok(true)
            },
            |_, _| {},
        )
        .unwrap();
    assert_eq!(report.control_visits, 2);
    assert!(session.actors()[1].is_none());
    assert_eq!(session.actors()[2].unwrap().health().unwrap().current, 83);
}

#[test]
fn failed_local_actor_closure_keeps_its_rng_requests_and_combat_words_when_outer_stage_handles_error()
 {
    let mut session = owner();
    let before = encoded(&session);
    session
        .transact_match(|services| {
            let result = services.with_actor(0, |actor, random| {
                actor.combat.hit_latch_158 = 1;
                actor.emit_match_voice(0x26).unwrap();
                random.next_u32(GameRandomStream::State1138);
                Err::<(), _>(MovementSessionError::Bounds("local contact rollback"))
            });
            assert!(result.is_err());
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
    assert_eq!(encoded(&session), before);
}

#[test]
fn match_request_window_drains_only_after_complete_payload_retention_succeeds() {
    let mut session = owner();
    session
        .transact_match(|services| {
            services.emit_match_voice(0, 0x26)?;
            services.damage(0, 11, 0)?;
            let before = *services.actor(0)?;
            let rejected = services.drain_match_requests(0, |requests, health| {
                assert_eq!(requests.len(), 2);
                assert_eq!(health.iter().flatten().count(), 1);
                Err::<(), _>(MovementSessionError::Bounds("receipt rejected"))
            });
            assert!(rejected.is_err());
            assert_eq!(*services.actor(0)?, before);
            let retained = services
                .drain_match_requests(0, |requests, health| Ok((requests[1], health[0])))?;
            assert_eq!(
                retained.0.unwrap().tag,
                crate::worm_damage::DAMAGE_EVENT_TAG
            );
            assert_eq!(retained.1.unwrap().request_index, 1);
            assert!(services.actor(0)?.movement().requests().is_empty());
            assert!(
                services
                    .actor(0)?
                    .health_requests()
                    .iter()
                    .all(Option::is_none)
            );
            assert_eq!(services.actor(0)?.health().unwrap().current, 89);
            Ok::<_, MovementSessionError>(())
        })
        .unwrap();
}

#[test]
fn actor_stage_window_drain_observes_remainder_from_zero_without_duplicate_old_cues() {
    use core::cell::RefCell;
    let rows = [0; 256];
    let terrain = empty_terrain(&rows);
    let mut session = owner();
    let observed = RefCell::new(([0u32; 4], 0usize));
    session
        .tick_service_stages(
            terrain,
            &[],
            |services| {
                for cue in 1..=3 {
                    services.emit_match_voice(0, cue)?;
                }
                Ok(())
            },
            |slot, services| {
                if slot == 0 {
                    services.drain_match_requests(slot, |requests, _| {
                        assert_eq!(requests.iter().flatten().filter(|r| r.tag == 9).count(), 3);
                        Ok(())
                    })?;
                    services.emit_match_voice(0, 4)?;
                }
                Ok(true)
            },
            |_, requests| {
                for request in requests.iter().flatten().filter(|request| request.tag == 9) {
                    let mut values = observed.borrow_mut();
                    let i = values.1;
                    values.0[i] = request.words[1];
                    values.1 += 1;
                }
            },
        )
        .unwrap();
    assert_eq!(*observed.borrow(), ([1, 2, 3, 4], 4));
}
