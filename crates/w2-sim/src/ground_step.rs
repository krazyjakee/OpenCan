//! Ordered ground-position search from original helper 0x414730.
//!
//! Coordinates and the horizontal delta are explicit signed 16.16 words.
//! Contact is supplied by the caller; no terrain, velocity, clock or entity
//! rules are owned here. The defensive search cap is a portable work bound.

use core::fmt;

/// At most this many vertical trials, plus the initial contact query.
pub const MAX_SEARCH_LIMIT: i32 = 64;
const VERTICAL_STEP: i32 = 0x1_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundPosition {
    pub x: i32,
    pub y: i32,
}

impl GroundPosition {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum GroundStepStatus {
    /// A clear candidate was found immediately above a downward contact, or
    /// the upward search found its first clear candidate.
    Supported = 1,
    /// No downward contact was found within the requested search.
    Unsupported = -1,
    /// The initially blocked candidate remained blocked throughout the search.
    Blocked = 0,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundStep {
    pub position: GroundPosition,
    pub status: GroundStepStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundStepError {
    SearchLimitExceeded { requested: i32, maximum: i32 },
}

impl fmt::Display for GroundStepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SearchLimitExceeded { requested, maximum } => {
                write!(
                    f,
                    "Ground search limit {requested} exceeds the supported maximum {maximum}"
                )
            }
        }
    }
}

impl core::error::Error for GroundStepError {}

/// Search the original candidate in its exact contact-query order.
///
/// The initial query uses wrapping `x + delta_x` and the original y. An initial
/// clear query searches downward one whole pixel at a time, retaining the clear
/// position just above its first contact. Exhaustion returns `Unsupported`,
/// updating only x and preserving the original y, including any fractional bits.
/// An initial blocked query searches upward; its first clear candidate updates
/// both words, while exhaustion returns `Blocked` and preserves both originals.
///
/// Zero and negative limits still perform the initial query, then no trials.
/// Limits above 64 fail before any callback. Accepted calls invoke the predicate
/// at most 65 times. Predicate side effects belong to the caller.
pub fn ground_step(
    position: GroundPosition,
    delta_x: i32,
    search_limit: i32,
    mut blocked: impl FnMut(i32, i32) -> bool,
) -> Result<GroundStep, GroundStepError> {
    if search_limit > MAX_SEARCH_LIMIT {
        return Err(GroundStepError::SearchLimitExceeded {
            requested: search_limit,
            maximum: MAX_SEARCH_LIMIT,
        });
    }
    let candidate_x = position.x.wrapping_add(delta_x);
    let mut candidate_y = position.y;
    if blocked(candidate_x, candidate_y) {
        for _ in 0..search_limit {
            candidate_y = candidate_y.wrapping_sub(VERTICAL_STEP);
            if !blocked(candidate_x, candidate_y) {
                return Ok(GroundStep {
                    position: GroundPosition::new(candidate_x, candidate_y),
                    status: GroundStepStatus::Supported,
                });
            }
        }
        Ok(GroundStep {
            position,
            status: GroundStepStatus::Blocked,
        })
    } else {
        for _ in 0..search_limit {
            let below = candidate_y.wrapping_add(VERTICAL_STEP);
            if blocked(candidate_x, below) {
                return Ok(GroundStep {
                    position: GroundPosition::new(candidate_x, candidate_y),
                    status: GroundStepStatus::Supported,
                });
            }
            candidate_y = below;
        }
        Ok(GroundStep {
            position: GroundPosition::new(candidate_x, position.y),
            status: GroundStepStatus::Unsupported,
        })
    }
}

#[cfg(test)]
mod tests {
    mod acceptance_tests;
    use super::*;

    fn run_answers(
        position: GroundPosition,
        delta_x: i32,
        limit: i32,
        answers: &[bool],
    ) -> (GroundStep, [(i32, i32); 65], usize) {
        let mut calls = [(0, 0); 65];
        let mut count = 0;
        let step = ground_step(position, delta_x, limit, |x, y| {
            calls[count] = (x, y);
            let answer = answers[count];
            count += 1;
            answer
        })
        .unwrap();
        assert_eq!(count, answers.len());
        (step, calls, count)
    }

    #[test]
    fn flat_support_returns_the_clear_position_with_initial_then_below_queries() {
        let position = GroundPosition::new(0x2_1234, 0x5_5678);
        let (step, calls, count) = run_answers(position, -0x8000, 8, &[false, true]);
        assert_eq!(count, 2);
        assert_eq!(
            &calls[..count],
            &[(0x1_9234, 0x5_5678), (0x1_9234, 0x6_5678)]
        );
        assert_eq!(
            step,
            GroundStep {
                position: GroundPosition::new(0x1_9234, position.y),
                status: GroundStepStatus::Supported,
            }
        );
    }

