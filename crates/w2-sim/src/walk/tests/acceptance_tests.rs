//! Composition regressions: supported WalkState -> ground_step -> CPU masks.
//!
//! The explicit 2x2 synthetic caller footprint is not a recovered spawn or
//! universal worm shape.

use super::*;
use crate::ground_step::ground_step;
use crate::overlap::{MonoStamp, nonzero_overlap};
use crate::terrain::{MaskLayout, MonoMask, MonoMaskMut};
use core::cell::RefCell;

const WIDTH: u16 = 24;
const HEIGHT: u16 = 32;
const STORAGE: usize = 128;
const BODY_ROWS: [u8; 8] = [3, 0x96, 0xa5, 0x5a, 3, 0x69, 0xa5, 0x5a];

fn position(x: i32, y: i32) -> GroundPosition {
    GroundPosition { x, y: y << 16 }
}

fn painted(shape: impl Fn(i32, i32) -> bool) -> [u8; STORAGE] {
    let mut rows = [0; STORAGE];
    for row in rows.as_chunks_mut::<4>().0 {
        // The last byte is outside the 24 logical columns and must not become
        // contact data or change during any movement/query/failed callback.
        row[3] = 0xa5;
    }
    let mut mask =
        MonoMaskMut::new(MaskLayout::aligned(WIDTH, HEIGHT).unwrap(), &mut rows).unwrap();
    for y in 0..i32::from(HEIGHT) {
        for x in 0..i32::from(WIDTH) {
            if shape(x, y) {
                assert!(mask.set(x, y, 1));
            }
        }
    }
    rows
}

fn view(rows: &[u8; STORAGE]) -> MonoMask<'_> {
    MonoMask::new(MaskLayout::aligned(WIDTH, HEIGHT).unwrap(), rows).unwrap()
}

fn body() -> MonoStamp<'static> {
    let source = MonoMask::new(MaskLayout::aligned(2, 2).unwrap(), &BODY_ROWS).unwrap();
    MonoStamp::new(source, 2, 2, 0, 0).unwrap()
}

