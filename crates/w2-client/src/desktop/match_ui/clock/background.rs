//!43a3e0 composes the existing56x42 scratch surface using black8 and the
//!accepted physical owner's45bf40 colour, not a glyph's RGB or app theme.
use w2_ui::{self as ui, Color32, Painter, Pos2, Rect};

const WIDTH: usize = 56;
const HEIGHT: usize = 42;

fn pixel(x: usize, y: usize, border: Color32) -> Option<Color32> {
    if (x == 0 || x == WIDTH - 1) && (y == 0 || y == HEIGHT - 1) {
        return None;
    }
    let edge = x == 0
        || x == WIDTH - 1
        || y == 0
        || y == HEIGHT - 1
        || ((x == 1 || x == WIDTH - 2) && (y == 1 || y == HEIGHT - 2));
    Some(if edge {
        border
    } else {
        super::super::palette::BACKGROUND
    })
}

///The caller supplies43a500 source-cache placement and the existing viewport
///scale. Source raster and painting cannot change the clock owner.
pub(in crate::desktop::match_ui) fn paint_with_colours(
    painter: &Painter,
    anchor: Pos2,
    scale: f32,
    raw_team: u8,
    map_colour: &dyn Fn([u8; 3]) -> [u8; 3],
) {
    let Some(border) = super::super::palette::team(raw_team) else {
        return;
    };
    for y in 0..HEIGHT {
        let mut x = 0;
        while x < WIDTH {
            let colour = pixel(x, y, border);
            let start = x;
            x += 1;
            while x < WIDTH && pixel(x, y, border) == colour {
                x += 1;
            }
            if let Some(colour) = colour {
                let [r, g, b] = map_colour([colour.r(), colour.g(), colour.b()]);
                let colour = Color32::from_rgb(r, g, b);
                painter.rect_filled(
                    Rect::from_min_size(
                        anchor + ui::vec2(start as f32, y as f32) * scale,
                        ui::vec2((x - start) as f32, 1.0) * scale,
                    ),
                    0.0,
                    colour,
                );
            }
        }
    }
}
