//! Entries below have synthetic effects to test caller staging/order,
//! not native provider metadata or state-entry fidelity. Callback observations
//! deliberately survive errors; only owner rollback is claimed by this API.

use super::{ONE, canonical, fixture};
use crate::ground_step::{GroundPosition, GroundStep, GroundStepStatus, ground_step};
use crate::walk::WalkInput;
use crate::worm_movement::{
    MOVEMENT_WORD_BYTES, WormMovementError, WormMovementServices, WormMovementWords,
    worm_movement_walk,
};

const OWNER_BYTES: usize = 552;
const MAX_CALLS: usize = 5;
const MAX_CONTACTS: usize = 18;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Request {
    Ground(GroundPosition, i32, i32),
    Enter(u32),
    Position(GroundPosition),
}
#[derive(Clone, Copy)]
struct Observation {
    request: Request,
    owner: Option<WormMovementWords>,
}
#[derive(Clone, Copy)]
enum Failure {
    Enter(u32),
    Position,
}
struct FallingServices {
    calls: [Observation; MAX_CALLS],
    len: usize,
    contacts: [GroundPosition; MAX_CONTACTS],
    contact_len: usize,
    accept: bool,
    post_idle_13c: Option<u32>,
    failure: Option<Failure>,
}
impl FallingServices {
    fn new(accept: bool) -> Self {
        Self {
            calls: [Observation {
                request: Request::Enter(0),
                owner: None,
            }; MAX_CALLS],
            len: 0,
            contacts: [GroundPosition { x: 0, y: 0 }; MAX_CONTACTS],
            contact_len: 0,
            accept,
            post_idle_13c: None,
            failure: None,
        }
    }
    fn record(&mut self, request: Request, owner: Option<WormMovementWords>) {
        assert!(self.len < MAX_CALLS);
        self.calls[self.len] = Observation { request, owner };
        self.len += 1;
    }
    fn requests<const N: usize>(&self) -> [Request; N] {
        assert_eq!(self.len, N);
        core::array::from_fn(|index| self.calls[index].request)
    }
}
impl WormMovementServices for FallingServices {
    type Error = &'static str;
    fn ground(
        &mut self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, Self::Error> {
        self.record(Request::Ground(position, delta, limit), None);
        // Explicit empty contact domain: every actual ground_step trial is
        // clear. Each eight-trial downward search has nine queries; unsupported
        // preserves original Y while publishing the horizontally shifted X.
        let result = ground_step(position, delta, limit, |x, y| {
            assert!(self.contact_len < MAX_CONTACTS);
            self.contacts[self.contact_len] = GroundPosition { x, y };
            self.contact_len += 1;
            false
        })
        .map_err(|_| "ground bound")?;
        assert_eq!(result.status, GroundStepStatus::Unsupported);
        Ok(result)
    }
    fn accept_position(&mut self, position: GroundPosition) -> Result<bool, Self::Error> {
        self.record(Request::Position(position), None);
        if matches!(self.failure, Some(Failure::Position)) {
            Err("position")
        } else {
            Ok(self.accept)
        }
    }
    fn enter(&mut self, words: &mut WormMovementWords, mode: u32) -> Result<(), Self::Error> {
        self.record(Request::Enter(mode), Some(*words));
        // Intentionally synthetic, explicit writes exercise retained entry
        // effects and full-owner rollback without assuming sprite defaults.
        words.body.contact.landing.entry.word_8c = mode;
        words.body.contact.landing.entry.word_210 = mode;
        words.provider.current.phase_c = words.provider.current.phase_c.wrapping_add(1);
        if mode == 0x65
            && let Some(word) = self.post_idle_13c
        {
            words.control.word_13c = word;
        }
        if matches!(self.failure, Some(Failure::Enter(failed)) if failed == mode) {
            Err("entry")
        } else {
            Ok(())
        }
    }
    fn coefficients(&mut self, _angle: u32) -> Result<[i32; 2], Self::Error> {
        panic!("ordinary helper no-op must not request launch coefficients")
    }
    fn queue_resource(
        &mut self,
        _words: &mut WormMovementWords,
        _resource: u32,
    ) -> Result<(), Self::Error> {
        panic!("ordinary helper no-op must not request a resource")
    }
}
fn input() -> WalkInput {
    WalkInput {
        left: false,
        right: true,
        sprite_id: 0x25,
    }
}
fn requests(original: &WormMovementWords) -> [Request; MAX_CALLS] {
    let position = original.body.contact.landing.position;
    [
        Request::Ground(position, 0x8000, 8),
        Request::Ground(position, ONE, 8),
        Request::Enter(0x7b),
        Request::Enter(0x65),
        Request::Position(GroundPosition::new(2 * ONE, 4 * ONE)),
    ]
}
fn verify_ground_trace(services: &FallingServices) {
    assert_eq!(services.contact_len, MAX_CONTACTS);
    // Independent trace: initial Y=4 then eight clear downward trials 5..12;
    // first X=1.5, fallback X=2. No unsupported trial Y is retained.
    for query in 0..2 {
        for trial in 0..9 {
            assert_eq!(
                services.contacts[query * 9 + trial],
                GroundPosition {
                    x: if query == 0 { ONE + 0x8000 } else { 2 * ONE },
                    y: (4 + trial as i32) * ONE,
                }
            );
        }
    }
}

#[test]
fn ordinary_double_unsupported_observes_entries_then_position_and_post_entry_zero_guard() {
    assert_eq!(MOVEMENT_WORD_BYTES, OWNER_BYTES);
    for accept in [false, true] {
        for word_14c in [0, 1, u32::MAX] {
            // The second case proves admission reads the POST-entry word: an
            // explicit entry callback clears initially nonzero full13c.
            for (initial_13c, post_idle_13c) in [(0, None), (0x10000, Some(0))] {
                let mut words = fixture();
                words.control.word_13c = initial_13c;
                words.control.word_14c = word_14c;
                words.control.word_1e0 = 0x76543210;
                words.control.word_1dc = -9;
                words.control.word_1e4 = -10;
                words.provider.current.phase_c = 5;
                let original = words;
                let mut services = FallingServices::new(accept);
                services.post_idle_13c = post_idle_13c;
                let outcome = worm_movement_walk(&mut words, input(), &mut services)
                    .expect("ordinary post-entry13c0 must complete the caller");
                assert_eq!(services.requests::<5>(), requests(&original));
                verify_ground_trace(&services);
                assert_eq!(outcome.ground_status, Some(GroundStepStatus::Unsupported));
                assert_eq!(outcome.queries, 2);
                assert_eq!(outcome.commit_accepted, Some(accept));
                assert!(outcome.falling_requested);
                assert!(outcome.moved_flag_written);
                assert!(!outcome.phase_advanced);
                let before_7b = services.calls[2].owner.unwrap();
                assert_eq!(before_7b.body, original.body);
                assert_eq!(before_7b.control.word_1e0, 0);
                assert_eq!(before_7b.control.word_1dc, 0);
                assert_eq!(before_7b.control.word_1e4, ONE);
                let before_65 = services.calls[3].owner.unwrap();
                assert_eq!(before_65.body.contact.landing.entry.word_8c, 0x7b);
                assert_eq!(
                    before_65.body.contact.landing.position,
                    original.body.contact.landing.position
                );
                assert_eq!(before_65.body.contact.landing.entry.word_18c, 0);
                assert_eq!(before_65.provider.current.phase_c, 6);
                let mut expected = original;
                expected.control.word_13c = 0;
                expected.control.word_1e0 = 0;
                expected.control.word_1dc = 0;
                expected.control.word_1e4 = ONE;
                expected.body.contact.landing.entry.word_8c = 0x65;
                expected.body.contact.landing.entry.word_210 = 0x65;
                expected.body.contact.landing.entry.word_18c = 1;
                expected.provider.current.phase_c = 7;
                if accept {
                    expected.body.contact.landing.position = GroundPosition::new(2 * ONE, 4 * ONE);
                    expected.body.contact.landing.wake_f4 = 0;
                }
                assert_eq!(words, expected);
                let actual_bytes: [u8; OWNER_BYTES] = canonical(&words);
                let expected_bytes: [u8; OWNER_BYTES] = canonical(&expected);
                assert_eq!(actual_bytes, expected_bytes);
                assert_eq!(words.control.word_14c, word_14c);
                assert_eq!(
                    words.body.contact.landing.velocity_x,
                    original.body.contact.landing.velocity_x
                );
                assert_eq!(
                    words.body.contact.landing.entry.velocity_y,
                    original.body.contact.landing.entry.velocity_y
                );
            }
        }
    }
}

#[test]
fn active_full_word_guard_and_late_service_errors_retain_all_544_owner_bytes() {
    assert_eq!(MOVEMENT_WORD_BYTES, OWNER_BYTES);
    for active in [1, 0x10000, u32::MAX] {
        for word_14c in [0, u32::MAX] {
            for (initial_13c, post_idle_13c) in [(active, None), (0, Some(active))] {
                let mut words = fixture();
                words.control.word_13c = initial_13c;
                words.control.word_14c = word_14c;
                let original = words;
                let before: [u8; OWNER_BYTES] = canonical(&words);
                let mut services = FallingServices::new(true);
                services.post_idle_13c = post_idle_13c;
                assert_eq!(
                    worm_movement_walk(&mut words, input(), &mut services),
                    Err(WormMovementError::FallingContinuation)
                );
                assert_eq!(services.requests::<5>(), requests(&original));
                verify_ground_trace(&services);
                assert_eq!(words, original);
                let after: [u8; OWNER_BYTES] = canonical(&words);
                assert_eq!(after, before);
            }
        }
    }
    for failure in [
        Failure::Enter(0x7b),
        Failure::Enter(0x65),
        Failure::Position,
    ] {
        let mut words = fixture();
        let original = words;
        let before: [u8; OWNER_BYTES] = canonical(&words);
        let mut services = FallingServices::new(true);
        services.failure = Some(failure);
        let expected_error = if matches!(failure, Failure::Position) {
            "position"
        } else {
            "entry"
        };
        assert_eq!(
            worm_movement_walk(&mut words, input(), &mut services),
            Err(WormMovementError::Service(expected_error))
        );
        let prefix_len = match failure {
            Failure::Enter(0x7b) => 3,
            Failure::Enter(0x65) => 4,
            Failure::Position => 5,
            Failure::Enter(_) => panic!("fixture only names the two caller entries"),
        };
        assert_eq!(services.len, prefix_len);
        let expected = requests(&original);
        for (index, request) in expected[..prefix_len].iter().enumerate() {
            assert_eq!(services.calls[index].request, *request);
        }
        verify_ground_trace(&services);
        assert_eq!(words, original);
        let after: [u8; OWNER_BYTES] = canonical(&words);
        assert_eq!(after, before);
    }
}
