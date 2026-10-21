//! Dialog154's two-column group/field geometry, in original dialog units.

use super::*;

// Word order is the existing verified editor contract. Rectangles are from
// the saved English dialog154 resource, not inferred gameplay units.
#[derive(Clone, Copy)]
struct FieldUnits {
    input: [i32; 4],
    label: Option<[i32; 4]>,
    readout: Option<[i32; 4]>,
}

// Input, caption and readout are independent rectangles in dialog154.
// Combo heights describe only the closed control, not the dropdown list.
const FIELDS: [FieldUnits; 32] = [
    FieldUnits {
        input: [13, 188, 100, 19],
        label: Some([14, 178, 171, 8]),
        readout: Some([117, 194, 65, 8]),
    },
    FieldUnits {
        input: [13, 236, 100, 19],
        label: Some([14, 226, 171, 8]),
        readout: Some([117, 242, 65, 8]),
    },
    FieldUnits {
        input: [13, 267, 100, 19],
        label: Some([14, 258, 171, 8]),
        readout: Some([117, 273, 65, 8]),
    },
    FieldUnits {
        input: [13, 298, 100, 19],
        label: Some([14, 288, 171, 8]),
        readout: Some([117, 304, 65, 8]),
    },
    FieldUnits {
        input: [13, 384, 100, 19],
        label: Some([13, 375, 171, 8]),
        readout: Some([117, 391, 65, 8]),
    },
    FieldUnits {
        input: [13, 416, 100, 19],
        label: Some([13, 407, 171, 8]),
        readout: Some([117, 422, 65, 8]),
    },
    FieldUnits {
        input: [13, 440, 171, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [205, 406, 100, 19],
        label: Some([205, 396, 171, 8]),
        readout: Some([310, 412, 69, 8]),
    },
    FieldUnits {
        input: [205, 442, 94, 14],
        label: Some([205, 429, 168, 8]),
        readout: None,
    },
    FieldUnits {
        input: [205, 320, 100, 19],
        label: Some([205, 310, 171, 8]),
        readout: Some([310, 326, 69, 8]),
    },
    FieldUnits {
        input: [205, 351, 100, 19],
        label: Some([205, 341, 171, 8]),
        readout: Some([310, 356, 69, 8]),
    },
    FieldUnits {
        input: [205, 299, 170, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [205, 140, 100, 19],
        label: Some([205, 130, 171, 8]),
        readout: Some([310, 146, 69, 8]),
    },
    FieldUnits {
        input: [205, 108, 100, 19],
        label: Some([205, 98, 171, 8]),
        readout: Some([310, 114, 69, 8]),
    },
    FieldUnits {
        input: [14, 213, 170, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [205, 257, 100, 19],
        label: Some([205, 246, 166, 8]),
        readout: Some([310, 262, 69, 8]),
    },
    FieldUnits {
        input: [205, 229, 170, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [205, 59, 171, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [205, 48, 171, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [205, 28, 105, 14],
        label: Some([205, 17, 164, 8]),
        readout: None,
    },
    FieldUnits {
        input: [205, 70, 171, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [13, 332, 100, 19],
        label: Some([14, 322, 171, 8]),
        readout: Some([117, 338, 65, 8]),
    },
    FieldUnits {
        input: [14, 18, 172, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [13, 70, 100, 19],
        label: Some([14, 61, 172, 8]),
        readout: Some([117, 76, 65, 8]),
    },
    FieldUnits {
        input: [13, 101, 100, 19],
        label: Some([14, 91, 172, 8]),
        readout: Some([117, 107, 65, 8]),
    },
    FieldUnits {
        input: [13, 134, 100, 19],
        label: Some([14, 124, 172, 8]),
        readout: Some([117, 140, 65, 8]),
    },
    FieldUnits {
        input: [14, 48, 172, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [14, 33, 172, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [205, 172, 100, 19],
        label: Some([205, 161, 171, 8]),
        readout: Some([310, 178, 69, 8]),
    },
    FieldUnits {
        input: [205, 81, 171, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [205, 216, 170, 10],
        label: None,
        readout: None,
    },
    FieldUnits {
        input: [13, 453, 171, 10],
        label: None,
        readout: None,
    },
];

// Caption IDs from the retained154 template; checkbox captions use their
// input IDs.41edd0 imports each child's own resource string.
const CAPTIONS: [u16; 32] = [
    2031, 2034, 2037, 2040, 2046, 2050, 0, 2052, 2055, 2063, 2066, 0, 2076, 2071, 0, 2077, 0, 0, 0,
    2068, 0, 2083, 0, 2088, 2091, 2094, 0, 0, 2078, 0, 0, 0,
];

/// Dialog154's group boxes: units, caption ID and English fallback.
const GROUPS: [([i32; 4], u16, &str); 7] = [
    ([8, 6, 184, 154], 2086, "Weapons menu"),
    ([8, 165, 184, 194], 2244, "Timing"),
    ([8, 363, 184, 103], 2043, "Land mines"),
    ([199, 6, 184, 192], 2069, "General options"),
    ([199, 203, 184, 80], 2058, "Sudden death"),
    ([199, 288, 184, 88], 2061, "Action replays"),
    ([199, 380, 184, 86], 2051, "Environment"),
];

/// The option words inside each dialog154 group box, top to bottom, with
/// the group's caption ID and English fallback (the modern menu's layout).
pub(super) fn option_group_words() -> Vec<(u16, &'static str, Vec<usize>)> {
    GROUPS
        .iter()
        .map(|(units, id, fallback)| {
            let mut words: Vec<usize> = OPTION_CONTROLS
                .iter()
                .map(|control| control.word)
                .filter(|word| {
                    let [x, y, ..] = FIELDS[*word].input;
                    (units[0]..units[0] + units[2]).contains(&x)
                        && (units[1]..units[1] + units[3]).contains(&y)
                })
                .collect();
            words.sort_by_key(|word| {
                let field = FIELDS[*word];
                (
                    field.label.map_or(field.input[1], |label| label[1]),
                    field.input[0],
                )
            });
            (*id, *fallback, words)
        })
        .collect()
}

/// The resource string captioning `word` (checkboxes caption themselves).
pub(super) fn caption_id(word: usize, control_id: u16) -> u16 {
    if CAPTIONS[word] == 0 {
        control_id
    } else {
        CAPTIONS[word]
    }
}

///458284 formats the full signed value and chooses the original singular/
///plural resource. The external word remains presentation-only.
pub(super) fn option_readout(
    panel: &crate::desktop::frontend_ui::MenuPanel,
    control: u16,
    value: i32,
) -> String {
    if control == 0x8a2 && value == -1 {
        return panel.original_string(158).unwrap_or("-1").to_owned();
    }
    if matches!(control, 0x8a4 | 0x8b2 | 0x8b4) {
        return format!("{value} %");
    }
    let unit = match control {
        0x898 => Some(if value == 1 { 193 } else { 189 }),
        0x89a | 0x89c | 0x89e | 0x8b0 | 0x8a2 => Some(if value == 1 { 192 } else { 188 }),
        0x8a8 | 0x8b6 | 0x8b8 | 0x8ac => Some(if value == 1 { 194 } else { 190 }),
        0x8ae => Some(if value == 1 { 195 } else { 191 }),
        _ => None,
    };
    format!(
        "{value} {}",
        unit.and_then(|id| panel.original_string(id)).unwrap_or("")
    )
}

impl DesktopShell {
    pub(super) fn original_option_fields(&mut self, ui: &mut ui::Ui) {
        let declaration = crate::desktop::frontend_ui::dialog_geometry::Layout::new(
            &self.menu_panel,
            154,
            ui::Pos2::ZERO,
        );
        let (page, _) = ui.allocate_exact_size(declaration.size([386, 468]), ui::Sense::hover());
        let origin = page.min;
        let layout = crate::desktop::frontend_ui::dialog_geometry::Layout::new(
            &self.menu_panel,
            154,
            origin,
        );
        layout.apply_font(ui);
        for (units, id, fallback) in GROUPS {
            let title = self.menu_panel.original_string(id).unwrap_or(fallback);
            dialog_layout::group(ui, layout.control(u32::from(id), units), title);
        }
        for descriptor in OPTION_CONTROLS {
            let word = descriptor.word;
            let geometry = FIELDS[word];
            let input = if matches!(word, 8 | 19) {
                layout.closed_control(u32::from(descriptor.control_id), geometry.input, 14)
            } else {
                layout.control(u32::from(descriptor.control_id), geometry.input)
            };
            let caption = geometry
                .label
                .map(|units| layout.control(u32::from(CAPTIONS[word]), units));
            let caption_id = if CAPTIONS[word] == 0 {
                descriptor.control_id
            } else {
                CAPTIONS[word]
            };
            let translated = self
                .menu_panel
                .original_string(caption_id)
                .unwrap_or(OPTION_LABELS[word])
                .to_owned();
            let label = translated.as_str();
            let Some(mut value) = self
                .scheme_panel
                .options
                .as_ref()
                .and_then(|editor| editor.value(word))
            else {
                controls::label(ui, input, format!("{label}: unavailable in this profile"));
                continue;
            };
            let mut changed = false;
            let busy = self.worker.busy();
            if matches!(word, 8 | 19) {
                let title = controls::label(ui, caption.expect("choice caption"), label);
                controls::at(ui, input, ("original-option-choice", word), |ui| {
                    let selected = option_choice(word, value)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("{value} (custom)"));
                    let response = ui
                        .add_enabled_ui(!busy, |ui| {
                            ui::ComboBox::from_id_salt(descriptor.control_id)
                                .width(input.width())
                                .selected_text(&selected)
                                .show_ui(ui, |ui| {
                                    for candidate in descriptor.minimum..=descriptor.maximum {
                                        if let Some(label) = option_choice(word, candidate) {
                                            changed |= ui
                                                .selectable_value(&mut value, candidate, label)
                                                .changed();
                                        }
                                    }
                                })
                                .response
                        })
                        .inner
                        .labelled_by(title.id);
                    track_label(ui, &response, &title, &mut self.scheme_panel);
                    response.widget_info(|| {
                        let current = option_choice(word, value)
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("{value} (custom)"));
                        controls::choice_info(label, response.enabled(), &current)
                    });
                    layout.track(u32::from(descriptor.control_id), &response);
                    controls::control_hint(ui, &response, &self.menu_panel, descriptor.control_id);
                    controls::focus(ui, &response);
                });
            } else if descriptor.minimum == 0 && descriptor.maximum == 1 {
                controls::at(ui, input, ("original-option-toggle", word), |ui| {
                    ui.spacing_mut().interact_size.y = input.height();
                    ui.spacing_mut().icon_width = 13.0;
                    ui.spacing_mut().button_padding.y = 0.0;
                    // Outside-domain imported bits must survive display. An
                    // explicit numeric correction remains available here.
                    let response = if matches!(value, 0 | 1) {
                        let mut checked = value != 0;
                        let response = ui.add_enabled(
                            !busy,
                            ui::Checkbox::new(
                                &mut checked,
                                if word == 31
                                    && self.menu_panel.original_string(caption_id).is_none()
                                {
                                    "Oil drums"
                                } else {
                                    label
                                },
                            ),
                        );
                        if response.changed() {
                            value = i32::from(checked);
                            changed = true;
                        }
                        response
                    } else {
                        ui.horizontal(|ui| {
                            let title = ui.label(label);
                            let response = ui
                                .add_enabled(
                                    !busy,
                                    ui::DragValue::new(&mut value).clamp_existing_to_range(false),
                                )
                                .labelled_by(title.id);
                            changed = response.changed();
                            response
                        })
                        .inner
                    };
                    track(&response, &mut self.scheme_panel);
                    response.widget_info(|| {
                        if matches!(value, 0 | 1) {
                            ui::WidgetInfo::selected(
                                ui::WidgetType::Checkbox,
                                response.enabled(),
                                value != 0,
                                label,
                            )
                        } else {
                            let mut info =
                                ui::WidgetInfo::drag_value(response.enabled(), f64::from(value));
                            info.label = Some(label.to_owned());
                            info
                        }
                    });
                    layout.track(u32::from(descriptor.control_id), &response);
                    controls::control_hint(ui, &response, &self.menu_panel, descriptor.control_id);
                    controls::focus(ui, &response);
                });
            } else {
                let title = controls::label(ui, caption.expect("slider caption"), label);
                controls::at(ui, input, ("original-option-slider", word), |ui| {
                    ui.spacing_mut().slider_width = input.width();
                    ui.spacing_mut().interact_size.y = input.height();
                    let response = ui
                        .add_enabled(
                            !busy,
                            ui::Slider::new(&mut value, descriptor.minimum..=descriptor.maximum)
                                .clamping(ui::SliderClamping::Edits)
                                .show_value(false),
                        )
                        .labelled_by(title.id);
                    changed |= response.changed();
                    track_label(ui, &response, &title, &mut self.scheme_panel);
                    response.widget_info(|| {
                        let mut info =
                            ui::WidgetInfo::slider(response.enabled(), f64::from(value), label);
                        info.label = Some(label.to_owned());
                        info
                    });
                    layout.track(u32::from(descriptor.control_id), &response);
                    controls::control_hint(ui, &response, &self.menu_panel, descriptor.control_id);
                    controls::focus(ui, &response);
                });
                controls::at(
                    ui,
                    layout.control(
                        u32::from(descriptor.control_id) + 1,
                        geometry.readout.expect("slider readout"),
                    ),
                    ("original-option-value", word),
                    |ui| {
                        if (descriptor.minimum..=descriptor.maximum).contains(&value) {
                            let text =
                                option_readout(&self.menu_panel, descriptor.control_id, value);
                            let response = ui.add(ui::Label::new(&text));
                            ui.ctx().accesskit_node_builder(response.id, |node| {
                                node.set_label(format!("{label} value"));
                                node.set_value(text);
                            });
                            controls::control_hint(
                                ui,
                                &response,
                                &self.menu_panel,
                                descriptor.control_id,
                            );
                            return;
                        }
                        // Unsupported imported values retain the explicit numeric
                        // correction field; ordinary values use the native readout.
                        ui.spacing_mut().interact_size.y = 13.0;
                        ui.spacing_mut().button_padding.y = 0.0;
                        let response = ui
                            .add_enabled(
                                !busy,
                                ui::DragValue::new(&mut value).clamp_existing_to_range(false),
                            )
                            .labelled_by(title.id);
                        changed |= response.changed();
                        track_label(ui, &response, &title, &mut self.scheme_panel);
                        response.widget_info(|| {
                            let mut info =
                                ui::WidgetInfo::drag_value(response.enabled(), f64::from(value));
                            info.label = Some(format!("{label} value"));
                            info
                        });
                        layout.track(u32::from(descriptor.control_id) + 1, &response);
                        controls::control_hint(
                            ui,
                            &response,
                            &self.menu_panel,
                            descriptor.control_id,
                        );
                        controls::focus(ui, &response);
                    },
                );
            }
            if changed
                && let Err(error) = self
                    .scheme_panel
                    .options
                    .as_mut()
                    .expect("displayed option editor")
                    .edit(&[(word, value)])
            {
                self.data_message = error;
            }
        }
        layout.finish(ui);
    }
}

pub(super) fn option_choice(word: usize, value: i32) -> Option<&'static str> {
    if word == 31 {
        return match value {
            0 => Some("Mines"),
            1 => Some("Oil drums"),
            _ => None,
        };
    }
    crate::option_editor::choice_label(word, value)
}
