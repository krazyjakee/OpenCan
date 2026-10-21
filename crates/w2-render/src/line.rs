//! Original image line and span rasterisation recovered from `worms2.exe`.
//!
//! Image vtable `0x46b030` slot 7 (`0x440160`) draws the outlined two-pixel
//! line that the world queue's tag-7 polylines (rope and attached constraint)
//! reach through graphics slot 23 (`0x40d710`). It clips the 16.16 segment
//! with `0x43f7a0`, draws the eight-pixel outline ring per step with
//! `0x43fec0` (x-major) or `0x440010` (y-major), then the 2x2 core with
//! `0x43fce0` or `0x43fdd0`. Slots 9/10 (`0x43ed90`/`0x43ee40`) draw clipped
//! half-open horizontal and vertical spans. Every plotted pixel passes the
//! half-open clip test of set-pixel `0x402f70` before reaching the caller.
//!
//! Arithmetic matches the original helpers: `0x4023fc` multiplies two words
//! and keeps bits 16..47, `0x40240d` divides a word shifted left by 16. The
//! original divisions fault on a zero divisor or an overflowing quotient;
//! here that geometry rejects the segment instead. Clip edges are limited to
//! the signed sixteen-bit range so their 16.16 forms cannot wrap.

/// Largest accepted clip width or height in pixels (import policy).
pub const MAX_RASTER_AXIS: i32 = 16_384;

/// Signed half-open pixel clip, the image's left/top/right/bottom words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RasterClip {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl RasterClip {
    /// Rejects inverted, oversized or out-of-range clips.
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Option<Self> {
        let in_range = |edge: i32| (-0x8000..=0x7fff).contains(&edge);
        let valid = [left, top, right, bottom].into_iter().all(in_range)
            && right >= left
            && bottom >= top
            && right - left <= MAX_RASTER_AXIS
            && bottom - top <= MAX_RASTER_AXIS;
        valid.then_some(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    pub const fn left(self) -> i32 {
        self.left
    }

    pub const fn top(self) -> i32 {
        self.top
    }

    pub const fn right(self) -> i32 {
        self.right
    }

    pub const fn bottom(self) -> i32 {
        self.bottom
    }

    /// The set-pixel `0x402f70` test.
    pub const fn contains(self, x: i32, y: i32) -> bool {
        self.left <= x && x < self.right && self.top <= y && y < self.bottom
    }
}

/// A segment between two 16.16 fixed points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedSegment {
    pub start: [i32; 2],
    pub end: [i32; 2],
}

/// Which of the two `0x440160` colours a plotted pixel takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinePart {
    /// Eight-pixel ring around each step, drawn first (`0x440160` argument 6).
    Outline,
    /// 2x2 core drawn over the whole ring afterwards (`0x440160` argument 5).
    Core,
}

fn fixed_mul(left: i32, right: i32) -> i32 {
    ((i64::from(left) * i64::from(right)) >> 16) as i32
}

fn fixed_div(numerator: i32, divisor: i32) -> Option<i32> {
    if divisor == 0 {
        return None;
    }
    i32::try_from((i64::from(numerator) << 16) / i64::from(divisor)).ok()
}

fn pixel_center(word: i32) -> i32 {
    (word & !0xffff).wrapping_add(0x8000)
}

