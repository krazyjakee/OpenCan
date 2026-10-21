//! The original top chat panel of a network match.
//!
//! - 4403e0 builds it only when two or more machines take part (`0x311c`):
//!   a 640 x (5 x 12 + 16) image with five 12 px history lines. Its chat
//!   area is 640 less one 120 px status column per six further machines.
//! - 443220 (inlined in the 442ef0 work visit) slides it with 446e30's
//!   easing: shown while the field is active, otherwise hidden.
//! - 446630 shows its bottom rows, `(slide x height)` with bit 16 cleared.
//! - 446360 draws the border, the field separator and the field. Its caret
//!   blinks with bit 4 of the frame counter, or holds for 25 visits after an
//!   edit.
//! - 45d930 draws the field text before and after the cursor and places a
//!   two-column caret at the cursor's x.
use super::ui;
use w2_sim::fixed_word::fixed_mul;

pub(super) const LINES: i32 = 5;
pub(super) const LINE_PITCH: i32 = 12;
pub(super) const WIDTH: i32 = 640;
pub(super) const HEIGHT: i32 = LINES * LINE_PITCH + 16;
const STATUS_COLUMN: i32 = 120;
/// 446360: the separator above the field, the field origin and the bottom
/// border row.
pub(super) const SEPARATOR: i32 = LINES * LINE_PITCH + 1;
pub(super) const FIELD: [i32; 2] = [2, LINES * LINE_PITCH + 2];
pub(super) const BOTTOM_BORDER: i32 = LINES * LINE_PITCH + 14;
/// 4403e0 gives the field the selector-8 font (`smlwht2`), 12 rows and 70
/// characters.
pub(super) const FIELD_FONT: u8 = 8;
const EDIT_HOLD: i32 = 25;

/// 446e30: step toward `target` by `|delta x 0x1999|` (16.16), at least
/// `minimum`, and land on it once the remaining distance is no larger.
pub(super) fn ease(value: i32, target: i32, minimum: i32) -> i32 {
    let delta = target.wrapping_sub(value);
    let step = fixed_mul(delta, 0x1999).wrapping_abs().max(minimum);
    if step < delta.wrapping_abs() {
        if target < value {
            value.wrapping_sub(step)
        } else {
            value.wrapping_add(step)
        }
    } else {
        target
    }
}

/// 4403e0: the chat area beside the machine-status columns.
pub(super) fn chat_width(machines: i32) -> Option<i32> {
    (machines >= 2).then(|| {
        let columns = (machines - 2) / (LINES + 1) + 1;
        WIDTH - columns * STATUS_COLUMN
    })
}

/// The panel words 1f8 (slide), 23c (message hold), 240 (message notice)
/// and 244 (edit hold).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PanelMotion {
    pub(super) slide: i32,
    pub(super) hold: i32,
    pub(super) notice: i32,
    pub(super) edit_hold: i32,
}

impl PanelMotion {
    /// One committed work visit: 442ef0's edit-hold countdown and its
    /// inlined 443220.
    pub(super) fn work_visit(&mut self, composing: bool) {
        self.edit_hold = (self.edit_hold - 1).max(0);
        self.slide = ease(self.slide, if composing { 0x10000 } else { 0 }, 0x1333);
        if self.hold != 0 {
            self.hold -= 1;
        }
        let notice = if !composing && self.hold != 0 {
            0x10000
        } else {
            0
        };
        self.notice = ease(self.notice, notice, 0xccc);
    }

    /// 443ea0's chat key clears the message hold. 445430, which sets it to
    /// 150 visits for a newly shown message, is not ported.
    pub(super) fn chat_key(&mut self) {
        self.hold = 0;
    }

    /// 446360 holds the caret for 25 visits after a field change.
    pub(super) fn edited(&mut self) {
        self.edit_hold = EDIT_HOLD;
    }

    /// 446630: the panel's visible bottom rows. The slide times the image
    /// height has bit 16 cleared before the shift, so only even counts show.
    pub(super) fn visible_rows(self) -> i32 {
        (self.slide.wrapping_mul(HEIGHT) & !0x10000) >> 16
    }

    /// 446360: an active field shows its caret on odd sixteenths of the frame
    /// counter, or throughout an edit hold.
    pub(super) fn caret_visible(self, active: bool, frame: i32) -> bool {
        active && ((frame / 16) & 1 != 0 || self.edit_hold != 0)
    }
}

