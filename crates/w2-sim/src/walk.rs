//! Ordinary numeric walking from original `0x41c840` and its phase caller.
//!
//! Explicit commands, injected ground queries and position acceptance replace
//! host input/registry access. Only modes `0x65`/`0x66` are represented. This
//! preserves their numeric work; state-entry sprite callbacks, falling physics,
//! other controls, event scheduling and a gameplay clock are outside this API.

use core::fmt;

use crate::ground_step::{GroundPosition, GroundStep, GroundStepStatus};

pub const WALK_SEARCH_LIMIT: i32 = 8;
pub const WALK_PHASE_INCREMENT: u32 = 0x0f5c;
pub const WALK_SPRITE_ID: u32 = 0x25;

// Original cumulative horizontal offsets indexed by the low phase word.
const DISPLACEMENTS: [i32; 15] = [
    0x08000, 0x10000, 0x18000, 0x20000, 0x38000, 0x54000, 0x6c000, 0x80000, 0x84000, 0x88000,
    0x8c000, 0x90000, 0x90000, 0x90000, 0x90000,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum WalkDirection {
    Left = -1,
    Right = 1,
}

impl WalkDirection {
    pub const fn raw(self) -> i32 {
        self as i32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum WalkMode {
    Idle = 0x65,
    Walking = 0x66,
}

impl WalkMode {
    pub const fn raw(self) -> u32 {
        self as u32
    }

    /// Other original states require their own consumers before import.
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0x65 => Some(Self::Idle),
            0x66 => Some(Self::Walking),
            _ => None,
        }
    }
}

/// One consumed horizontal command and an explicit post-control sprite ID.
///
/// Opposing horizontal flags cancel as in the original control dispatcher.
/// No flags are retained or polled. `sprite_id` supplies the caller's actual
/// post-control selection for the phase gate; it is not a requested resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkInput {
    pub left: bool,
    pub right: bool,
    pub sprite_id: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkOutcome {
    /// Effective first-query status, including the original fallback override.
    pub ground_status: Option<GroundStepStatus>,
    pub queries: u8,
    /// None when no position setter was invoked.
    pub commit_accepted: Option<bool>,
    /// Original +0x18c receives 1 even when no coordinate changes.
    /// False means this call did not write the flag; it does not clear old state.
    pub moved_flag_written: bool,
    /// Both queries returned -1. The original invokes separate falling work;
    /// the caller must handle this outcome without inventing that physics.
    pub falling_requested: bool,
    pub phase_advanced: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkError<E> {
    Ground(E),
    Commit(E),
}

impl<E: fmt::Display> fmt::Display for WalkError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ground(error) => write!(f, "Walking ground query failed: {error}"),
            Self::Commit(error) => write!(f, "Walking position acceptance failed: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for WalkError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Ground(error) | Self::Commit(error) => Some(error),
        }
    }
}

/// Original fixed-point coordinates and retained numeric walk-cycle words.
///
/// Public fields permit exact owned snapshots within the supported mode profile.
/// There is no asset, rendering, wall-clock or input-device state here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkState {
    pub x: i32,
    pub y: i32,
    pub direction: WalkDirection,
    pub phase: u32,
    pub cycle: i32,
    pub origin: i32,
    pub mode: WalkMode,
}

impl WalkState {
    /// An owned preview initial state; this is not an original spawn rule.
    pub const fn new(position: GroundPosition) -> Self {
        Self {
            x: position.x,
            y: position.y,
            direction: WalkDirection::Right,
            phase: 0,
            cycle: 0,
            origin: position.x,
            mode: WalkMode::Idle,
        }
    }

    pub const fn position(&self) -> GroundPosition {
        GroundPosition::new(self.x, self.y)
    }

