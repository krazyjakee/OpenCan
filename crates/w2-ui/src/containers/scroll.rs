//! Clipped scrolling viewports with classic scrollbars.
use super::*;

pub mod scroll_area {
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub enum ScrollBarVisibility {
        AlwaysHidden,
        #[default]
        VisibleWhenNeeded,
        AlwaysVisible,
    }
    #[derive(Clone, Copy, Debug, Default)]
    pub struct State {
        pub offset: crate::Vec2,
    }
}
pub struct ScrollArea {
    horizontal: bool,
    vertical: bool,
    id: Option<Id>,
    max_height: Option<f32>,
    max_width: Option<f32>,
    shrink: [bool; 2],
    visibility: scroll_area::ScrollBarVisibility,
    min_height: f32,
    bar_width: f32,
}
pub struct ScrollAreaOutput<R> {
    pub inner: R,
    pub id: Id,
    pub state: scroll_area::State,
    pub content_size: Vec2,
    pub inner_rect: Rect,
}
#[derive(Clone, Copy, Default)]
struct ScrollCache {
    offset: Vec2,
    content: Vec2,
}
impl ScrollArea {
    pub fn vertical() -> Self {
        Self {
            horizontal: false,
            vertical: true,
            id: None,
            max_height: None,
            max_width: None,
            shrink: [true, true],
            visibility: scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
            min_height: 16.0,
            bar_width: 8.0,
        }
    }
    pub fn horizontal() -> Self {
        Self {
            horizontal: true,
            vertical: false,
            ..Self::vertical()
        }
    }
    pub fn both() -> Self {
        Self {
            horizontal: true,
            ..Self::vertical()
        }
    }
    pub fn id_salt(mut self, salt: impl Hash) -> Self {
        self.id = Some(Id::new(salt));
        self
    }
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = Some(width);
        self
    }
    pub fn auto_shrink(mut self, shrink: [bool; 2]) -> Self {
        self.shrink = shrink;
        self
    }
    pub fn animated(self, _: bool) -> Self {
        self
    }
    pub fn min_scrolled_height(mut self, height: f32) -> Self {
        self.min_height = height;
        self
    }
    pub fn scroll_bar_visibility(mut self, visibility: scroll_area::ScrollBarVisibility) -> Self {
        self.visibility = visibility;
        self
    }
    /// Select the source-pixel track width for a native-control composition.
    /// The default 8 px remains unchanged; the original editor opts into 16 px.
    pub fn scroll_bar_width(mut self, width: f32) -> Self {
        if width.is_finite() {
            self.bar_width = width.clamp(1.0, 64.0);
        }
        self
    }
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> ScrollAreaOutput<R> {
        let id = self
            .id
            .map(|id| ui.id().with(id))
            .unwrap_or_else(|| ui.next_id())
            .with("scroll");
        let cache_id = id.with("offset");
        let mut cache = ui
            .ctx()
            .data(|d| d.get_temp::<ScrollCache>(cache_id))
            .unwrap_or_default();
        let width = self
            .max_width
            .unwrap_or(ui.available_width())
            .min(ui.available_width())
            .max(1.0);
        let parent_scroll = ui
            .scroll_ancestors
            .last()
            .filter(|ancestor| ancestor.vertical);
        let height_limit = parent_scroll
            .map_or_else(
                || ui.available_height(),
                |ancestor| {
                    let parent_height = ancestor.viewport.height();
                    // A list directly in scrolling content may begin below the
                    // parent's viewport. An explicitly bounded child, however,
                    // must retain its smaller viewport and clipping contract.
                    if ui.explicit_max_rect {
                        ui.available_height().min(parent_height)
                    } else {
                        parent_height
                    }
                },
            )
            .max(1.0);
        let height = self
            .max_height
            .unwrap_or(height_limit)
            .min(height_limit)
            .max(self.min_height.min(height_limit).max(1.0));
        let outer = Rect::from_min_size(ui.cursor, vec2(width, height));
        let intersection = outer.intersect(ui.clip_rect());
        let clip = Rect::from_min_max(intersection.min, intersection.max.max(intersection.min));
        if let Some(request) = ui
            .ctx()
            .data(|d| d.get_temp::<ScrollRequest>(id.with("scroll-request")))
            && request.frame.saturating_add(1) >= ui.ctx().cumulative_frame_nr()
        {
            let target = request.rect.translate(outer.min.to_vec2() - cache.offset);
            cache.offset +=
                reveal_delta(target, outer, request.align, self.horizontal, self.vertical);
        }
        let pointer_here = ui.input(|i| i.pointer.hover_pos().is_some_and(|p| clip.contains(p)));
        if pointer_here {
            let delta = ui.input(|i| i.smooth_scroll_delta);
            if self.vertical {
                cache.offset.y -= delta.y;
            }
            if self.horizontal {
                cache.offset.x -= if self.vertical {
                    delta.x
                } else {
                    delta.x + delta.y
                };
            }
        }
        let max_offset = (cache.content - outer.size()).max(Vec2::ZERO);
        cache.offset.x = cache.offset.x.clamp(0.0, max_offset.x);
        cache.offset.y = cache.offset.y.clamp(0.0, max_offset.y);
        let content_rect = outer.translate(-cache.offset);
        let mut child = ui.new_child(UiBuilder::new().id(id).max_rect(content_rect));
        if self.vertical {
            child.explicit_max_rect = false;
        }
        child.scroll_ancestors.push(ScrollAncestor {
            id,
            viewport: outer,
            content_min: content_rect.min,
            horizontal: self.horizontal,
            vertical: self.vertical,
        });
        child.set_clip_rect(clip);
        let inner = add(&mut child);
        let content_size = child.min_rect.max - content_rect.min;
        cache.content = content_size;
        let maximum = (content_size - outer.size()).max(Vec2::ZERO);
        cache.offset = cache.offset.min(maximum).max(Vec2::ZERO);
        let actual = vec2(
            if self.shrink[0] {
                content_size.x.min(width)
            } else {
                width
            },
            if self.shrink[1] {
                content_size.y.min(height)
            } else {
                height
            },
        );
        let viewport = Rect::from_min_size(outer.min, actual);
        if self.visibility != scroll_area::ScrollBarVisibility::AlwaysHidden {
            if self.vertical
                && (maximum.y > 0.0
                    || self.visibility == scroll_area::ScrollBarVisibility::AlwaysVisible)
            {
                let track =
                    Rect::from_min_max(pos2(outer.max.x - self.bar_width, outer.min.y), outer.max);
                let track_id = id.with("v-bar");
                let response = ui.interact(track, track_id, scrollbar_sense());
                cache.offset.y = classic_scrollbar(
                    ui,
                    &response,
                    track,
                    true,
                    self.bar_width,
                    height,
                    content_size.y,
                    maximum.y,
                    cache.offset.y,
                );
            }
            if self.horizontal && maximum.x > 0.0 {
                let track =
                    Rect::from_min_max(pos2(outer.min.x, outer.max.y - self.bar_width), outer.max);
                let response = ui.interact(track, id.with("h-bar"), scrollbar_sense());
                cache.offset.x = classic_scrollbar(
                    ui,
                    &response,
                    track,
                    false,
                    self.bar_width,
                    width,
                    content_size.x,
                    maximum.x,
                    cache.offset.x,
                );
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(cache_id, cache));
        ui.advance_cursor_after_rect(viewport);
        ScrollAreaOutput {
            inner,
            id,
            state: scroll_area::State {
                offset: cache.offset,
            },
            content_size,
            inner_rect: viewport,
        }
    }
}