/// 45d930's placement of the text before and after the cursor and its caret,
/// in field pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FieldLayout {
    /// The suffix starts at the prefix width; the caret takes this column
    /// and the next one, over rows `1..height - 1`.
    pub(super) caret_x: i32,
    pub(super) width: i32,
}

pub(super) fn field_layout(prefix_width: i32, suffix_width: i32) -> FieldLayout {
    FieldLayout {
        caret_x: prefix_width,
        width: prefix_width + suffix_width + 2,
    }
}

/// The longest catch-up after a stalled frame; the panel settles well within
/// it from either end.
const MAX_CATCH_UP_VISITS: u64 = 64;

impl super::DesktopShell {
    /// The network match's chat: the original top panel, stepped once per
    /// committed work visit and drawn while it is open or still sliding.
    pub(super) fn classic_chat_panel(&mut self, ui: &mut ui::Ui) {
        let composing = self.game_input.classic_ui.chat;
        if let Some(tick) = self.classic_committed_tick() {
            let state = &mut self.game_input.classic_ui;
            let last = state.panel_tick.unwrap_or(tick);
            for _ in 0..tick.saturating_sub(last).min(MAX_CATCH_UP_VISITS) {
                state.panel.work_visit(composing);
            }
            state.panel_tick = Some(tick);
        }
        let motion = self.game_input.classic_ui.panel;
        let rows = motion.visible_rows();
        if rows == 0 && !composing {
            return;
        }
        let (lines, labels) = self.classic_chat_lines();
        let chat = chat_width(labels.len() as i32 + 1).unwrap_or(WIDTH - 120);
        // 446630 queues the image so that only its bottom `rows` rows fall
        // inside the match surface, which starts at the viewport top.
        let viewport = ui.ctx().content_rect();
        let surface = ui::pos2(viewport.center().x - WIDTH as f32 / 2.0, viewport.top());
        let origin = surface + ui::vec2(0.0, (rows - HEIGHT) as f32);
        let at = |x: i32, y: i32, width: i32, height: i32| {
            ui::Rect::from_min_size(
                origin + ui::vec2(x as f32, y as f32),
                ui::vec2(width as f32, height as f32),
            )
        };
        let panel = at(0, 0, WIDTH, HEIGHT);
        let id = ui::Id::new("classic179-chat-panel");
        let layer = ui::LayerId::new(ui::Order::Foreground, id);
        ui.ctx().register_floating_area(layer, panel);
        let mut panel_ui = ui::Ui::new(
            ui.ctx().clone(),
            id,
            ui::UiBuilder::new().max_rect(panel).layer_id(layer),
        );
        panel_ui.set_enabled(ui.is_enabled());
        panel_ui.set_clip_rect(ui::Rect::from_min_max(
            surface,
            surface + ui::vec2(WIDTH as f32, rows as f32),
        ));
        // 446360's border spans and field separator, in scene colour 9, which
        // 448bb0 interns as white.
        let white = ui::Color32::WHITE;
        for rect in [
            at(0, 0, WIDTH, 1),
            at(0, BOTTOM_BORDER, WIDTH, 1),
            at(0, 0, 1, HEIGHT - 1),
            at(WIDTH - 1, 0, 1, HEIGHT - 1),
            at(0, SEPARATOR, chat, 1),
        ] {
            panel_ui.painter().rect_filled(rect, 0.0, white);
        }
        // 443330 keeps the five newest lines, oldest at the top, at x 2.
        let shown = lines.iter().rev().take(LINES as usize).rev();
        let first = LINES - lines.len().min(LINES as usize) as i32;
        for (row, line) in (first..).zip(shown) {
            panel_ui.put(
                at(2, 1 + row * LINE_PITCH, chat - 4, LINE_PITCH),
                ui::Label::new(super::chat_text(line).size(LINE_PITCH as f32 - 1.0)).truncate(),
            );
        }
        for (row, label) in labels.iter().enumerate() {
            panel_ui.put(
                at(
                    chat + 2,
                    1 + row as i32 * LINE_PITCH,
                    WIDTH - chat - 4,
                    LINE_PITCH,
                ),
                ui::Label::new(ui::RichText::new(label).size(LINE_PITCH as f32 - 1.0)).truncate(),
            );
        }
        // The invisible editor stays at the open field's place on screen, so
        // its focus and IME position never depend on the slide.
        let edit = ui::Rect::from_min_size(
            surface + ui::vec2(FIELD[0] as f32, FIELD[1] as f32),
            ui::vec2((chat - 4) as f32, LINE_PITCH as f32),
        );
        let field = at(FIELD[0], FIELD[1], chat - 4, LINE_PITCH);
        self.classic_chat_field(ui, edit, &panel_ui, field, motion);
    }

