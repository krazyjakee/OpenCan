//! Dialog288 at the independently calibrated6x13 MS Sans Serif8 baseline.
//! Controller order is serialized center/UL/LR/LL/UR, not spatial sorting.
use super::*;
use crate::desktop::frontend_ui::dialog_geometry;

pub(super) const CARDS: [(usize, [i32; 4]); 5] = [
    (1, [13, 7, 120, 44]),
    (4, [187, 7, 120, 44]),
    (0, [85, 61, 150, 55]),
    (3, [13, 126, 120, 44]),
    (2, [187, 127, 120, 44]),
];

pub(super) fn outer(origin: ui::Pos2, units: [i32; 4]) -> ui::Rect {
    dialog_geometry::rect(origin + ui::vec2(3.0, 25.0), units)
}

pub(super) fn content(outer: ui::Rect) -> ui::Rect {
    // Native owner-drawn picture control retains its six-source-pixel frame.
    outer.shrink(6.0)
}

/// Resource IDs bind442d44's retained controller order to dialog288.
pub(super) fn card_control(index: usize) -> u32 {
    [1033, 1018, 1014, 1016, 1012][index]
}
