use super::*;
use crate::ground_step::GroundStep;
use crate::movement_entry::{MovementEntryServices, movement_entry};
use crate::provider_phase::ProviderPhaseEntry;
use crate::random::GameRandomStates;
use crate::test_support::{UNIT_CONTACT, movement_words as fixture};
use crate::worm_movement::{MovementResourceRecord, MovementResources};
use crate::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

/// Static terrain and every body whose slot 10 returns zero.
struct ZeroSlot10;

impl<E> ContactedSlot10<E> for ZeroSlot10 {
    fn respond(
        &mut self,
        _: &WormMovementWords,
        _: u32,
        _: &mut MotionVelocity,
        _: &mut GameRandomStreams,
    ) -> Result<Option<MotionVelocity>, E> {
        Ok(None)
    }
}

fn run_contact(
    words: &mut WormMovementWords,
    contact_velocity: &mut MotionVelocity,
    context: MovementContactContext,
    random: &mut GameRandomStreams,
    services: &mut Services,
) -> Result<MovementContactOutcome, MovementContactError<u8>> {
    movement_contact(
        words,
        contact_velocity,
        context,
        random,
        &mut ZeroSlot10,
        services,
    )
}

fn words(mode: u32) -> WormMovementWords {
    let mut actor = fixture(mode);
    actor.body.contact.landing.velocity_x = 3 * ONE;
    actor.body.contact.landing.entry.velocity_y = 2 * ONE;
    actor.body.contact.landing.entry.word_22c = u32::MAX;
    actor.body.contact.landing.entry.word_78 = if mode == 0x76 { 11 } else { 9 };
    actor.body.contact.parameters = UNIT_CONTACT;
    actor.body.contact.response_word_88 = 0;
    actor.provider.current.resource_8 = if mode == 0x76 { 0x1b } else { 0x2e };
    actor.body.contact.word_19c = 7;
    actor.body.contact.word_1a0 = 0x87654321;
    actor
}
fn random() -> GameRandomStreams {
    GameRandomStreams::from_states(GameRandomStates {
        state_30c8: 0xfeedbeef,
        state_113c: 0x87654321,
        state_1138: 0,
    })
}
fn context(edge: u32, class: u32) -> MovementContactContext {
    MovementContactContext {
        raw_edge: edge,
        contacted_class: class,
        context_9d1d: 0x85,
        accepted_counter_268: 1000,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Position(GroundPosition),
    Enter(u32),
    Voice(u32),
    Pair,
    Clear,
    Push(u32),
    Remove,
    Insert,
    Free(u32),
    Metadata(u32),
    Register(u32),
    Flag(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seen {
    kind: Kind,
    actor: Option<WormMovementWords>,
}
struct Services {
    requests: [Option<Seen>; 24],
    count: usize,
    accepted: [Result<bool, u8>; 4],
    position_count: usize,
    pair: [u32; 2],
    metadata: MovementResources,
    fail_voice: bool,
    fail_flag: bool,
}
impl Services {
    fn new() -> Self {
        Self {
            requests: [None; 24],
            count: 0,
            accepted: [Ok(false); 4],
            position_count: 0,
            pair: [0, 0],
            fail_voice: false,
            fail_flag: false,
            metadata: MovementResources::new(&[
                MovementResourceRecord::from_loaded_sprite(0x22, ONE as u32, 1, 3),
                MovementResourceRecord::from_loaded_sprite(0x1f, ONE as u32, 1, 4),
                MovementResourceRecord::from_loaded_sprite(0x14b, ONE as u32, 1, 5),
            ])
            .unwrap(),
        }
    }
    fn record(&mut self, kind: Kind, actor: Option<WormMovementWords>) {
        self.requests[self.count] = Some(Seen { kind, actor });
        self.count += 1;
    }
}
impl WormMovementServices for Services {
    type Error = u8;
    fn ground(&mut self, _: GroundPosition, _: i32, _: i32) -> Result<GroundStep, u8> {
        panic!("contact does not request ordinary ground search")
    }
    fn accept_position(&mut self, position: GroundPosition) -> Result<bool, u8> {
        self.record(Kind::Position(position), None);
        let result = self.accepted[self.position_count];
        self.position_count += 1;
        result
    }
    fn enter(&mut self, actor: &mut WormMovementWords, mode: u32) -> Result<(), u8> {
        self.record(Kind::Enter(mode), Some(*actor));
        self.pair = [
            actor.provider.current.resource_8,
            actor.provider.current.phase_c,
        ];
        movement_entry(actor, mode, 0x85, self)
            .map(|_| ())
            .map_err(|_| 9)
    }
    fn coefficients(&mut self, _: u32) -> Result<[i32; 2], u8> {
        panic!("contact does not request launch coefficients")
    }
    fn queue_resource(&mut self, _: &mut WormMovementWords, _: u32) -> Result<(), u8> {
        panic!("contact does not request descent queues")
    }
}
impl WormStateEntryServices for Services {
    type Error = u8;
    fn get_sprite_pair(&mut self, _: &WormStateEntryWords) -> Result<[u32; 2], u8> {
        self.record(Kind::Pair, None);
        Ok(self.pair)
    }
    fn clear_sprite(&mut self, _: &WormStateEntryWords) -> Result<(), u8> {
        self.record(Kind::Clear, None);
        Ok(())
    }
    fn push_sprite(&mut self, _: &WormStateEntryWords, resource: u32) -> Result<(), u8> {
        self.record(Kind::Push(resource), None);
        Ok(())
    }
    fn remove_registry(&mut self, _: &WormStateEntryWords) -> Result<(), u8> {
        self.record(Kind::Remove, None);
        Ok(())
    }
    fn insert_registry(&mut self, _: &WormStateEntryWords) -> Result<(), u8> {
        self.record(Kind::Insert, None);
        Ok(())
    }
    fn free_word(&mut self, _: &WormStateEntryWords, value: u32) -> Result<(), u8> {
        self.record(Kind::Free(value), None);
        Ok(())
    }
    fn register_state(
        &mut self,
        _: &WormStateEntryWords,
        _: [u32; 2],
        mode: u32,
    ) -> Result<(), u8> {
        self.record(Kind::Register(mode), None);
        Ok(())
    }
    fn state_flag(&mut self, _: &WormStateEntryWords, _: [u32; 2], flag: u32) -> Result<u32, u8> {
        self.record(Kind::Flag(flag), None);
        if self.fail_flag {
            Err(9)
        } else {
            Ok(0xdeadbeef)
        }
    }
}
impl MovementEntryServices for Services {
    fn metadata(&mut self, resource: u32) -> Result<ProviderPhaseEntry, u8> {
        self.record(Kind::Metadata(resource), None);
        self.metadata.lookup(resource).map_err(|_| 8)
    }
    fn jump_voice(&mut self, _: &WormMovementWords, _: u32, _: bool) -> Result<(), u8> {
        panic!("landing77 does not request jump voice")
    }
}
impl MovementContactServices for Services {
    fn ceiling_voice(&mut self, actor: &WormMovementWords, cue: u32) -> Result<(), u8> {
        self.record(Kind::Voice(cue), Some(*actor));
        if self.fail_voice { Err(9) } else { Ok(()) }
    }
}

#[test]
fn fire_punch_ceiling_and_support_keep_its_principal_instead_of_entering_landing() {
    for edge in [1, 2, 3, 4] {
        let mut actor = words(0x6c);
        let provider = actor.provider;
        let position = actor.body.contact.landing.position;
        let mut contacted = MotionVelocity::new(0x12345, -0x23456);
        let original_contact = contacted;
        let mut rng = random();
        let mut expected = rng;
        if edge == 1 {
            expected.next_u32(GameRandomStream::State1138);
        }
        let mut service = Services::new();
        let result = run_contact(
            &mut actor,
            &mut contacted,
            context(edge, 18),
            &mut rng,
            &mut service,
        )
        .unwrap();
        assert_eq!(actor.body.contact.landing.entry.word_8c, 0x6c);
        assert_eq!(actor.provider, provider);
        assert_eq!(actor.body.contact.landing.position, position);
        assert_eq!(
            (
                actor.body.contact.landing.velocity_x,
                actor.body.contact.landing.entry.velocity_y,
                actor.body.contact.landing.angular_velocity_e0
            ),
            (0, 0, 0)
        );
        assert_eq!(contacted, original_contact);
        assert_eq!(rng, expected);
        assert!(
            !service
                .requests
                .iter()
                .flatten()
                .any(|request| matches!(request.kind, Kind::Enter(_)))
        );
        if edge == 1 {
            assert!(matches!(result, MovementContactOutcome::Ceiling { .. }));
        } else {
            assert_eq!(result, MovementContactOutcome::Landed);
            assert_eq!(service.position_count, 1);
        }
    }
}

#[test]
fn full_class9_bypasses_ceiling_only_for76_and_other_paths_draw1138_after_clears() {
    for (mode, class) in [(0x76, 9), (0x76, 18), (0x76, 0x10009), (0x7b, 9)] {
        let mut actor = words(mode);
        let before = actor;
        let mut contact = MotionVelocity { x: 1, y: 1 };
        let contact_before = contact;
        let mut rng = random();
        let rng_before = rng;
        let mut service = Services::new();
        let outcome = run_contact(
            &mut actor,
            &mut contact,
            context(1, class),
            &mut rng,
            &mut service,
        )
        .unwrap();
        assert_eq!(
            (
                actor.body.contact.landing.word_224,
                actor.body.contact.landing.word_228,
                actor.body.contact.landing.entry.word_22c
            ),
            (0, 0, 0)
        );
        if mode == 0x76 && class == 9 {
            assert_eq!(outcome, MovementContactOutcome::Reflected);
            assert_eq!(
                (
                    actor.body.contact.landing.velocity_x,
                    actor.body.contact.landing.entry.velocity_y
                ),
                (3 * ONE, -2 * ONE)
            );
            assert_eq!(
                actor.body.contact.landing.angular_velocity_e0,
                before.body.contact.landing.angular_velocity_e0
            );
            assert_eq!(actor.body.contact.word_19c, before.body.contact.word_19c);
            assert_eq!(actor.body.contact.word_1a0, before.body.contact.word_1a0);
            assert_eq!(contact, MotionVelocity { x: 0, y: 0 });
            assert_eq!(rng, rng_before);
            assert_eq!(service.count, 0);
        } else {
            assert_eq!(outcome, MovementContactOutcome::Ceiling { cue: 0x28 });
            assert_eq!(
                (
                    actor.body.contact.landing.angular_velocity_e0,
                    actor.body.contact.landing.velocity_x,
                    actor.body.contact.landing.entry.velocity_y
                ),
                (0, 0, 0)
            );
            assert_eq!(contact, contact_before);
            assert_eq!(
                rng.states(),
                GameRandomStates {
                    state_1138: 0x3c6ef35f,
                    ..rng_before.states()
                }
            );
            assert_eq!(service.count, 1);
            let seen = service.requests[0].unwrap();
            assert_eq!(seen.kind, Kind::Voice(0x28));
            assert_eq!(seen.actor.unwrap(), actor);
        }
    }
}

#[test]
fn hard_ground_runs_full_entry77_with_impact_velocity_provider_and76_response_setter() {
    for mode in [0x76, 0x7b] {
        let mut actor = words(mode);
        actor.body.contact.landing.entry.velocity_y = 6 * ONE;
        actor.body.contact.landing.entry.word_104 = 1;
        let before = actor;
        let mut contact = MotionVelocity { x: 1, y: 1 };
        let mut rng = random();
        let rng_before = rng;
        let mut service = Services::new();
        assert_eq!(
            run_contact(
                &mut actor,
                &mut contact,
                context(3, 18),
                &mut rng,
                &mut service
            )
            .unwrap(),
            MovementContactOutcome::Landed
        );
        let impact = service.requests[1].unwrap();
        assert_eq!(impact.kind, Kind::Enter(0x77));
        let impact_actor = impact.actor.unwrap();
        assert_eq!(
            (
                impact_actor.body.contact.landing.velocity_x,
                impact_actor.body.contact.landing.entry.velocity_y
            ),
            (3 * ONE, 6 * ONE)
        );
        assert_eq!(
            impact_actor.body.contact.landing.position,
            before.body.contact.landing.position
        );
        assert_eq!(impact_actor.body.contact.landing.entry.word_22c, 0);
        assert_eq!(actor.body.contact.landing.entry.word_8c, 0x77);
        assert_eq!(
            actor.body.contact.response_word_88,
            if mode == 0x76 { 1 } else { 0 }
        );
        assert_eq!(
            actor.provider.current,
            service.metadata.lookup(0x22).unwrap()
        );
        assert_eq!(
            (actor.provider.pending_tail_1c, actor.provider.cursor_20),
            (1, 1)
        );
        assert_eq!(actor.body.contact.landing.entry.word_78, 9);
        assert_eq!(actor.body.contact.landing.entry.word_154, 0x85);
        assert_eq!(
            (
                actor.body.contact.landing.velocity_x,
                actor.body.contact.landing.entry.velocity_y,
                actor.body.contact.landing.angular_velocity_e0
            ),
            (0, 0, 0)
        );
        assert_eq!(
            actor.body.contact.landing.wake_f4,
            before.body.contact.landing.wake_f4
        );
        assert_eq!(actor.body.contact.word_19c, before.body.contact.word_19c);
        assert_eq!(actor.body.contact.word_1a0, before.body.contact.word_1a0);
        assert_eq!(contact, MotionVelocity { x: 1, y: 1 });
        assert_eq!(rng, rng_before);
    }
}

#[test]
fn default_modes_skip_landing_and_suffix_uses_strict_vx_and_wrapping_elapsed() {
    for mode in [0x65, 0x66, 0x75, 0x77] {
        let mut actor = words(mode);
        let mut contact = MotionVelocity { x: ONE, y: 0 };
        let mut rng = random();
        let before_rng = rng;
        let mut service = Services::new();
        assert_eq!(
            run_contact(
                &mut actor,
                &mut contact,
                context(3, 18),
                &mut rng,
                &mut service
            )
            .unwrap(),
            MovementContactOutcome::Reflected
        );
        assert_eq!(service.count, 0);
        assert_eq!(rng, before_rng);
        assert_eq!(
            (
                actor.body.contact.landing.velocity_x,
                actor.body.contact.landing.entry.velocity_y
            ),
            (3 * ONE, -2 * ONE)
        );
        assert_eq!(actor.body.contact.word_1a0, 1);
        assert_eq!(actor.body.contact.word_19c, 1000);
    }
    for vx in [-0x6667, -0x6666, 0x6666, 0x6667] {
        for elapsed in [10_u32, 11, u32::MAX] {
            let mut actor = words(0x65);
            actor.body.contact.landing.velocity_x = vx;
            actor.body.contact.landing.entry.velocity_y = ONE;
            actor.body.contact.word_19c = 0xfffffff8;
            let before = actor;
            let mut ctx = context(3, 18);
            ctx.accepted_counter_268 = actor.body.contact.word_19c.wrapping_add(elapsed);
            let mut contact = MotionVelocity { x: ONE, y: 0 };
            let mut rng = random();
            run_contact(
                &mut actor,
                &mut contact,
                ctx,
                &mut rng,
                &mut Services::new(),
            )
            .unwrap();
            let facing = if elapsed > 10 && vx < -0x6666 {
                Some(u32::MAX)
            } else if elapsed > 10 && vx > 0x6666 {
                Some(1)
            } else {
                None
            };
            assert_eq!(
                actor.body.contact.word_1a0,
                facing.unwrap_or(before.body.contact.word_1a0)
            );
            assert_eq!(
                actor.body.contact.word_19c,
                if facing.is_some() {
                    ctx.accepted_counter_268
                } else {
                    before.body.contact.word_19c
                }
            );
        }
    }
}

#[test]
fn side_down_restore_uses_saved_vy_strict_boundary_and_keeps_rejected_restore_pose() {
    for edge in [2, 4] {
        for vy in [-ONE - 1, -ONE, -ONE + 1] {
            let mut actor = words(0x7b);
            actor.body.contact.landing.entry.velocity_y = vy;
            let before = actor;
            let mut service = Services::new();
            service.accepted = [Ok(true), Ok(false), Ok(false), Ok(false)];
            let mut contact = MotionVelocity { x: ONE, y: 0 };
            let mut rng = random();
            assert_eq!(
                run_contact(
                    &mut actor,
                    &mut contact,
                    context(edge, 18),
                    &mut rng,
                    &mut service
                )
                .unwrap(),
                MovementContactOutcome::Reflected
            );
            if vy > -ONE {
                let down = GroundPosition::new(
                    before.body.contact.landing.position.x,
                    before.body.contact.landing.position.y.wrapping_add(ONE),
                );
                assert_eq!(service.position_count, 2);
                assert_eq!(service.requests[0].unwrap().kind, Kind::Position(down));
                assert_eq!(
                    service.requests[1].unwrap().kind,
                    Kind::Position(before.body.contact.landing.position)
                );
                assert_eq!(actor.body.contact.landing.position, down);
                assert_eq!(actor.body.contact.landing.wake_f4, 0);
            } else {
                assert_eq!(service.position_count, 0);
                assert_eq!(
                    actor.body.contact.landing.position,
                    before.body.contact.landing.position
                );
                assert_eq!(
                    actor.body.contact.landing.wake_f4,
                    before.body.contact.landing.wake_f4
                );
            }
        }
    }
}

#[test]
fn default_nonzero_response_composes_the_actual_second_diagonal_acceptance() {
    for edge in [2, 4] {
        for sign in [-1, 1] {
            let mut actor = words(0x65);
            actor.body.contact.response_word_88 = u32::MAX;
            actor.body.contact.landing.velocity_x = sign * 3 * ONE;
            let before = actor;
            let mut service = Services::new();
            service.accepted = [Ok(false), Ok(true), Ok(false), Ok(false)];
            let mut contact = MotionVelocity { x: 1, y: 1 };
            let mut rng = random();
            run_contact(
                &mut actor,
                &mut contact,
                context(edge, 18),
                &mut rng,
                &mut service,
            )
            .unwrap();
            let first = GroundPosition::new(
                before.body.contact.landing.position.x + sign * ONE,
                before.body.contact.landing.position.y - ONE,
            );
            let second = GroundPosition {
                y: before.body.contact.landing.position.y + ONE,
                ..first
            };
            assert_eq!(service.position_count, 2);
            assert_eq!(service.requests[0].unwrap().kind, Kind::Position(first));
            assert_eq!(service.requests[1].unwrap().kind, Kind::Position(second));
            assert_eq!(actor.body.contact.landing.position, second);
            assert_eq!(actor.body.contact.landing.wake_f4, 0);
            assert_eq!(actor.body.contact.landing.velocity_x, sign * 0x2d000);
            assert_eq!(actor.body.contact.landing.entry.velocity_y, 2 * ONE);
            assert_eq!(contact, MotionVelocity { x: 0, y: 0 });
            assert_eq!(actor.body.contact.contact_velocity, contact);
        }
    }
}

#[test]
fn nuclear_mode_uses_default_contact_on_every_edge_without_landing_or_rng() {
    for (edge, expected) in [
        (1, (3 * ONE, -2 * ONE)),
        (2, (-3 * ONE, 2 * ONE)),
        (3, (3 * ONE, -2 * ONE)),
        (4, (-3 * ONE, 2 * ONE)),
    ] {
        let mut actor = words(0x73);
        let before = actor;
        let mut contact = MotionVelocity { x: ONE, y: 0 };
        let mut rng = random();
        let before_rng = rng;
        let mut service = Services::new();
        assert_eq!(
            run_contact(
                &mut actor,
                &mut contact,
                context(edge, 18),
                &mut rng,
                &mut service,
            )
            .unwrap(),
            MovementContactOutcome::Reflected
        );
        assert_eq!(service.count, 0);
        assert_eq!(rng, before_rng);
        assert_eq!(actor.provider, before.provider);
        assert_eq!(actor.body.contact.landing.entry.word_8c, 0x73);
        assert_eq!(
            actor.body.contact.landing.position,
            before.body.contact.landing.position
        );
        assert_eq!(
            (
                actor.body.contact.landing.velocity_x,
                actor.body.contact.landing.entry.velocity_y,
            ),
            expected
        );
        assert_eq!(contact, MotionVelocity { x: ONE, y: 0 });
        assert_eq!(actor.body.contact.contact_velocity, contact);
        assert_eq!(actor.body.contact.landing.word_224, 0);
        assert_eq!(actor.body.contact.landing.word_228, 0);
        assert_eq!(actor.body.contact.landing.entry.word_22c, 0);
        assert_eq!(
            actor.body.contact.word_1a0,
            if expected.0 < 0 { u32::MAX } else { 1 }
        );
        assert_eq!(actor.body.contact.word_19c, 1000);
    }
}

#[test]
fn late_voice_entry_and_restore_failures_retain_actor_contact_and_rng_but_not_requests() {
    for failure in 0..3 {
        let mut actor = words(0x76);
        let mut contact = MotionVelocity { x: 1, y: 1 };
        let mut rng = random();
        let before = (actor, contact, rng);
        let mut service = Services::new();
        let result = match failure {
            0 => {
                service.fail_voice = true;
                run_contact(
                    &mut actor,
                    &mut contact,
                    context(1, 18),
                    &mut rng,
                    &mut service,
                )
            }
            1 => {
                service.fail_flag = true;
                run_contact(
                    &mut actor,
                    &mut contact,
                    context(3, 18),
                    &mut rng,
                    &mut service,
                )
            }
            _ => {
                service.accepted = [Ok(true), Err(9), Ok(false), Ok(false)];
                run_contact(
                    &mut actor,
                    &mut contact,
                    context(3, 18),
                    &mut rng,
                    &mut service,
                )
            }
        };
        assert_eq!(
            result,
            Err(match failure {
                0 => MovementContactError::Voice(9),
                1 => MovementContactError::Entry(9),
                _ => MovementContactError::Position(9),
            })
        );
        assert_eq!((actor, contact, rng), before);
        assert!(service.count > 0);
        if failure == 0 {
            let observed = service.requests[0].unwrap().actor.unwrap();
            assert_eq!(
                (
                    observed.body.contact.landing.angular_velocity_e0,
                    observed.body.contact.landing.velocity_x,
                    observed.body.contact.landing.entry.velocity_y
                ),
                (0, 0, 0)
            );
            assert_eq!(service.requests[0].unwrap().kind, Kind::Voice(0x28));
        } else if failure == 1 {
            assert!(service.count > 5);
        } else {
            assert_eq!(service.position_count, 2);
        }
    }
}

#[test]
fn unsupported_modes_and_edges_reject_before_clears_or_service_effects() {
    for (mode, edge) in [
        (0x6d, 1),
        (0x7c, 3),
        (0x7d, 3),
        (0x7e, 3),
        (0x10073, 3),
        (0x10076, 1),
        (0x76, 0),
        (0x76, 5),
        (0x76, 0x10001),
    ] {
        let mut actor = words(mode);
        let mut contact = MotionVelocity::new(i32::MIN, i32::MAX);
        let mut rng = random();
        let before = (actor, contact, rng);
        let mut service = Services::new();
        assert!(
            run_contact(
                &mut actor,
                &mut contact,
                context(edge, 18),
                &mut rng,
                &mut service
            )
            .is_err()
        );
        assert_eq!((actor, contact, rng), before);
        assert_eq!(service.count, 0);
    }
}