    /// The editable field: an invisible text editor keeps input, IME and
    /// accessibility, and the original 45d930 field is drawn over it.
    fn classic_chat_field(
        &mut self,
        ui: &mut ui::Ui,
        edit_rect: ui::Rect,
        panel: &ui::Ui,
        field: ui::Rect,
        motion: PanelMotion,
    ) {
        let opening = std::mem::take(&mut self.game_input.classic_ui.opening);
        let composing = self.game_input.classic_ui.chat;
        let before = self.game_input.classic_ui.chat_draft.clone();
        let prefills = self.game_input.classic_ui.chat_prefills;
        let mut submit = false;
        let mut focused = false;
        let mut cursor = None;
        if composing {
            let previous = ui.visuals().clone();
            let visuals = ui.visuals_mut();
            visuals.override_text_color = Some(ui::Color32::TRANSPARENT);
            visuals.selection.bg_fill = ui::Color32::TRANSPARENT;
            visuals.selection.stroke.color = ui::Color32::TRANSPARENT;
            //The original editor's 70 narrow bytes; admission below
            //keeps every character a single Windows-1252 byte.
            let edit = ui.put(
                edit_rect,
                ui::TextEdit::singleline(&mut self.game_input.classic_ui.chat_draft)
                    .char_limit(crate::network_chat::CHAT_DRAFT_BYTES)
                    .frame(false)
                    .hint_text("Chat draft")
                    .id_salt(("classic-chat-draft", prefills)),
            );
            *ui.visuals_mut() = previous;
            if opening {
                edit.request_focus();
            }
            focused = edit.has_focus();
            submit = focused && ui.input(|input| input.key_pressed(ui::Key::Enter));
            cursor = ui::TextEdit::cursor_byte(ui.ctx(), edit.id);
        }
        let draft = &mut self.game_input.classic_ui.chat_draft;
        let admitted = crate::network_chat::admit_chat_draft(draft);
        if admitted != *draft {
            *draft = admitted;
        }
        let after = draft.chars().count();
        if *draft != before {
            self.game_input.classic_ui.panel.edited();
        }
        let keys = std::mem::take(&mut self.game_input.classic_ui.chat_keys);
        if let Some(cue) = crate::network_chat::chat_editor_cue(
            &keys,
            after > before.chars().count(),
            after < before.chars().count(),
        ) {
            self.presentation_effect(cue.words());
        }
        self.game_input.classic_ui.chat_focused = focused;
        // 45d930: the text before the cursor, the rest at its width, and a
        // two-column caret at the cursor over rows 1..height - 1.
        let draft = self.game_input.classic_ui.chat_draft.clone();
        let split = cursor
            .filter(|at| draft.is_char_boundary(*at))
            .unwrap_or(draft.len());
        let encode = |text: &str| w2_formats::legacy_text::encode_windows1252(text).ok();
        if let (Some(prefix), Some(suffix)) = (encode(&draft[..split]), encode(&draft[split..])) {
            let painter = panel.painter().clone();
            let paint = |text: &[u8], x: f32| {
                if text.is_empty() {
                    return 0;
                }
                self.classic_chat_paint(&painter, FIELD_FONT, text, field.min + ui::vec2(x, 0.0))
                    .map_or(0, |rect| rect.width().round() as i32)
            };
            let prefix_width = paint(&prefix, 0.0);
            let suffix_width = paint(&suffix, prefix_width as f32);
            let layout = field_layout(prefix_width, suffix_width);
            let frame = self.game_input.classic_ui.panel_tick.unwrap_or(0) as i32;
            if motion.caret_visible(focused, frame) {
                for column in [layout.caret_x, layout.caret_x + 1] {
                    painter.rect_filled(
                        ui::Rect::from_min_size(
                            field.min + ui::vec2(column as f32, 1.0),
                            ui::vec2(1.0, (LINE_PITCH - 2) as f32),
                        ),
                        0.0,
                        ui::Color32::WHITE,
                    );
                }
            }
        }
        if submit && !self.game_input.classic_ui.chat_draft.trim().is_empty() {
            let line = std::mem::take(&mut self.game_input.classic_ui.chat_draft);
            if let Err(error) = self.classic_chat_send(&line) {
                self.game_input.message = error;
            }
        }
    }
}
