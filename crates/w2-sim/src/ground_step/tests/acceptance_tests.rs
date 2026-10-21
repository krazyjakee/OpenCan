//! Actual borrowed CPU-mask contacts for the bounded ground-position search.
//!
//! The one-pixel and two-by-two stamps are explicit synthetic caller profiles,
//! not inferred worm footprints, solidity, slopes, jumps or movement responses.

use super::*;
use crate::holder_overlap::overlap_words;
use crate::overlap::{MonoStamp, nonzero_overlap};
use crate::terrain::{ClipRect, MaskLayout, MonoMask, MonoMaskMut};

const WIDTH: u16 = 16;
const HEIGHT: u16 = 80;
const STORAGE: usize = 320;
const POINT: [u8; 4] = [1, 0, 0, 0];
const SQUARE: [u8; 8] = [3, 0, 0, 0, 3, 0, 0, 0];
type Query = (i32, i32, bool);

fn painted(pixels: &[(i32, i32)]) -> [u8; STORAGE] {
    let mut rows = [0; STORAGE];
    // Distinct padding sentinels are outside the sixteen logical columns.
    for row in rows.as_chunks_mut::<4>().0 {
        row[2] = 0xa5;
        row[3] = 0x5a;
    }
    let layout = MaskLayout::aligned(WIDTH, HEIGHT).unwrap();
    let mut mask = MonoMaskMut::new(layout, &mut rows).unwrap();
    for &(x, y) in pixels {
        assert!(mask.set(x, y, 1));
    }
    rows
}

fn view(rows: &[u8; STORAGE]) -> MonoMask<'_> {
    MonoMask::new(MaskLayout::aligned(WIDTH, HEIGHT).unwrap(), rows).unwrap()
}

fn point() -> MonoStamp<'static> {
    let image = MonoMask::new(MaskLayout::aligned(1, 1).unwrap(), &POINT).unwrap();
    MonoStamp::new(image, 1, 1, 0, 0).unwrap()
}

fn square() -> MonoStamp<'static> {
    let image = MonoMask::new(MaskLayout::aligned(2, 2).unwrap(), &SQUARE).unwrap();
    MonoStamp::new(image, 2, 2, 0, 0).unwrap()
}

fn queried(
    target: MonoMask<'_>,
    stamp: MonoStamp<'_>,
    position: GroundPosition,
    delta_x: i32,
    limit: i32,
) -> (GroundStep, [Query; 65], usize) {
    let mut calls = [(0, 0, false); 65];
    let mut count = 0;
    let result = ground_step(position, delta_x, limit, |x, y| {
        // This caller profile projects signed 16.16 anchors to whole pixels.
        // Contact itself is always queried from the two real borrowed masks.
        let contact = nonzero_overlap(&target, &stamp, x >> 16, y >> 16);
        assert!(count < calls.len());
        calls[count] = (x, y, contact);
        count += 1;
        contact
    })
    .unwrap();
    (result, calls, count)
}

