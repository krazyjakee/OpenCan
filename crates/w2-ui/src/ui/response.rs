//! Interaction senses, widget semantics and the per-widget response.
use super::*;
use std::ops::BitOr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sense {
    pub click: bool,
    pub drag: bool,
    pub focusable: bool,
}
impl Sense {
    pub fn hover() -> Self {
        Self::default()
    }
    pub fn click() -> Self {
        Self {
            click: true,
            focusable: true,
            ..Self::default()
        }
    }
    pub fn drag() -> Self {
        Self {
            drag: true,
            focusable: true,
            ..Self::default()
        }
    }
    pub fn click_and_drag() -> Self {
        Self {
            click: true,
            drag: true,
            focusable: true,
        }
    }
    pub fn focusable_noninteractive() -> Self {
        Self {
            focusable: true,
            ..Self::default()
        }
    }
    pub fn union(self, other: Self) -> Self {
        Self {
            click: self.click || other.click,
            drag: self.drag || other.drag,
            focusable: self.focusable || other.focusable,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidgetType {
    #[default]
    Label,
    Button,
    Checkbox,
    RadioButton,
    TextEdit,
    Slider,
    DragValue,
    ComboBox,
    CollapsingHeader,
    Image,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WidgetInfo {
    pub typ: WidgetType,
    pub enabled: bool,
    pub label: Option<String>,
    pub current_text_value: Option<String>,
    pub prev_text_value: Option<String>,
    pub selected: Option<bool>,
    pub value: Option<f64>,
}
impl WidgetInfo {
    pub fn labeled(typ: WidgetType, enabled: bool, label: impl ToString) -> Self {
        Self {
            typ,
            enabled,
            label: Some(label.to_string()),
            ..Self::default()
        }
    }
    pub fn selected(typ: WidgetType, enabled: bool, selected: bool, label: impl ToString) -> Self {
        Self {
            selected: Some(selected),
            ..Self::labeled(typ, enabled, label)
        }
    }
    pub fn text_edit(
        enabled: bool,
        previous: impl ToString,
        current: impl ToString,
        hint: impl ToString,
    ) -> Self {
        let hint = hint.to_string();
        Self {
            typ: WidgetType::TextEdit,
            enabled,
            label: (!hint.is_empty()).then_some(hint),
            prev_text_value: Some(previous.to_string()),
            current_text_value: Some(current.to_string()),
            ..Self::default()
        }
    }
    pub fn slider(enabled: bool, value: f64, label: impl ToString) -> Self {
        Self {
            value: Some(value),
            ..Self::labeled(WidgetType::Slider, enabled, label)
        }
    }
    pub fn drag_value(enabled: bool, value: f64) -> Self {
        Self {
            typ: WidgetType::DragValue,
            enabled,
            value: Some(value),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug)]
pub struct Response {
    pub ctx: Context,
    pub id: Id,
    pub rect: Rect,
    pub interact_rect: Rect,
    pub sense: Sense,
    pub layer_id: LayerId,
    pub(crate) enabled: bool,
    pub(crate) hovered: bool,
    pub(crate) clicked: bool,
    pub(crate) secondary_clicked: bool,
    pub(crate) dragged: bool,
    pub(crate) drag_started: bool,
    pub(crate) drag_stopped: bool,
    pub(crate) changed: bool,
    pub(crate) pointer_down: bool,
    pub(crate) pointer_pos: Option<Pos2>,
    pub(crate) drag_delta: Vec2,
    pub(crate) gained_focus: bool,
    pub(crate) lost_focus: bool,
}
impl Response {
    pub fn new(
        ctx: Context,
        id: Id,
        rect: Rect,
        interact_rect: Rect,
        sense: Sense,
        enabled: bool,
    ) -> Self {
        Self {
            ctx,
            id,
            rect,
            interact_rect,
            sense,
            layer_id: LayerId::new(Order::Middle, id),
            enabled,
            hovered: false,
            clicked: false,
            secondary_clicked: false,
            dragged: false,
            drag_started: false,
            drag_stopped: false,
            changed: false,
            pointer_down: false,
            pointer_pos: None,
            drag_delta: Vec2::ZERO,
            gained_focus: false,
            lost_focus: false,
        }
    }
    pub fn clicked(&self) -> bool {
        self.clicked
    }
    pub fn secondary_clicked(&self) -> bool {
        self.secondary_clicked
    }
    pub fn clicked_by(&self, button: PointerButton) -> bool {
        if button == PointerButton::Primary {
            self.clicked
        } else if button == PointerButton::Secondary {
            self.secondary_clicked
        } else {
            false
        }
    }
    pub fn clicked_elsewhere(&self) -> bool {
        self.ctx.input(|i| i.pointer.any_click()) && !self.hovered
    }
    pub fn hovered(&self) -> bool {
        self.hovered
    }
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn changed(&self) -> bool {
        self.changed
    }
    pub fn mark_changed(&mut self) {
        self.changed = true;
    }
    pub fn has_focus(&self) -> bool {
        self.ctx.memory(|m| m.focused() == Some(self.id))
    }
    pub fn gained_focus(&self) -> bool {
        self.gained_focus
    }
    pub fn lost_focus(&self) -> bool {
        self.lost_focus
    }
    pub fn request_focus(&self) {
        // The caller owns restoration after closing a modal. Its previous
        // response can still carry that modal's disabled flag for this frame.
        self.ctx.memory_mut(|m| m.request_focus(self.id));
        self.scroll_to_me(None);
    }
    pub fn surrender_focus(&self) {
        self.ctx.memory_mut(|m| m.surrender_focus(self.id));
    }
    pub fn dragged(&self) -> bool {
        self.dragged
    }
    pub fn drag_started(&self) -> bool {
        self.drag_started
    }
    pub fn drag_stopped(&self) -> bool {
        self.drag_stopped
    }
    pub fn drag_delta(&self) -> Vec2 {
        self.drag_delta
    }
    pub fn interact_pointer_pos(&self) -> Option<Pos2> {
        self.pointer_pos
    }
    pub fn is_pointer_button_down_on(&self) -> bool {
        self.pointer_down
    }
    /// Request a semantic OS pointer role while this enabled response is
    /// hovered or dragged (a captured text selection keeps its I-beam).
    pub fn on_hover_cursor(self, icon: CursorIcon) -> Self {
        if self.enabled && (self.hovered || self.dragged) {
            self.ctx.set_hover_cursor(self.id, icon);
        }
        self
    }
    pub fn on_hover_text(self, text: impl ToString) -> Self {
        if self.hovered {
            self.ctx
                .accesskit_node_builder(self.id, |n| n.set_description(text.to_string()));
        }
        self
    }
    pub fn on_disabled_hover_text(self, text: impl ToString) -> Self {
        if !self.enabled {
            self.ctx
                .accesskit_node_builder(self.id, |node| node.set_description(text.to_string()));
        }
        self
    }
    pub fn labelled_by(self, label: Id) -> Self {
        self.ctx
            .accesskit_node_builder(self.id, |n| n.set_labelled_by(vec![label.accesskit_id()]));
        self
    }
    pub fn widget_info(&self, make: impl FnOnce() -> WidgetInfo) {
        self.ctx.register_widget(self.id, self.rect, make());
    }
    pub fn scroll_to_me(&self, align: Option<Align>) {
        let ancestors = self
            .ctx
            .data(|data| data.get_temp::<Vec<ScrollAncestor>>(self.id.with("scroll-ancestors")))
            .unwrap_or_default();
        queue_scroll_request(&self.ctx, self.rect, align, &ancestors);
    }
    pub fn scroll_to_me_animation(&self, align: Option<Align>, _: style::ScrollAnimation) {
        self.scroll_to_me(align);
    }
    pub fn union(mut self, rhs: Self) -> Self {
        self.rect = self.rect.union(rhs.rect);
        self.interact_rect = self.interact_rect.union(rhs.interact_rect);
        self.clicked |= rhs.clicked;
        self.secondary_clicked |= rhs.secondary_clicked;
        self.hovered |= rhs.hovered;
        self.changed |= rhs.changed;
        self.dragged |= rhs.dragged;
        self
    }
}
impl BitOr for Response {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}
