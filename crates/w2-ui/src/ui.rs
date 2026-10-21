//! Widget identity, interaction responses and bounded immediate layout.
use crate::*;
use std::{hash::Hash, sync::Arc};

mod response;
mod reveal;
pub use response::*;
use reveal::queue_scroll_request;
pub(crate) use reveal::{ScrollAncestor, ScrollRequest, reveal_delta};

pub struct InnerResponse<R> {
    pub inner: R,
    pub response: Response,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    LeftToRight,
    TopDown,
}
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub main_dir: Direction,
    pub main_wrap: bool,
}
impl Default for Layout {
    fn default() -> Self {
        Self::top_down(Align::Min)
    }
}
// Children always start at the cross-axis minimum; the requested cross
// alignment is accepted for call-site compatibility but has no effect.
impl Layout {
    pub fn top_down(_cross_align: Align) -> Self {
        Self {
            main_dir: Direction::TopDown,
            main_wrap: false,
        }
    }
    pub fn left_to_right(_cross_align: Align) -> Self {
        Self {
            main_dir: Direction::LeftToRight,
            main_wrap: false,
        }
    }
    pub fn with_main_wrap(mut self, wrap: bool) -> Self {
        self.main_wrap = wrap;
        self
    }
    fn horizontal(self) -> bool {
        self.main_dir == Direction::LeftToRight
    }
}

#[derive(Clone, Debug, Default)]
pub struct UiBuilder {
    pub(crate) id: Option<Id>,
    pub(crate) id_salt: Option<Id>,
    pub(crate) rect: Option<Rect>,
    pub(crate) layout: Option<Layout>,
    pub(crate) layer: Option<LayerId>,
    pub(crate) disabled: bool,
}
impl UiBuilder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self.id_salt = None;
        self
    }
    pub fn id_salt(mut self, salt: impl Hash) -> Self {
        self.id = None;
        self.id_salt = Some(Id::new(salt));
        self
    }
    pub fn max_rect(mut self, rect: Rect) -> Self {
        self.rect = Some(rect);
        self
    }
    pub fn layout(mut self, layout: Layout) -> Self {
        self.layout = Some(layout);
        self
    }
    pub fn layer_id(mut self, layer: LayerId) -> Self {
        self.layer = Some(layer);
        self
    }
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
}

