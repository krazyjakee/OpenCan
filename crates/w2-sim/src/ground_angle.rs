//! Raw average ground slope from the original334-byte helper at0x414810.
//! Mask selection/restoration and geometry ownership remain caller services.

use crate::ground_step::{GroundPosition, GroundStep, GroundStepStatus};

const ONE: i32 = 0x10000;
const SIDE_SAMPLES: usize = 3;

/// Sample the original saved pose, without committing an authoritative position.
///
/// First ask below at wrappingY+65536. No contact returnsNone before any ground
/// trial. With contact, take at mostthree left trials and thenthree right trials,
/// resetting the second side to the saved pose. Every trial receives the exact
/// supplied search limit. Any full nonzero status succeeds: Unsupported(-1)
/// counts, while Blocked(0) ends only that side. Carry its returned position to
/// the next successful-side trial. Left adds previousY-returnedY, right adds
/// returnedY-previousY, with low32 wrapping arithmetic throughout.
///
/// ReturnSome(signedaccumulator/count) with truncation towardzero for any positive
/// count, including slopezero; otherwiseNone. With Y down, ground rising to the
/// right is negative: 41e12e multiplies by facing1a0 for the1a4 pose latch, so
/// a right-facing worm reads it as uphill (41c0c0 then draws row+1).
/// Errors stop immediately without later trials. Callback observations/effects
/// survive; caller storage is not mutated by this pure-output API. The original
/// temporarymask0x40000 and full prior-mask restoration are obligations of the
/// enclosing service profile, not an inferred terrain category or mask
/// substitution owned by this helper.
pub fn ground_angle<E>(
    position: GroundPosition,
    search_limit: i32,
    mut blocked_below: impl FnMut(GroundPosition) -> Result<bool, E>,
    mut ground: impl FnMut(GroundPosition, i32, i32) -> Result<GroundStep, E>,
) -> Result<Option<i32>, E> {
    if !blocked_below(GroundPosition::new(
        position.x,
        position.y.wrapping_add(ONE),
    ))? {
        return Ok(None);
    }
    let mut accumulator = 0_i32;
    let mut count = 0_i32;
    for delta in [-ONE, ONE] {
        let mut current = position;
        for _ in 0..SIDE_SAMPLES {
            let returned = ground(current, delta, search_limit)?;
            if returned.status == GroundStepStatus::Blocked {
                break;
            }
            let change = if delta < 0 {
                current.y.wrapping_sub(returned.position.y)
            } else {
                returned.position.y.wrapping_sub(current.y)
            };
            accumulator = accumulator.wrapping_add(change);
            count += 1;
            current = returned.position;
        }
    }
    Ok(if count == 0 {
        None
    } else {
        Some(accumulator / count)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::{Cell, RefCell};
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Query {
        Below(GroundPosition),
        Ground(GroundPosition, i32, i32),
    }
    fn step(x: i32, y: i32, status: GroundStepStatus) -> GroundStep {
        GroundStep {
            position: GroundPosition { x, y },
            status,
        }
    }
    fn run(
        position: GroundPosition,
        limit: i32,
        below: Result<bool, &'static str>,
        answers: &[Result<GroundStep, &'static str>],
    ) -> (Result<Option<i32>, &'static str>, [Option<Query>; 7], usize) {
        let observations = RefCell::new(([None; 7], 0_usize));
        let trial = Cell::new(0_usize);
        let record = |query| {
            let mut state = observations.borrow_mut();
            let index = state.1;
            state.0[index] = Some(query);
            state.1 += 1;
        };
        let result = ground_angle(
            position,
            limit,
            |position| {
                record(Query::Below(position));
                below
            },
            |position, delta, limit| {
                record(Query::Ground(position, delta, limit));
                let index = trial.get();
                trial.set(index + 1);
                *answers.get(index).expect("unexpected additional trial")
            },
        );
        let (calls, count) = observations.into_inner();
        (result, calls, count)
    }

    #[test]
    fn clear_below_or_first_error_stops_before_all_ground_trials_with_wrapping_y() {
        let position = GroundPosition::new(i32::MIN, i32::MAX);
        for (below, expected) in [(Ok(false), Ok(None)), (Err("below"), Err("below"))] {
            let (result, calls, count) = run(position, 65, below, &[]);
            assert_eq!(result, expected);
            assert_eq!(count, 1);
            assert_eq!(
                calls[0],
                Some(Query::Below(GroundPosition::new(
                    i32::MIN,
                    i32::MAX.wrapping_add(ONE)
                )))
            );
        }
    }

    #[test]
    fn unsupported_is_nonzero_success_and_blocked_stops_only_its_side() {
        let position = GroundPosition::new(10 * ONE, 2 * ONE);
        let answers = core::array::from_fn::<_, 6, _>(|index| {
            let x = if index < 3 {
                (9 - index as i32) * ONE
            } else {
                (11 + (index - 3) as i32) * ONE
            };
            Ok(step(x, position.y, GroundStepStatus::Unsupported))
        });
        let (result, calls, count) = run(position, 0, Ok(true), &answers);
        assert_eq!(result, Ok(Some(0)));
        assert_eq!(count, 7);
        assert_eq!(calls[1], Some(Query::Ground(position, -ONE, 0)));
        assert_eq!(
            calls[2],
            Some(Query::Ground(answers[0].unwrap().position, -ONE, 0))
        );
        assert_eq!(
            calls[3],
            Some(Query::Ground(answers[1].unwrap().position, -ONE, 0))
        );
        assert_eq!(calls[4], Some(Query::Ground(position, ONE, 0)));
        assert_eq!(
            calls[6],
            Some(Query::Ground(answers[4].unwrap().position, ONE, 0))
        );
        let answers = [Ok(step(i32::MIN, i32::MAX, GroundStepStatus::Blocked)); 2];
        let (result, calls, count) = run(position, -1, Ok(true), &answers);
        assert_eq!(result, Ok(None));
        assert_eq!(count, 3);
        assert_eq!(calls[1], Some(Query::Ground(position, -ONE, -1)));
        assert_eq!(calls[2], Some(Query::Ground(position, ONE, -1)));
    }

    #[test]
    fn asymmetric_fractional_samples_carry_positions_and_reset_right_to_saved_pose() {
        let position = GroundPosition::new(3 * ONE, 7 * ONE);
        let answers = [
            Ok(step(2 * ONE, 6 * ONE + 5, GroundStepStatus::Supported)),
            Ok(step(ONE, 6 * ONE + 2, GroundStepStatus::Unsupported)),
            Ok(step(-1, i32::MIN, GroundStepStatus::Blocked)),
            Ok(step(4 * ONE, 8 * ONE + 10, GroundStepStatus::Supported)),
            Ok(step(i32::MAX, i32::MAX, GroundStepStatus::Blocked)),
        ];
        let (result, calls, count) = run(position, -7, Ok(true), &answers);
        // ((65536-5)+3+(65536+10))/3 =43693, integer truncation.
        assert_eq!(result, Ok(Some(43693)));
        assert_eq!(count, 6);
        assert_eq!(calls[1], Some(Query::Ground(position, -ONE, -7)));
        assert_eq!(
            calls[2],
            Some(Query::Ground(answers[0].unwrap().position, -ONE, -7))
        );
        assert_eq!(
            calls[3],
            Some(Query::Ground(answers[1].unwrap().position, -ONE, -7))
        );
        assert_eq!(calls[4], Some(Query::Ground(position, ONE, -7)));
        assert_eq!(
            calls[5],
            Some(Query::Ground(answers[3].unwrap().position, ONE, -7))
        );
    }

    #[test]
    fn signed_division_and_both_difference_and_accumulator_wrap_are_raw_integer_operations() {
        let position = GroundPosition { x: 0, y: 0 };
        let answers = [
            Ok(step(-ONE, 5, GroundStepStatus::Supported)),
            Ok(step(-ONE, 5, GroundStepStatus::Blocked)),
            Ok(step(ONE, 2, GroundStepStatus::Unsupported)),
            Ok(step(ONE, 2, GroundStepStatus::Blocked)),
        ];
        assert_eq!(run(position, 8, Ok(true), &answers).0, Ok(Some(-1))); // -3/2 towardzero.
        for (old_y, new_y, expected) in [(i32::MIN, i32::MAX, 1), (i32::MAX, i32::MIN, -1)] {
            let position = GroundPosition { x: 0, y: old_y };
            let answers = [
                Ok(step(-ONE, new_y, GroundStepStatus::Supported)),
                Ok(step(-ONE, new_y, GroundStepStatus::Blocked)),
                Ok(step(ONE, old_y, GroundStepStatus::Blocked)),
            ];
            assert_eq!(run(position, 8, Ok(true), &answers).0, Ok(Some(expected)));
        }
        let answers = [
            Ok(step(-ONE, i32::MIN, GroundStepStatus::Supported)),
            Ok(step(-2 * ONE, 0, GroundStepStatus::Unsupported)),
            Ok(step(-2 * ONE, 0, GroundStepStatus::Blocked)),
            Ok(step(ONE, 0, GroundStepStatus::Blocked)),
        ];
        assert_eq!(run(position, 8, Ok(true), &answers).0, Ok(Some(0)));
    }

    #[test]
    fn ground_rising_to_the_right_is_negative_and_falling_is_positive() {
        let position = GroundPosition::new(10 * ONE, 10 * ONE);
        for (rise, expected) in [(ONE, -ONE), (-ONE, ONE), (ONE / 2, -ONE / 2)] {
            //Left trials step down by `rise`, right trials step up by it.
            let answers: [_; 6] = core::array::from_fn(|index| {
                let steps = (index % 3 + 1) as i32;
                let (dx, dy) = if index < 3 {
                    (-steps * ONE, steps * rise)
                } else {
                    (steps * ONE, -steps * rise)
                };
                Ok(step(
                    position.x + dx,
                    position.y + dy,
                    GroundStepStatus::Supported,
                ))
            });
            assert_eq!(run(position, 8, Ok(true), &answers).0, Ok(Some(expected)));
        }
    }

    #[test]
    fn first_left_later_left_and_right_errors_stop_without_speculative_later_queries() {
        let position = GroundPosition::new(0x12345, -0x56789);
        for failure in [0, 1, 3, 5] {
            let mut answers = [Ok(step(0, position.y, GroundStepStatus::Supported)); 6];
            answers[failure] = Err("ground");
            let (result, _, count) = run(position, 64, Ok(true), &answers);
            assert_eq!(result, Err("ground"));
            assert_eq!(count, failure + 2);
            assert_eq!(position, GroundPosition::new(0x12345, -0x56789));
        }
    }
}