#[test]
fn narrow_ledge_flat_slope_and_steep_column_search_real_cpu_pixels() {
    let flat_rows = painted(&[(1, 8), (2, 8), (3, 8), (4, 8), (5, 8)]);
    let flat = view(&flat_rows);
    assert_eq!((flat.get(3, 7), flat.get(3, 8)), (0, 1));
    let (step, calls, count) = queried(
        flat,
        point(),
        GroundPosition::new(2 << 16, 7 << 16),
        1 << 16,
        4,
    );
    assert_eq!(
        step,
        GroundStep {
            position: GroundPosition::new(3 << 16, 7 << 16),
            status: GroundStepStatus::Supported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[(3 << 16, 7 << 16, false), (3 << 16, 8 << 16, true)]
    );

    // Explicit diagonal pixels: moving right climbs one row, left descends one.
    let slope_rows = painted(&[(1, 10), (2, 9), (3, 8), (4, 7), (5, 6)]);
    let slope = view(&slope_rows);
    let (up, calls, count) = queried(
        slope,
        point(),
        GroundPosition::new(2 << 16, 8 << 16),
        1 << 16,
        3,
    );
    assert_eq!(
        up,
        GroundStep {
            position: GroundPosition::new(3 << 16, 7 << 16),
            status: GroundStepStatus::Supported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[(3 << 16, 8 << 16, true), (3 << 16, 7 << 16, false)]
    );
    let (down, calls, count) = queried(slope, point(), up.position, -(1 << 16), 3);
    assert_eq!(
        down,
        GroundStep {
            position: GroundPosition::new(2 << 16, 8 << 16),
            status: GroundStepStatus::Supported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[
            (2 << 16, 7 << 16, false),
            (2 << 16, 8 << 16, false),
            (2 << 16, 9 << 16, true),
        ]
    );

    let steep_rows = painted(&[
        (4, 3),
        (4, 4),
        (4, 5),
        (4, 6),
        (4, 7),
        (4, 8),
        (4, 9),
        (4, 10),
        (4, 11),
        (4, 12),
    ]);
    let steep = view(&steep_rows);
    let original = GroundPosition::new(3 << 16, 9 << 16);
    let (blocked, calls, count) = queried(steep, point(), original, 1 << 16, 3);
    assert_eq!(
        blocked,
        GroundStep {
            position: original,
            status: GroundStepStatus::Blocked
        }
    );
    assert_eq!(
        &calls[..count],
        &[
            (4 << 16, 9 << 16, true),
            (4 << 16, 8 << 16, true),
            (4 << 16, 7 << 16, true),
            (4 << 16, 6 << 16, true),
        ]
    );
    let (clear, calls, count) = queried(steep, point(), original, 1 << 16, 7);
    assert_eq!(
        clear,
        GroundStep {
            position: GroundPosition::new(4 << 16, 2 << 16),
            status: GroundStepStatus::Supported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[
            (4 << 16, 9 << 16, true),
            (4 << 16, 8 << 16, true),
            (4 << 16, 7 << 16, true),
            (4 << 16, 6 << 16, true),
            (4 << 16, 5 << 16, true),
            (4 << 16, 4 << 16, true),
            (4 << 16, 3 << 16, true),
            (4 << 16, 2 << 16, false),
        ]
    );

    let ledge_rows = painted(&[(8, 10)]);
    let ledge = view(&ledge_rows);
    let (on, calls, count) = queried(
        ledge,
        point(),
        GroundPosition::new(7 << 16, 9 << 16),
        1 << 16,
        2,
    );
    assert_eq!(
        on,
        GroundStep {
            position: GroundPosition::new(8 << 16, 9 << 16),
            status: GroundStepStatus::Supported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[(8 << 16, 9 << 16, false), (8 << 16, 10 << 16, true)]
    );
    let (off, calls, count) = queried(ledge, point(), on.position, 1 << 16, 2);
    assert_eq!(
        off,
        GroundStep {
            position: GroundPosition::new(9 << 16, 9 << 16),
            status: GroundStepStatus::Unsupported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[
            (9 << 16, 9 << 16, false),
            (9 << 16, 10 << 16, false),
            (9 << 16, 11 << 16, false),
        ]
    );
    assert_eq!(flat.rows(), &flat_rows);
    assert_eq!(slope.rows(), &slope_rows);
    assert_eq!(steep.rows(), &steep_rows);
    assert_eq!(ledge.rows(), &ledge_rows);
}

#[test]
fn ceiling_and_half_open_edges_distinguish_touching_from_overlapping_pixels() {
    let rows = painted(&[(3, 3), (4, 3), (3, 10), (4, 10), (0, 0), (15, 79)]);
    let target = view(&rows);
    let body = square();
    assert!(!nonzero_overlap(&target, &body, 3, 8)); // Bottom edge touches row10.
    assert!(nonzero_overlap(&target, &body, 3, 9)); // One body row now covers row10.
    assert!(nonzero_overlap(&target, &body, 4, 9));
    assert!(!nonzero_overlap(&target, &body, 5, 9)); // Left edge touches column4's right edge.
    let (floor, calls, count) = queried(target, body, GroundPosition::new(3 << 16, 8 << 16), 0, 2);
    assert_eq!(floor.status, GroundStepStatus::Supported);
    assert_eq!(floor.position, GroundPosition::new(3 << 16, 8 << 16));
    assert_eq!(
        &calls[..count],
        &[(3 << 16, 8 << 16, false), (3 << 16, 9 << 16, true)]
    );

    assert!(!nonzero_overlap(&target, &body, 3, 4));
    let (ceiling, calls, count) =
        queried(target, body, GroundPosition::new(3 << 16, 3 << 16), 0, 2);
    assert_eq!(
        ceiling,
        GroundStep {
            position: GroundPosition::new(3 << 16, 1 << 16),
            status: GroundStepStatus::Supported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[
            (3 << 16, 3 << 16, true),
            (3 << 16, 2 << 16, true),
            (3 << 16, 1 << 16, false),
        ]
    );
    assert!(nonzero_overlap(&target, &body, -1, -1)); // The source's last pixel covers(0,0).
    assert!(!nonzero_overlap(&target, &body, -2, -1));
    assert!(!nonzero_overlap(&target, &body, -1, -2));
    assert!(!nonzero_overlap(&target, &body, 14, 77));
    assert!(nonzero_overlap(&target, &body, 14, 78));
    let (edge, calls, count) = queried(target, body, GroundPosition::new(15 << 16, 78 << 16), 0, 1);
    assert_eq!(
        edge,
        GroundStep {
            position: GroundPosition::new(15 << 16, 77 << 16),
            status: GroundStepStatus::Supported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[(15 << 16, 78 << 16, true), (15 << 16, 77 << 16, false)]
    );
    let (outside, calls, count) = queried(target, body, edge.position, 1 << 16, 2);
    assert_eq!(
        outside,
        GroundStep {
            position: GroundPosition::new(16 << 16, 77 << 16),
            status: GroundStepStatus::Unsupported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[
            (16 << 16, 77 << 16, false),
            (16 << 16, 78 << 16, false),
            (16 << 16, 79 << 16, false),
        ]
    );
    let clipped_layout = target
        .layout()
        .with_clip(ClipRect {
            left: 0,
            top: 0,
            right: 15,
            bottom: 79,
        })
        .unwrap();
    let clipped = MonoMask::new(clipped_layout, &rows).unwrap();
    assert!(!nonzero_overlap(&clipped, &body, 14, 78));
    assert_eq!(target.get(15, 79), 1);
    assert_eq!(clipped.get(15, 79), 0);
    assert_eq!(clipped.rows(), target.rows());
}

#[test]
fn signed_fractional_queries_and_search_caps_retain_the_required_original_words() {
    let rows = painted(&[(0, 1)]);
    let target = view(&rows);
    let (crossing, calls, count) = queried(
        target,
        point(),
        GroundPosition::new(-0x8000, 0x8000),
        0x8000,
        2,
    );
    assert_eq!(
        crossing,
        GroundStep {
            position: GroundPosition { x: 0, y: 0x8000 },
            status: GroundStepStatus::Supported,
        }
    );
    assert_eq!(&calls[..count], &[(0, 0x8000, false), (0, 0x1_8000, true)]);
    let (negative_y, calls, count) =
        queried(target, point(), GroundPosition { x: 0, y: -0x8000 }, 0, 2);
    assert_eq!(negative_y.position, GroundPosition { x: 0, y: 0x8000 });
    assert_eq!(negative_y.status, GroundStepStatus::Supported);
    assert_eq!(
        &calls[..count],
        &[(0, -0x8000, false), (0, 0x8000, false), (0, 0x1_8000, true)]
    );
    let (negative_x, calls, count) = queried(
        target,
        point(),
        GroundPosition::new(0x8000, 0x8000),
        -0x8001,
        2,
    );
    assert_eq!(
        negative_x,
        GroundStep {
            position: GroundPosition { x: -1, y: 0x8000 },
            status: GroundStepStatus::Unsupported,
        }
    );
    assert_eq!(
        &calls[..count],
        &[
            (-1, 0x8000, false),
            (-1, 0x1_8000, false),
            (-1, 0x2_8000, false)
        ]
    );

    let last_rows = painted(&[(8, 65)]);
    let beyond_rows = painted(&[(8, 66)]);
    let origin = GroundPosition::new(7 << 16, 0x1_1234);
    let (last, calls, count) =
        queried(view(&last_rows), point(), origin, 1 << 16, MAX_SEARCH_LIMIT);
    assert_eq!(count, 65);
    assert_eq!(calls[0], (8 << 16, 0x1_1234, false));
    assert_eq!(calls[63], (8 << 16, 0x40_1234, false));
    assert_eq!(calls[64], (8 << 16, 0x41_1234, true));
    assert_eq!(
        last,
        GroundStep {
            position: GroundPosition::new(8 << 16, 0x40_1234),
            status: GroundStepStatus::Supported,
        }
    );
    let (beyond, calls, count) = queried(
        view(&beyond_rows),
        point(),
        origin,
        1 << 16,
        MAX_SEARCH_LIMIT,
    );
    assert_eq!(count, 65);
    assert_eq!(calls[64], (8 << 16, 0x41_1234, false));
    assert_eq!(
        beyond,
        GroundStep {
            position: GroundPosition::new(8 << 16, origin.y),
            status: GroundStepStatus::Unsupported,
        }
    );

    let mut column_rows = painted(&[]);
    {
        let mut column = MonoMaskMut::new(
            MaskLayout::aligned(WIDTH, HEIGHT).unwrap(),
            &mut column_rows,
        )
        .unwrap();
        for y in 0..80 {
            assert!(column.set(5, y, 1));
        }
    }
    let column = view(&column_rows);
    let original = GroundPosition::new(4 << 16, 0x4b_abcd);
    let (blocked, calls, count) = queried(column, point(), original, 1 << 16, MAX_SEARCH_LIMIT);
    assert_eq!(count, 65);
    assert_eq!(calls[0], (5 << 16, 0x4b_abcd, true));
    assert_eq!(calls[64], (5 << 16, 0xb_abcd, true));
    assert_eq!(
        blocked,
        GroundStep {
            position: original,
            status: GroundStepStatus::Blocked
        }
    );
    for limit in [0, -1, i32::MIN] {
        let (blocked, _, count) = queried(column, point(), original, 1 << 16, limit);
        assert_eq!(count, 1);
        assert_eq!(
            blocked,
            GroundStep {
                position: original,
                status: GroundStepStatus::Blocked
            }
        );
        let (clear, _, count) = queried(column, point(), original, 2 << 16, limit);
        assert_eq!(count, 1);
        assert_eq!(
            clear,
            GroundStep {
                position: GroundPosition::new(6 << 16, original.y),
                status: GroundStepStatus::Unsupported,
            }
        );
    }
    let before = column_rows;
    let mut count = 0;
    let result = ground_step(original, 1 << 16, 65, |x, y| {
        count += 1;
        nonzero_overlap(&column, &point(), x >> 16, y >> 16)
    });
    assert_eq!(
        result,
        Err(GroundStepError::SearchLimitExceeded {
            requested: 65,
            maximum: 64
        })
    );
    assert_eq!(count, 0);
    assert_eq!(column.rows(), &before);
}

#[test]
fn repeated_pixel_and_selected_holder_queries_are_identical_and_preserve_mask_storage() {
    let rows = painted(&[(8, 1), (8, 6), (2, 4), (15, 79)]);
    let before = rows;
    let target = view(&rows);
    let address = target.rows().as_ptr();
    // Explicit selected bank for a single pixel at horizontal anchor8: no tail bits.
    let shifted_rows = [0, 1, 0, 0];
    let shifted = MonoMask::new(MaskLayout::aligned(9, 1).unwrap(), &shifted_rows).unwrap();
    let original = GroundPosition::new(8 << 16, 3 << 16);
    let expected = GroundStep {
        position: GroundPosition::new(8 << 16, 5 << 16),
        status: GroundStepStatus::Supported,
    };
    let expected_calls = [
        (8 << 16, 3 << 16, false),
        (8 << 16, 4 << 16, false),
        (8 << 16, 5 << 16, false),
        (8 << 16, 6 << 16, true),
    ];
    for _ in 0..8 {
        let (pixels, calls, count) = queried(target, point(), original, 0, 4);
        assert_eq!(pixels, expected);
        assert_eq!(&calls[..count], &expected_calls);
        let mut word_calls = [(0, 0, false); 65];
        let mut word_count = 0;
        let words = ground_step(original, 0, 4, |x, y| {
            assert_eq!(x, 8 << 16);
            // The bank is already selected; only its vertical origin varies.
            let contact = overlap_words(target, shifted, 0, y >> 16).unwrap();
            word_calls[word_count] = (x, y, contact);
            word_count += 1;
            contact
        })
        .unwrap();
        assert_eq!(words, expected);
        assert_eq!(&word_calls[..word_count], &expected_calls);
        assert_eq!(target.rows(), &before);
        assert_eq!(target.rows().as_ptr(), address);
        assert_eq!(shifted.rows(), &[0, 1, 0, 0]);
        for row in target.rows().as_chunks::<4>().0 {
            assert_eq!(&row[2..], &[0xa5, 0x5a]);
        }
    }
    assert_eq!(rows, before);
    assert_eq!(POINT, [1, 0, 0, 0]);
    assert_eq!(SQUARE, [3, 0, 0, 0, 3, 0, 0, 0]);
}
