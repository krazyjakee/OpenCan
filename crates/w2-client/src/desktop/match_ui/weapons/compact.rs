//! Compact original palette: 454170 divides both hover axes by29.
//! The private accepted1024x768 menu normalizes to151x283 source pixels
//! for nine nonempty categories. Empty categories and absent stock rows
//! remain the inventory owner's decision; this module only lays them out.
use w2_ui::{self as ui, Rect};

pub(super) const CELL: f32 = 29.0;
pub(super) const WIDTH: f32 = 151.0;
const FIRST_ICON_X: f32 = 36.0;
const TOP: f32 = 4.0;
const FOOTER: f32 = 18.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Row {
    pub category: u8,
    ///Indices into the unchanged authoritative visible weapon list.
    pub entries: Vec<usize>,
}

pub(super) fn rows(ids: impl IntoIterator<Item = u32>) -> Vec<Row> {
    let ids: Vec<_> = ids.into_iter().enumerate().collect();
    (1..=12)
        .filter_map(|category| {
            let entries: Vec<_> = ids
                .iter()
                .filter_map(|&(index, id)| {
                    ((1..=48).contains(&id) && (id - 1) / 4 + 1 == u32::from(category))
                        .then_some(index)
                })
                .take(4)
                .collect();
            (!entries.is_empty()).then_some(Row { category, entries })
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    pub panel: Rect,
    pub scale: f32,
    rows: usize,
}
impl Layout {
    pub fn new(viewport: Rect, rows: usize) -> Self {
        let rows = rows.min(12);
        let height = TOP + rows as f32 * CELL + FOOTER;
        //The native host already applies the chosen integer UI scale. Keep
        //one source pixel per logical point, including UI1x at HD resolutions.
        //Only an actually undersized viewport shrinks this modern extension:
        //fit the complete palette with9px side gutters and8px top/22px bottom
        //source allowances. This tiny-window fit has no original parity claim.
        let scale = 1.0_f32
            .min(viewport.width() / (WIDTH + 18.0))
            .min(viewport.height() / (height + 30.0))
            .max(f32::MIN_POSITIVE);
        let size = ui::vec2(WIDTH, height) * scale;
        let max = viewport.max - ui::vec2(9.0, 22.0) * scale;
        Self {
            panel: Rect::from_min_size(max - size, size),
            scale,
            rows,
        }
    }
    ///407690 adds fixed_mul((paletteW+30)<<16, ONE-TEAM104) before
    ///the screen-packet snap. The admitted full-open endpoint is unchanged.
    pub fn at_fraction(viewport: Rect, rows: usize, fraction: i32) -> Self {
        let mut layout = Self::new(viewport, rows);
        let delta = w2_sim::fixed_word::fixed_mul(
            ((WIDTH as i32) + 30).wrapping_shl(16),
            0x10000_i32.wrapping_sub(fraction),
        );
        layout.panel = layout
            .panel
            .translate(ui::vec2((delta >> 16) as f32 * layout.scale, 0.0));
        layout
    }

    pub fn category(self, row: usize) -> Rect {
        self.rect(1.0, 1.0 + row as f32 * CELL, 32.0, CELL)
    }
    pub fn row_divider(self, row: usize) -> Rect {
        //4544a8..4544cf: one horizontal divider, not two card outlines.
        self.rect(1.0, 30.0 + row as f32 * CELL, WIDTH - 2.0, 1.0)
    }
    pub fn column_divider(self, column: usize) -> Rect {
        //4544fd..45450f: first_icon_x-3+29*column, y1..29*rows+2.
        self.rect(
            FIRST_ICON_X - 3.0 + column as f32 * CELL,
            1.0,
            1.0,
            self.rows as f32 * CELL + 1.0,
        )
    }
    pub fn cell(self, row: usize, column: usize) -> Rect {
        //454170 subtracts the actual first-icon origin before dividing by29.
        //The final hover slot reaches beyond the151px canvas and is clipped.
        self.rect(
            FIRST_ICON_X + column as f32 * CELL,
            TOP + row as f32 * CELL,
            CELL,
            CELL,
        )
        .intersect(self.panel)
    }
    pub fn icon(self, row: usize, column: usize) -> Rect {
        //454240 writes+20=36;453db0 uses it directly for a24x24 crop.
        self.rect(
            FIRST_ICON_X + column as f32 * CELL,
            TOP + row as f32 * CELL,
            24.0,
            24.0,
        )
    }
    pub fn footer(self) -> Rect {
        //453fe0 clears x3..width-3, yheight-19..height-3.
        self.rect(3.0, TOP + self.rows as f32 * CELL - 1.0, WIDTH - 6.0, 16.0)
    }
    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(
            self.panel.min + ui::vec2(x, y) * self.scale,
            ui::vec2(w, h) * self.scale,
        )
    }
}