/// `0x43f7a0`: outcode rejection, then X clipping of each end, a second
/// rejection on Y, Y clipping of each end and a final X rejection. The right
/// and bottom tests are strict, so an end may land exactly on those edges;
/// set-pixel clipping removes such pixels later.
pub fn clip_segment(clip: RasterClip, segment: FixedSegment) -> Option<FixedSegment> {
    let left = clip.left << 16;
    let top = clip.top << 16;
    let right = clip.right << 16;
    let bottom = clip.bottom << 16;
    let [mut x1, mut y1] = segment.start;
    let [mut x2, mut y2] = segment.end;
    let outcode = |x: i32, y: i32| {
        u8::from(x < left)
            | u8::from(right < x) << 1
            | u8::from(y < top) << 2
            | u8::from(bottom < y) << 3
    };
    if outcode(x1, y1) & outcode(x2, y2) != 0 {
        return None;
    }
    let toward = |from: i32, to: i32, edge: i32, along_from: i32, along_to: i32| {
        let ratio = fixed_div(edge.wrapping_sub(from), to.wrapping_sub(from))?;
        Some(along_from.wrapping_add(fixed_mul(along_to.wrapping_sub(along_from), ratio)))
    };
    if x1 < left {
        y1 = toward(x1, x2, left, y1, y2)?;
        x1 = left;
    } else if right < x1 {
        y1 = toward(x1, x2, right, y1, y2)?;
        x1 = right;
    }
    if x2 < left {
        y2 = toward(x2, x1, left, y2, y1)?;
        x2 = left;
    } else if right < x2 {
        y2 = toward(x2, x1, right, y2, y1)?;
        x2 = right;
    }
    if (y1 < top && y2 < top) || (bottom < y1 && bottom < y2) {
        return None;
    }
    if y1 < top {
        x1 = toward(y1, y2, top, x1, x2)?;
        y1 = top;
    } else if bottom < y1 {
        x1 = toward(y1, y2, bottom, x1, x2)?;
        y1 = bottom;
    }
    if y2 < top {
        x2 = toward(y2, y1, top, x2, x1)?;
        y2 = top;
    } else if bottom < y2 {
        x2 = toward(y2, y1, bottom, x2, x1)?;
        y2 = bottom;
    }
    if (x1 < left && x2 < left) || (right < x1 && right < x2) {
        return None;
    }
    Some(FixedSegment {
        start: [x1, y1],
        end: [x2, y2],
    })
}

const CORE: [[i32; 2]; 4] = [[0, 0], [1, 0], [0, 1], [1, 1]];
const OUTLINE: [[i32; 2]; 8] = [
    [0, -1],
    [1, -1],
    [-1, 0],
    [2, 0],
    [-1, 1],
    [2, 1],
    [0, 2],
    [1, 2],
];

/// One stepping pass of `0x43fce0`/`0x43fdd0` (core) or `0x43fec0`/`0x440010`
/// (outline). `major` selects the stepped axis: 0 for x, 1 for y.
fn step_pass(
    clip: RasterClip,
    segment: FixedSegment,
    major: usize,
    pattern: &[[i32; 2]],
    part: LinePart,
    plot: &mut impl FnMut(i32, i32, LinePart),
) {
    let minor = 1 - major;
    let [mut start, mut end] = [segment.start, segment.end];
    // The outline routines re-sort their own ends; the core routines rely on
    // their caller's order.
    if part == LinePart::Outline && end[major] < start[major] {
        core::mem::swap(&mut start, &mut end);
    }
    let first = pixel_center(start[major]);
    let last = pixel_center(end[major]);
    if first == last {
        return;
    }
    let Some(slope) = fixed_div(
        end[minor].wrapping_sub(start[minor]),
        end[major].wrapping_sub(start[major]),
    ) else {
        return;
    };
    // A reversed core pass would loop through the whole word range in the
    // original; the sorted caller never supplies one.
    let count = last.wrapping_sub(first) >> 16;
    let mut along = start[minor].wrapping_add(fixed_mul(slope, first.wrapping_sub(start[major])));
    let mut step = first >> 16;
    for _ in 0..count.max(0) {
        let mut base = [0; 2];
        base[major] = step;
        base[minor] = along >> 16;
        // Both axes use the same absolute x/y offsets from the stepped pixel.
        for offset in pattern {
            let x = base[0].wrapping_add(offset[0]);
            let y = base[1].wrapping_add(offset[1]);
            if clip.contains(x, y) {
                plot(x, y, part);
            }
        }
        along = along.wrapping_add(slope);
        step = step.wrapping_add(1);
    }
}

