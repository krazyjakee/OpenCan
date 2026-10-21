//! Scroll requests that reveal a rectangle through nested scroll areas.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollRequest {
    // Coordinates relative to this area's content origin, not its viewport.
    pub rect: Rect,
    pub align: Option<Align>,
    pub frame: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollAncestor {
    pub id: Id,
    pub viewport: Rect,
    pub content_min: Pos2,
    pub horizontal: bool,
    pub vertical: bool,
}

pub(crate) fn reveal_delta(
    rect: Rect,
    viewport: Rect,
    align: Option<Align>,
    horizontal: bool,
    vertical: bool,
) -> Vec2 {
    fn axis(start: f32, end: f32, low: f32, high: f32, align: Option<Align>) -> f32 {
        if start >= low && end <= high {
            return 0.0;
        }
        match align {
            Some(Align::Center) => (start + end - low - high) / 2.0,
            Some(Align::Max) => end - high,
            _ => {
                if start < low {
                    start - low
                } else {
                    end - high
                }
            }
        }
    }
    vec2(
        if horizontal {
            axis(
                rect.min.x,
                rect.max.x,
                viewport.min.x,
                viewport.max.x,
                align,
            )
        } else {
            0.0
        },
        if vertical {
            axis(
                rect.min.y,
                rect.max.y,
                viewport.min.y,
                viewport.max.y,
                align,
            )
        } else {
            0.0
        },
    )
}

pub(super) fn queue_scroll_request(
    ctx: &Context,
    mut rect: Rect,
    align: Option<Align>,
    ancestors: &[ScrollAncestor],
) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| {
        for ancestor in ancestors.iter().rev() {
            data.insert_temp(
                ancestor.id.with("scroll-request"),
                ScrollRequest {
                    rect: rect.translate(-ancestor.content_min.to_vec2()),
                    align,
                    frame,
                },
            );
            // Parents reveal the place the child will occupy after its own
            // scroll adjustment, rather than an offscreen descendant's raw y.
            rect = rect.translate(-reveal_delta(
                rect,
                ancestor.viewport,
                align,
                ancestor.horizontal,
                ancestor.vertical,
            ));
        }
    });
    if !ancestors.is_empty() {
        ctx.request_repaint();
    }
}
