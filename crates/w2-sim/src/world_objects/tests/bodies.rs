use super::super::*;
use super::Log;
use crate::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Query(GroundPosition, u32),
    Phase(GroundPosition, i32),
}
struct Geometry {
    calls: Log<Call>,
    blocked_at: Option<i32>,
    origin_blocked: bool,
    slope: Option<i32>,
}
impl WorldConstructionGeometry for Geometry {
    type Error = &'static str;
    fn blocked(&mut self, p: GroundPosition, mask: u32) -> Result<bool, Self::Error> {
        self.calls.push(Call::Query(p, mask));
        Ok(if mask == 0x40000 {
            self.origin_blocked
        } else {
            self.blocked_at == Some(p.y)
        })
    }
    fn ground_slope(&mut self, p: GroundPosition, limit: i32) -> Result<Option<i32>, Self::Error> {
        self.calls.push(Call::Phase(p, limit));
        Ok(self.slope)
    }
}
fn position(y: i32) -> GroundPosition {
    GroundPosition::new(123 << 16, y << 16)
}
fn geometry() -> Geometry {
    Geometry {
        calls: Log::default(),
        blocked_at: Some(5 << 16),
        origin_blocked: false,
        slope: Some(65536),
    }
}

#[test]
fn crate_has_actual_category14_and_selector4_without_a_projectile_contact_or_fuse() {
    for clear in [false, true] {
        let mut calls: Log<_> = Log::new();
        let init = crate_body(position(2), 96, |p, m| {
            calls.push((p, m));
            Ok::<_, ()>(!clear)
        })
        .unwrap();
        assert_eq!(calls, [(position(2), 0x40000)]);
        assert_eq!((init.category, init.footprint_selector), (14, 4));
        assert_eq!(
            init.body.position,
            if clear {
                position(2)
            } else {
                GroundPosition::new(0, -0x4000000)
            }
        );
        assert_eq!(init.body.collision_mask, 0x444600);
        assert_eq!(
            (
                init.body.motion.contact_b4,
                init.body.motion.contact_b8,
                init.body.motion.contact_bc
            ),
            (0, 0x8000, (96 << 16) / 100)
        );
        assert_eq!(
            (
                init.body.motion.force_a0,
                init.body.motion.force_a4,
                init.body.motion.force_a8
            ),
            (65536, 0, 65536)
        );
        assert!(init.body.enabled);
        assert!(init.body.contact.is_none());
        assert_eq!(
            (init.body.primary_fuse_ms, init.body.secondary_fuse_ms),
            (0, 0)
        );
    }
}

#[test]
fn oil_and_mine_distinct_ground_searches_use_final_probe_and_same_body() {
    let mut oil = geometry();
    let init = oil_drum_body(position(2), 96, 10, &mut oil).unwrap();
    assert_eq!((init.category, init.footprint_selector), (23, 6));
    assert_eq!(init.body.position, position(4));
    assert_eq!(
        oil.calls,
        [
            Call::Query(position(2), 0x40000),
            Call::Query(position(2), 0x444600),
            Call::Query(position(3), 0x444600),
            Call::Query(position(4), 0x444600),
            Call::Query(position(5), 0x444600)
        ]
    );
    let mut mine = geometry();
    let hazard = InitialHazard {
        kind: InitialHazardKind::Mine,
        position: position(2),
        fuse_ms: 2999,
    };
    let init = initial_mine_body(hazard, 96, 10, &mut mine).unwrap();
    assert_eq!(init.body.position, position(4));
    assert_eq!(init.body.angular_phase, 8192);
    assert_eq!(init.category_78, 13);
    assert_eq!(init.body.collision_mask, 0xe44200);
    assert_eq!(
        mine.calls,
        [
            Call::Query(position(2), 0x40000),
            Call::Query(position(3), 0xe44200),
            Call::Query(position(4), 0xe44200),
            Call::Query(position(5), 0xe44200),
            Call::Phase(position(5), 4)
        ]
    );
}

