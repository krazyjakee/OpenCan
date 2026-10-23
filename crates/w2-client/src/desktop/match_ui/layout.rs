//! Reference anchors measured from the retained 1024x768 original match.
//! These are capture measurements, not recovered variable-name/bar sorting rules.

use w2_ui::{self as ui, Pos2, Rect, Vec2};

pub(super) const MATCH_SIZE: Vec2 = ui::vec2(1024.0, 768.0);

#[derive(Clone, Copy, Debug)]
pub(super) struct MatchLayout {
    pub(super) bounds: Rect,
    pub(super) viewport: Rect,
    pub(super) scale: f32,
}

impl MatchLayout {
    pub(super) fn new(viewport: Rect) -> Self {
        //The native host already applied the chosen integer640x480 factor.
        //HUD source pixels therefore stay one logical point; no independent
        //fit to a centred4:3box can shrink or fractionally stretch them.
        let scale = 1.0 / 1.6;
        let bounds = Rect::from_min_size(
            ui::pos2(viewport.center().x - 320.0, viewport.top()),
            MATCH_SIZE * scale,
        );
        Self {
            bounds,
            viewport,
            scale,
        }
    }

    pub(super) fn point(self, x: f32, y: f32) -> Pos2 {
        self.bounds.min + ui::vec2(x, y) * self.scale
    }

    /// Cached446630 explicitly renders the ordinary unexpanded surface at
    ///640x480; the retained1024x768 capture is the presentation of that surface.
    pub(super) fn source_scale(self) -> f32 {
        self.scale * 1.6
    }

    pub(super) fn rect(self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(self.point(x, y), ui::vec2(width, height) * self.scale)
    }

    ///43a500's actual queued position plus the saved40cf50 entry arithmetic.
    ///The ordinary640x480 surface origin is[320,240]; the56x42 source crop
    ///starts at[10,429] when visible. Later receiver flags/clipping remain
    ///outside the covered prefix, rather than invented as a general contract.
    pub(super) fn clock_at(self, visibility: i32) -> Rect {
        let rise = (i64::from(60 << 16) * i64::from(visibility)) >> 16;
        //40f150 floors each queued packet before40f330 dispatch. Preserve
        //that operation before scaling rather than interpolating host pixels.
        let queued_y = (270_i32 << 16).wrapping_sub(rise as i32);
        let [x, y] = super::compositor::bitmap_prefix_origin(
            [320, 240],
            [-282 << 16, queued_y],
            [0, 0, 56, 42],
        );
        Rect::from_min_size(
            ui::pos2(
                self.viewport.left(),
                self.viewport.bottom() - 480.0 * self.source_scale(),
            ) + ui::vec2(x as f32, y as f32) * self.source_scale(),
            ui::vec2(56.0, 42.0) * self.source_scale(),
        )
    }

    fn bottom_rect(self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        let mut result = self.rect(x, y, width, height);
        let offset = self.viewport.height() - 480.0 * self.source_scale();
        result.min.y += offset;
        result.max.y += offset;
        result
    }

    pub(super) fn bottom_right_source(self, x: f32, y: f32) -> Pos2 {
        self.viewport.max - ui::vec2(640.0 - x, 480.0 - y) * self.source_scale()
    }

    ///427e70's0x12-pixel row pitch is the measured28-point capture pitch, so
    ///a row-pitch offset of -1 is the last live row.
    fn team_row(self, x: f32, placement: [i32; 2], width: f32) -> Rect {
        let [dx, dy] = placement.map(|word| word as f32 / 65536.0 * 28.0);
        self.bottom_rect(x + dx, 766.0 + dy, width, 25.0)
    }

    pub(super) fn team_name(self, placement: [i32; 2]) -> Rect {
        self.team_row(360.0, placement, 160.0)
    }

    pub(super) fn team_bar(self, placement: [i32; 2]) -> Rect {
        self.team_row(526.0, placement, 164.0)
    }
}
