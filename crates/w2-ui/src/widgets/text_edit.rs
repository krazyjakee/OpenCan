//! Single- and multi-line text editing with IME composition and accessibility text runs.
use super::*;

pub trait TextBuffer {
    fn as_str(&self) -> &str;
    fn is_mutable(&self) -> bool {
        true
    }
    fn replace(&mut self, text: &str);
}
impl TextBuffer for String {
    fn as_str(&self) -> &str {
        self
    }
    fn replace(&mut self, text: &str) {
        self.clear();
        self.push_str(text);
    }
}
impl TextBuffer for &str {
    fn as_str(&self) -> &str {
        self
    }
    fn is_mutable(&self) -> bool {
        false
    }
    fn replace(&mut self, _: &str) {}
}
#[derive(Clone, Default)]
pub(super) struct EditState {
    pub(super) cursor: usize,
    pub(super) anchor: Option<usize>,
    initialized: bool,
    pub(super) scroll_x: f32,
    pub(super) composition: Option<Composition>,
    select_all_requested: bool,
}
#[derive(Clone)]
pub(super) struct Composition {
    text: String,
    active_range_chars: Option<std::ops::Range<usize>>,
}
impl EditState {
    pub(super) fn selection(&self) -> std::ops::Range<usize> {
        let anchor = self.anchor.unwrap_or(self.cursor);
        anchor.min(self.cursor)..anchor.max(self.cursor)
    }
    fn insert(&mut self, text: &mut String, insert: &str) {
        let range = self.selection();
        text.replace_range(range.clone(), insert);
        self.cursor = range.start + insert.len();
        self.anchor = None;
    }
}
pub(super) fn char_byte(text: &str, character: usize) -> usize {
    text.char_indices()
        .nth(character)
        .map(|(i, _)| i)
        .unwrap_or(text.len())
}
fn paint_edit_range(
    painter: &Painter,
    galley: &Galley,
    range: std::ops::Range<usize>,
    origin: Pos2,
    fill: Option<Color32>,
    underline: Option<Stroke>,
) {
    let characters =
        galley.text()[..range.start].chars().count()..galley.text()[..range.end].chars().count();
    for bounds in galley.selection_rects(characters) {
        let bounds = bounds.translate(origin.to_vec2());
        if let Some(fill) = fill {
            painter.rect_filled(bounds, CornerRadius::ZERO, fill);
        }
        if let Some(stroke) = underline {
            painter.line_segment(
                [
                    pos2(bounds.min.x, bounds.max.y - 1.0),
                    pos2(bounds.max.x, bounds.max.y - 1.0),
                ],
                stroke,
            );
        }
    }
}
fn pointer_byte(text: &str, galley: &Galley, point: Pos2, origin: Pos2) -> usize {
    char_byte(text, galley.cursor_from_pos((point - origin).to_pos2()))
}
fn editor_ink_inset(galley: &Galley) -> f32 {
    // Advances start at the pen position, while some first glyphs paint to
    // its left. Keep that ink inside the editor's content clip without
    // changing measured glyph advances or cursor coordinates.
    (-galley.rect.union(galley.ink_rect).left()).max(0.0)
}
fn editor_origin(rect: Rect, galley: &Galley, scroll_x: f32) -> Pos2 {
    pos2(rect.min.x + editor_ink_inset(galley) - scroll_x, rect.min.y)
}
fn text_runs(text: &str, id: Id) -> Vec<(Id, usize, &str)> {
    let mut offset = 0;
    let mut runs = Vec::new();
    for (line, value) in text.split_inclusive('\n').enumerate() {
        runs.push((id.with(("text-run", line)), offset, value));
        offset += value.len();
    }
    if runs.is_empty() || text.ends_with('\n') {
        runs.push((id.with(("text-run", runs.len())), offset, ""));
    }
    runs
}
fn accessible_byte(text: &str, id: Id, position: accesskit::TextPosition) -> usize {
    for (node, start, value) in text_runs(text, id) {
        if position.node == node.accesskit_id() {
            return start + char_byte(value, position.character_index);
        }
    }
    char_byte(text, position.character_index)
}
pub(super) fn accessible_position(text: &str, id: Id, byte: usize) -> accesskit::TextPosition {
    let runs = text_runs(text, id);
    let (node, start, value) = runs
        .into_iter()
        .rev()
        .find(|(_, start, _)| *start <= byte)
        .expect("editor always has a text run");
    accesskit::TextPosition {
        node: node.accesskit_id(),
        character_index: value[..(byte - start).min(value.len())].chars().count(),
    }
}
type Layouter<'a> = &'a mut dyn FnMut(&Ui, &dyn TextBuffer, f32) -> Arc<Galley>;
pub struct TextEdit<'a> {
    text: &'a mut dyn TextBuffer,
    id: Option<Id>,
    scoped_id: bool,
    rows: usize,
    width: Option<f32>,
    limit: usize,
    hint: String,
    multiline: bool,
    frame: bool,
    interactive: bool,
    layouter: Option<Layouter<'a>>,
}
impl<'a> TextEdit<'a> {
    pub fn singleline(text: &'a mut dyn TextBuffer) -> Self {
        Self {
            text,
            id: None,
            scoped_id: false,
            rows: 1,
            width: None,
            limit: usize::MAX,
            hint: String::new(),
            multiline: false,
            frame: true,
            interactive: true,
            layouter: None,
        }
    }
    pub fn multiline(text: &'a mut dyn TextBuffer) -> Self {
        Self {
            multiline: true,
            rows: 4,
            ..Self::singleline(text)
        }
    }
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self.scoped_id = false;
        self
    }
    pub fn id_salt(mut self, salt: impl Hash) -> Self {
        self.id = Some(Id::new(salt));
        self.scoped_id = true;
        self
    }
    pub fn desired_rows(mut self, rows: usize) -> Self {
        self.rows = rows;
        self
    }
    pub fn desired_width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    pub fn char_limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }
    pub fn hint_text(mut self, hint: impl ToString) -> Self {
        self.hint = hint.to_string();
        self
    }
    pub fn layouter(mut self, layouter: Layouter<'a>) -> Self {
        self.layouter = Some(layouter);
        self
    }
    pub fn frame(mut self, frame: bool) -> Self {
        self.frame = frame;
        self
    }
    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }
    /// Select all text when this editor is next presented. Use the actual
    /// response id, including any scoped salt. This changes neither focus nor
    /// text and also works before the editor's first frame.
    pub fn select_all(ctx: &Context, id: Id) {
        let key = id.with("edit-state");
        ctx.data_mut(|data| {
            let mut state = data.get_temp::<EditState>(key).unwrap_or_default();
            state.select_all_requested = true;
            data.insert_temp(key, state);
        });
    }

    /// The byte cursor that the edit with this response id kept after its
    /// last frame, for callers that draw their own field over it.
    pub fn cursor_byte(ctx: &Context, id: Id) -> Option<usize> {
        ctx.data(|data| data.get_temp::<EditState>(id.with("edit-state")))
            .filter(|state| state.initialized)
            .map(|state| state.cursor)
    }
}
impl Widget for TextEdit<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let width = self
            .width
            .unwrap_or(ui.spacing().text_edit_width)
            .min(ui.available_width())
            .max(1.0);
        let width = if self.multiline {
            width.min(ui.ctx().content_rect().width()).max(1.0)
        } else {
            width
        };
        let font = ui.style().override_font_id.clone().unwrap_or_else(|| {
            ui.style()
                .text_styles
                .get(&TextStyle::Body)
                .cloned()
                .unwrap_or_else(|| FontId::proportional(14.0))
        });
        let padding = if self.frame {
            ui.spacing().button_padding
        } else {
            Vec2::ZERO
        };
        let row_height = ui
            .painter()
            .layout_no_wrap("M".to_owned(), font.clone(), ui.visuals().text_color())
            .size()
            .y;
        let previous = self.text.as_str().to_owned();
        let mut value = previous.clone();
        let wrap_width = (width - padding.x * 2.0).max(1.0);
        let pointer_galley = if let Some(layouter) = self.layouter.as_mut() {
            layouter(ui, &value, wrap_width)
        } else {
            ui.painter().layout(
                value.clone(),
                font.clone(),
                ui.visuals().text_color(),
                if self.multiline {
                    wrap_width
                } else {
                    f32::INFINITY
                },
            )
        };
        let content_height = if self.multiline {
            pointer_galley
                .size()
                .y
                .max(row_height * self.rows.max(1) as f32)
        } else {
            row_height * self.rows.max(1) as f32
        };
        let width = if self.multiline {
            // Whole-word reflow can retain a long word or its separators past
            // the requested wrap width. Allocate that measured content too;
            // an enclosing scroll viewport owns any resulting overflow.
            width.max(pointer_galley.rect.union(pointer_galley.ink_rect).width() + padding.x * 2.0)
        } else {
            width
        };
        let height = (content_height + padding.y * 2.0).max(ui.spacing().interact_size.y);
        let (auto, rect) = ui.allocate_space(vec2(width, height));
        let id = self
            .id
            .map(|salt| {
                if self.scoped_id {
                    ui.id().with(salt)
                } else {
                    salt
                }
            })
            .unwrap_or(auto);
        let sense = if self.interactive {
            Sense::click_and_drag()
        } else {
            Sense::focusable_noninteractive()
        };
        let mut response = ui.interact(rect, id, sense);
        if self.interactive {
            // Editable and selectable read-only text use the EDIT class I-beam.
            response = response.on_hover_cursor(CursorIcon::Text);
        }
        let state_id = id.with("edit-state");
        let mut state = ui
            .ctx()
            .data(|d| d.get_temp::<EditState>(state_id))
            .unwrap_or_default();
        if !state.initialized {
            state.cursor = if self.multiline && !self.text.is_mutable() {
                0
            } else {
                value.len()
            };
            state.initialized = true;
        }
        if std::mem::take(&mut state.select_all_requested) {
            state.cursor = value.len();
            state.anchor = Some(0);
            state.composition = None;
        }
        while state.cursor > value.len() || !value.is_char_boundary(state.cursor) {
            state.cursor = state.cursor.saturating_sub(1);
        }
        state.anchor = state
            .anchor
            .filter(|&a| a <= value.len() && value.is_char_boundary(a));
        if !response.has_focus()
            || !response.enabled()
            || !self.interactive
            || !self.text.is_mutable()
            || !ui.input(|input| input.focused)
        {
            state.composition = None;
        }
        let edit_rect = rect.shrink2(padding);
        let text_origin = editor_origin(edit_rect, &pointer_galley, state.scroll_x);
        if response.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
            && let Some(point) = response.interact_pointer_pos()
        {
            state.composition = None;
            response.request_focus();
            state.cursor = pointer_byte(&value, &pointer_galley, point, text_origin);
            state.anchor = Some(state.cursor);
        }
        if response.dragged()
            && let Some(point) = response.interact_pointer_pos()
        {
            state.cursor = pointer_byte(&value, &pointer_galley, point, text_origin);
        }
        if response.clicked() && state.selection().is_empty() {
            response.request_focus();
            if let Some(point) = response.interact_pointer_pos() {
                state.cursor = pointer_byte(&value, &pointer_galley, point, text_origin);
                state.anchor = None;
            }
        }
        let events = ui.input(|i| i.events.clone());
        let mut keyboard_caret_changed = false;
        if response.enabled() && self.interactive {
            for event in &events {
                if let Event::AccessKitActionRequest(request) = event
                    && request.target_node == id.accesskit_id()
                {
                    match (&request.action, &request.data) {
                        (accesskit::Action::SetValue, Some(accesskit::ActionData::Value(text)))
                            if self.text.is_mutable() =>
                        {
                            value = text.to_string();
                            state.cursor = value.len();
                            state.anchor = None;
                        }
                        (
                            accesskit::Action::SetTextSelection,
                            Some(accesskit::ActionData::SetTextSelection(selection)),
                        ) => {
                            state.anchor = Some(accessible_byte(&value, id, selection.anchor));
                            state.cursor = accessible_byte(&value, id, selection.focus);
                        }
                        _ => {}
                    }
                }
            }
        }
        if response.has_focus() && response.enabled() && self.interactive {
            ui.ctx().mark_text_edit(id);
            // Caret navigation reuses the pointer layout while the text is unchanged.
            let mut navigation_galley = |ui: &Ui, value: &String| {
                if *value == previous {
                    pointer_galley.clone()
                } else if let Some(layouter) = self.layouter.as_mut() {
                    layouter(ui, value, edit_rect.width())
                } else {
                    ui.painter().layout(
                        value.clone(),
                        font.clone(),
                        ui.visuals().text_color(),
                        edit_rect.width(),
                    )
                }
            };
            for event in events {
                match event {
                    Event::Ime(ImeEvent::Preedit {
                        text,
                        active_range_chars,
                    }) if self.text.is_mutable() => {
                        let count = text.chars().count();
                        let active_range_chars = active_range_chars.map(|range| {
                            range.start.min(range.end).min(count)
                                ..range.end.max(range.start).min(count)
                        });
                        state.composition = (!text.is_empty()).then_some(Composition {
                            text,
                            active_range_chars,
                        });
                    }
                    Event::Ime(ImeEvent::Enabled | ImeEvent::Disabled) => state.composition = None,
                    Event::Key { .. } if state.composition.is_some() => {}
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        let previous_caret = (state.cursor, state.anchor);
                        let command = modifiers.command || modifiers.ctrl;
                        if key == Key::A && command {
                            state.anchor = Some(0);
                            state.cursor = value.len();
                        } else if command && matches!(key, Key::C | Key::X) {
                            if !state.selection().is_empty() {
                                ui.ctx().copy_text(value[state.selection()].to_owned());
                                if key == Key::X && self.text.is_mutable() {
                                    state.insert(&mut value, "");
                                }
                            }
                        } else if matches!(
                            key,
                            Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::Home
                                | Key::End
                                | Key::ArrowUp
                                | Key::ArrowDown
                        ) || (self.multiline
                            && matches!(key, Key::PageUp | Key::PageDown))
                        {
                            if modifiers.shift && state.anchor.is_none() {
                                state.anchor = Some(state.cursor);
                            }
                            let next = match key {
                                Key::Home if command => 0,
                                Key::End if command => value.len(),
                                Key::Home => value[..state.cursor]
                                    .rfind('\n')
                                    .map(|i| i + 1)
                                    .unwrap_or(0),
                                Key::End => value[state.cursor..]
                                    .find('\n')
                                    .map(|i| i + state.cursor)
                                    .unwrap_or(value.len()),
                                Key::ArrowLeft => value[..state.cursor]
                                    .char_indices()
                                    .last()
                                    .map(|(i, _)| i)
                                    .unwrap_or(0),
                                Key::ArrowRight => value[state.cursor..]
                                    .chars()
                                    .next()
                                    .map(|c| state.cursor + c.len_utf8())
                                    .unwrap_or(value.len()),
                                Key::ArrowUp | Key::ArrowDown => {
                                    if !self.multiline {
                                        if key == Key::ArrowUp { 0 } else { value.len() }
                                    } else {
                                        let navigation = navigation_galley(ui, &value);
                                        let position = navigation
                                            .cursor_rect(value[..state.cursor].chars().count());
                                        if key == Key::ArrowUp && position.min.y <= 0.0 {
                                            0
                                        } else if key == Key::ArrowDown
                                            && position.max.y >= navigation.size().y
                                        {
                                            value.len()
                                        } else {
                                            let point = pos2(
                                                position.min.x,
                                                if key == Key::ArrowUp {
                                                    position.min.y - 0.5
                                                } else {
                                                    position.max.y + 0.5
                                                },
                                            );
                                            char_byte(&value, navigation.cursor_from_pos(point))
                                        }
                                    }
                                }
                                Key::PageUp | Key::PageDown => {
                                    let navigation = navigation_galley(ui, &value);
                                    let position = navigation
                                        .cursor_rect(value[..state.cursor].chars().count());
                                    let page_height = ui
                                        .scroll_ancestors
                                        .iter()
                                        .rev()
                                        .find(|ancestor| ancestor.vertical)
                                        .map_or(ui.clip_rect().height(), |ancestor| {
                                            ancestor.viewport.intersect(ui.clip_rect()).height()
                                        })
                                        .max(1.0);
                                    let direction = if key == Key::PageUp { -1.0 } else { 1.0 };
                                    let target = pos2(
                                        position.min.x,
                                        position.center().y + direction * page_height,
                                    );
                                    char_byte(&value, navigation.cursor_from_pos(target))
                                }
                                _ => state.cursor,
                            };
                            state.cursor = next;
                            if !modifiers.shift {
                                state.anchor = None;
                            }
                        } else if self.text.is_mutable() {
                            if key == Key::Backspace {
                                if state.selection().is_empty() {
                                    state.anchor =
                                        value[..state.cursor].char_indices().last().map(|(i, _)| i);
                                }
                                state.insert(&mut value, "");
                            } else if key == Key::Delete {
                                if state.selection().is_empty() {
                                    state.anchor = value[state.cursor..]
                                        .chars()
                                        .next()
                                        .map(|c| state.cursor + c.len_utf8());
                                }
                                state.insert(&mut value, "");
                            } else if key == Key::Enter && self.multiline {
                                state.insert(&mut value, "\n");
                            }
                        }
                        keyboard_caret_changed |= previous_caret != (state.cursor, state.anchor);
                    }
                    Event::Text(text) | Event::Paste(text) if self.text.is_mutable() => {
                        let text = if self.multiline {
                            text
                        } else {
                            text.as_str().replace(['\n', '\r'], "")
                        };
                        state.insert(&mut value, &text);
                    }
                    Event::Ime(ImeEvent::Commit(text)) if self.text.is_mutable() => {
                        state.composition = None;
                        let text = if self.multiline {
                            text
                        } else {
                            text.as_str().replace(['\n', '\r'], "")
                        };
                        state.insert(&mut value, &text);
                    }
                    Event::Copy => {
                        if !state.selection().is_empty() {
                            ui.ctx().copy_text(value[state.selection()].to_owned());
                        }
                    }
                    Event::Cut if !state.selection().is_empty() => {
                        ui.ctx().copy_text(value[state.selection()].to_owned());
                        if self.text.is_mutable() {
                            state.insert(&mut value, "");
                        }
                    }
                    _ => {}
                }
            }
            ui.input_mut(|i| {
                i.events.retain(|event| {
                    !(matches!(
                        event,
                        Event::Key {
                            key: Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::ArrowUp
                                | Key::ArrowDown
                                | Key::Home
                                | Key::End
                                | Key::Backspace
                                | Key::Delete,
                            pressed: true,
                            ..
                        }
                    ) || (self.multiline
                        && matches!(
                            event,
                            Event::Key {
                                key: Key::PageUp | Key::PageDown,
                                pressed: true,
                                ..
                            }
                        )))
                })
            });
        }
        if value != previous {
            if !self.multiline {
                value = value.as_str().replace(['\n', '\r'], "");
            }
            value = value.chars().take(self.limit).collect();
        }
        state.cursor = state.cursor.min(value.len());
        while !value.is_char_boundary(state.cursor) {
            state.cursor -= 1;
        }
        state.anchor = state
            .anchor
            .filter(|&a| a <= value.len() && value.is_char_boundary(a));
        if value != previous && self.text.is_mutable() {
            self.text.replace(&value);
            response.mark_changed();
        }
        let mut display = value.clone();
        let mut display_cursor = state.cursor;
        let composition_ranges = state.composition.as_ref().map(|composition| {
            let replacement = state.selection();
            let start = replacement.start;
            display.replace_range(replacement, &composition.text);
            display_cursor = start
                + char_byte(
                    &composition.text,
                    composition
                        .active_range_chars
                        .as_ref()
                        .map(|range| range.end)
                        .unwrap_or_else(|| composition.text.chars().count()),
                );
            let active = composition.active_range_chars.as_ref().map(|range| {
                (start + char_byte(&composition.text, range.start))
                    ..(start + char_byte(&composition.text, range.end))
            });
            (start..start + composition.text.len(), active)
        });
        if self.frame {
            paint_frame(ui, &response, false);
        }
        let color = ui.visuals().text_color();
        let text_rect = rect.shrink2(padding);
        let painter = ui.painter_at(text_rect);
        let galley = if display == previous {
            pointer_galley.clone()
        } else if let Some(layouter) = self.layouter.as_mut() {
            layouter(ui, &display, text_rect.width())
        } else {
            painter.layout(
                display.clone(),
                font.clone(),
                color,
                if self.multiline {
                    text_rect.width()
                } else {
                    f32::INFINITY
                },
            )
        };
        let caret_rect = galley.cursor_rect(display[..display_cursor].chars().count());
        let caret = caret_rect.min;
        if !self.multiline {
            let visible_width = (text_rect.width() - editor_ink_inset(&galley)).max(1.0);
            if galley.rect.union(galley.ink_rect).width() <= text_rect.width() - 2.0 {
                state.scroll_x = 0.0;
            }
            if caret.x < state.scroll_x {
                state.scroll_x = caret.x;
            }
            if caret.x - state.scroll_x > visible_width - 2.0 {
                state.scroll_x = (caret.x - visible_width + 2.0).max(0.0);
            }
        }
        let text_origin = editor_origin(text_rect, &galley, state.scroll_x);
        if self.multiline
            && response.enabled()
            && response.has_focus()
            && (response.gained_focus() || keyboard_caret_changed)
        {
            // Override the generic full-widget focus reveal with the final
            // measured caret, including a read-only document's active end.
            // Unchanged focus and pointer/wheel gestures do not recenter it.
            ui.scroll_to_rect(caret_rect.translate(text_origin.to_vec2()), None);
        }
        let selection_foreground =
            (response.has_focus() && composition_ranges.is_none() && !state.selection().is_empty())
                .then(|| {
                    let range = state.selection();
                    TextColorOverride {
                        characters: galley.text()[..range.start].chars().count()
                            ..galley.text()[..range.end].chars().count(),
                        color: ui.visuals().selection.stroke.color,
                    }
                });
        if selection_foreground.is_some() {
            paint_edit_range(
                &painter,
                &galley,
                state.selection(),
                text_origin,
                Some(ui.visuals().selection.bg_fill),
                None,
            );
        }
        if let Some((composition, active)) = composition_ranges.as_ref() {
            paint_edit_range(
                &painter,
                &galley,
                composition.clone(),
                text_origin,
                None,
                Some(Stroke::new(1.0, color)),
            );
            if let Some(active) = active {
                paint_edit_range(
                    &painter,
                    &galley,
                    active.clone(),
                    text_origin,
                    Some(ui.visuals().selection.bg_fill.gamma_multiply(0.35)),
                    Some(Stroke::new(2.0, color)),
                );
            }
        }
        if display.is_empty() && !self.hint.is_empty() {
            let color = ui.visuals().weak_text_color();
            let hint = painter.layout_no_wrap(self.hint.clone(), font.clone(), color);
            let origin = editor_origin(text_rect, &hint, 0.0);
            painter.galley(origin, hint, color);
        } else if let Some(foreground) = selection_foreground {
            painter.galley_with_foreground_override(text_origin, galley.clone(), color, foreground);
        } else {
            painter.galley(text_origin, galley.clone(), color);
        }
        if response.has_focus() && self.text.is_mutable() {
            let point = text_origin + caret.to_vec2();
            painter.line_segment(
                [point, point + vec2(0.0, caret_rect.height())],
                Stroke::new(1.0, color),
            );
        }
        let selection = accesskit::TextSelection {
            anchor: accessible_position(&value, id, state.anchor.unwrap_or(state.cursor)),
            focus: accessible_position(&value, id, state.cursor),
        };
        ui.ctx().data_mut(|d| d.insert_temp(state_id, state));
        let semantic_galley = if display == value {
            galley.clone()
        } else if value == previous {
            pointer_galley.clone()
        } else {
            painter.layout(
                value.clone(),
                font.clone(),
                color,
                if self.multiline {
                    text_rect.width()
                } else {
                    f32::INFINITY
                },
            )
        };
        response.widget_info(|| {
            WidgetInfo::text_edit(response.enabled(), previous, self.text.as_str(), self.hint)
        });
        let runs = text_runs(&value, id);
        let children: Vec<_> = runs.iter().map(|(id, _, _)| id.accesskit_id()).collect();
        ui.ctx().accesskit_node_builder(id, |n| {
            n.set_role(if self.multiline {
                accesskit::Role::MultilineTextInput
            } else {
                accesskit::Role::TextInput
            });
            n.set_children(children);
            n.set_text_selection(selection);
            n.add_action(accesskit::Action::SetTextSelection);
            if !self.text.is_mutable() {
                n.set_read_only();
            } else {
                n.add_action(accesskit::Action::SetValue);
            }
        });
        for (run_id, start, contents) in runs {
            let start_char = value[..start].chars().count();
            let mut bounds = semantic_galley
                .selection_rects(start_char..start_char + contents.chars().count())
                .into_iter()
                .fold(Rect::NOTHING, Rect::union);
            if !bounds.is_finite() {
                bounds = Rect::from_min_size(
                    semantic_galley.cursor_position(start_char),
                    vec2(0.0, semantic_galley.line_height()),
                );
            }
            let bounds = bounds.translate(text_origin.to_vec2());
            let lengths: Vec<u8> = contents.chars().map(|c| c.len_utf8() as u8).collect();
            ui.ctx().set_accesskit_parent(run_id, id);
            ui.ctx().accesskit_node_builder(run_id, |n| {
                n.set_role(accesskit::Role::TextRun);
                n.set_value(contents);
                n.set_character_lengths(lengths);
                n.set_text_direction(accesskit::TextDirection::LeftToRight);
                n.set_bounds(accesskit::Rect {
                    x0: f64::from(bounds.min.x),
                    y0: f64::from(bounds.min.y),
                    x1: f64::from(bounds.max.x),
                    y1: f64::from(bounds.max.y),
                });
            });
        }
        response
    }
}

#[cfg(test)]
mod tests;
