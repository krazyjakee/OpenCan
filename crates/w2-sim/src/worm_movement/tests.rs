//! Synthetic service composition tests, not original entry/coefficient fidelity.

use super::*;
mod artillery;
mod entry_composition_tests;
mod prepared_owner_tests;
mod walking_fall_tests;
use crate::ground_step::GroundStepStatus;
use crate::motion_step::MotionVelocity;
use crate::provider_phase::{ProviderPhaseEntry, provider_phase_clear, provider_phase_enqueue};
use crate::test_support::{ZERO_CONTEXT, ZERO_ROW as ROW, pixel_mask, worm_words as fixture};

const ONE: i32 = 0x10000;
const COMPLETE_BYTES: usize = DRY_WORD_BYTES + (12 + 87) * 4;
fn enqueue_loaded(words: &mut WormMovementWords, resource: u32) {
    let entry = ProviderPhaseEntry {
        resource_8: resource,
        rate_10: ONE,
        loop_14: 1,
        divisor_18: 1,
        ..ROW
    };
    provider_phase_enqueue(&mut words.provider, entry).unwrap();
}
fn context() -> WormControlContext {
    ZERO_CONTEXT
}
fn launch() -> WormMovementWords {
    let mut words = fixture();
    words.body.contact.landing.entry.word_8c = 0x75;
    words.provider.current.phase_c = 0xffff;
    words.provider.current.resource_8 = 0x18;
    words.control.word_270 = 1;
    words.control.word_274 = 0;
    words
}
fn canonical(words: &WormMovementWords) -> [u8; COMPLETE_BYTES] {
    let mut output = [0; COMPLETE_BYTES];
    assert_eq!(words.encode_canonical(&mut output).unwrap(), COMPLETE_BYTES);
    output
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Ground(GroundPosition, i32, i32),
    Commit(GroundPosition),
    Enter(u32),
    Coefficients(u32),
    Queue(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Call {
    kind: Kind,
    snapshot: Option<WormMovementWords>,
}
struct Calls {
    rows: [Call; 16],
    len: usize,
}
impl Calls {
    fn new() -> Self {
        Self {
            rows: [Call {
                kind: Kind::Queue(0),
                snapshot: None,
            }; 16],
            len: 0,
        }
    }
    fn push(&mut self, call: Call) {
        assert!(self.len < self.rows.len());
        self.rows[self.len] = call;
        self.len += 1;
    }
}
impl core::ops::Deref for Calls {
    type Target = [Call];
    fn deref(&self) -> &[Call] {
        &self.rows[..self.len]
    }
}
struct Services {
    calls: Calls,
    coefficients: [i32; 2],
    ground_status: GroundStepStatus,
    accept: bool,
    fail_coefficients: bool,
    fail_entry: bool,
    fail_queue_at: Option<usize>,
    queue_calls: usize,
}
impl Services {
    fn new() -> Self {
        Self {
            calls: Calls::new(),
            coefficients: [0x8000, 0x4000],
            ground_status: GroundStepStatus::Supported,
            accept: true,
            fail_coefficients: false,
            fail_entry: false,
            fail_queue_at: None,
            queue_calls: 0,
        }
    }
    fn record(&mut self, kind: Kind, snapshot: Option<WormMovementWords>) {
        self.calls.push(Call { kind, snapshot });
    }
    fn kinds<const N: usize>(&self) -> [Kind; N] {
        assert_eq!(self.calls.len(), N);
        core::array::from_fn(|index| self.calls[index].kind)
    }
}
impl WormMovementServices for Services {
    type Error = &'static str;
    fn ground(
        &mut self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, Self::Error> {
        self.record(Kind::Ground(position, delta, limit), None);
        Ok(GroundStep {
            position: GroundPosition::new(
                position.x.wrapping_add(delta),
                position.y.wrapping_sub(ONE),
            ),
            status: self.ground_status,
        })
    }
    fn accept_position(&mut self, position: GroundPosition) -> Result<bool, Self::Error> {
        self.record(Kind::Commit(position), None);
        Ok(self.accept)
    }
    fn enter(&mut self, words: &mut WormMovementWords, mode: u32) -> Result<(), Self::Error> {
        self.record(Kind::Enter(mode), Some(*words));
        if self.fail_entry {
            words.control.word_274 = 0xdeadbeef;
            return Err("entry");
        }
        // Explicit synthetic service, deliberately not a reconstruction of4194f0.
        words.body.contact.landing.entry.word_8c = mode;
        provider_phase_clear(&mut words.provider);
        let resource = match mode {
            0x75 => 0x18,
            0x76 => 0x1b,
            0x66 => 0x25,
            0x7b => 0x2e,
            _ => 0x25,
        };
        enqueue_loaded(words, resource);
        Ok(())
    }
    fn coefficients(&mut self, angle: u32) -> Result<[i32; 2], Self::Error> {
        self.record(Kind::Coefficients(angle), None);
        if self.fail_coefficients {
            Err("coefficients")
        } else {
            Ok(self.coefficients)
        }
    }
    fn queue_resource(
        &mut self,
        words: &mut WormMovementWords,
        resource: u32,
    ) -> Result<(), Self::Error> {
        self.record(Kind::Queue(resource), Some(*words));
        let index = self.queue_calls;
        self.queue_calls += 1;
        if self.fail_queue_at == Some(index) {
            words.control.word_274 = 0xdeadbeef;
            return Err("queue");
        }
        enqueue_loaded(words, resource);
        Ok(())
    }
}

#[test]
fn forward_and_secondary_requests_have_distinct_entry_observation_order() {
    for mode in [0x65, 0x66] {
        for tag in [0x405, 0x406] {
            let mut words = fixture();
            words.body.contact.landing.entry.word_8c = mode;
            let mut services = Services::new();
            worm_movement_event(&mut words, context(), tag, &mut services).unwrap();
            assert_eq!(services.kinds::<1>(), [Kind::Enter(0x75)]);
            let entry = services.calls[0].snapshot.unwrap();
            assert_eq!(
                (entry.control.word_270, entry.control.word_274),
                if tag == 0x405 { (1, 0) } else { (7, 9) }
            );
            assert_eq!(
                (words.control.word_270, words.control.word_274),
                if tag == 0x405 { (1, 0) } else { (0, 0) }
            );
            assert_eq!(words.body.contact.landing.entry.word_8c, 0x75);
        }
    }
}

#[test]
fn windup_requests_and_blocked_shared_gate_preserve_exact_supported_words() {
    let mut words = launch();
    let mut services = Services::new();
    worm_movement_event(&mut words, context(), 0x405, &mut services).unwrap();
    assert_eq!(words.control.word_270, -1);
    assert!(services.calls.is_empty());
    for request in [-1, 0, 1] {
        let mut words = launch();
        words.control.word_270 = request;
        worm_movement_event(&mut words, context(), 0x406, &mut services).unwrap();
        assert_eq!(words.control.word_274, u32::from(request == 0));
    }
    for tag in [0x405, 0x406] {
        let mut words = fixture();
        words.body.contact.landing.entry.word_8c = 0x6d;
        let original = words;
        worm_movement_event(
            &mut words,
            WormControlContext {
                input_gate_9d3a: 0xff,
                boost_1148: u32::MAX,
            },
            tag,
            &mut services,
        )
        .unwrap();
        assert_eq!(words, original);
    }
    let mut words = fixture();
    let original = words;
    assert_eq!(
        worm_movement_event(&mut words, context(), 0x407, &mut services),
        Err(WormMovementError::UnsupportedEvent(0x407))
    );
    assert_eq!(words, original);
    assert!(services.calls.is_empty());
    words.body.contact.landing.entry.word_104 = 1;
    let original = words;
    assert_eq!(
        worm_movement_event(&mut words, context(), 0x405, &mut services),
        Err(WormMovementError::UnsupportedWord {
            offset: 0x104,
            word: 1
        })
    );
    assert_eq!(words, original);
}

#[test]
fn provider_advances_before_launch_and_actual_scaled_impulse_is_additive_or_held() {
    for (request, direction, boost, word144, held, angle, dx, dy) in [
        (1, 1_u32, 0, 0, 0, 0x2aaa, 0x24000_i32, -0x12000_i32),
        (-1, 1, 0, 0, 0, 0x38e3, -0x24000, -0x12000),
        (0, 1, 0, 0, 0, 0x4000, -0x24000, -0x12000),
        (1, 1, 1, 0, 0, 0x2aaa, 0x36000, -0x1b000),
        (1, 1, 1, 1, 0, 0x2aaa, 0x24000, -0x12000),
        (1, 0x10001, 0, 0, 0, 0x2aaa, 0x40024000, -0x12000),
        (1, 1, 0, 0, 0x80000000, 0x2aaa, 0, 0),
    ] {
        let mut words = launch();
        words.control.word_270 = request;
        words.control.word_144 = word144;
        words.body.contact.word_1a0 = direction;
        words.body.word_90 = held;
        let mut services = Services::new();
        worm_movement_control(
            &mut words,
            WormControlContext {
                input_gate_9d3a: 0,
                boost_1148: boost,
            },
            &mut services,
        )
        .unwrap();
        assert_eq!(
            services.kinds::<2>(),
            [Kind::Coefficients(angle), Kind::Enter(0x76)]
        );
        let entry = services.calls[1].snapshot.unwrap();
        assert_eq!(entry.provider.current.phase_c, 0x1051d);
        assert_eq!(
            entry.body.contact.landing.velocity_x,
            0x111_i32.wrapping_add(dx)
        );
        assert_eq!(
            entry.body.contact.landing.entry.velocity_y,
            0x222_i32.wrapping_add(dy)
        );
        assert_eq!(entry.body.contact.landing.angular_velocity_e0, 0x333);
        assert_eq!(words.body.contact.landing.entry.word_8c, 0x76);
    }
}

#[test]
fn secondary_three_halves_applies_direction_then_wrapping_triple_then_signed_division() {
    for (direction, expected_x) in [(u32::MAX, 19), (i32::MAX as u32, -1073741804)] {
        let mut words = launch();
        words.control.word_270 = 0;
        words.control.word_274 = 1;
        words.body.contact.word_1a0 = direction;
        words.body.contact.landing.velocity_x = 0;
        words.body.contact.landing.entry.velocity_y = 0;
        let mut services = Services::new();
        services.coefficients = [3, -1];
        worm_movement_control(
            &mut words,
            WormControlContext {
                input_gate_9d3a: 0,
                boost_1148: u32::MAX,
            },
            &mut services,
        )
        .unwrap();
        assert_eq!(
            services.kinds::<2>(),
            [Kind::Coefficients(0x3d70), Kind::Enter(0x76)]
        );
        assert_eq!(words.body.contact.landing.velocity_x, expected_x);
        assert_eq!(words.body.contact.landing.entry.velocity_y, 7);
    }
}

#[test]
fn walking_entry_precedes_commit_and_only_later_control_advances_the_phase() {
    for accept in [false, true] {
        let mut words = fixture();
        let original = words;
        let mut services = Services::new();
        services.accept = accept;
        let outcome = worm_movement_walk(
            &mut words,
            WalkInput {
                left: false,
                right: true,
                sprite_id: 0x25,
            },
            &mut services,
        )
        .unwrap();
        assert!(!outcome.phase_advanced);
        let proposed = GroundPosition::new(ONE + 0x8000, 3 * ONE);
        assert_eq!(
            services.kinds::<3>(),
            [
                Kind::Ground(original.body.contact.landing.position, 0x8000, 8),
                Kind::Enter(0x66),
                Kind::Commit(proposed)
            ]
        );
        let entry = services.calls[1].snapshot.unwrap();
        assert_eq!(
            entry.body.contact.landing.position,
            original.body.contact.landing.position
        );
        assert_eq!(
            entry.body.contact.landing.wake_f4,
            original.body.contact.landing.wake_f4
        );
        assert_eq!(
            words.body.contact.landing.position,
            if accept {
                proposed
            } else {
                original.body.contact.landing.position
            }
        );
        assert_eq!(
            words.body.contact.landing.wake_f4,
            if accept {
                0
            } else {
                original.body.contact.landing.wake_f4
            }
        );
        assert_eq!(words.control.word_1e0, 0);
        worm_movement_control(&mut words, context(), &mut services).unwrap();
        assert_eq!(words.control.word_1e0, 0xf5c);
        assert_eq!(words.provider.current.phase_c, 0x51e);
    }
}

#[test]
fn coefficient_entry_provider_and_late_queue_failures_retain_complete_owner_bytes() {
    for fail_coefficients in [true, false] {
        let mut words = launch();
        let original = words;
        let bytes = canonical(&words);
        let mut services = Services::new();
        services.fail_coefficients = fail_coefficients;
        services.fail_entry = !fail_coefficients;
        assert_eq!(
            worm_movement_control(&mut words, context(), &mut services),
            Err(WormMovementError::Service(if fail_coefficients {
                "coefficients"
            } else {
                "entry"
            }))
        );
        assert_eq!(words, original);
        assert_eq!(canonical(&words), bytes);
        assert!(!services.calls.is_empty()); // External observations are not rolled back.
    }
    let mut words = launch();
    words.provider.pending_tail_1c = 1;
    words.provider.entries[0] = ProviderPhaseEntry {
        resource_8: 99,
        rate_10: ONE,
        divisor_18: 0,
        ..ROW
    };
    let original = words;
    let bytes = canonical(&words);
    let mut services = Services::new();
    assert_eq!(
        worm_movement_control(&mut words, context(), &mut services),
        Err(WormMovementError::Provider(
            ProviderPhaseError::IntegerDivideByZero
        ))
    );
    assert_eq!(words, original);
    assert_eq!(canonical(&words), bytes);
    assert!(services.calls.is_empty());
    let mut words = fixture();
    words.body.contact.landing.entry.word_8c = 0x76;
    words.body.contact.landing.entry.velocity_y = 1;
    words.provider.current.resource_8 = 0x1b;
    let original = words;
    let bytes = canonical(&words);
    let mut services = Services::new();
    services.fail_queue_at = Some(1);
    assert_eq!(
        worm_movement_control(&mut words, context(), &mut services),
        Err(WormMovementError::Service("queue"))
    );
    assert_eq!(
        services.kinds::<2>(),
        [Kind::Queue(0x1d), Kind::Queue(0x1c)]
    );
    assert_eq!(
        services.calls[1].snapshot.unwrap().provider.entries[0].resource_8,
        0x1d
    );
    assert_eq!(words, original);
    assert_eq!(canonical(&words), bytes);
}

#[test]
fn descent_uses_exact_resource_and_signed_velocity_while_negative_phase_cannot_launch() {
    for (resource, velocity, queues) in [
        (0x1b, 1, true),
        (0x3b, 1, false),
        (0x1b, 0, false),
        (0x1b, -1, false),
    ] {
        let mut words = fixture();
        words.body.contact.landing.entry.word_8c = 0x76;
        words.provider.current.resource_8 = resource;
        words.body.contact.landing.entry.velocity_y = velocity;
        let mut services = Services::new();
        worm_movement_control(&mut words, context(), &mut services).unwrap();
        if queues {
            assert_eq!(
                services.kinds::<2>(),
                [Kind::Queue(0x1d), Kind::Queue(0x1c)]
            );
        } else {
            assert!(services.calls.is_empty());
        }
    }
    let mut words = launch();
    words.provider.current.phase_c = 0x80010000;
    let mut services = Services::new();
    worm_movement_control(&mut words, context(), &mut services).unwrap();
    assert_eq!(words.body.contact.landing.entry.word_8c, 0x75);
    assert!(services.calls.is_empty());
    let mut words = fixture();
    words.body.contact.landing.entry.word_8c = 0x76;
    words.body.contact.landing.entry.velocity_y = 0x80000;
    let original = words;
    assert_eq!(
        worm_movement_control(&mut words, context(), &mut services),
        Err(WormMovementError::FastFallContinuation)
    );
    assert_eq!(words, original);
}

#[test]
fn complete_canonical_bytes_cover_physical_holes_and_short_output_is_untouched() {
    let words = fixture();
    assert_eq!(MOVEMENT_WORD_BYTES, COMPLETE_BYTES);
    let body: [u32; 39] = [
        9,
        0x65,
        ONE as u32,
        0,
        0,
        2,
        3,
        0x85,
        0,
        0xdeadbeef,
        0,
        0,
        0x222,
        ONE as u32,
        4 * ONE as u32,
        0x111,
        0x12340000,
        0x333,
        0x44556677,
        0,
        0,
        ONE as u32,
        0,
        ONE as u32,
        1,
        0,
        0,
        7,
        1,
        1,
        0,
        0xf333,
        0,
        ONE as u32,
        0xe46200,
        1,
        0,
        0,
        0,
    ];
    let control: [u32; 12] = [ONE as u32, 0, 0, 0, 0, 0, 0, ONE as u32, 0, 0, 7, 9];
    let mut expected = [0; COMPLETE_BYTES];
    let mut offset = 0;
    for word in body
        .into_iter()
        .chain(control)
        .chain([0, 0x25, ONE as u32, 1, 1])
    {
        expected[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        offset += 4;
    }
    assert_eq!(offset + (80 + 2) * 4, COMPLETE_BYTES);
    assert_eq!(canonical(&words), expected);
    let mut hole = words;
    hole.provider.entries[15].phase_c = 0x89abcdef;
    hole.provider.entries[15].rate_10 = i32::MIN;
    hole.provider.entries[15].loop_14 = u32::MAX;
    hole.provider.entries[15].divisor_18 = -1;
    assert_eq!(hole.provider.entries[15].resource_8, 0);
    let hole_bytes = canonical(&hole);
    assert_ne!(hole_bytes, expected);
    let offset = DRY_WORD_BYTES + 12 * 4 + 5 * 4 + 15 * 5 * 4;
    assert_eq!(
        &hole_bytes[offset..offset + 20],
        &[
            0xef, 0xcd, 0xab, 0x89, 0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff
        ]
    );
    for size in [0, DRY_WORD_BYTES, COMPLETE_BYTES - 1] {
        let mut output = [0xa5; COMPLETE_BYTES];
        let original = output;
        assert_eq!(
            words.encode_canonical(&mut output[..size]),
            Err(EncodingError::Capacity {
                offset: 0,
                total_needed: COMPLETE_BYTES,
                capacity: size
            })
        );
        assert_eq!(output, original);
    }
}

#[test]
fn ordinary_nonjump_modes_ignore_repeated_jump_events_without_word_or_service_changes() {
    for mode in (0x68..=0x74).chain(0x76..=0x77).chain(0x7b..=0x7e) {
        for tag in [0x405, 0x406] {
            let mut words = fixture();
            words.body.contact.landing.entry.word_8c = mode;
            let before = words;
            let mut services = Services::new();
            worm_movement_event(&mut words, context(), tag, &mut services).unwrap();
            assert_eq!(words, before);
            assert!(services.calls.is_empty());
        }
    }
    for mode in [0x64, 0x81, 0x10076] {
        for tag in [0x405, 0x406] {
            let mut words = fixture();
            words.body.contact.landing.entry.word_8c = mode;
            let before = words;
            let mut services = Services::new();
            assert_eq!(
                worm_movement_event(&mut words, context(), tag, &mut services),
                Err(WormMovementError::UnsupportedMode(mode))
            );
            assert_eq!(words, before);
            assert!(services.calls.is_empty());
        }
    }
}