    /// Consume one supported ordinary horizontal-control update.
    ///
    /// The caller owns the original shared movement gate (supported here as
    /// clear), entity filtering and actual position acceptance. `ground` must
    /// preserve the `ground_step` output/status contract. `commit` returns
    /// whether the proposed position is accepted, without rewriting it.
    ///
    /// State is staged until both callbacks succeed. Errors preserve this
    /// complete state; observations/effects inside callbacks are not rolled back.
    /// A rejected commit still retains native numeric mode/direction/reset work,
    /// records the moved-flag write, and may advance phase with unchanged X.
    pub fn step<E>(
        &mut self,
        input: WalkInput,
        mut ground: impl FnMut(GroundPosition, i32, i32) -> Result<GroundStep, E>,
        mut commit: impl FnMut(GroundPosition) -> Result<bool, E>,
    ) -> Result<WalkOutcome, WalkError<E>> {
        let mut next = *self;
        let direction = match (input.left, input.right) {
            (true, false) => WalkDirection::Left,
            (false, true) => WalkDirection::Right,
            _ => {
                next.mode = WalkMode::Idle;
                *self = next;
                return Ok(WalkOutcome {
                    ground_status: None,
                    queries: 0,
                    commit_accepted: None,
                    moved_flag_written: false,
                    falling_requested: false,
                    phase_advanced: false,
                });
            }
        };
        if next.mode != WalkMode::Walking || next.direction != direction {
            next.origin = next.x;
            next.cycle = 0;
            next.phase = 0;
        }
        next.direction = direction;
        let index = ((next.phase & 0xffff) * 15) >> 16;
        let delta = DISPLACEMENTS[index as usize]
            .wrapping_mul(direction.raw())
            .wrapping_add(next.origin)
            .wrapping_sub(next.x);
        let original = self.position();
        let first = ground(original, delta, WALK_SEARCH_LIMIT).map_err(WalkError::Ground)?;
        let mut candidate = first.position;
        let mut status = first.status;
        let mut queries = 1;
        if status == GroundStepStatus::Unsupported {
            // Original resets only the candidate X before the second query.
            // Unsupported ground_step leaves Y at the original value.
            let restart = GroundPosition::new(original.x, candidate.y);
            let fallback_delta = direction.raw().wrapping_shl(16);
            let second =
                ground(restart, fallback_delta, WALK_SEARCH_LIMIT).map_err(WalkError::Ground)?;
            candidate = second.position;
            queries = 2;
            if second.status != GroundStepStatus::Unsupported {
                // A fallback 0 still overrides the first -1 with effective 1.
                status = GroundStepStatus::Supported;
            }
        }
        next.mode = if status == GroundStepStatus::Supported {
            WalkMode::Walking
        } else {
            WalkMode::Idle
        };
        let accepted = commit(candidate).map_err(WalkError::Commit)?;
        if accepted {
            next.x = candidate.x;
            next.y = candidate.y;
        }
        let phase_advanced = next.mode == WalkMode::Walking && input.sprite_id == WALK_SPRITE_ID;
        if phase_advanced {
            next.phase = next.phase.wrapping_add(WALK_PHASE_INCREMENT);
            let cycle = (next.phase as i32) >> 16;
            if next.cycle != cycle {
                next.cycle = cycle;
                next.origin = next.x;
            }
        }
        *self = next;
        Ok(WalkOutcome {
            ground_status: Some(status),
            queries,
            commit_accepted: Some(accepted),
            moved_flag_written: true,
            falling_requested: status == GroundStepStatus::Unsupported,
            phase_advanced,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod acceptance_tests;

    fn right(sprite_id: u32) -> WalkInput {
        WalkInput {
            left: false,
            right: true,
            sprite_id,
        }
    }

    fn accepted(_: GroundPosition) -> Result<bool, &'static str> {
        Ok(true)
    }

    fn supported(position: GroundPosition, delta: i32, _: i32) -> Result<GroundStep, &'static str> {
        Ok(GroundStep {
            position: GroundPosition::new(position.x.wrapping_add(delta), position.y),
            status: GroundStepStatus::Supported,
        })
    }

    #[test]
    fn idle_and_opposing_commands_never_query_or_advance_phase() {
        for (left, right) in [(false, false), (true, true)] {
            let mut state = WalkState {
                mode: WalkMode::Walking,
                phase: 0x1234_5678,
                cycle: 0x1234,
                ..WalkState::new(GroundPosition { x: 7, y: 11 })
            };
            let before = state;
            let outcome = state
                .step::<&str>(
                    WalkInput {
                        left,
                        right,
                        sprite_id: WALK_SPRITE_ID,
                    },
                    |_, _, _| panic!("idle ground query"),
                    |_| panic!("idle commit"),
                )
                .unwrap();
            assert_eq!(
                state,
                WalkState {
                    mode: WalkMode::Idle,
                    ..before
                }
            );
            assert_eq!(outcome.ground_status, None);
            assert_eq!(outcome.commit_accepted, None);
            assert!(!outcome.moved_flag_written);
            assert!(!outcome.phase_advanced);
            // Reading presentation state has no phase advancement side effect.
            for _ in 0..120 {
                assert_eq!(state.position(), before.position());
                assert_eq!(state.phase, before.phase);
            }
        }
    }

    #[test]
    fn idle_entry_and_direction_change_reset_before_the_first_query() {
        for mode in [WalkMode::Idle, WalkMode::Walking] {
            let mut state = WalkState {
                phase: 0xdead_beef,
                cycle: -7,
                origin: -123,
                mode,
                ..WalkState::new(GroundPosition::new(0x20000, 0x30000))
            };
            let mut queried = false;
            let outcome = state
                .step(
                    WalkInput {
                        left: true,
                        right: false,
                        sprite_id: WALK_SPRITE_ID,
                    },
                    |position, delta, limit| {
                        queried = true;
                        assert_eq!(position, GroundPosition::new(0x20000, 0x30000));
                        assert_eq!((delta, limit), (-0x8000, 8));
                        supported(position, delta, limit)
                    },
                    accepted,
                )
                .unwrap();
            assert!(queried);
            assert_eq!(state.direction, WalkDirection::Left);
            assert_eq!(state.mode, WalkMode::Walking);
            assert_eq!((state.x, state.y), (0x18000, 0x30000));
            assert_eq!(
                (state.origin, state.cycle, state.phase),
                (0x20000, 0, 0xf5c)
            );
            assert_eq!(outcome.queries, 1);
        }
    }

    #[test]
    fn cumulative_offsets_use_low_phase_and_retained_cycle_origin() {
        for (phase, expected) in [
            (0, 0x8000),
            (0x4000, 0x20000),
            (0x8000, 0x80000),
            (0xffff, 0x90000),
        ] {
            let mut state = WalkState {
                x: 0x10000,
                origin: 0,
                phase,
                mode: WalkMode::Walking,
                ..WalkState::new(GroundPosition { x: 0, y: 0 })
            };
            state
                .step(
                    right(0x26),
                    |position, delta, limit| {
                        assert_eq!(delta, expected - 0x10000);
                        supported(position, delta, limit)
                    },
                    accepted,
                )
                .unwrap();
            assert_eq!(state.x, expected);
            assert_eq!(state.phase, phase);
        }
    }

    #[test]
    fn fallback_restarts_x_and_second_blocked_still_forces_supported() {
        let original = GroundPosition::new(0x40000, 0x70000);
        let mut state = WalkState::new(original);
        let mut queries = 0;
        let committed = core::cell::Cell::new(false);
        let outcome = state
            .step(
                right(WALK_SPRITE_ID),
                |position, delta, limit| {
                    queries += 1;
                    assert!(!committed.get());
                    assert_eq!(position, original);
                    assert_eq!(limit, 8);
                    if queries == 1 {
                        assert_eq!(delta, 0x8000);
                        Ok(GroundStep {
                            position: GroundPosition::new(original.x + delta, original.y),
                            status: GroundStepStatus::Unsupported,
                        })
                    } else {
                        assert_eq!(delta, 0x10000);
                        Ok(GroundStep {
                            position: original,
                            status: GroundStepStatus::Blocked,
                        })
                    }
                },
                |candidate| {
                    assert_eq!(candidate, original);
                    committed.set(true);
                    Ok::<_, &'static str>(true)
                },
            )
            .unwrap();
        assert!(committed.get());
        assert_eq!(queries, 2);
        assert_eq!(state.position(), original);
        assert_eq!(state.mode, WalkMode::Walking);
        assert_eq!(state.phase, 0xf5c);
        assert_eq!(outcome.ground_status, Some(GroundStepStatus::Supported));
        assert!(outcome.moved_flag_written);
        assert!(!outcome.falling_requested);
    }

    #[test]
    fn two_unsupported_queries_commit_numeric_candidate_and_report_falling_separately() {
        let mut state = WalkState::new(GroundPosition::new(0x40000, 0x70000));
        let outcome = state
            .step(
                WalkInput {
                    left: true,
                    right: false,
                    sprite_id: WALK_SPRITE_ID,
                },
                |position, delta, _| {
                    Ok::<_, &'static str>(GroundStep {
                        position: GroundPosition::new(position.x.wrapping_add(delta), position.y),
                        status: GroundStepStatus::Unsupported,
                    })
                },
                accepted,
            )
            .unwrap();
        assert_eq!(state.position(), GroundPosition::new(0x30000, 0x70000));
        assert_eq!(state.mode, WalkMode::Idle);
        assert_eq!(state.phase, 0);
        assert_eq!(outcome.queries, 2);
        assert_eq!(outcome.ground_status, Some(GroundStepStatus::Unsupported));
        assert!(outcome.falling_requested);
        assert!(!outcome.phase_advanced);
    }

    #[test]
    fn initial_blocked_attempt_enters_idle_without_fallback_or_phase_advance() {
        let mut state = WalkState {
            mode: WalkMode::Walking,
            phase: 0x1234,
            ..WalkState::new(GroundPosition { x: 4, y: 7 })
        };
        let original = state.position();
        let outcome = state
            .step(
                right(WALK_SPRITE_ID),
                |position, _, _| {
                    Ok::<_, &'static str>(GroundStep {
                        position,
                        status: GroundStepStatus::Blocked,
                    })
                },
                accepted,
            )
            .unwrap();
        assert_eq!(state.position(), original);
        assert_eq!(state.phase, 0x1234);
        assert_eq!(state.mode, WalkMode::Idle);
        assert_eq!(outcome.queries, 1);
        assert!(!outcome.phase_advanced);
        assert!(outcome.moved_flag_written);
    }

    #[test]
    fn rejected_commit_retains_position_but_phase_carry_uses_actual_x() {
        let original = GroundPosition::new(0x10000, 0x70000);
        let mut state = WalkState {
            phase: 0xffff,
            mode: WalkMode::Walking,
            ..WalkState::new(original)
        };
        let outcome = state
            .step(right(WALK_SPRITE_ID), supported, |candidate| {
                assert_eq!(candidate.x, 0xa0000);
                Ok::<_, &'static str>(false)
            })
            .unwrap();
        assert_eq!(state.position(), original);
        assert_eq!(state.phase, 0x10f5b);
        assert_eq!((state.cycle, state.origin), (1, original.x));
        assert_eq!(state.mode, WalkMode::Walking);
        assert_eq!(outcome.commit_accepted, Some(false));
        assert!(outcome.phase_advanced);
        assert!(outcome.moved_flag_written);
    }

    #[test]
    fn callbacks_fail_atomically_even_after_reset_or_an_unsupported_first_query() {
        let original = WalkState {
            mode: WalkMode::Idle,
            phase: 99,
            origin: 123,
            cycle: 7,
            ..WalkState::new(GroundPosition { x: 5, y: 9 })
        };
        for fail_at in [1, 2, 3] {
            let mut state = original;
            let mut queries = 0;
            let result = state.step(
                right(WALK_SPRITE_ID),
                |position, delta, _| {
                    queries += 1;
                    if queries == fail_at {
                        return Err("ground failed");
                    }
                    Ok(GroundStep {
                        position: GroundPosition::new(position.x.wrapping_add(delta), position.y),
                        status: GroundStepStatus::Unsupported,
                    })
                },
                |_| Err("commit failed"),
            );
            assert_eq!(state, original);
            if fail_at == 3 {
                assert_eq!(result, Err(WalkError::Commit("commit failed")));
                assert_eq!(queries, 2);
            } else {
                assert_eq!(result, Err(WalkError::Ground("ground failed")));
                assert_eq!(queries, fail_at);
            }
        }
    }

    #[test]
    fn phase_and_displacement_wrap_and_cycle_uses_signed_high_word() {
        let mut state = WalkState {
            x: i32::MIN,
            y: i32::MAX,
            direction: WalkDirection::Left,
            phase: u32::MAX,
            cycle: -1,
            origin: i32::MAX,
            mode: WalkMode::Walking,
        };
        let outcome = state
            .step(
                WalkInput {
                    left: true,
                    right: false,
                    sprite_id: WALK_SPRITE_ID,
                },
                |position, delta, limit| {
                    assert_eq!(delta, -0x90001);
                    supported(position, delta, limit)
                },
                accepted,
            )
            .unwrap();
        assert_eq!(state.phase, 0xf5b);
        assert_eq!(state.cycle, 0);
        assert_eq!(state.origin, state.x);
        assert_eq!(state.x, i32::MIN.wrapping_sub(0x90001));
        assert_eq!(state.y, i32::MAX);
        assert!(outcome.phase_advanced);
    }

    #[test]
    fn only_the_explicit_flat_walk_sprite_allows_phase_advance() {
        for sprite_id in [0, 0x25, 0x26, 0x27, u32::MAX] {
            let mut state = WalkState::new(GroundPosition { x: 0, y: 0 });
            let outcome = state.step(right(sprite_id), supported, accepted).unwrap();
            assert_eq!(state.x, 0x8000);
            assert_eq!(state.mode, WalkMode::Walking);
            assert_eq!(outcome.phase_advanced, sprite_id == 0x25);
            assert_eq!(state.phase, if sprite_id == 0x25 { 0xf5c } else { 0 });
        }
        assert_eq!(WalkMode::from_raw(0x67), None);
        assert_eq!(WalkMode::from_raw(0x6d), None);
        assert_eq!(WalkMode::from_raw(0x7b), None);
    }
}