/// `0x440160`: choose the major axis by absolute delta (x when `dx >= dy`),
/// order the ends along it, clip, then draw the outline ring for the whole
/// segment before its core. Returns false when the segment is rejected.
pub fn outlined_line(
    clip: RasterClip,
    segment: FixedSegment,
    mut plot: impl FnMut(i32, i32, LinePart),
) -> bool {
    let dx = segment.end[0].wrapping_sub(segment.start[0]).wrapping_abs();
    let dy = segment.end[1].wrapping_sub(segment.start[1]).wrapping_abs();
    let major = usize::from(dx < dy);
    let ordered = if segment.end[major] < segment.start[major] {
        FixedSegment {
            start: segment.end,
            end: segment.start,
        }
    } else {
        segment
    };
    let Some(clipped) = clip_segment(clip, ordered) else {
        return false;
    };
    step_pass(clip, clipped, major, &OUTLINE, LinePart::Outline, &mut plot);
    step_pass(clip, clipped, major, &CORE, LinePart::Core, &mut plot);
    true
}

/// `0x43ed90`: plot `[left,right)` on row `y` after clipping. Returns false
/// without plotting for an empty, off-row or disjoint span.
pub fn horizontal_span(
    clip: RasterClip,
    left: i32,
    right: i32,
    y: i32,
    plot: impl FnMut(i32, i32),
) -> bool {
    span(clip, [left, right], y, 0, plot)
}

/// `0x43ee40`: plot `[top,bottom)` in column `x` after clipping.
pub fn vertical_span(
    clip: RasterClip,
    x: i32,
    top: i32,
    bottom: i32,
    plot: impl FnMut(i32, i32),
) -> bool {
    span(clip, [top, bottom], x, 1, plot)
}