#[test]
fn waterline_stops_before_collision_but_mine_still_samples_exact_next_probe() {
    let mut host = geometry();
    host.blocked_at = None;
    host.slope = None;
    let hazard = InitialHazard {
        kind: InitialHazardKind::Mine,
        position: position(2),
        fuse_ms: 0,
    };
    let init = initial_mine_body(hazard, 0, 4, &mut host).unwrap();
    assert_eq!(init.body.position, position(3));
    assert_eq!(init.body.angular_phase, 0);
    assert_eq!(
        host.calls,
        [
            Call::Query(position(2), 0x40000),
            Call::Query(position(3), 0xe44200),
            Call::Phase(position(4), 4)
        ]
    );
    host.calls.clear();
    let init = oil_drum_body(position(4), 0, 4, &mut host).unwrap();
    assert_eq!(init.body.position, position(4));
    assert_eq!(host.calls, [Call::Query(position(4), 0x40000)]);
}

#[test]
fn blocked_ground_retains_base_position_and_errors_leave_no_completed_constructor() {
    let mut host = geometry();
    host.origin_blocked = true;
    host.blocked_at = Some(3 << 16);
    let hazard = InitialHazard {
        kind: InitialHazardKind::Mine,
        position: position(2),
        fuse_ms: 0,
    };
    let init = initial_mine_body(hazard, 96, 10, &mut host).unwrap();
    assert_eq!(init.body.position, GroundPosition::new(0, -0x4000000));
    assert_eq!(init.body.angular_phase, 8192);
    assert!(matches!(
        crate_body(position(2), 0, |_, _| Err::<bool, _>("query")),
        Err("query")
    ));
    let hazard = InitialHazard {
        position: GroundPosition { x: 0, y: i32::MAX },
        ..hazard
    };
    assert!(matches!(
        initial_mine_body(hazard, 96, 10, &mut host),
        Err(WorldBodyError::PositionOverflow)
    ));
}

#[test]
fn world_slope_conversion_reuses_signed_phase_axes_diagonals_and_wrap() {
    for (slope, phase) in [(0, 0), (65536, 8192), (-65536, 57344)] {
        assert_eq!(slope_phase(slope), phase);
    }
}

#[test]
fn parachute_release_drops_only_opening_or_descending_crates_at_full_force() {
    let original = crate_body(position(2), 96, |_, _| Ok::<_, ()>(false))
        .unwrap()
        .body;
    for mode in [0x64, 0x65, 0x66, 0x67, 0x68] {
        let mut body = original;
        let mut state = CrateState::initialized(
            position(2),
            CrateContents {
                selector: 19,
                quantity: 5,
            },
            false,
        );
        let _ = state.enter_mode(&mut body, mode);
        state.animation_phase = 456;
        let before = (state, body);
        let released = state.release_parachute(&mut body);
        assert_eq!(released, matches!(mode, 0x64 | 0x65));
        if released {
            assert_eq!((state.mode, state.animation_phase), (0x68, 0));
            assert_eq!(body.motion.force_a0, 65536);
            assert_eq!(body.motion.contact_b8, 0x3333);
        } else {
            assert_eq!((state, body), before);
        }
    }
}

#[test]
fn actual_crate_mode_entry_sets_only_raw_a0_and_mode_specific_animation_words() {
    let original = crate_body(position(2), 96, |_, _| Ok::<_, ()>(false))
        .unwrap()
        .body;
    for mode in [0, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, u32::MAX] {
        let mut body = original;
        let mut state = CrateState::initialized(
            position(2),
            CrateContents {
                selector: 19,
                quantity: 5,
            },
            false,
        );
        state.opening = 123;
        state.animation_phase = 456;
        state.water_phase = 789;
        let cue = state.enter_mode(&mut body, mode);
        let mut expected = original;
        expected.motion.force_a0 = match mode {
            0x64 => 0,
            0x65 => 0xe8f5,
            _ => 65536,
        };
        assert_eq!(body, expected);
        assert_eq!(state.mode, mode);
        assert_eq!(state.water_phase, 789);
        assert_eq!(state.opening, if mode == 0x64 { 0 } else { 123 });
        assert_eq!(
            state.animation_phase,
            if (0x65..=0x68).contains(&mode) {
                0
            } else {
                456
            }
        );
        assert_eq!(
            cue,
            if mode == 0x64 {
                Some([0x23, 2, 65536, 65536, 0])
            } else {
                None
            }
        );
    }
}
