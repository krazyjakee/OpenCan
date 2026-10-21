//! Dialog131, MS Sans Serif8, pinned6x13 native dialog-unit baseline.
//! Cached321x173 DU ->482x281 native client; its original parent inset is77,84.
//! This maps control bounds, not font advances or a screenshot fit transform.
use w2_ui as ui;

const CONTROLS: &[(u32, [i32; 4])] = &[
    (1006, [5, 11, 74, 14]),
    (1222, [82, 11, 16, 14]),
    (1007, [5, 40, 74, 14]),
    (1223, [82, 40, 16, 14]),
    (1008, [5, 56, 74, 14]),
    (1224, [82, 56, 16, 14]),
    (1009, [5, 72, 74, 14]),
    (1225, [82, 72, 16, 14]),
    (1010, [5, 88, 74, 14]),
    (1226, [82, 88, 16, 14]),
    (1011, [5, 104, 74, 14]),
    (1227, [82, 104, 16, 14]),
    (1012, [5, 120, 74, 14]),
    (1228, [82, 120, 16, 14]),
    (1013, [5, 136, 74, 14]),
    (1229, [82, 136, 16, 14]),
    (1014, [5, 152, 74, 14]),
    (1230, [82, 152, 16, 14]),
    (2, [130, 112, 73, 18]),
    (3, [217, 112, 73, 18]),
    (1023, [129, 133, 161, 32]),
    (1015, [138, 17, 151, 10]),
    (1016, [138, 35, 146, 10]),
    (1127, [115, 51, 192, 15]),
    (1027, [148, 83, 125, 87]),
    (4294967295, [126, 107, 169, 62]),
    (1028, [1, 1, 101, 28]),
    (1029, [106, 1, 213, 70]),
    (1030, [1, 30, 101, 139]),
    (1031, [144, 73, 133, 29]),
    (1064, [112, 10, 20, 20]),
    (1063, [112, 30, 20, 20]),
    (1061, [290, 30, 20, 20]),
];

pub(super) fn units(id: u32) -> [i32; 4] {
    let (_, du) = CONTROLS
        .iter()
        .find(|(control, _)| *control == id)
        .expect("selected dialog131 control ID");
    *du
}

/// Modern library/files/save/full-word/preset actions live below the original
/// canvas. They cover neither dialog131 nor its retained Setup backdrop/footer.
pub(super) fn extension(canvas_origin: ui::Pos2) -> ui::Rect {
    ui::Rect::from_min_size(canvas_origin + ui::vec2(77.0, 431.0), ui::vec2(482.0, 20.0))
}