fn span(
    clip: RasterClip,
    [mut from, mut to]: [i32; 2],
    fixed: i32,
    axis: usize,
    mut plot: impl FnMut(i32, i32),
) -> bool {
    let (low, high, fixed_low, fixed_high) = if axis == 0 {
        (clip.left, clip.right, clip.top, clip.bottom)
    } else {
        (clip.top, clip.bottom, clip.left, clip.right)
    };
    if to <= from || fixed < fixed_low || fixed_high <= fixed || high <= from || to <= low {
        return false;
    }
    from = from.max(low);
    to = to.min(high);
    for along in from..to {
        let point = if axis == 0 {
            [along, fixed]
        } else {
            [fixed, along]
        };
        // The span already lies inside the clip, so set-pixel accepts it.
        plot(point[0], point[1]);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    extern crate std;
    use std::vec::Vec;

    const ONE: i32 = 0x1_0000;

    fn clip() -> RasterClip {
        RasterClip::new(0, 0, 32, 24).unwrap()
    }

    fn fixed(x: i32, y: i32) -> [i32; 2] {
        [x * ONE, y * ONE]
    }

    fn segment(start: [i32; 2], end: [i32; 2]) -> FixedSegment {
        FixedSegment { start, end }
    }

    fn collect(clip: RasterClip, line: FixedSegment) -> (bool, Vec<(i32, i32, LinePart)>) {
        let mut pixels = Vec::new();
        let drawn = outlined_line(clip, line, |x, y, part| pixels.push((x, y, part)));
        (drawn, pixels)
    }

    #[test]
    fn horizontal_line_draws_whole_ring_then_core_and_omits_the_final_column() {
        let (drawn, pixels) = collect(clip(), segment(fixed(4, 10), fixed(7, 10)));
        assert!(drawn);
        // Columns 4..7 exclusive: three steps of eight ring then four core.
        assert_eq!(pixels.len(), 3 * 8 + 3 * 4);
        assert!(
            pixels[..24]
                .iter()
                .all(|pixel| pixel.2 == LinePart::Outline)
        );
        assert!(pixels[24..].iter().all(|pixel| pixel.2 == LinePart::Core));
        assert_eq!(
            &pixels[..8],
            &[
                (4, 9, LinePart::Outline),
                (5, 9, LinePart::Outline),
                (3, 10, LinePart::Outline),
                (6, 10, LinePart::Outline),
                (3, 11, LinePart::Outline),
                (6, 11, LinePart::Outline),
                (4, 12, LinePart::Outline),
                (5, 12, LinePart::Outline),
            ]
        );
        assert_eq!(
            &pixels[24..28],
            &[
                (4, 10, LinePart::Core),
                (5, 10, LinePart::Core),
                (4, 11, LinePart::Core),
                (5, 11, LinePart::Core),
            ]
        );
        // The last step is column 6: its 2x2 core reaches column 7 and its
        // ring column 8, and nothing steps from column 7.
        let max_x = |part| {
            pixels
                .iter()
                .filter(|pixel| pixel.2 == part)
                .map(|pixel| pixel.0)
                .max()
        };
        assert_eq!(max_x(LinePart::Core), Some(7));
        assert_eq!(max_x(LinePart::Outline), Some(8));
    }

    #[test]
    fn reversed_and_steep_segments_order_ends_on_their_major_axis() {
        let (_, forward) = collect(clip(), segment(fixed(4, 2), fixed(6, 9)));
        let (_, reverse) = collect(clip(), segment(fixed(6, 9), fixed(4, 2)));
        assert_eq!(forward, reverse);
        // Y-major: seven rows from the row-2 centre; the truncated 2/7 slope
        // leaves row 5 at x = 4.99997.
        let cores: Vec<_> = forward
            .iter()
            .filter(|pixel| pixel.2 == LinePart::Core)
            .step_by(4)
            .map(|pixel| (pixel.0, pixel.1))
            .collect();
        assert_eq!(
            cores,
            [(4, 2), (4, 3), (4, 4), (4, 5), (5, 6), (5, 7), (5, 8)]
        );
    }

    #[test]
    fn diagonal_tie_steps_along_x_with_unit_slope() {
        let (_, pixels) = collect(clip(), segment(fixed(2, 2), fixed(5, 5)));
        let cores: Vec<_> = pixels
            .iter()
            .filter(|pixel| pixel.2 == LinePart::Core)
            .step_by(4)
            .map(|pixel| (pixel.0, pixel.1))
            .collect();
        assert_eq!(cores, [(2, 2), (3, 3), (4, 4)]);
    }

    #[test]
    fn fractional_ends_sample_from_the_first_pixel_centre() {
        let start = [2 * ONE + 0xc000, 3 * ONE + 0x4000];
        let end = [6 * ONE + 0x2000, 5 * ONE + 0xc000];
        let (_, pixels) = collect(clip(), segment(start, end));
        let cores: Vec<_> = pixels
            .iter()
            .filter(|pixel| pixel.2 == LinePart::Core)
            .step_by(4)
            .map(|pixel| (pixel.0, pixel.1))
            .collect();
        // slope = 0x28000/0x36000; columns 2..6 from x=2.5.
        let slope = fixed_div(end[1] - start[1], end[0] - start[0]).unwrap();
        let mut y = start[1] + fixed_mul(slope, (2 * ONE + 0x8000) - start[0]);
        let mut expected = Vec::new();
        for x in 2..6 {
            expected.push((x, y >> 16));
            y += slope;
        }
        assert_eq!(cores, expected);
    }

    #[test]
    fn clipping_moves_ends_to_edges_and_setpixel_removes_edge_pixels() {
        let clip = RasterClip::new(0, 0, 10, 10).unwrap();
        let clipped = clip_segment(clip, segment(fixed(-5, 2), fixed(15, 2))).unwrap();
        assert_eq!(clipped, segment(fixed(0, 2), fixed(10, 2)));
        let (_, pixels) = collect(clip, segment(fixed(-5, 2), fixed(15, 2)));
        assert!(pixels.iter().all(|&(x, y, _)| clip.contains(x, y)));
        assert!(
            pixels
                .iter()
                .any(|&(x, _, part)| x == 9 && part == LinePart::Outline)
        );
        // Column 9's core is the last step's left pixel; its right pixel is off-clip.
        assert!(
            pixels
                .iter()
                .any(|&(x, _, part)| x == 9 && part == LinePart::Core)
        );
        assert!(!pixels.iter().any(|&(x, _, _)| x == 10 || x < 0));
    }

    #[test]
    fn clipping_interpolates_both_axes_and_rejects_disjoint_segments() {
        let clip = RasterClip::new(0, 0, 10, 10).unwrap();
        // Each end interpolates from the other's already clipped words, so the
        // truncated ratios land within a few units of the exact corners.
        let clipped = clip_segment(clip, segment(fixed(-10, -10), fixed(20, 20))).unwrap();
        assert_eq!(clipped, segment([0, 0], [10 * ONE, 10 * ONE - 5]));
        let y_major = clip_segment(clip, segment(fixed(4, -8), fixed(6, 16))).unwrap();
        assert_eq!(y_major.start[1], 0);
        assert_eq!(y_major.end[1], 10 * ONE);
        assert!((y_major.start[0] - (4 * ONE + 0xaaaa)).abs() <= 2);
        for outside in [
            segment(fixed(-5, 1), fixed(-1, 8)),
            segment(fixed(11, 1), fixed(30, 8)),
            segment(fixed(1, -5), fixed(8, -1)),
            segment(fixed(1, 11), fixed(8, 30)),
            // Crosses the corner region without entering the clip.
            segment(fixed(-5, 4), fixed(4, -5)),
        ] {
            assert_eq!(clip_segment(clip, outside), None);
            assert_eq!(collect(clip, outside), (false, Vec::new()));
        }
    }

    #[test]
    fn single_column_segments_draw_nothing_but_are_accepted() {
        let line = segment(
            [4 * ONE + 0x1000, 4 * ONE],
            [4 * ONE + 0xf000, 4 * ONE + 0x8000],
        );
        assert_eq!(collect(clip(), line), (true, Vec::new()));
    }

    #[test]
    fn spans_clip_to_half_open_edges_and_reject_empty_or_disjoint_requests() {
        let clip = RasterClip::new(2, 3, 8, 9).unwrap();
        let mut row = Vec::new();
        assert!(horizontal_span(clip, -4, 20, 5, |x, y| row.push((x, y))));
        assert_eq!(row, (2..8).map(|x| (x, 5)).collect::<Vec<_>>());
        let mut column = Vec::new();
        assert!(vertical_span(clip, 7, 0, 5, |x, y| column.push((x, y))));
        assert_eq!(column, [(7, 3), (7, 4)]);
        let mut none = Vec::new();
        for (left, right, y) in [
            (5, 5, 4),
            (6, 4, 4),
            (0, 2, 4),
            (8, 12, 4),
            (3, 6, 2),
            (3, 6, 9),
        ] {
            assert!(!horizontal_span(clip, left, right, y, |x, y| none.push((x, y))));
        }
        for (x, top, bottom) in [(1, 4, 6), (8, 4, 6), (4, 9, 12), (4, 0, 3), (4, 6, 6)] {
            assert!(!vertical_span(clip, x, top, bottom, |x, y| none.push((x, y))));
        }
        assert!(none.is_empty());
    }

    #[test]
    fn clip_construction_rejects_inverted_oversized_or_wrapping_edges() {
        assert!(RasterClip::new(0, 0, 0, 0).is_some());
        assert!(RasterClip::new(5, 0, 4, 1).is_none());
        assert!(RasterClip::new(0, 5, 1, 4).is_none());
        assert!(RasterClip::new(0, 0, MAX_RASTER_AXIS + 1, 1).is_none());
        assert!(RasterClip::new(-0x8001, 0, 0, 1).is_none());
        assert!(RasterClip::new(0, 0, 1, 0x8000).is_none());
    }

    #[test]
    fn fixed_helpers_match_the_original_word_arithmetic() {
        assert_eq!(fixed_mul(3 * ONE, -ONE / 2), -0x1_8000);
        assert_eq!(fixed_mul(i32::MIN, i32::MIN), 0);
        assert_eq!(fixed_div(ONE, 2 * ONE), Some(0x8000));
        assert_eq!(fixed_div(-3 * ONE, 2 * ONE), Some(-0x1_8000));
        assert_eq!(fixed_div(ONE, 0), None);
        assert_eq!(fixed_div(0x7fff_0000, 1), None);
    }
}