/// Each child has a private cursor and style; identity remains stable through
/// explicit scopes, and every interaction goes through the shared context.
pub struct Ui {
    pub(crate) ctx: Context,
    pub(crate) id: Id,
    pub(crate) max_rect: Rect,
    pub(crate) clip_rect: Rect,
    pub(crate) min_rect: Rect,
    pub(crate) cursor: Pos2,
    pub(crate) row_height: f32,
    pub(crate) layout: Layout,
    pub(crate) enabled: bool,
    pub(crate) style: Arc<Style>,
    pub(crate) layer: LayerId,
    pub(crate) auto_id: u64,
    pub(crate) next_size: Option<Vec2>,
    pub(crate) grid: Option<(usize, usize, f32)>,
    pub(crate) popup_anchor: Option<Id>,
    pub(crate) scroll_ancestors: Vec<ScrollAncestor>,
    pub(crate) explicit_max_rect: bool,
    painter: Painter,
}
impl Ui {
    pub fn new(ctx: Context, id: Id, builder: UiBuilder) -> Self {
        let explicit_max_rect = builder.rect.is_some();
        let rect = builder.rect.unwrap_or_else(|| ctx.content_rect());
        let style = ctx.style();
        let layer = builder
            .layer
            .unwrap_or_else(|| LayerId::new(Order::Middle, id));
        let painter = ctx.painter(layer, rect);
        Self {
            ctx,
            id: builder
                .id
                .or_else(|| builder.id_salt.map(|salt| id.with(salt)))
                .unwrap_or(id),
            max_rect: rect,
            clip_rect: rect,
            min_rect: Rect::from_min_size(rect.min, Vec2::ZERO),
            cursor: rect.min,
            row_height: 0.0,
            layout: builder.layout.unwrap_or_default(),
            enabled: !builder.disabled,
            style,
            layer,
            auto_id: 0,
            next_size: None,
            grid: None,
            popup_anchor: None,
            scroll_ancestors: Vec::new(),
            explicit_max_rect,
            painter,
        }
    }
    pub fn ctx(&self) -> &Context {
        &self.ctx
    }
    pub fn id(&self) -> Id {
        self.id
    }
    pub fn layer_id(&self) -> LayerId {
        self.layer
    }
    pub fn painter(&self) -> &Painter {
        &self.painter
    }
    pub fn painter_at(&self, rect: Rect) -> Painter {
        self.ctx.painter(self.layer, self.clip_rect.intersect(rect))
    }
    pub fn input<R>(&self, f: impl FnOnce(&InputState) -> R) -> R {
        self.ctx.input(f)
    }
    pub fn input_mut<R>(&self, f: impl FnOnce(&mut InputState) -> R) -> R {
        self.ctx.input_mut(f)
    }
    pub fn memory<R>(&self, f: impl FnOnce(&Memory) -> R) -> R {
        self.ctx.memory(f)
    }
    pub fn memory_mut<R>(&self, f: impl FnOnce(&mut Memory) -> R) -> R {
        self.ctx.memory_mut(f)
    }
    pub fn fonts_mut<R>(&self, f: impl FnOnce(&mut Fonts) -> R) -> R {
        self.ctx.fonts_mut(f)
    }
    pub fn style(&self) -> &Arc<Style> {
        &self.style
    }
    pub fn style_mut(&mut self) -> &mut Style {
        Arc::make_mut(&mut self.style)
    }
    pub fn spacing(&self) -> &style::Spacing {
        &self.style.spacing
    }
    pub fn spacing_mut(&mut self) -> &mut style::Spacing {
        &mut self.style_mut().spacing
    }
    pub fn visuals(&self) -> &Visuals {
        &self.style.visuals
    }
    pub fn visuals_mut(&mut self) -> &mut Visuals {
        &mut self.style_mut().visuals
    }
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
    pub fn disable(&mut self) {
        self.enabled = false;
    }
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled &= enabled;
    }
    pub fn clip_rect(&self) -> Rect {
        self.clip_rect
    }
    pub fn set_clip_rect(&mut self, rect: Rect) {
        let rect = Rect::from_min_max(rect.min, rect.max.max(rect.min));
        self.clip_rect = rect;
        self.painter = self.ctx.painter(self.layer, rect);
    }
    pub(crate) fn set_layer_id(&mut self, layer: LayerId) {
        self.layer = layer;
        self.painter = self.ctx.painter(layer, self.clip_rect);
    }
    pub fn max_rect(&self) -> Rect {
        self.max_rect
    }
    pub fn min_rect(&self) -> Rect {
        self.min_rect
    }
    pub fn cursor(&self) -> Rect {
        let mut max = self.max_rect.max;
        if let Some((_, _, width)) = self.grid {
            max.x = self.cursor.x + width;
        }
        Rect::from_min_max(self.cursor, max)
    }
    pub fn available_width(&self) -> f32 {
        if let Some((_, _, width)) = self.grid {
            width.max(0.0)
        } else if self.layout.horizontal() && self.layout.main_wrap {
            self.max_rect.width().max(0.0)
        } else {
            (self.max_rect.max.x - self.cursor.x).max(0.0)
        }
    }
    pub fn available_height(&self) -> f32 {
        (self.max_rect.max.y - self.cursor.y).max(0.0)
    }
    pub fn available_size(&self) -> Vec2 {
        vec2(self.available_width(), self.available_height())
    }
    pub fn available_rect_before_wrap(&self) -> Rect {
        self.cursor()
    }
    pub fn set_max_width(&mut self, width: f32) {
        self.max_rect.max.x = self.max_rect.min.x + width.max(0.0);
    }
    pub fn set_max_height(&mut self, height: f32) {
        self.explicit_max_rect = true;
        self.max_rect.max.y = self.max_rect.min.y + height.max(0.0);
    }
    pub fn set_width(&mut self, width: f32) {
        self.set_max_width(width);
        self.set_min_width(width);
    }
    pub fn set_min_size(&mut self, size: Vec2) {
        self.min_rect = self
            .min_rect
            .union(Rect::from_min_size(self.max_rect.min, size));
    }
    pub fn set_min_width(&mut self, width: f32) {
        self.min_rect.max.x = self.min_rect.max.x.max(self.min_rect.min.x + width);
    }
    pub fn make_persistent_id(&self, salt: impl Hash) -> Id {
        self.id.with(salt)
    }
    pub fn next_auto_id(&self) -> Id {
        self.id.with(self.auto_id)
    }
    pub fn skip_ahead_auto_ids(&mut self, count: usize) {
        self.auto_id += count as u64;
    }
    pub fn interact(&self, rect: Rect, id: Id, sense: Sense) -> Response {
        if id != self.id {
            self.ctx.set_accesskit_parent(id, self.id);
        }
        self.ctx.data_mut(|data| {
            data.insert_temp(id.with("scroll-ancestors"), self.scroll_ancestors.clone())
        });
        let response =
            self.ctx
                .interact_layer(rect, self.clip_rect, id, sense, self.enabled, self.layer);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        response
    }
    pub fn response(&self) -> Response {
        self.interact(self.min_rect, self.id, Sense::hover())
    }
    pub(crate) fn next_id(&mut self) -> Id {
        let id = self.next_auto_id();
        self.auto_id += 1;
        id
    }
    pub fn allocate_space(&mut self, size: Vec2) -> (Id, Rect) {
        let id = self.next_id();
        let rect = self.reserve(size);
        (id, rect)
    }
    pub fn allocate_exact_size(&mut self, size: Vec2, sense: Sense) -> (Rect, Response) {
        let (id, rect) = self.allocate_space(size);
        let response = self.interact(rect, id, sense);
        (rect, response)
    }
    pub fn allocate_rect(&mut self, rect: Rect, sense: Sense) -> Response {
        let id = self.next_id();
        self.advance_cursor_after_rect(rect);
        self.interact(rect, id, sense)
    }
    pub(crate) fn reserve(&mut self, requested: Vec2) -> Rect {
        let mut size = self.next_size.take().unwrap_or(requested);
        size.x = size.x.max(0.0);
        size.y = size.y.max(0.0);
        if self
            .grid
            .is_some_and(|(columns, column, _)| columns > 0 && column >= columns)
        {
            self.end_row();
        }
        if let Some((columns, column, width)) = self.grid
            && columns > 0
        {
            self.cursor.x =
                self.max_rect.min.x + column as f32 * (width + self.spacing().item_spacing.x);
        }
        if self.layout.horizontal()
            && self.layout.main_wrap
            && self.cursor.x > self.max_rect.min.x
            && self.cursor.x + size.x > self.max_rect.max.x
        {
            self.end_row();
        }
        let rect = Rect::from_min_size(self.cursor, size);
        self.advance_cursor_after_rect(rect);
        rect
    }
    pub fn advance_cursor_after_rect(&mut self, rect: Rect) {
        self.min_rect = self.min_rect.union(rect);
        self.row_height = self.row_height.max(rect.height());
        if let Some((_, column, width)) = self.grid.as_mut() {
            *column += 1;
            self.cursor.x =
                self.max_rect.min.x + *column as f32 * (*width + self.style.spacing.item_spacing.x);
        } else if self.layout.horizontal() {
            self.cursor.x += rect.width() + self.spacing().item_spacing.x;
        } else {
            self.cursor.y = self
                .cursor
                .y
                .max(rect.max.y + self.spacing().item_spacing.y);
            self.row_height = 0.0;
        }
    }
    pub fn end_row(&mut self) {
        self.cursor.x = self.max_rect.min.x;
        self.cursor.y = self.min_rect.max.y + self.spacing().item_spacing.y;
        self.row_height = 0.0;
        if let Some((_, column, _)) = self.grid.as_mut() {
            *column = 0;
        }
    }
    pub fn add_space(&mut self, amount: f32) {
        if self.layout.horizontal() {
            self.cursor.x += amount;
        } else {
            self.cursor.y += amount;
        }
    }
    pub fn add<W: Widget>(&mut self, widget: W) -> Response {
        widget.ui(self)
    }
    pub fn add_enabled<W: Widget>(&mut self, enabled: bool, widget: W) -> Response {
        let previous = self.enabled;
        self.enabled &= enabled;
        let response = widget.ui(self);
        self.enabled = previous;
        response
    }
    pub fn add_sized<W: Widget>(&mut self, size: impl Into<Vec2>, widget: W) -> Response {
        self.next_size = Some(size.into());
        widget.ui(self)
    }
    pub fn put<W: Widget>(&mut self, rect: Rect, widget: W) -> Response {
        let mut child = self.new_child(UiBuilder::new().id(self.next_auto_id()).max_rect(rect));
        self.auto_id += 1;
        child.next_size = Some(rect.size());
        widget.ui(&mut child)
    }
    pub fn new_child(&mut self, builder: UiBuilder) -> Ui {
        let explicit_max_rect = builder.rect.is_some() || self.explicit_max_rect;
        if self
            .grid
            .is_some_and(|(columns, column, _)| columns > 0 && column >= columns)
        {
            self.end_row();
        }
        let id = self.next_id();
        let builder = if let Some(salt) = builder.id_salt {
            UiBuilder {
                id: Some(self.id.with(salt)),
                id_salt: None,
                ..builder
            }
        } else {
            builder
        };
        let layer = builder.layer.unwrap_or(self.layer);
        let rect = builder.rect.unwrap_or_else(|| {
            if let Some((_, column, width)) = self.grid {
                let left =
                    self.max_rect.min.x + column as f32 * (width + self.spacing().item_spacing.x);
                Rect::from_min_max(
                    pos2(left, self.cursor.y),
                    pos2(left + width, self.max_rect.max.y),
                )
            } else {
                self.cursor()
            }
        });
        let mut child = Ui::new(
            self.ctx.clone(),
            id,
            UiBuilder {
                rect: Some(rect),
                ..builder
            },
        );
        child.style = self.style.clone();
        child.enabled &= self.enabled;
        child.set_layer_id(layer);
        child.set_clip_rect(self.clip_rect);
        child.popup_anchor = self.popup_anchor;
        child.scroll_ancestors = self.scroll_ancestors.clone();
        child.explicit_max_rect = explicit_max_rect;
        if child.id != self.id {
            self.ctx.set_accesskit_parent(child.id, self.id);
        }
        child
    }
    pub fn scope_builder<R>(
        &mut self,
        builder: UiBuilder,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        let mut child = self.new_child(builder);
        let inner = add(&mut child);
        let response = child.response();
        self.advance_cursor_after_rect(child.min_rect);
        InnerResponse { inner, response }
    }
    pub fn scope<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.scope_builder(UiBuilder::new().layout(self.layout), add)
    }
    pub fn push_id<R>(
        &mut self,
        salt: impl Hash,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        self.scope_builder(
            UiBuilder::new().id(self.id.with(salt)).layout(self.layout),
            add,
        )
    }
    pub fn horizontal<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.scope_builder(
            UiBuilder::new().layout(Layout::left_to_right(Align::Center)),
            add,
        )
    }
    pub fn horizontal_wrapped<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.scope_builder(
            UiBuilder::new().layout(Layout::left_to_right(Align::Center).with_main_wrap(true)),
            add,
        )
    }
    pub fn vertical<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.scope_builder(UiBuilder::new().layout(Layout::top_down(Align::Min)), add)
    }
    pub fn add_enabled_ui<R>(
        &mut self,
        enabled: bool,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        let previous = self.enabled;
        self.enabled &= enabled;
        let result = self.scope(add);
        self.enabled = previous;
        result
    }
    pub fn allocate_ui_with_layout<R>(
        &mut self,
        size: Vec2,
        layout: Layout,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        let rect = self.reserve(size);
        let mut child = self.new_child(UiBuilder::new().max_rect(rect).layout(layout));
        let inner = add(&mut child);
        InnerResponse {
            inner,
            response: child.response(),
        }
    }
    pub fn columns<R>(&mut self, count: usize, add: impl FnOnce(&mut [Ui]) -> R) -> R {
        let width = (self.available_width()
            - self.spacing().item_spacing.x * count.saturating_sub(1) as f32)
            / count.max(1) as f32;
        let origin = self.cursor;
        let mut children: Vec<_> = (0..count)
            .map(|i| {
                self.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                    pos2(
                        origin.x + i as f32 * (width + self.spacing().item_spacing.x),
                        origin.y,
                    ),
                    vec2(width, self.available_height()),
                )))
            })
            .collect();
        let result = add(&mut children);
        for child in children {
            self.min_rect = self.min_rect.union(child.min_rect);
        }
        self.cursor.y = self.min_rect.max.y + self.spacing().item_spacing.y;
        result
    }
    pub fn label(&mut self, text: impl Into<WidgetText>) -> Response {
        self.add(Label::new(text))
    }
    pub fn small(&mut self, text: impl Into<WidgetText>) -> Response {
        let mut text = text.into();
        text.size = Some(11.0);
        self.label(text)
    }
    pub fn weak(&mut self, text: impl Into<WidgetText>) -> Response {
        let mut text = text.into();
        text.color = Some(Color32::GRAY);
        self.label(text)
    }
    pub fn heading(&mut self, text: impl Into<WidgetText>) -> Response {
        let mut text = text.into();
        text.size = Some(22.0);
        self.label(text)
    }
    pub fn colored_label(&mut self, color: Color32, text: impl Into<WidgetText>) -> Response {
        let mut text = text.into();
        text.color = Some(color);
        self.label(text)
    }
    pub fn button(&mut self, text: impl Into<WidgetText>) -> Response {
        self.add(Button::new(text))
    }
    pub fn small_button(&mut self, text: impl Into<WidgetText>) -> Response {
        self.add(Button::new(text).small())
    }
    pub fn checkbox(&mut self, checked: &mut bool, text: impl Into<WidgetText>) -> Response {
        self.add(Checkbox::new(checked, text))
    }
    pub fn selectable_label(&mut self, selected: bool, text: impl Into<WidgetText>) -> Response {
        let response = self.add(Button::new(text).selected(selected));
        if let Some(anchor) = self.popup_anchor {
            self.ctx.data_mut(|d| {
                let key = anchor.with("popup-rows");
                let mut rows = d.get_temp::<Vec<Id>>(key).unwrap_or_default();
                rows.push(response.id);
                d.insert_temp(key, rows);
            });
            self.ctx.accesskit_node_builder(response.id, |n| {
                n.set_role(accesskit::Role::ListBoxOption);
                n.set_selected(selected);
            });
            if selected && self.ctx.memory(|m| m.focused() == Some(anchor)) {
                response.request_focus();
            }
            if response.clicked() {
                Popup::close_all(&self.ctx);
            }
        }
        response
    }
    pub fn selectable_value<T: PartialEq>(
        &mut self,
        value: &mut T,
        selected: T,
        text: impl Into<WidgetText>,
    ) -> Response {
        let mut response = self.selectable_label(*value == selected, text);
        if response.clicked() && *value != selected {
            *value = selected;
            response.mark_changed();
        }
        response
    }
    pub fn radio_value<T: PartialEq>(
        &mut self,
        value: &mut T,
        selected: T,
        text: impl Into<WidgetText>,
    ) -> Response {
        let mut response = self.add(RadioButton::new(*value == selected, text));
        if response.clicked() && *value != selected {
            *value = selected;
            response.mark_changed();
        }
        response
    }
    pub fn separator(&mut self) -> Response {
        let (rect, response) =
            self.allocate_exact_size(vec2(self.available_width(), 6.0), Sense::hover());
        self.painter().line_segment(
            [
                pos2(rect.min.x, rect.center().y),
                pos2(rect.max.x, rect.center().y),
            ],
            Stroke::new(1.0, Color32::GRAY),
        );
        response
    }
    pub fn spinner(&mut self) -> Response {
        self.ctx.request_repaint();
        self.label("◌")
    }
    pub fn group<R>(&mut self, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        Frame::group(&self.style).show(self, add)
    }
    pub fn collapsing<R>(
        &mut self,
        title: impl Into<WidgetText>,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> CollapsingResponse<R> {
        CollapsingHeader::new(title).show(self, add)
    }
    pub fn scroll_to_rect(&self, rect: Rect, align: Option<Align>) {
        queue_scroll_request(&self.ctx, rect, align, &self.scroll_ancestors);
    }
}

#[cfg(test)]
mod tests;
