use super::*;

#[test]
fn ordinary_position_ascends_from_original_y_while_forced_uses_ground_and_terminal_queries_repeat()
{
    for forced in [false, true] {
        let mut calls: Log<_> = Log::new();
        let requested = GroundPosition::new(100 << 16, 10 << 16);
        let result = position_crate(requested, 696, forced, |point, mask| {
            calls.push((point.y >> 16, mask));
            Ok::<_, ()>(point.y >= 40 * 65536 || point.y <= -10 * 65536)
        })
        .unwrap()
        .unwrap();
        assert_eq!(result.ground, GroundPosition::new(100 << 16, 34 << 16));
        assert_eq!(
            result.start,
            GroundPosition {
                x: 100 << 16,
                y: if forced { 34 << 16 } else { -6 * 65536 }
            }
        );
        if forced {
            assert_eq!(
                calls,
                [
                    (10, 0x44200),
                    (18, 0x44200),
                    (26, 0x44200),
                    (34, 0x44200),
                    (42, 0x44200),
                    (42, 0x44200)
                ]
            );
        } else {
            assert_eq!(
                calls,
                [
                    (10, 0x44200),
                    (18, 0x44200),
                    (26, 0x44200),
                    (34, 0x44200),
                    (42, 0x44200),
                    (42, 0x44200),
                    (2, 0x44200),
                    (-6, 0x44200),
                    (-14, 0x44200)
                ]
            );
        }
    }
}

#[test]
fn blocked_initial_or_missing_support_rejects_without_ascending_and_errors_stop_at_exact_probe() {
    let position = GroundPosition::new(100 << 16, 10 << 16);
    let mut calls: Log<_> = Log::new();
    assert_eq!(
        position_crate(position, 696, false, |point, mask| {
            calls.push((point, mask));
            Ok::<_, ()>(true)
        })
        .unwrap(),
        None
    );
    assert_eq!(calls, [(position, 0x44200)]);
    calls.clear();
    assert_eq!(
        position_crate(position, 64, false, |point, mask| {
            calls.push((point, mask));
            Ok::<_, ()>(false)
        })
        .unwrap(),
        None
    );
    assert_eq!(
        calls,
        [
            (position, 0x44200),
            (GroundPosition::new(100 << 16, 18 << 16), 0x44200),
            (GroundPosition::new(100 << 16, 18 << 16), 0x44200)
        ]
    );
    calls.clear();
    let error = position_crate(position, 696, false, |point, mask| {
        calls.push((point, mask));
        if point.y == 26 << 16 {
            Err("query")
        } else {
            Ok(false)
        }
    });
    assert_eq!(error, Err(WorldBodyError::Query("query")));
    assert_eq!(
        calls,
        [
            (position, 0x44200),
            (GroundPosition::new(100 << 16, 18 << 16), 0x44200),
            (GroundPosition::new(100 << 16, 26 << 16), 0x44200)
        ]
    );
}

#[test]
fn random_position_preserves_two_draws_per_attempt_and_checks_ground_distance_after_placement() {
    use core::cell::Cell;
    let draws = Cell::new(0usize);
    let attempts = Cell::new(0usize);
    let mut calls: Log<_> = Log::new();
    let result = random_crate_position(
        false,
        false,
        || {
            let n = draws.get();
            draws.set(n + 1);
            if n.is_multiple_of(2) {
                0xffff0010
            } else {
                0xabcd000a
            }
        },
        |requested, forced| {
            assert!(!forced);
            assert_eq!(requested, GroundPosition::new(48 << 16, 10 << 16));
            let n = attempts.get();
            attempts.set(n + 1);
            Ok::<_, ()>(Some(CratePosition {
                start: GroundPosition::new(requested.x, -256 * 65536),
                ground: requested,
            }))
        },
        |position, mask| {
            calls.push((position, mask));
            Ok(if calls.len() == 1 {
                Some(0x3fffff)
            } else {
                Some(0x400000)
            })
        },
    )
    .unwrap();
    assert_eq!(result, Some(GroundPosition::new(48 << 16, -256 * 65536)));
    assert_eq!(draws.get(), 4);
    assert_eq!(attempts.get(), 2);
    assert_eq!(
        calls,
        [
            (GroundPosition::new(48 << 16, 10 << 16), 0x806200),
            (GroundPosition::new(48 << 16, 10 << 16), 0x806200)
        ],
        "43bec8 receives43ba00 ground outputs, never the falling start at-256"
    );
}
#[test]
fn failed_random_placement_consumes_exact150_draws_and_a_query_error_stops_before_next_draw() {
    use core::cell::Cell;
    let draws = Cell::new(0u32);
    assert_eq!(
        random_crate_position(
            true,
            false,
            || {
                draws.set(draws.get() + 1);
                u32::MAX
            },
            |requested, _| {
                assert_eq!(requested.x, 607 << 16);
                assert_eq!(requested.y, 255 << 16);
                Ok::<_, ()>(None)
            },
            |_, _| panic!("no placement means no nearest query")
        ),
        Ok(None)
    );
    assert_eq!(draws.get(), 150);
    draws.set(0);
    assert_eq!(
        random_crate_position(
            false,
            true,
            || {
                draws.set(draws.get() + 1);
                0
            },
            |_, _| Err::<Option<CratePosition>, _>("position"),
            |_, _| panic!("position failed")
        ),
        Err("position")
    );
    assert_eq!(draws.get(), 2);
}
