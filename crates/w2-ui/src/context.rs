//! Shared UI state. Input, focus, resources and rendering are distinct locks so
//! readers can inspect another owner without re-entering the same lock.
use crate::*;
mod accessibility;
mod interaction;
mod memory;
pub mod output;
mod textures;
mod ui_scale;
pub use memory::*;
pub use output::*;
use std::{
    any::{Any, TypeId},
    collections::{BTreeMap, HashMap},
    hash::{Hash, Hasher},
    num::NonZeroUsize,
    sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard},
    time::Duration,
};
pub use textures::*;

#[derive(Clone, Debug)]
pub struct Options {
    pub max_passes: NonZeroUsize,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            max_passes: NonZeroUsize::new(2).unwrap(),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}
struct FrameState {
    frame: u64,
    pass: u64,
    shapes: Vec<(LayerId, ClippedShape)>,
    responses: HashMap<Id, Response>,
    previous_responses: HashMap<Id, Response>,
    scroll_ancestors: HashMap<Id, Vec<ScrollAncestor>>,
    previous_scroll_ancestors: HashMap<Id, Vec<ScrollAncestor>>,
    floating_areas: Vec<(LayerId, Rect)>,
    previous_floating_areas: Vec<(LayerId, Rect)>,
    nodes: BTreeMap<Id, accesskit::Node>,
    child_parents: HashMap<accesskit::NodeId, Id>,
    events: Vec<OutputEvent>,
    pointer_owner: Option<Id>,
    pointer_origin: Option<Pos2>,
    text_focus: Option<Id>,
    discard: bool,
    repaint: Duration,
    viewport_commands: Vec<ViewportCommand>,
    modal_seen: bool,
    modal_layers: Vec<LayerId>,
    released_modal_capture: Option<LayerId>,
    previous_modal: Option<LayerId>,
    modal_chain_active: bool,
    modal_return_focus: Option<Id>,
    declared_enabled: HashMap<Id, bool>,
    declared_focusable: Vec<Id>,
    widget_types: HashMap<Id, WidgetType>,
    widget_info: HashMap<Id, WidgetInfo>,
    copied_text: String,
    cursor_wait: bool,
    cursor_hover: Option<(Id, CursorIcon)>,
}
impl Default for FrameState {
    fn default() -> Self {
        Self {
            frame: 0,
            pass: 0,
            shapes: vec![],
            responses: HashMap::new(),
            previous_responses: HashMap::new(),
            scroll_ancestors: HashMap::new(),
            previous_scroll_ancestors: HashMap::new(),
            floating_areas: Vec::new(),
            previous_floating_areas: Vec::new(),
            nodes: BTreeMap::new(),
            child_parents: HashMap::new(),
            events: vec![],
            pointer_owner: None,
            pointer_origin: None,
            text_focus: None,
            discard: false,
            repaint: Duration::from_secs(60),
            viewport_commands: vec![],
            modal_seen: false,
            modal_layers: Vec::new(),
            released_modal_capture: None,
            previous_modal: None,
            modal_chain_active: false,
            modal_return_focus: None,
            declared_enabled: HashMap::new(),
            declared_focusable: Vec::new(),
            widget_types: HashMap::new(),
            widget_info: HashMap::new(),
            copied_text: String::new(),
            cursor_wait: false,
            cursor_hover: None,
        }
    }
}
#[derive(Default)]
struct State {
    input: Mutex<InputState>,
    memory: Mutex<Memory>,
    data: Mutex<IdTypeMap>,
    frame: Mutex<FrameState>,
    options: Mutex<Options>,
    style: Mutex<Arc<Style>>,
    textures: Arc<SharedLock<TextureManager>>,
    zoom: Mutex<(f32, f32)>,
    ui_scale: Mutex<Option<ui_scale::ScaleBinding>>,
    fonts: Mutex<Fonts>,
    accessibility: Mutex<bool>,
}
#[derive(Clone, Default)]
pub struct Context(Arc<State>);
impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Context")
            .field(&Arc::as_ptr(&self.0))
            .finish()
    }
}
impl PartialEq for Context {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Context {}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
impl Context {
    pub fn input<R>(&self, f: impl FnOnce(&InputState) -> R) -> R {
        f(&lock(&self.0.input))
    }
    pub fn input_mut<R>(&self, f: impl FnOnce(&mut InputState) -> R) -> R {
        f(&mut lock(&self.0.input))
    }
    pub fn memory<R>(&self, f: impl FnOnce(&Memory) -> R) -> R {
        f(&lock(&self.0.memory))
    }
    pub fn memory_mut<R>(&self, f: impl FnOnce(&mut Memory) -> R) -> R {
        f(&mut lock(&self.0.memory))
    }
    pub fn data<R>(&self, f: impl FnOnce(&IdTypeMap) -> R) -> R {
        f(&lock(&self.0.data))
    }
    pub fn data_mut<R>(&self, f: impl FnOnce(&mut IdTypeMap) -> R) -> R {
        f(&mut lock(&self.0.data))
    }
    pub fn fonts_mut<R>(&self, f: impl FnOnce(&mut Fonts) -> R) -> R {
        f(&mut lock(&self.0.fonts))
    }
    pub fn options_mut<R>(&self, f: impl FnOnce(&mut Options) -> R) -> R {
        f(&mut lock(&self.0.options))
    }
    pub fn options<R>(&self, f: impl FnOnce(&Options) -> R) -> R {
        f(&lock(&self.0.options))
    }
    pub fn style(&self) -> Arc<Style> {
        lock(&self.0.style).clone()
    }
    pub fn global_style_mut(&self, f: impl FnOnce(&mut Style)) {
        f(Arc::make_mut(&mut lock(&self.0.style)));
    }
    pub fn all_styles_mut(&self, f: impl FnOnce(&mut Style)) {
        self.global_style_mut(f);
    }
    pub fn set_visuals(&self, visuals: Visuals) {
        self.global_style_mut(|s| s.visuals = visuals);
    }
    pub fn theme(&self) -> Theme {
        if self.style().visuals.dark_mode {
            Theme::Dark
        } else {
            Theme::Light
        }
    }
    pub fn content_rect(&self) -> Rect {
        self.input(|i| i.screen_rect)
    }
    pub fn native_pixels_per_point(&self) -> Option<f32> {
        let value = lock(&self.0.zoom).1;
        (value > 0.0).then_some(value)
    }
    pub fn pixels_per_point(&self) -> f32 {
        let z = lock(&self.0.zoom);
        let native = if z.1 > 0.0 { z.1 } else { 1.0 };
        let fallback = native * if z.0 > 0.0 { z.0 } else { 1.0 };
        drop(z);
        self.bound_ui_pixels_per_point().unwrap_or(fallback)
    }
    pub fn set_pixels_per_point(&self, value: f32) {
        if value.is_finite() && value > 0.0 {
            lock(&self.0.zoom).1 = value;
        }
    }
    pub fn set_zoom_factor(&self, value: f32) {
        if value.is_finite() && value > 0.0 {
            lock(&self.0.zoom).0 = value;
            self.request_bound_zoom(value);
        }
    }
    pub fn zoom_factor(&self) -> f32 {
        let z = lock(&self.0.zoom).0;
        if z > 0.0 { z } else { 1.0 }
    }
    pub fn cumulative_frame_nr(&self) -> u64 {
        lock(&self.0.frame).frame
    }
    /// Monotonic layout-pass identity. Shape indices and widget declarations
    /// are rebuilt on discard retries within the same physical frame.
    pub fn cumulative_pass_nr(&self) -> u64 {
        lock(&self.0.frame).pass
    }
    /// Current-pass declared focus IDs, including controls temporarily blocked
    /// by a modal. A caller can capture a compound control's explicit children.
    pub fn declared_focus_ids(&self) -> Vec<Id> {
        lock(&self.0.frame).declared_focusable.clone()
    }
    /// Reorder only this declared group, leaving unrelated focus stops in
    /// their existing slots. Modal teardown uses the same reordered declaration.
    pub fn order_focus_group(&self, order: &[Id]) {
        fn reorder(entries: &mut [Id], order: &[Id]) {
            let positions: Vec<_> = entries
                .iter()
                .enumerate()
                .filter_map(|(index, id)| order.contains(id).then_some(index))
                .collect();
            let mut values: Vec<_> = positions.iter().map(|index| entries[*index]).collect();
            values.sort_by_key(|id| order.iter().position(|candidate| candidate == id));
            for (index, id) in positions.into_iter().zip(values) {
                entries[index] = id;
            }
        }
        reorder(&mut lock(&self.0.frame).declared_focusable, order);
        self.memory_mut(|memory| reorder(&mut memory.focusable, order));
    }
    pub fn request_repaint(&self) {
        self.request_repaint_after(Duration::ZERO);
    }
    pub fn request_repaint_after(&self, delay: Duration) {
        let mut s = lock(&self.0.frame);
        s.repaint = s.repaint.min(delay);
    }
    pub fn request_discard(&self, _reason: impl ToString) {
        lock(&self.0.frame).discard = true;
    }
    pub fn copy_text(&self, text: String) {
        lock(&self.0.frame).copied_text = text;
    }
    /// Show the busy pointer for this pass, over every control, like the
    /// original CWaitCursor. It expires with the pass that requested it.
    pub fn set_cursor_wait(&self) {
        lock(&self.0.frame).cursor_wait = true;
    }
    /// Request a pointer role for one hovered response. The last request wins;
    /// a response disabled by a modal layer at the end of the pass falls back
    /// to the default arrow, so a covered field never leaks its I-beam.
    pub fn set_hover_cursor(&self, id: Id, icon: CursorIcon) {
        lock(&self.0.frame).cursor_hover = Some((id, icon));
    }
    pub fn send_viewport_cmd(&self, command: ViewportCommand) {
        lock(&self.0.frame).viewport_commands.push(command);
    }
    pub fn enable_accesskit(&self) {
        *lock(&self.0.accessibility) = true;
    }
    pub fn text_edit_focused(&self) -> bool {
        let id = lock(&self.0.frame).text_focus;
        id.is_some() && self.memory(|m| m.focused()) == id
    }
    pub fn wants_keyboard_input(&self) -> bool {
        self.memory(|memory| memory.focused()).is_some_and(|id| {
            lock(&self.0.frame)
                .responses
                .get(&id)
                .is_some_and(|response| response.enabled() && response.sense.focusable)
        })
    }
    pub fn is_using_pointer(&self) -> bool {
        lock(&self.0.frame).pointer_owner.is_some()
    }
    pub fn mark_text_edit(&self, id: Id) {
        lock(&self.0.frame).text_focus = Some(id);
    }
    pub fn painter(&self, layer: LayerId, clip: Rect) -> Painter {
        Painter::new(self.clone(), layer, clip)
    }
    pub fn layer_painter(&self, layer: LayerId) -> Painter {
        self.painter(layer, self.content_rect())
    }
    pub fn add_shape(&self, layer: LayerId, clip: Rect, shape: Shape) -> ShapeIdx {
        let mut s = lock(&self.0.frame);
        let id = ShapeIdx(s.shapes.len());
        s.shapes.push((
            layer,
            ClippedShape {
                clip_rect: clip,
                shape,
            },
        ));
        id
    }
    pub fn set_shape(&self, index: ShapeIdx, shape: Shape) {
        if let Some((_, entry)) = lock(&self.0.frame).shapes.get_mut(index.0) {
            entry.shape = shape;
        }
    }
    pub(crate) fn scroll_ancestors(&self, id: Id) -> Option<Vec<ScrollAncestor>> {
        let s = lock(&self.0.frame);
        s.scroll_ancestors
            .get(&id)
            .or_else(|| {
                (!s.responses.contains_key(&id))
                    .then(|| s.previous_scroll_ancestors.get(&id))
                    .flatten()
            })
            .cloned()
    }
    pub fn read_response(&self, id: Id) -> Option<Response> {
        let s = lock(&self.0.frame);
        s.responses
            .get(&id)
            .or_else(|| s.previous_responses.get(&id))
            .cloned()
            .map(|mut response| {
                response.ctx = self.clone();
                response
            })
    }
    pub fn run_ui(&self, raw: RawInput, mut render: impl FnMut(&mut Ui)) -> FullOutput {
        self.input_mut(|i| i.begin_frame(raw));
        let previous_modal = {
            let mut m = lock(&self.0.memory);
            m.previous = m.focused;
            m.previous_focusable = std::mem::take(&mut m.focusable);
            m.modal.take()
        };
        {
            let mut s = lock(&self.0.frame);
            s.frame += 1;
            s.previous_responses = std::mem::take(&mut s.responses);
            s.previous_scroll_ancestors = std::mem::take(&mut s.scroll_ancestors);
            s.previous_floating_areas = std::mem::take(&mut s.floating_areas);
            s.repaint = Duration::from_secs(60);
            s.text_focus = None;
            s.modal_seen = false;
            s.previous_modal = previous_modal;
        }
        let navigation = self.input_mut(|i| {
            if i.consume_key(Modifiers::SHIFT, Key::Tab) {
                Some(FocusDirection::Previous)
            } else if i.consume_key(Modifiers::NONE, Key::Tab) {
                Some(FocusDirection::Next)
            } else {
                None
            }
        });
        if let Some(direction) = navigation {
            self.memory_mut(|m| m.move_focus(direction));
        }
        let passes = self.options(|o| o.max_passes.get());
        for pass in 0..passes {
            self.memory_mut(|memory| {
                memory.focusable.clear();
                memory.modal = None;
            });
            {
                let mut s = lock(&self.0.frame);
                if pass > 0 {
                    s.previous_floating_areas = std::mem::take(&mut s.floating_areas);
                }
                s.pass += 1;
                s.floating_areas.clear();
                s.shapes.clear();
                s.responses.clear();
                s.scroll_ancestors.clear();
                s.nodes.clear();
                s.child_parents.clear();
                s.events.clear();
                s.widget_info.clear();
                s.cursor_wait = false;
                s.cursor_hover = None;
                s.declared_enabled.clear();
                s.declared_focusable.clear();
                s.discard = false;
                s.modal_seen = false;
                s.modal_layers.clear();
                s.released_modal_capture = None;
            }
            let mut root = Ui::new(
                self.clone(),
                Id::new("root"),
                UiBuilder::new().max_rect(self.content_rect()),
            );
            render(&mut root);
            let modal_closed = {
                let mut state = lock(&self.0.frame);
                let closed = state.previous_modal.is_some() && !state.modal_seen;
                if closed {
                    // The opening layer is no longer present. A fresh layout
                    // lets enabled-guarded caller focus restoration run now.
                    state.previous_modal = None;
                    state.discard = true;
                    state.repaint = Duration::ZERO;
                    // These controls were disabled only by the preceding
                    // modal. Preserve their declared state even when the host
                    // permits just one layout pass this frame.
                    let enabled: Vec<_> = state
                        .declared_enabled
                        .iter()
                        .filter_map(|(id, enabled)| enabled.then_some(*id))
                        .collect();
                    for id in enabled {
                        if state.responses.get(&id).is_some_and(|response| {
                            state.released_modal_capture == Some(response.layer_id)
                        }) {
                            continue;
                        }
                        if let Some(response) = state.responses.get_mut(&id) {
                            response.enabled = true;
                        }
                        if let Some(node) = state.nodes.get_mut(&id) {
                            node.clear_disabled();
                        }
                    }
                    self.memory_mut(|memory| {
                        memory.focusable = state
                            .declared_focusable
                            .iter()
                            .copied()
                            .filter(|id| {
                                state
                                    .responses
                                    .get(id)
                                    .is_some_and(|response| response.enabled())
                            })
                            .collect();
                    });
                }
                closed
            };
            if modal_closed {
                // Teardown must never replay a key, text, click, drag or wheel
                // gesture into the newly exposed background on the next pass.
                self.clear_transient_input();
            }
            if !lock(&self.0.frame).discard {
                break;
            }
        }
        let mut s = lock(&self.0.frame);
        s.shapes.sort_by_key(|(layer, _)| layer.order);
        let mut output = FullOutput {
            shapes: std::mem::take(&mut s.shapes)
                .into_iter()
                .map(|(_, shape)| shape)
                .collect(),
            pixels_per_point: self.pixels_per_point(),
            textures_delta: self.0.textures.write().take_delta(),
            ..FullOutput::default()
        };
        output.platform_output.copied_text = std::mem::take(&mut s.copied_text);
        if !s.modal_seen {
            s.modal_chain_active = false;
            self.memory_mut(|memory| {
                memory.modal = None;
                if let Some(origin) = s.modal_return_focus {
                    let live_enabled = |id: Id| {
                        s.responses
                            .get(&id)
                            .is_some_and(|response| response.enabled() && response.sense.focusable)
                    };
                    let current_is_live = memory.focused().is_some_and(live_enabled);
                    let origin_is_live = live_enabled(origin);
                    if current_is_live {
                        // An explicit caller-owned restoration always wins.
                        s.modal_return_focus = None;
                    } else if origin_is_live {
                        memory.request_focus(origin);
                        s.modal_return_focus = None;
                    } else if !s.responses.contains_key(&origin) {
                        s.modal_return_focus = None;
                    }
                }
            });
        }
        if let Some(modal) = self.memory(|memory| memory.modal) {
            let blocked: Vec<_> = s
                .responses
                .iter()
                .filter(|(_, response)| response.layer_id != modal)
                .map(|(id, _)| *id)
                .collect();
            for id in blocked {
                if let Some(response) = s.responses.get_mut(&id) {
                    response.enabled = false;
                    response.clicked = false;
                    response.secondary_clicked = false;
                }
                if let Some(node) = s.nodes.get_mut(&id) {
                    node.set_disabled();
                }
            }
        }
        // A dynamic layout can remove a control or change focus after its
        // semantics were registered. Report only the completed layout's live
        // focus, rather than an earlier widget's transient focus event.
        let gained_focus = self.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                let live = s
                    .responses
                    .get(&id)
                    .is_some_and(|response| response.enabled() && response.sense.focusable);
                if !live {
                    memory.surrender_focus(id);
                }
            }
            memory.focused().filter(|id| memory.previous != Some(*id))
        });
        if let Some(id) = gained_focus
            && let Some(info) = s.widget_info.get(&id)
        {
            let mut info = info.clone();
            info.enabled = true;
            s.events.push(OutputEvent::FocusGained(info));
        }
        output.platform_output.events = std::mem::take(&mut s.events);
        output.platform_output.cursor_icon = if s.cursor_wait {
            CursorIcon::Wait
        } else {
            s.cursor_hover
                .filter(|(id, _)| s.responses.get(id).is_some_and(Response::enabled))
                .map_or(CursorIcon::Default, |(_, icon)| icon)
        };
        if !self.input(|input| input.pointer.button_down(PointerButton::Primary)) {
            s.pointer_owner = None;
            s.pointer_origin = None;
        }
        if *lock(&self.0.accessibility) {
            output.platform_output.accesskit_update = Some(self.accesskit_update(&mut s));
        }
        output.viewport_output.insert(
            ViewportId::ROOT,
            ViewportOutput {
                commands: std::mem::take(&mut s.viewport_commands),
                repaint_delay: s.repaint,
            },
        );
        if self.input(|i| !i.pointer.primary_down()) {
            s.pointer_owner = None;
            s.pointer_origin = None;
        }
        output
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod cursor_tests;
#[cfg(test)]
mod indexed_tests;