fn input(direction: WalkDirection, sprite_id: u32) -> WalkInput {
    WalkInput {
        left: direction == WalkDirection::Left,
        right: direction == WalkDirection::Right,
        sprite_id,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Observation {
    Empty,
    Ground {
        position: GroundPosition,
        delta: i32,
        limit: i32,
    },
    Contact {
        position: GroundPosition,
        blocked: bool,
    },
    Commit(GroundPosition),
}

struct Trace {
    events: [Observation; 32],
    len: usize,
    results: [Option<GroundStep>; 2],
}

impl Trace {
    fn new() -> Self {
        Self {
            events: [Observation::Empty; 32],
            len: 0,
            results: [None; 2],
        }
    }

    fn push(&mut self, event: Observation) {
        assert!(self.len < self.events.len());
        self.events[self.len] = event;
        self.len += 1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallbackFailure {
    Ground,
    Commit,
}

#[derive(Clone, Copy)]
enum Decision {
    Accept,
    Reject,
    Error,
}

fn drive(
    state: &mut WalkState,
    rows: &[u8; STORAGE],
    command: WalkInput,
    fail_ground: Option<usize>,
    decision: Decision,
) -> (Result<WalkOutcome, WalkError<CallbackFailure>>, Trace) {
    let mask = view(rows);
    let source_rows = BODY_ROWS;
    let source_before = source_rows;
    let source = MonoMask::new(MaskLayout::aligned(2, 2).unwrap(), &source_rows).unwrap();
    let stamp = MonoStamp::new(source, 2, 2, 0, 0).unwrap();
    let trace = RefCell::new(Trace::new());
    let mut requests = 0;
    let outcome = state.step(
        command,
        |origin, delta, limit| {
            requests += 1;
            assert!(requests <= 2);
            trace.borrow_mut().push(Observation::Ground {
                position: origin,
                delta,
                limit,
            });
            let result = ground_step(origin, delta, limit, |x, y| {
                // Explicit caller projection; every answer is computed from
                // real immutable CPU terrain and source footprint pixels.
                let blocked = nonzero_overlap(&mask, &stamp, x >> 16, y >> 16);
                trace.borrow_mut().push(Observation::Contact {
                    position: GroundPosition { x, y },
                    blocked,
                });
                blocked
            })
            .expect("WalkState requests the supported eight-trial search");
            trace.borrow_mut().results[requests - 1] = Some(result);
            // Error injection is after a real query, never a canned GroundStep.
            if fail_ground == Some(requests) {
                Err(CallbackFailure::Ground)
            } else {
                Ok(result)
            }
        },
        |candidate| {
            trace.borrow_mut().push(Observation::Commit(candidate));
            match decision {
                Decision::Accept => Ok(true),
                Decision::Reject => Ok(false),
                Decision::Error => Err(CallbackFailure::Commit),
            }
        },
    );
    assert_eq!(source.rows(), &source_before);
    assert_eq!(mask.rows(), rows);
    (outcome, trace.into_inner())
}

fn assert_one(
    trace: &Trace,
    origin: GroundPosition,
    delta: i32,
    contacts: &[(GroundPosition, bool)],
    candidate: GroundPosition,
    status: GroundStepStatus,
) {
    assert_eq!(trace.len, contacts.len() + 2);
    assert_eq!(
        trace.events[0],
        Observation::Ground {
            position: origin,
            delta,
            limit: 8
        }
    );
    for (index, &(position, blocked)) in contacts.iter().enumerate() {
        assert_eq!(
            trace.events[index + 1],
            Observation::Contact { position, blocked }
        );
    }
    assert_eq!(trace.events[trace.len - 1], Observation::Commit(candidate));
    assert_eq!(
        trace.results,
        [
            Some(GroundStep {
                position: candidate,
                status
            }),
            None
        ]
    );
}

fn assert_supported(outcome: WalkOutcome, advanced: bool, accepted: bool) {
    assert_eq!(
        outcome,
        WalkOutcome {
            ground_status: Some(GroundStepStatus::Supported),
            queries: 1,
            commit_accepted: Some(accepted),
            moved_flag_written: true,
            falling_requested: false,
            phase_advanced: advanced,
        }
    );
}

fn walking(
    x: i32,
    y: i32,
    direction: WalkDirection,
    phase: u32,
    cycle: i32,
    origin: i32,
) -> WalkState {
    WalkState {
        x,
        y: y << 16,
        direction,
        phase,
        cycle,
        origin,
        mode: WalkMode::Walking,
    }
}

/// Drives one accepted command and checks its single supported ground query,
/// outcome and resulting walking state.
#[track_caller]
fn supported_step(
    state: &mut WalkState,
    rows: &[u8; STORAGE],
    delta: i32,
    contacts: &[(GroundPosition, bool)],
    expected: WalkState,
) {
    let before = *state;
    let command = input(expected.direction, 0x25);
    let (outcome, trace) = drive(state, rows, command, None, Decision::Accept);
    let (candidate, supported) = (expected.position(), GroundStepStatus::Supported);
    assert_one(
        &trace,
        before.position(),
        delta,
        contacts,
        candidate,
        supported,
    );
    assert_supported(outcome.unwrap(), true, true);
    assert_eq!(*state, expected);
}

#[test]
fn bidirectional_flat_and_small_slope_commands_compose_real_masks_with_phase_cycle_and_query_order()
{
    let flat = painted(|_, y| y == 14);
    let flat_before = flat;
    let mut state = WalkState::new(position(0x80000, 12));
    // Explicit fixed-word expectations, not the production displacement
    // table copied into a fake contact service. Repeated X values are meaningful
    // phase steps; the seventeenth step carries cycle and installs actual X.
    let right_script = [
        (0x88000, 0x0f5c, 0, 0x80000),
        (0x88000, 0x1eb8, 0, 0x80000),
        (0x90000, 0x2e14, 0, 0x80000),
        (0x98000, 0x3d70, 0, 0x80000),
        (0xa0000, 0x4ccc, 0, 0x80000),
        (0xb8000, 0x5c28, 0, 0x80000),
        (0xd4000, 0x6b84, 0, 0x80000),
        (0xec000, 0x7ae0, 0, 0x80000),
        (0x100000, 0x8a3c, 0, 0x80000),
        (0x104000, 0x9998, 0, 0x80000),
        (0x104000, 0xa8f4, 0, 0x80000),
        (0x108000, 0xb850, 0, 0x80000),
        (0x10c000, 0xc7ac, 0, 0x80000),
        (0x110000, 0xd708, 0, 0x80000),
        (0x110000, 0xe664, 0, 0x80000),
        (0x110000, 0xf5c0, 0, 0x80000),
        (0x110000, 0x1051c, 1, 0x110000),
        (0x118000, 0x11478, 1, 0x110000),
    ];
    for (x, phase, cycle, origin) in right_script {
        let delta = x - state.x;
        let contacts = [(position(x, 12), false), (position(x, 13), true)];
        let expected = walking(x, 12, WalkDirection::Right, phase, cycle, origin);
        supported_step(&mut state, &flat, delta, &contacts, expected);
    }
    for (x, phase) in [(0x110000, 0x0f5c), (0x110000, 0x1eb8), (0x108000, 0x2e14)] {
        let delta = x - state.x;
        let contacts = [(position(x, 12), false), (position(x, 13), true)];
        let expected = walking(x, 12, WalkDirection::Left, phase, 0, 0x118000);
        supported_step(&mut state, &flat, delta, &contacts, expected);
    }

    let slope = painted(|x, y| {
        y == if x < 10 {
            14
        } else if x < 14 {
            13
        } else {
            12
        }
    });
    let slope_before = slope;
    let mut state = WalkState::new(position(0x80000, 12));
    for (x, y, phase) in [
        (0x88000, 12, 0x0f5c),
        (0x88000, 12, 0x1eb8),
        (0x90000, 11, 0x2e14),
        (0x98000, 11, 0x3d70),
        (0xa0000, 11, 0x4ccc),
    ] {
        let (delta, contacts) = if x == 0x90000 {
            (0x8000, [(position(x, 12), true), (position(x, 11), false)])
        } else {
            (
                x - state.x,
                [(position(x, y), false), (position(x, y + 1), true)],
            )
        };
        let expected = walking(x, y, WalkDirection::Right, phase, 0, 0x80000);
        supported_step(&mut state, &slope, delta, &contacts, expected);
    }
    for (x, y, phase) in [
        (0x98000, 11, 0x0f5c),
        (0x98000, 11, 0x1eb8),
        (0x90000, 11, 0x2e14),
        (0x88000, 12, 0x3d70),
    ] {
        let below = [
            (position(x, 11), false),
            (position(x, 12), false),
            (position(x, 13), true),
        ];
        let level = [(position(x, y), false), (position(x, y + 1), true)];
        let (delta, contacts): (_, &[_]) = if y == 12 {
            (-0x8000, &below)
        } else {
            (x - state.x, &level)
        };
        let expected = walking(x, y, WalkDirection::Left, phase, 0, 0xa0000);
        supported_step(&mut state, &slope, delta, contacts, expected);
    }
    assert_eq!(flat, flat_before);
    assert_eq!(slope, slope_before);
    assert_eq!(view(&flat).rows(), &flat_before);
}

#[test]
fn edge_departure_and_steep_ceiling_blockers_preserve_real_fallback_and_reversal_semantics() {
    let ledge = painted(|x, y| (x == 4 || x == 5) && y == 14);
    let ledge_before = ledge;
    let mut state = WalkState::new(position(0x50000, 12));
    for phase in [0x0f5c, 0x1eb8] {
        let (outcome, _) = drive(
            &mut state,
            &ledge,
            input(WalkDirection::Right, 0x25),
            None,
            Decision::Accept,
        );
        assert_supported(outcome.unwrap(), true, true);
        assert_eq!(state.position(), position(0x58000, 12));
        assert_eq!(state.phase, phase);
    }
    let before = state;
    let (outcome, trace) = drive(
        &mut state,
        &ledge,
        input(WalkDirection::Right, 0x25),
        None,
        Decision::Accept,
    );
    assert_eq!(trace.len, 21);
    assert_eq!(
        trace.events[0],
        Observation::Ground {
            position: before.position(),
            delta: 0x8000,
            limit: 8
        }
    );
    assert_eq!(
        trace.events[10],
        Observation::Ground {
            position: before.position(),
            delta: 0x10000,
            limit: 8
        }
    );
    let ys = [12, 13, 14, 15, 16, 17, 18, 19, 20];
    for (index, y) in ys.into_iter().enumerate() {
        assert_eq!(
            trace.events[index + 1],
            Observation::Contact {
                position: position(0x60000, y),
                blocked: false
            }
        );
        assert_eq!(
            trace.events[index + 11],
            Observation::Contact {
                position: position(0x68000, y),
                blocked: false
            }
        );
    }
    assert_eq!(
        trace.results,
        [
            Some(GroundStep {
                position: position(0x60000, 12),
                status: GroundStepStatus::Unsupported
            }),
            Some(GroundStep {
                position: position(0x68000, 12),
                status: GroundStepStatus::Unsupported
            }),
        ]
    );
    assert_eq!(trace.events[20], Observation::Commit(position(0x68000, 12)));
    assert_eq!(
        state,
        WalkState {
            x: 0x68000,
            mode: WalkMode::Idle,
            ..before
        }
    );
    assert_eq!(
        outcome.unwrap(),
        WalkOutcome {
            ground_status: Some(GroundStepStatus::Unsupported),
            queries: 2,
            commit_accepted: Some(true),
            moved_flag_written: true,
            falling_requested: true,
            phase_advanced: false,
        }
    );

    // Real tall wall, with a ceiling cap; the two-by-two source cannot find a
    // clear candidate in eight upward trials. The initial body is clear.
    let blocked_rows = painted(|x, y| {
        ((x == 6 || x == 7) && (4..=13).contains(&y))
            || ((2..=7).contains(&x) && y == 4)
            || ((2..=5).contains(&x) && y == 14)
    });
    let blocked_before = blocked_rows;
    let mut blocked = WalkState {
        phase: 0x1eb8,
        mode: WalkMode::Walking,
        origin: 0x40000,
        ..WalkState::new(position(0x48000, 12))
    };
    assert!(!nonzero_overlap(&view(&blocked_rows), &body(), 4, 12));
    let before = blocked;
    let (outcome, trace) = drive(
        &mut blocked,
        &blocked_rows,
        input(WalkDirection::Right, 0x25),
        None,
        Decision::Accept,
    );
    let contacts = [
        (position(0x50000, 12), true),
        (position(0x50000, 11), true),
        (position(0x50000, 10), true),
        (position(0x50000, 9), true),
        (position(0x50000, 8), true),
        (position(0x50000, 7), true),
        (position(0x50000, 6), true),
        (position(0x50000, 5), true),
        (position(0x50000, 4), true),
    ];
    assert_one(
        &trace,
        before.position(),
        0x8000,
        &contacts,
        before.position(),
        GroundStepStatus::Blocked,
    );
    assert_eq!(
        blocked,
        WalkState {
            mode: WalkMode::Idle,
            ..before
        }
    );
    assert_eq!(
        outcome.unwrap(),
        WalkOutcome {
            ground_status: Some(GroundStepStatus::Blocked),
            queries: 1,
            commit_accepted: Some(true),
            moved_flag_written: true,
            falling_requested: false,
            phase_advanced: false,
        }
    );
    let (outcome, trace) = drive(
        &mut blocked,
        &blocked_rows,
        input(WalkDirection::Left, 0x25),
        None,
        Decision::Accept,
    );
    assert_one(
        &trace,
        before.position(),
        -0x8000,
        &[
            (position(0x40000, 12), false),
            (position(0x40000, 13), true),
        ],
        position(0x40000, 12),
        GroundStepStatus::Supported,
    );
    assert_supported(outcome.unwrap(), true, true);
    let expected = walking(0x40000, 12, WalkDirection::Left, 0x0f5c, 0, 0x48000);
    assert_eq!(blocked, expected);

    // First half-pixel search is unsupported; its full-pixel fallback reaches
    // a real blocker. Native effective status becomes Supported even though
    // that second ground result is Blocked and its commit position is unchanged.
    let fallback_rows = painted(|x, y| x == 7 && (4..=13).contains(&y));
    let fallback_before = fallback_rows;
    let mut fallback = WalkState::new(position(0x50000, 12));
    let (outcome, trace) = drive(
        &mut fallback,
        &fallback_rows,
        input(WalkDirection::Right, 0x25),
        None,
        Decision::Accept,
    );
    assert_eq!(trace.len, 21);
    assert_eq!(
        trace.results,
        [
            Some(GroundStep {
                position: position(0x58000, 12),
                status: GroundStepStatus::Unsupported
            }),
            Some(GroundStep {
                position: position(0x50000, 12),
                status: GroundStepStatus::Blocked
            }),
        ]
    );
    assert_eq!(
        trace.events[0],
        Observation::Ground {
            position: position(0x50000, 12),
            delta: 0x8000,
            limit: 8
        }
    );
    assert_eq!(
        trace.events[10],
        Observation::Ground {
            position: position(0x50000, 12),
            delta: 0x10000,
            limit: 8
        }
    );
    for (index, y) in [12, 13, 14, 15, 16, 17, 18, 19, 20].into_iter().enumerate() {
        assert_eq!(
            trace.events[index + 1],
            Observation::Contact {
                position: position(0x58000, y),
                blocked: false
            }
        );
    }
    for (index, y) in [12, 11, 10, 9, 8, 7, 6, 5, 4].into_iter().enumerate() {
        assert_eq!(
            trace.events[index + 11],
            Observation::Contact {
                position: position(0x60000, y),
                blocked: true
            }
        );
    }
    assert_eq!(trace.events[20], Observation::Commit(position(0x50000, 12)));
    assert_eq!(
        fallback,
        WalkState {
            phase: 0x0f5c,
            mode: WalkMode::Walking,
            ..WalkState::new(position(0x50000, 12))
        }
    );
    let outcome = outcome.unwrap();
    assert_eq!(outcome.ground_status, Some(GroundStepStatus::Supported));
    assert_eq!(outcome.queries, 2);
    assert_eq!(outcome.commit_accepted, Some(true));
    assert!(outcome.phase_advanced && outcome.moved_flag_written);
    assert!(!outcome.falling_requested);
    assert_eq!(ledge, ledge_before);
    assert_eq!(blocked_rows, blocked_before);
    assert_eq!(fallback_rows, fallback_before);
}

#[test]
fn idle_opposing_and_callback_errors_keep_owned_snapshot_and_rows_distinct_from_native_rejection() {
    let flat = painted(|_, y| y == 14);
    let flat_before = flat;
    let seed = WalkState {
        direction: WalkDirection::Left,
        phase: 0x1234_5678,
        cycle: 0x1234,
        origin: 0x30000,
        mode: WalkMode::Walking,
        ..WalkState::new(position(0x80000, 12))
    };
    for (left, right) in [(false, false), (true, true)] {
        let mut state = seed;
        let (outcome, trace) = drive(
            &mut state,
            &flat,
            WalkInput {
                left,
                right,
                sprite_id: 0x25,
            },
            None,
            Decision::Accept,
        );
        assert_eq!(
            state,
            WalkState {
                mode: WalkMode::Idle,
                ..seed
            }
        );
        assert_eq!(trace.len, 0);
        assert_eq!(trace.results, [None, None]);
        assert_eq!(
            outcome.unwrap(),
            WalkOutcome {
                ground_status: None,
                queries: 0,
                commit_accepted: None,
                moved_flag_written: false,
                falling_requested: false,
                phase_advanced: false,
            }
        );
    }

    for (fail_ground, decision, error) in [
        (
            Some(1),
            Decision::Accept,
            WalkError::Ground(CallbackFailure::Ground),
        ),
        (
            None,
            Decision::Error,
            WalkError::Commit(CallbackFailure::Commit),
        ),
    ] {
        let mut state = seed;
        let (result, trace) = drive(
            &mut state,
            &flat,
            input(WalkDirection::Right, 0x25),
            fail_ground,
            decision,
        );
        assert_eq!(result, Err(error));
        assert_eq!(state, seed);
        assert_eq!(
            trace.results[0],
            Some(GroundStep {
                position: position(0x88000, 12),
                status: GroundStepStatus::Supported,
            })
        );
        assert_eq!(
            trace.events[0],
            Observation::Ground {
                position: seed.position(),
                delta: 0x8000,
                limit: 8
            }
        );
        assert_eq!(
            trace.events[1],
            Observation::Contact {
                position: position(0x88000, 12),
                blocked: false
            }
        );
        assert_eq!(
            trace.events[2],
            Observation::Contact {
                position: position(0x88000, 13),
                blocked: true
            }
        );
        if fail_ground.is_some() {
            assert_eq!(trace.len, 3); // no commit; callback observations remain.
        } else {
            assert_eq!(trace.len, 4);
            assert_eq!(trace.events[3], Observation::Commit(position(0x88000, 12)));
        }
    }

    let ledge = painted(|x, y| (x == 4 || x == 5) && y == 14);
    let ledge_before = ledge;
    let before = WalkState {
        x: 0x58000,
        phase: 0x1eb8,
        mode: WalkMode::Walking,
        ..WalkState::new(position(0x50000, 12))
    };
    let mut state = before;
    let (result, trace) = drive(
        &mut state,
        &ledge,
        input(WalkDirection::Right, 0x25),
        Some(2),
        Decision::Accept,
    );
    assert_eq!(result, Err(WalkError::Ground(CallbackFailure::Ground)));
    assert_eq!(state, before);
    assert_eq!(trace.len, 20);
    assert_eq!(
        trace.results,
        [
            Some(GroundStep {
                position: position(0x60000, 12),
                status: GroundStepStatus::Unsupported
            }),
            Some(GroundStep {
                position: position(0x68000, 12),
                status: GroundStepStatus::Unsupported
            }),
        ]
    );
    assert!(
        !trace.events[..trace.len]
            .iter()
            .any(|event| matches!(event, Observation::Commit(_)))
    );

    // Rejection is a successful callback result, unlike an error. Its real
    // supported candidate is not installed, but native phase/cycle/moved work is.
    let before = WalkState {
        phase: 0xffff,
        mode: WalkMode::Walking,
        ..WalkState::new(position(0x80000, 12))
    };
    let mut rejected = before;
    let (outcome, trace) = drive(
        &mut rejected,
        &flat,
        input(WalkDirection::Right, 0x25),
        None,
        Decision::Reject,
    );
    assert_one(
        &trace,
        before.position(),
        0x90000,
        &[
            (position(0x110000, 12), false),
            (position(0x110000, 13), true),
        ],
        position(0x110000, 12),
        GroundStepStatus::Supported,
    );
    assert_supported(outcome.unwrap(), true, false);
    assert_eq!(
        rejected,
        WalkState {
            phase: 0x10f5b,
            cycle: 1,
            origin: before.x,
            ..before
        }
    );
    assert_eq!(rejected.position(), before.position());

    // The explicit caller's non-walking sprite suppresses phase advancement,
    // without suppressing the same successful CPU-ground movement.
    let mut other_sprite = WalkState::new(position(0x80000, 12));
    let (outcome, trace) = drive(
        &mut other_sprite,
        &flat,
        input(WalkDirection::Right, 0x26),
        None,
        Decision::Accept,
    );
    assert_one(
        &trace,
        position(0x80000, 12),
        0x8000,
        &[
            (position(0x88000, 12), false),
            (position(0x88000, 13), true),
        ],
        position(0x88000, 12),
        GroundStepStatus::Supported,
    );
    assert_supported(outcome.unwrap(), false, true);
    assert_eq!(
        other_sprite,
        WalkState {
            x: 0x88000,
            mode: WalkMode::Walking,
            ..WalkState::new(position(0x80000, 12))
        }
    );
    assert_eq!(WalkMode::Idle.raw(), 0x65);
    assert_eq!(WalkMode::Walking.raw(), 0x66);
    assert_eq!(flat, flat_before);
    assert_eq!(ledge, ledge_before);
    assert_eq!(view(&flat).rows(), &flat_before);
}