    #[test]
    fn downward_search_returns_one_above_first_contact_including_last_trial() {
        let position = GroundPosition { x: 10, y: 0x4000 };
        let (step, calls, count) = run_answers(position, 20, 3, &[false, false, false, true]);
        assert_eq!(
            &calls[..count],
            &[(30, 0x4000), (30, 0x1_4000), (30, 0x2_4000), (30, 0x3_4000)]
        );
        assert_eq!(step.position, GroundPosition { x: 30, y: 0x2_4000 });
        assert_eq!(step.status, GroundStepStatus::Supported);
    }

    #[test]
    fn upward_search_returns_first_clear_candidate_and_stops_querying() {
        let position = GroundPosition { x: -10, y: 0x4000 };
        let (step, calls, count) = run_answers(position, -20, 8, &[true, true, false]);
        assert_eq!(
            &calls[..count],
            &[(-30, 0x4000), (-30, -0xc000), (-30, -0x1_c000)]
        );
        assert_eq!(step.position, GroundPosition::new(-30, -0x1_c000));
        assert_eq!(step.status, GroundStepStatus::Supported);
    }

    #[test]
    fn downward_exhaustion_updates_only_x_without_retaining_trial_y() {
        let position = GroundPosition { x: 7, y: -0x3_1234 };
        let (step, calls, count) = run_answers(position, 9, 2, &[false; 3]);
        assert_eq!(
            &calls[..count],
            &[(16, -0x3_1234), (16, -0x2_1234), (16, -0x1_1234)]
        );
        assert_eq!(
            step,
            GroundStep {
                position: GroundPosition::new(16, position.y),
                status: GroundStepStatus::Unsupported,
            }
        );
    }

    #[test]
    fn upward_exhaustion_preserves_both_original_words() {
        let position = GroundPosition { x: 7, y: -0x3_1234 };
        let (step, calls, count) = run_answers(position, 9, 2, &[true; 3]);
        assert_eq!(
            &calls[..count],
            &[(16, -0x3_1234), (16, -0x4_1234), (16, -0x5_1234)]
        );
        assert_eq!(step.position, position);
        assert_eq!(step.status, GroundStepStatus::Blocked);
    }

    #[test]
    fn nonpositive_limits_still_query_initial_contact_and_apply_empty_semantics() {
        let position = GroundPosition::new(i32::MAX, i32::MIN);
        for limit in [0, -1, i32::MIN] {
            for initial in [false, true] {
                let (step, calls, count) = run_answers(position, 1, limit, &[initial]);
                assert_eq!(count, 1);
                assert_eq!(calls[0], (i32::MIN, i32::MIN));
                assert_eq!(
                    step,
                    if initial {
                        GroundStep {
                            position,
                            status: GroundStepStatus::Blocked,
                        }
                    } else {
                        GroundStep {
                            position: GroundPosition::new(i32::MIN, position.y),
                            status: GroundStepStatus::Unsupported,
                        }
                    }
                );
            }
        }
    }

    #[test]
    fn maximum_search_bounds_all_callbacks_and_excess_rejects_before_callbacks() {
        for initial in [false, true] {
            let position = GroundPosition { x: 0, y: 123 };
            let (step, calls, count) = run_answers(position, 0, MAX_SEARCH_LIMIT, &[initial; 65]);
            assert_eq!(count, 65);
            let last_y = if initial {
                123 - 64 * VERTICAL_STEP
            } else {
                123 + 64 * VERTICAL_STEP
            };
            assert_eq!(calls[64], (0, last_y));
            assert_eq!(step.position, position);
        }
        for requested in [65, i32::MAX] {
            assert_eq!(
                ground_step(GroundPosition { x: 1, y: 2 }, 3, requested, |_, _| panic!(
                    "must not query"
                )),
                Err(GroundStepError::SearchLimitExceeded {
                    requested,
                    maximum: MAX_SEARCH_LIMIT
                })
            );
        }
    }

    #[test]
    fn wraps_horizontal_and_vertical_words_without_changing_fractional_bits() {
        let position = GroundPosition::new(i32::MAX, 0x7fff_8000);
        let y1 = position.y.wrapping_add(VERTICAL_STEP);
        let y2 = y1.wrapping_add(VERTICAL_STEP);
        let (step, calls, count) = run_answers(position, 1, 2, &[false, false, true]);
        assert_eq!(
            &calls[..count],
            &[(i32::MIN, position.y), (i32::MIN, y1), (i32::MIN, y2)]
        );
        assert_eq!(step.position, GroundPosition { x: i32::MIN, y: y1 });
        assert!(y1 < 0);
        assert_eq!(step.position.y as u32 & 0xffff, 0x8000);

        let position = GroundPosition::new(i32::MIN, i32::MIN + 0x1234);
        let above = position.y.wrapping_sub(VERTICAL_STEP);
        let (step, calls, count) = run_answers(position, i32::MAX, 1, &[true, false]);
        assert_eq!(&calls[..count], &[(-1, position.y), (-1, above)]);
        assert_eq!(step.position, GroundPosition { x: -1, y: above });
        assert!(above > 0);
        assert_eq!(step.position.y as u32 & 0xffff, 0x1234);
    }
}
