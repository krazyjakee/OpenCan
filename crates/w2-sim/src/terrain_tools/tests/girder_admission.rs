use super::*;
use crate::test_support::Trace;

struct Admission {
    position: Option<[i32; 2]>,
    blocked: bool,
    fail: bool,
    calls: Trace<u8, 2>,
}
impl GirderAdmissionWorld for Admission {
    type Error = u8;
    fn actor_position(&mut self) -> Result<Option<[i32; 2]>, u8> {
        self.calls.push(1);
        Ok(self.position)
    }
    fn overlaps(&mut self, _: GirderPlacement) -> Result<bool, u8> {
        self.calls.push(2);
        if self.fail { Err(17) } else { Ok(self.blocked) }
    }
}
fn world(position: Option<[i32; 2]>) -> Admission {
    Admission {
        position,
        blocked: false,
        fail: false,
        calls: Trace::new(),
    }
}
fn placement(pixel: [i32; 2], size: [i32; 2]) -> GirderPlacement {
    GirderPlacement {
        variant: GirderVariant::checked(0, 18).unwrap(),
        pixel,
        size,
    }
}

#[test]
fn full_girder_bounds_reject_before_actor_lookup_and_include_exact_right_bottom_edges() {
    for (pixel, size, accepted) in [
        ([0, 0], [7, 3], true),
        ([1913, 693], [7, 3], true),
        ([-1, 0], [7, 3], false),
        ([0, -1], [7, 3], false),
        ([1914, 693], [7, 3], false),
        ([1913, 694], [7, 3], false),
    ] {
        let mut w = world(Some([pixel[0] << 16, pixel[1] << 16]));
        assert_eq!(
            admit_girder(&mut w, placement(pixel, size), 400),
            Ok(accepted)
        );
        assert_eq!(w.calls.len(), if accepted { 2 } else { 0 });
        if accepted {
            assert_eq!(w.calls, [1, 2]);
        }
    }
}

#[test]
fn girder_reach_is_inclusive_top_left_manhattan_with_signed_fixed_pixel_conversion() {
    let p = placement([100, 100], [17, 9]);
    for (position, limit, accepted) in [
        ([300 << 16, 300 << 16], 400, true),
        ([301 << 16, 300 << 16], 400, false),
        ([300 << 16, 300 << 16], 399, false),
        ([300 << 16, 300 << 16], 4000, true),
        ([-1, 100 << 16], 100, false),
        ([-1, 100 << 16], 101, true),
        ([(300 << 16) + 65535, 300 << 16], 400, true),
    ] {
        let mut w = world(Some(position));
        assert_eq!(admit_girder(&mut w, p, limit), Ok(accepted));
        assert_eq!(w.calls.len(), if accepted { 2 } else { 1 });
    }
    assert_eq!(p.reach_distance([300 << 16, 300 << 16]), 400);
    //A center-based test would measure388 for this odd-size source.
    assert_eq!(p.pixel, [100, 100]);
}

#[test]
fn absent_lookup_and_reach_failure_do_not_query_scratch_and_overlap_has_no_cavern_flag_alias() {
    let p = placement([100, 100], [7, 3]);
    let mut missing = world(None);
    assert_eq!(admit_girder(&mut missing, p, 4000), Ok(false));
    assert_eq!(missing.calls.len(), 1);
    let mut far = world(Some([800 << 16, 600 << 16]));
    far.fail = true;
    assert_eq!(admit_girder(&mut far, p, 400), Ok(false));
    assert_eq!(far.calls.len(), 1);
    for blocked in [false, true] {
        let mut w = world(Some([100 << 16, 100 << 16]));
        w.blocked = blocked;
        assert_eq!(admit_girder(&mut w, p, 400), Ok(!blocked));
        assert_eq!(w.calls, [1, 2]);
    }
    let mut failed = world(Some([100 << 16, 100 << 16]));
    failed.fail = true;
    assert_eq!(admit_girder(&mut failed, p, 400), Err(17));
    assert_eq!(failed.calls, [1, 2]);
}

#[test]
fn accepted_girder_command_is_exhaustively_projected_and_retained_through_original_before_and_retirement()
 {
    let p = placement([100, 101], [17, 9]);
    let mut action = TerrainToolAction::default();
    assert!(action.begin(1));
    action.girder = Some(p);
    let words = action.canonical_words();
    assert_eq!(&words[7..], &[1, 0, 100, 101, 17, 9]);
    assert_eq!(action.control(true, 1), TerrainToolControl::None);
    assert_eq!(action.control(true, 1), TerrainToolControl::Fire);
    assert_eq!(action.girder, Some(p));
    action.dispatched(TerrainToolId::Girder, 0x69);
    assert_eq!(action.control(true, 1), TerrainToolControl::Finishing);
    assert_eq!(action.control(true, 1), TerrainToolControl::Retired);
    assert_eq!(action.girder, Some(p));
    assert_eq!(&action.canonical_words()[7..], &words[7..]);
    assert!(!action.can_change_weapon());
}

#[test]
fn team_cursor_clamp_moves_whole_pixels_and_reuses_the_original_edge() {
    const ONE: i32 = 0x1_0000;
    //Inside: unchanged, including the fraction.
    assert_eq!(
        clamp_girder_cursor([500 * ONE + 0x1234, 300 * ONE], [20, 11]),
        [500 * ONE + 0x1234, 300 * ONE]
    );
    //Left/top: left = 2 - 10 = -8 and top = 1 - 5 = -4 shift by +8/+4.
    assert_eq!(
        clamp_girder_cursor([2 * ONE + 7, ONE], [20, 11]),
        [10 * ONE + 7, 5 * ONE]
    );
    //Right/bottom: 1915-10 = 1905 overruns by 5; 694-5 = 689 by 4.
    assert_eq!(
        clamp_girder_cursor([1915 * ONE, 694 * ONE], [20, 11]),
        [1910 * ONE, 690 * ONE]
    );
    //Equality with the literal world edge is retained.
    assert_eq!(
        clamp_girder_cursor([1910 * ONE, 690 * ONE + 3], [20, 11]),
        [1910 * ONE, 690 * ONE + 3]
    );
    //A wider-than-world image: the right test still uses the original left
    //edge 955, so the cursor moves by 1920-1930-955 and ends at 955.
    assert_eq!(
        clamp_girder_cursor([1920 * ONE, 0], [1930, 2])[0],
        955 * ONE
    );
    //Negative coordinates shift arithmetically; odd sizes truncate.
    assert_eq!(
        clamp_girder_cursor([-3 * ONE, 10 * ONE], [21, 3])[0],
        10 * ONE
    );
}
