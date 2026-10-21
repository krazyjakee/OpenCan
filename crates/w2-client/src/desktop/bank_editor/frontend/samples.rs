//! Original BankEditor owner-draw sample rows (BankEditor.exe DrawItem 0x4016e0).
//! Selected rows fill yellow with red text; other rows fill black with cyan
//! text. The left sixth holds the user-sound indicator, the middle four sixths
//! the name and the right sixth the rounded "%dk" size, all left aligned.
use super::*;
use crate::bank_library::{Sound, UserBank};
use w2_assets::NativeDirectory;

/// Reference row density: LBS_OWNERDRAWFIXED with the 8-point dialog font.
pub(super) const ROW_HEIGHT: f32 = 16.0;
const BLACK: ui::Color32 = ui::Color32::BLACK;
const CYAN: ui::Color32 = ui::Color32::from_rgb(0, 255, 255);
const YELLOW: ui::Color32 = ui::Color32::from_rgb(255, 255, 0);
const RED: ui::Color32 = ui::Color32::from_rgb(255, 0, 0);
const BLUE: ui::Color32 = ui::Color32::from_rgb(0, 0, 255);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SampleRow {
    pub(super) index: usize,
    pub(super) name: String,
    /// Original sample flag +0x14: a user file replaced the default sound.
    pub(super) user: bool,
    /// Sample bytes; None when the sound is missing or its file is unindexed.
    pub(super) bytes: Option<u64>,
}

impl SampleRow {
    pub(super) fn collect(bank: &UserBank, source: Option<&NativeDirectory>) -> Vec<Self> {
        bank.phrases()
            .iter()
            .enumerate()
            .map(|(index, phrase)| {
                let sound = bank.sound(phrase.kind, &phrase.filename);
                let bytes = match sound {
                    Some(Sound::User(bytes)) => Some(bytes.len() as u64),
                    Some(Sound::Original(path)) => source
                        .and_then(|source| source.info(path.as_str()).ok())
                        .map(|info| info.bytes),
                    Some(Sound::Missing) | None => None,
                };
                Self {
                    index,
                    name: phrase.name.clone(),
                    user: matches!(sound, Some(Sound::User(_))),
                    bytes,
                }
            })
            .collect()
    }

    /// Non-colour state for assistive technology.
    fn description(&self) -> String {
        let source = if self.user {
            "User sound"
        } else {
            "Default sound"
        };
        match self.bytes {
            Some(bytes) => format!("{source}, {}", size_label(bytes)),
            None => format!("{source}, file unavailable"),
        }
    }
}

/// 0x401a40(bytes, 1024): the quotient rounds up only above half a kilobyte.
pub(super) fn size_label(bytes: u64) -> String {
    let (kilobytes, remainder) = (bytes / 1024, bytes % 1024);
    format!("{}k", kilobytes + u64::from(remainder > 512))
}

/// Integer DeflateRect splits of the item width (x*5/6 and x/6 truncate).
pub(super) fn columns(row: ui::Rect) -> [ui::Rect; 3] {
    let width = row.width().round() as i32;
    let fifth = (width * 5 / 6) as f32;
    let sixth = (width / 6) as f32;
    let indicator = ui::Rect::from_min_max(row.min, ui::pos2(row.max.x - fifth, row.max.y))
        .shrink2(ui::vec2(6.0, 3.0));
    let name = ui::Rect::from_min_max(
        ui::pos2(row.min.x + sixth, row.min.y),
        ui::pos2(row.max.x - sixth, row.max.y),
    );
    let size = ui::Rect::from_min_max(ui::pos2(row.min.x + fifth, row.min.y), row.max);
    [indicator, name, size]
}

pub(super) fn row(
    ui: &mut ui::Ui,
    sample: &SampleRow,
    selected: bool,
    enabled: bool,
) -> ui::Response {
    let (_, rect) = ui.allocate_space(ui::vec2(ui.available_width(), ROW_HEIGHT));
    let id = ui.make_persistent_id(("original-bank-sample", sample.index));
    let mut cell = ui.new_child(ui::UiBuilder::new().id(id).max_rect(rect));
    cell.set_enabled(enabled);
    let response = cell.interact(rect, id, ui::Sense::click());
    let enabled = response.enabled();
    let accessible_selection = selected
        && crate::ui_display::Comfort::current(ui.ctx())
            .unwrap_or_default()
            .high_contrast;
    let (fill, ink) = if accessible_selection {
        let palette = controls::classic_selection(ui);
        (palette.bg_fill, palette.stroke.color)
    } else if selected {
        (YELLOW, RED)
    } else {
        (BLACK, CYAN)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, fill);
    if accessible_selection {
        painter.rect_stroke(rect, 0.0, ui::Stroke::new(2.0, ink), ui::StrokeKind::Inside);
    }
    let [indicator, name, size] = columns(rect);
    if sample.user {
        painter.rect_filled(indicator, 0.0, BLUE);
        painter.rect_stroke(
            indicator,
            0.0,
            ui::Stroke::new(1.0, ui::Color32::WHITE),
            ui::StrokeKind::Inside,
        );
    }
    let font = ui::TextStyle::Body.resolve(ui.style());
    painter.with_clip_rect(name).text(
        ui::pos2(name.min.x, name.center().y),
        ui::Align2::LEFT_CENTER,
        &sample.name,
        font.clone(),
        ink,
    );
    if let Some(bytes) = sample.bytes {
        painter.with_clip_rect(size).text(
            ui::pos2(size.min.x, size.center().y),
            ui::Align2::LEFT_CENTER,
            size_label(bytes),
            font,
            ink,
        );
    }
    let description = sample.description();
    response.widget_info(|| {
        ui::WidgetInfo::selected(ui::WidgetType::Button, enabled, selected, &sample.name)
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(description.clone());
    });
    controls::selection_semantics(ui, &response, selected, false);
    controls::selection_focus(ui, &response, selected);
    response
        .on_hover_text(&sample.name)
        .on_disabled_hover_text(&sample.name)
}

/// 0x4019d0: the sorted owner-draw list orders rows by byte-wise name
/// comparison (stable for equal names, so catalogue order breaks ties).
pub(super) fn sort_rows(rows: &mut [SampleRow]) {
    rows.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
}

/// The system double-click interval (500 ms by default).
const DOUBLE_CLICK_SECONDS: f64 = 0.5;

/// Record a click on a row; `true` when it completes a double-click on the
/// same row within the interval.
pub(super) fn double_click(ui: &ui::Ui, index: usize) -> bool {
    let key = ui::Id::new("original-bank-last-click");
    let now = ui.input(|input| input.time);
    let last = ui.ctx().data(|data| data.get_temp::<(usize, f64)>(key));
    let double = last.is_some_and(|(row, at)| row == index && now - at <= DOUBLE_CLICK_SECONDS);
    ui.ctx().data_mut(|data| {
        if double {
            data.remove::<(usize, f64)>(key);
        } else {
            data.insert_temp(key, (index, now));
        }
    });
    double
}