/// One scrollbar axis. Bars of at least 14 px use the native classic look
/// (#168): raised arrow buttons with glyphs that step one 16 px line, a light
/// track and a raised thumb. Thinner bars keep the compact modern strip.
/// Returns the new offset along this axis.
#[allow(clippy::too_many_arguments)]
fn classic_scrollbar(
    ui: &Ui,
    response: &Response,
    track: Rect,
    vertical: bool,
    bar_width: f32,
    length: f32,
    content: f32,
    maximum: f32,
    offset: f32,
) -> f32 {
    let classic = bar_width >= 14.0;
    let arrow = if classic {
        bar_width.min(length / 2.0)
    } else {
        0.0
    };
    let inner = (length - 2.0 * arrow).max(0.0);
    let thumb_length = (inner * length / content.max(length))
        .max(16.0_f32.min(inner))
        .min(inner);
    let start = if vertical { track.min.y } else { track.min.x } + arrow;
    let thumb_at = start
        + if maximum > 0.0 {
            offset / maximum * (inner - thumb_length)
        } else {
            0.0
        };
    let along = |from: f32, size: f32| {
        if vertical {
            Rect::from_min_size(pos2(track.min.x, from), vec2(bar_width, size))
        } else {
            Rect::from_min_size(pos2(from, track.min.y), vec2(size, bar_width))
        }
    };
    let thumb = along(thumb_at, thumb_length);
    let painter = ui.painter();
    let mut offset = offset;
    if classic {
        painter.rect_filled(track, CornerRadius::ZERO, Color32::from_gray(238));
        let first = along(start - arrow, arrow);
        let last = along(start + inner, arrow);
        let pointer = response.interact_pointer_pos();
        for (index, button) in [first, last].into_iter().enumerate() {
            let pressed =
                response.is_pointer_button_down_on() && pointer.is_some_and(|p| button.contains(p));
            painter.rect_filled(button, CornerRadius::ZERO, Color32::from_gray(245));
            crate::widgets::paint_classic_edges(painter, button, pressed);
            let c = button.center() + if pressed { vec2(1.0, 1.0) } else { Vec2::ZERO };
            let (tip, back) = if index == 0 { (-2.0, 2.0) } else { (2.0, -2.0) };
            let points = if vertical {
                vec![
                    pos2(c.x, c.y + tip),
                    pos2(c.x - 4.0, c.y + back),
                    pos2(c.x + 4.0, c.y + back),
                ]
            } else {
                vec![
                    pos2(c.x + tip, c.y),
                    pos2(c.x + back, c.y - 4.0),
                    pos2(c.x + back, c.y + 4.0),
                ]
            };
            painter.add(Shape::convex_polygon(points, Color32::BLACK, Stroke::NONE));
        }
        painter.rect_filled(thumb, CornerRadius::ZERO, Color32::from_gray(245));
        crate::widgets::paint_classic_edges(painter, thumb, false);
        if response.clicked()
            && let Some(p) = pointer
        {
            if first.contains(p) {
                ui.ctx().request_repaint();
                return (offset - 16.0).clamp(0.0, maximum);
            }
            if last.contains(p) {
                ui.ctx().request_repaint();
                return (offset + 16.0).clamp(0.0, maximum);
            }
        }
    } else {
        painter.rect_filled(track, CornerRadius::ZERO, ui.visuals().faint_bg_color);
        painter.rect_filled(
            thumb,
            CornerRadius::ZERO,
            ui.visuals().widgets.inactive.fg_stroke.color,
        );
    }
    if (response.dragged() || response.clicked())
        && let Some(pos) = response.interact_pointer_pos()
    {
        let along_pos = if vertical { pos.y } else { pos.x };
        offset = ((along_pos - start - thumb_length / 2.0) / (inner - thumb_length).max(1.0))
            .clamp(0.0, 1.0)
            * maximum;
        ui.ctx().request_repaint();
    }
    offset
}

fn scrollbar_sense() -> Sense {
    // Scrollbars respond to the pointer while keyboard focus remains on the
    // actual list controls, whose focus requests also reveal their rows.
    Sense {
        click: true,
        drag: true,
        focusable: false,
    }
}

#[cfg(test)]
mod tests;
