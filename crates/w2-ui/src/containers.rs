//! Panels, scrolling and transient controls for the ordinary client window.
use crate::*;
use std::hash::Hash;

mod overlay;
mod scroll;
pub use overlay::*;
pub use scroll::*;

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub fill: Color32,
    pub stroke: Stroke,
    pub inner_margin: f32,
}
impl Frame {
    pub const NONE: Self = Self {
        fill: Color32::TRANSPARENT,
        stroke: Stroke::NONE,
        inner_margin: 0.0,
    };
    pub fn new() -> Self {
        Self::NONE
    }
    pub fn group(style: &Style) -> Self {
        Self {
            stroke: style.visuals.widgets.noninteractive.bg_stroke,
            inner_margin: 6.0,
            ..Self::NONE
        }
    }
    pub fn fill(mut self, color: Color32) -> Self {
        self.fill = color;
        self
    }
    pub fn stroke(mut self, stroke: Stroke) -> Self {
        self.stroke = stroke;
        self
    }
    pub fn inner_margin(mut self, margin: impl Into<f32>) -> Self {
        self.inner_margin = margin.into();
        self
    }
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let rect = ui.cursor().shrink(self.inner_margin);
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
        let painter = ui.painter();
        let background = painter.add(Shape::Noop);
        let inner = add(&mut child);
        let outer = child.min_rect.expand(self.inner_margin);
        painter.set(
            background,
            Shape::Rect(RectShape {
                rect: outer,
                corner_radius: CornerRadius::ZERO,
                fill: self.fill,
                stroke: self.stroke,
                stroke_kind: StrokeKind::Inside,
            }),
        );
        ui.advance_cursor_after_rect(outer);
        InnerResponse {
            inner,
            response: child.response(),
        }
    }
}
impl Default for Frame {
    fn default() -> Self {
        Self::NONE
    }
}

#[derive(Default)]
pub struct CentralPanel {
    frame: Option<Frame>,
}
impl CentralPanel {
    pub fn frame(mut self, frame: Frame) -> Self {
        self.frame = Some(frame);
        self
    }
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let frame = self.frame.unwrap_or(Frame {
            fill: ui.visuals().panel_fill,
            inner_margin: 8.0,
            ..Frame::NONE
        });
        let rect = ui.max_rect;
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, frame.fill);
        let mut child = ui.new_child(
            UiBuilder::new()
                .id(ui.id().with("central-panel"))
                .max_rect(rect.shrink(frame.inner_margin)),
        );
        let inner = add(&mut child);
        let response = child.response();
        ui.advance_cursor_after_rect(rect);
        InnerResponse { inner, response }
    }
}

/// A fixed two-column grid with a 40-point minimum column width.
pub struct Grid {
    id: Id,
}
impl Grid {
    const COLUMNS: usize = 2;
    pub fn new(salt: impl Hash) -> Self {
        Self { id: Id::new(salt) }
    }
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let columns = Self::COLUMNS;
        let width = ((ui.available_width() - ui.spacing().item_spacing.x * (columns - 1) as f32)
            / columns as f32)
            .max(40.0);
        ui.scope_builder(UiBuilder::new().id(ui.id().with(self.id)), |ui| {
            ui.grid = Some((columns, 0, width));
            add(ui)
        })
    }
}

pub struct CollapsingHeader {
    title: WidgetText,
    id: Option<Id>,
    default_open: bool,
}
pub struct CollapsingResponse<R> {
    pub header_response: Response,
    pub body_response: Option<Response>,
    pub body_returned: Option<R>,
}
impl CollapsingHeader {
    pub fn new(title: impl Into<WidgetText>) -> Self {
        Self {
            title: title.into(),
            id: None,
            default_open: false,
        }
    }
    pub fn id_salt(mut self, salt: impl Hash) -> Self {
        self.id = Some(Id::new(salt));
        self
    }
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }
    pub fn show<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> CollapsingResponse<R> {
        let id = ui
            .id()
            .with(self.id.unwrap_or_else(|| Id::new(&self.title.text)));
        let state_id = id.with("open");
        let mut open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(state_id))
            .unwrap_or(self.default_open);
        let title = self.title.text.clone();
        let header = ui
            .push_id(id, |ui| {
                ui.add(Button::new(title.clone()).disclosure(open).frame(false))
            })
            .inner;
        if header.clicked() {
            open = !open;
        }
        ui.ctx().data_mut(|data| {
            data.insert_temp(state_id, open);
            data.insert_temp(header.id.with("open"), open);
        });
        header.widget_info(|| {
            WidgetInfo::labeled(WidgetType::CollapsingHeader, header.enabled(), title)
        });
        ui.ctx()
            .accesskit_node_builder(header.id, |n| n.set_expanded(open));
        if open {
            let body = ui.push_id(id.with("body"), add);
            CollapsingResponse {
                header_response: header,
                body_response: Some(body.response),
                body_returned: Some(body.inner),
            }
        } else {
            CollapsingResponse {
                header_response: header,
                body_response: None,
                body_returned: None,
            }
        }
    }
}
pub mod collapsing_header {
    use crate::*;
    #[derive(Clone, Copy)]
    pub struct CollapsingState {
        open: bool,
    }
    impl CollapsingState {
        pub fn load(ctx: &Context, id: Id) -> Option<Self> {
            ctx.data(|data| data.get_temp::<bool>(id.with("open")))
                .map(|open| Self { open })
        }
        pub fn is_open(&self) -> bool {
            self.open
        }
    }
}
