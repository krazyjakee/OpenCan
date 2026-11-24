//! Pointer, keyboard and modal-capture routing for declared widgets.
use super::*;

impl FrameState {
    fn floating_pointer_allowed(&self, layer: LayerId, point: Pos2) -> bool {
        // Preserve the preceding paint order while replacing moved areas with
        // this pass's geometry. Newly opened areas follow the existing ones.
        let retained = self.previous_floating_areas.iter().map(|previous| {
            self.floating_areas
                .iter()
                .find(|(id, _)| *id == previous.0)
                .unwrap_or(previous)
        });
        let added = self.floating_areas.iter().filter(|(id, _)| {
            !self
                .previous_floating_areas
                .iter()
                .any(|(previous, _)| previous == id)
        });
        retained
            .chain(added)
            .enumerate()
            .filter(|(_, (_, rect))| rect.contains(point))
            .max_by_key(|(index, (id, _))| (id.order, *index))
            .is_none_or(|(_, (top, _))| *top == layer || top.order < layer.order)
    }
}

impl Context {
    /// Register the visible bounds of a titlebar-free floating surface before
    /// its child interactions. It shares the ordinary Window pointer ordering
    /// and expires after a completed layout without that surface. This does
    /// not capture keyboard input, change focus, or create a modal backdrop.
    pub fn register_floating_area(&self, layer: LayerId, rect: Rect) {
        let mut state = lock(&self.0.frame);
        if let Some((_, bounds)) = state.floating_areas.iter_mut().find(|(id, _)| *id == layer) {
            *bounds = rect;
        } else {
            state.floating_areas.push((layer, rect));
        }
    }
    pub fn set_modal_layer(&self, layer: LayerId) {
        let focused = self.memory(|memory| memory.focused());
        let allowed = {
            let mut frame = lock(&self.0.frame);
            if !frame.modal_chain_active {
                // Keep the original caller through replacement and nested
                // dialogs. Parent dialogs retain their own default-focus
                // policy while any modal is still present.
                frame.modal_return_focus = focused;
                frame.modal_chain_active = true;
            }
            frame.modal_seen = true;
            if !frame.modal_layers.contains(&layer) {
                frame.modal_layers.push(layer);
            }
            frame
                .responses
                .iter()
                .filter(|(_, response)| response.layer_id == layer)
                .map(|(id, _)| *id)
                .collect::<std::collections::BTreeSet<_>>()
        };
        self.memory_mut(|memory| {
            memory.modal = Some(layer);
            memory.focusable.retain(|id| allowed.contains(id));
        });
    }
    pub(crate) fn release_modal_layer(&self, layer: LayerId) {
        let (parent, focusable) = {
            let mut state = lock(&self.0.frame);
            state.modal_layers.retain(|current| *current != layer);
            let parent = state.modal_layers.last().copied();
            state.modal_seen = parent.is_some();
            state.released_modal_capture.get_or_insert(layer);
            state.discard = true;
            state.repaint = Duration::ZERO;
            let declared: Vec<_> = state
                .declared_enabled
                .iter()
                .map(|(id, enabled)| (*id, *enabled))
                .collect();
            for (id, enabled) in declared {
                let enabled = enabled
                    && state.responses.get(&id).is_some_and(|response| {
                        response.layer_id != layer
                            && parent.is_none_or(|parent| response.layer_id == parent)
                    });
                if let Some(response) = state.responses.get_mut(&id) {
                    response.enabled = enabled;
                    if !enabled {
                        response.clicked = false;
                        response.secondary_clicked = false;
                    }
                }
                if let Some(node) = state.nodes.get_mut(&id) {
                    if enabled {
                        node.clear_disabled();
                    } else {
                        node.set_disabled();
                    }
                }
            }
            let focusable = state
                .declared_focusable
                .iter()
                .copied()
                .filter(|id| {
                    state
                        .responses
                        .get(id)
                        .is_some_and(|response| response.enabled())
                })
                .collect::<Vec<_>>();
            (parent, focusable)
        };
        self.memory_mut(|memory| {
            memory.modal = parent;
            memory.focusable = focusable;
        });
        self.clear_transient_input();
    }
    pub(super) fn clear_transient_input(&self) {
        self.input_mut(|input| {
            input.events.clear();
            input.raw.events.clear();
            input.pointer.clear_transient();
            input.pointer.previous_pos = input.pointer.pos;
            input.smooth_scroll_delta = Vec2::ZERO;
            input.raw_scroll_delta = Vec2::ZERO;
        });
    }
    pub fn interact(
        &self,
        rect: Rect,
        clip: Rect,
        id: Id,
        sense: Sense,
        enabled: bool,
    ) -> Response {
        self.interact_layer(
            rect,
            clip,
            id,
            sense,
            enabled,
            LayerId::new(Order::Middle, Id::NULL),
        )
    }
    pub fn interact_layer(
        &self,
        rect: Rect,
        clip: Rect,
        id: Id,
        sense: Sense,
        enabled: bool,
        layer: LayerId,
    ) -> Response {
        self.interact_layer_with_scroll(rect, clip, id, sense, enabled, layer, &[])
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn interact_layer_with_scroll(
        &self,
        rect: Rect,
        clip: Rect,
        id: Id,
        sense: Sense,
        enabled: bool,
        layer: LayerId,
        scroll_ancestors: &[ScrollAncestor],
    ) -> Response {
        let mut memory = lock(&self.0.memory);
        let mut s = lock(&self.0.frame);
        let mut input = lock(&self.0.input);
        let pointer = input.pointer;
        if scroll_ancestors.is_empty() {
            if !s.scroll_ancestors.is_empty() {
                s.scroll_ancestors.remove(&id);
            }
        } else {
            s.scroll_ancestors.insert(id, scroll_ancestors.to_vec());
        }
        s.declared_enabled.insert(id, enabled);
        if enabled && sense.focusable && !s.declared_focusable.contains(&id) {
            s.declared_focusable.push(id);
        }
        let input_enabled = enabled
            && s.released_modal_capture
                .or(s.previous_modal)
                .or(memory.modal)
                .is_none_or(|modal| modal == layer);
        let enabled = enabled
            && memory
                .modal
                .or(s.previous_modal)
                .is_none_or(|modal| modal == layer);
        let editable = s.widget_types.get(&id).is_some_and(|typ| {
            matches!(
                typ,
                WidgetType::TextEdit | WidgetType::DragValue | WidgetType::Slider
            )
        });
        let intersection = rect.intersect(clip);
        let interact_rect =
            Rect::from_min_max(intersection.min, intersection.max.max(intersection.min));
        let visible = interact_rect.is_positive();
        let modal_capture = s
            .released_modal_capture
            .or(s.previous_modal)
            .or(memory.modal)
            .is_some();
        let pointer_allowed = |point| modal_capture || s.floating_pointer_allowed(layer, point);
        let hovered = visible
            && pointer
                .pos
                .is_some_and(|p| interact_rect.contains(p) && pointer_allowed(p));
        let mut response = Response::new(self.clone(), id, rect, interact_rect, sense, enabled);
        response.layer_id = layer;
        response.hovered = hovered;
        response.pointer_pos = pointer.pos;
        if enabled && sense.focusable && !memory.focusable.contains(&id) {
            memory.focusable.push(id);
        }
        let mut consume_enter = false;
        let mut consume_space = false;
        for event in &input.events {
            match event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } if input_enabled
                    && hovered
                    && rect.contains(*pos)
                    && (modal_capture || s.floating_pointer_allowed(layer, *pos))
                    && (sense.click || sense.drag) =>
                {
                    s.pointer_owner = Some(id);
                    s.pointer_origin = Some(*pos);
                    if sense.focusable {
                        memory.request_focus(id);
                    }
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } if s.pointer_owner == Some(id) => {
                    response.clicked = input_enabled
                        && sense.click
                        && visible
                        && interact_rect.contains(*pos)
                        && (modal_capture || s.floating_pointer_allowed(layer, *pos));
                    response.drag_stopped = sense.drag;
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed: false,
                    ..
                } if input_enabled
                    && visible
                    && interact_rect.contains(*pos)
                    && (modal_capture || s.floating_pointer_allowed(layer, *pos)) =>
                {
                    response.secondary_clicked = true
                }
                Event::Key {
                    key: key @ (Key::Enter | Key::Space),
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if input_enabled
                    && sense.click
                    && !sense.drag
                    && !editable
                    && memory.focused == Some(id)
                    && !modifiers.any() =>
                {
                    response.clicked = true;
                    if *key == Key::Enter {
                        consume_enter = true;
                    } else {
                        consume_space = true;
                    }
                }
                Event::AccessKitActionRequest(request)
                    if input_enabled && request.target_node == id.accesskit_id() =>
                {
                    if request.action == accesskit::Action::Focus {
                        memory.request_focus(id);
                    } else if request.action == accesskit::Action::Click && sense.click {
                        response.clicked = true;
                    }
                }
                _ => {}
            }
        }
        if consume_enter {
            input.consume_key(Modifiers::NONE, Key::Enter);
        }
        if consume_space {
            input.consume_key(Modifiers::NONE, Key::Space);
        }
        drop(input);
        response.pointer_down = s.pointer_owner == Some(id) && pointer.primary_down();
        response.dragged = sense.drag && response.pointer_down && pointer.delta() != Vec2::ZERO;
        response.drag_started = response.dragged && pointer.button_pressed(PointerButton::Primary);
        response.drag_delta = if response.dragged {
            pointer.delta()
        } else {
            Vec2::ZERO
        };
        response.gained_focus = memory.focused == Some(id) && memory.previous != Some(id);
        // Records retain geometry/interaction flags without owning their parent
        // Context; otherwise every recorded response would form an Arc cycle.
        static RECORD_CONTEXT: std::sync::OnceLock<Context> = std::sync::OnceLock::new();
        let mut record = response.clone();
        record.ctx = RECORD_CONTEXT.get_or_init(Context::default).clone();
        s.responses.insert(id, record);
        response
    }
}
