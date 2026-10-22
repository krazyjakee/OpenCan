//! Dialog200's weapon list and selected original4900..4937 field pages.

use super::*;

// Present controls in each saved template. Runtime42fd90 visits ascending
// base IDs; template item order is not the display or keyboard order.
const ROW_FIELDS: [&[u8]; 38] = [
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 13],
    &[0, 1, 2, 5, 7, 8, 9, 10, 11, 12],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 13, 19],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 13, 15, 16, 17, 18, 19],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 13, 15, 16, 17, 18, 19],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 13, 19],
    &[0, 1, 2, 5, 7, 8, 9, 10, 11, 12, 15, 16, 17, 18, 19],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 20, 21, 22],
    &[0, 1, 2, 3, 5, 7, 6, 34, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 6, 34, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 6, 34, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 6, 34, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 23, 24, 26, 25],
    &[0, 1, 2, 3, 5, 7, 28, 29, 30, 27],
    &[0, 1, 3, 5, 7, 23, 24, 25, 31, 8],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 19],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 19, 16, 17, 18],
    &[0, 1, 2, 5, 7, 9, 10, 32, 33],
    &[0, 1, 2, 5, 7, 9, 10, 11, 12, 32, 33],
    &[0, 1, 2, 5, 7, 9, 10, 20, 21, 22, 32, 33],
    &[0, 1, 2, 5, 7, 9, 10, 32, 33],
    &[0, 1, 2, 5, 7],
    &[0, 1, 2, 3, 5, 7, 23, 24, 25, 31],
    &[0, 1, 2, 3, 5, 7, 23, 25],
    &[0, 1, 2, 3, 5, 7, 23, 24, 25],
    &[0, 1, 2, 5, 7],
    &[0, 1, 2, 3, 5, 7],
    &[0, 1, 2, 3, 5, 7],
    &[0, 1, 2, 3, 5, 7, 13],
    &[0, 1, 2, 3, 5, 7, 19, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 19, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 13, 15, 16, 17, 18],
    &[0, 1, 2, 3, 5, 7, 23, 24, 25, 31],
    &[0, 1, 2, 5, 7, 8, 9, 10, 11, 12],
    &[0, 1, 2, 3, 5, 7, 19, 8, 9, 10],
    &[0, 1, 2, 3, 5, 7, 8, 9, 10, 13, 15, 16, 17, 18],
];

pub(super) fn weapon_name(row: WeaponRowId) -> String {
    w2_formats::game_weapon_dispatch::GameWeaponId::from_wep_row(row)
        .metadata()
        .long_label
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Unidentified weapon {}", row.index() + 1))
}

#[derive(Clone, Debug)]
struct FieldPlacement {
    word: u8,
    label: ui::Rect,
    input: ui::Rect,
    readout: Option<ui::Rect>,
}

/// The words a weapon page shows, in the original's ascending display order:
/// the saved template's controls, or the recorded per-row fallback.
pub(super) fn page_words(
    row: WeaponRowId,
    template: Option<&crate::frontend_menu::DialogTemplate>,
) -> Vec<u8> {
    let mut words = if let Some(template) = template {
        weapon_controls()
            .filter(|control| template.controls.contains_key(&u32::from(control.base_id)))
            .map(|control| control.word.index() as u8)
            .collect::<Vec<_>>()
    } else {
        ROW_FIELDS[row.index()].to_vec()
    };
    words.sort_unstable();
    words
}

/// Cached42fd90 and the captured408fd0/408d10/408d30 helpers. Dimensions
/// originate in mapped template controls; the constants between them are
/// literal pixels. Keep the font-dependent mapping separate from the algorithm.
fn page_layout(
    row: WeaponRowId,
    du: ui::Vec2,
    template: Option<&crate::frontend_menu::DialogTemplate>,
) -> Result<(Vec<FieldPlacement>, f32), String> {
    let words = page_words(row, template);
    let mut y = 7.0;
    let mut result = Vec::with_capacity(words.len());
    for word in words {
        let base = 5000 + u16::from(word) * 5;
        let control = weapon_controls()
            .find(|control| control.base_id == base)
            .expect("recorded control");
        let declared_size = |id: u16, fallback: ui::Vec2| -> Result<ui::Vec2, String> {
            let Some(template) = template else {
                return Ok(if du == ui::vec2(1.5, 1.625) {
                    crate::desktop::frontend_ui::dialog_geometry::rect(
                        ui::Pos2::ZERO,
                        [0, 0, fallback.x as i32, fallback.y as i32],
                    )
                    .size()
                } else {
                    fallback * du
                });
            };
            let rect = template.controls.get(&u32::from(id)).ok_or("Original weapon template is missing a required field control. Retry artwork import.")?;
            if rect.width <= 0 || rect.height <= 0 {
                return Err("Original weapon template has an unsupported field size.".to_owned());
            }
            if du == ui::vec2(1.5, 1.625) {
                return Ok(crate::desktop::frontend_ui::dialog_geometry::rect(
                    ui::Pos2::ZERO,
                    [0, 0, i32::from(rect.width), i32::from(rect.height)],
                )
                .size());
            }
            Ok(ui::vec2(
                f32::from(rect.width) * du.x,
                f32::from(rect.height) * du.y,
            ))
        };
        let checkbox = if let Some(template) = template {
            let label = template
                .controls
                .get(&u32::from(base))
                .expect("selected template field");
            let input = template.controls.get(&u32::from(base + 1)).ok_or(
                "Original weapon template is missing a field input. Retry artwork import.",
            )?;
            // Cached42fe9a compares the mapped top coordinates. No inferred
            // boolean encoding or trackbar-to-checkbox conversion follows.
            let checkbox = label.y == input.y;
            if checkbox != control.editor_range.is_none() {
                return Err(
                    "Original weapon template uses an unsupported control arrangement.".to_owned(),
                );
            }
            checkbox
        } else {
            control.editor_range.is_none()
        };
        let label_size = declared_size(base, ui::vec2(122.0, 8.0))?;
        let input_size = declared_size(
            base + 1,
            if checkbox {
                ui::vec2(16.0, 8.0)
            } else {
                ui::vec2(162.0, 22.0)
            },
        )?;
        let readout_size = if checkbox {
            None
        } else {
            Some(declared_size(base + 2, ui::vec2(50.0, 8.0))?)
        };
        let field = if checkbox {
            FieldPlacement {
                word,
                label: ui::Rect::from_min_size(ui::pos2(39.0, y + 4.0), label_size),
                input: ui::Rect::from_min_size(ui::pos2(7.0, y + 4.0), input_size),
                readout: None,
            }
        } else {
            FieldPlacement {
                word,
                label: ui::Rect::from_min_size(ui::pos2(7.0, y), label_size),
                input: ui::Rect::from_min_size(ui::pos2(7.0, y + 16.0), input_size),
                readout: Some(ui::Rect::from_min_size(
                    ui::pos2(input_size.x + 16.0, y + 20.0),
                    readout_size.expect("slider readout"),
                )),
            }
        };
        y += if checkbox {
            2.0 * input_size.y
        } else {
            input_size.y + readout_size.expect("slider readout").y + 4.0
        };
        result.push(field);
    }
    Ok((result, y + 16.0))
}

pub(super) fn readout(
    panel: &crate::desktop::frontend_ui::MenuPanel,
    input: u16,
    value: i32,
) -> String {
    let special = match (input, value) {
        (5001, 10) => Some(4950),
        (5011, 10) => Some(4951),
        (5011, 0) => Some(99),
        _ => None,
    };
    if let Some(text) = special.and_then(|id| panel.original_string(id)) {
        return text.to_owned();
    }
    if input == 5041
        && let Some(unit) = panel.original_string(if value == 1 { 194 } else { 190 })
    {
        // The captured instructions load this unit into the second CString
        // and append it to the decimal value, unlike the stock substitutions.
        return format!("{value} {unit}");
    }
    if [5056, 5061, 5151, 5156].contains(&input)
        && let Some(unit) = panel.original_string(if value == 1000 { 192 } else { 188 })
    {
        return format!(
            "{value}.{remainder:02} {unit}",
            value = value / 1000,
            remainder = value % 1000
        );
    }
    if let Some(units) = panel.original_readout_units() {
        if [
            5036, 5046, 5051, 5066, 5081, 5101, 5106, 5111, 5116, 5131, 5141,
        ]
        .contains(&input)
        {
            return format!("{value} {}", units.percent);
        }
        if [5086, 5121, 5171].contains(&input) {
            return format!("{value} {}", units.angle);
        }
        // Cached227 also supplies the original numeric format's trailing space.
        return format!("{value} ");
    }
    // An older cache lacks unit data. Retain a truthful raw numeric readout,
    // never a guessed localized suffix or normalized imported word.
    value.to_string()
}

impl DesktopShell {
    pub(super) fn original_weapon_page(
        &mut self,
        ui: &mut ui::Ui,
        geometry: &crate::desktop::frontend_ui::dialog_geometry::Layout,
    ) {
        geometry.apply_font(ui);
        let list_frame = geometry.control(2014, [13, 10, 126, 150]);
        let list = list_frame.shrink(2.0);
        controls::bevel(ui.painter(), list_frame, true, Some(ui::Color32::WHITE));
        geometry.capture(ui, 2014, |ui| {
            controls::at(ui, list, "original-weapon-list", |ui| {
                ui::ScrollArea::vertical()
                    .animated(false)
                    .scroll_bar_width(16.0)
                    .scroll_bar_visibility(ui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .auto_shrink([false, false])
                    .max_height(list.height())
                    .id_salt("original-weapon-list-scroll")
                    .show(ui, |ui| {
                        ui.add_enabled_ui(!self.worker.busy(), |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let mut rows = Vec::new();
                            for row in WeaponRowId::iter() {
                                let label = self
                                    .menu_panel
                                    .original_string(4900 + row.index() as u16)
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| weapon_name(row));
                                let response = dialog_layout::weapon_row(
                                    ui,
                                    row.index(),
                                    &label,
                                    self.weapon_row == row.index(),
                                );
                                track(&response, &mut self.scheme_panel);
                                if response.clicked() {
                                    self.weapon_row = row.index();
                                }
                                rows.push(response);
                            }
                            if let Some(index) = controls::list_navigation(ui, &rows) {
                                self.weapon_row = index;
                            }
                            for (index, row) in rows.iter().enumerate() {
                                controls::selection_semantics(
                                    ui,
                                    row,
                                    self.weapon_row == index,
                                    false,
                                );
                            }
                            controls::list_semantics(ui, "Weapons", &rows, false);
                        });
                    });
            })
        });
        let fields = geometry.control(1004, [155, 14, 242, 157]);
        controls::bevel(
            ui.painter(),
            geometry.item(3, [150, 6, 253, 170]).shrink(1.0),
            true,
            None,
        );
        controls::bevel(
            ui.painter(),
            geometry.item(1, [153, 12, 247, 161]),
            true,
            Some(controls::GRAY),
        );
        geometry.capture(ui,1004,|ui|controls::at(ui, fields, "original-weapon-fields", |ui| {
            ui::ScrollArea::vertical().scroll_bar_width(16.0).auto_shrink([false, false]).max_height(fields.height())
                .id_salt(("original-weapon-field-scroll", self.weapon_row)).show(ui, |ui| {
                    let Some(row) = WeaponRowId::new(self.weapon_row).ok() else { return; };
                    if self.weapon_editor.is_none() {
                        ui.label("Choose a supplied or saved weapon scheme to begin."); return;
                    }
                    // The stack retains its recovered literal pixel offsets.
                    // Only the admitted MS Sans Serif8 declaration uses the
                    // calibrated6x13 dialog units. Other supplied declarations
                    // retain the existing compatibility layout, not a GDI claim.
                    let template = self.menu_panel.original_template(4900 + row.index() as u16);
                    if template.is_none() {
                        controls::status(ui, "Original weapon-page resources are missing from this import. Reimport frontend artwork or supply an updated data-only bundle in Settings. Your edits are retained.");
                    }
                    let calibrated = template.is_none_or(|template| template.font.as_ref().is_some_and(|font|
                        font.point_size == 8 && font.typeface.eq_ignore_ascii_case("MS Sans Serif")
                            && font.weight.is_none_or(|weight| matches!(weight,0 | 400))
                            && font.italic.is_none_or(|italic| italic == 0)
                            && font.charset.is_none_or(|charset| matches!(charset,0 | 1))));
                    let du = if calibrated { ui::vec2(1.5, 1.625) } else { ui::vec2(1.5, 1.5) };
                    let field_geometry=crate::desktop::frontend_ui::dialog_geometry::Layout::new(&self.menu_panel,4900+row.index() as u16,ui.cursor().min);
                    field_geometry.apply_font(ui);
                    let page_origin = ui.cursor().min;
                    let (placements, height) = match page_layout(row, du, template) {
                        Ok(layout) => layout,
                        Err(error) => { controls::status(ui, &error); return; },
                    };
                    ui.allocate_space(ui::vec2(fields.width() - 16.0, height));
                    for field in placements {
                        let word = WeaponWordId::new(usize::from(field.word)).expect("recorded original field");
                        let control = weapon_controls().find(|control| control.word == word).expect("recorded original control");
                        let name = self.menu_panel.original_string(control.base_id)
                            .map(str::to_owned).unwrap_or_else(|| weapon_setting_label(control.field).to_owned());
                        // A late same-source resource import can remove the
                        // missing-template notice or change preceding fields.
                        // Native input IDs must still identify this row/word.
                        ui.scope_builder(ui::UiBuilder::new().id(ui.id().with(("original-weapon-field", row.index(), control.input_id))), |ui| {
                            let raw = self.weapon_editor.as_ref().unwrap().working().word(row, word);
                            let label = controls::label(ui, field.label.translate(page_origin.to_vec2()), &name);
                            if let Some(range) = control.editor_range {
                                let mut value = raw as i32;
                                let input = field.input.translate(page_origin.to_vec2());
                                // Keep the native slider owner independent of
                                // preceding notices and of put's justified Ui.
                                // A template adoption can shrink this rectangle
                                // after a drag without retaining the old width.
                                let response = ui.scope_builder(ui::UiBuilder::new()
                                    .id(ui.id().with("slider-input")).max_rect(input)
                                    .layout(ui::Layout::left_to_right(ui::Align::Center)), |ui| {
                                    ui.set_clip_rect(input.intersect(ui.clip_rect()));
                                    ui.spacing_mut().slider_width = input.width();
                                    ui.add_enabled(!self.worker.busy(), ui::Slider::new(&mut value, range.minimum..=range.maximum)
                                        .clamping(ui::SliderClamping::Edits).show_value(false))
                                }).inner.labelled_by(label.id);
                                let readout = readout(&self.menu_panel, control.input_id, value);
                                controls::label(ui, field.readout.expect("slider readout").translate(page_origin.to_vec2()), &readout);
                                track_label(ui, &response, &label, &mut self.scheme_panel);
                                response.widget_info(|| {
                                    let mut info = ui::WidgetInfo::slider(response.enabled(), f64::from(value), &name);
                                    info.current_text_value = Some(readout.clone()); info
                                });
                                controls::control_hint(ui, &response, &self.menu_panel, control.input_id);
                                controls::focus(ui, &response);
                                if response.changed() && let Err(error) = self.weapon_editor.as_mut().unwrap().edit_control(row, control.input_id, value) {
                                    self.data_message = error;
                                }
                            } else {
                                // 430388/4304aa transfer these words unchanged
                                // through BM_SETCHECK/BM_GETCHECK. The supplied
                                // BUTTON class/style determines automatic cycles.
                                let states = template.map_or(Some(2), |template|
                                    template.automatic_check_states.get(&u32::from(control.input_id)).copied());
                                let mut value = raw;
                                if let Some(states) = states.filter(|states| raw < u32::from(*states)) {
                                    let semantic_name = if self.menu_panel.original_string(control.base_id).is_some() {
                                        name.clone()
                                    } else { format!("{name} word{}", word.index()) };
                                    let response = controls::checkbox(ui, field.input.translate(page_origin.to_vec2()),
                                        &semantic_name, &mut value, states, !self.worker.busy());
                                    controls::control_hint(ui, &response, &self.menu_panel, control.input_id);
                                    track_label(ui, &response, &label, &mut self.scheme_panel);
                                    if response.changed() && let Err(error) = self.weapon_editor.as_mut().unwrap().edit_words(&[(row, word, value)]) {
                                        self.data_message = error;
                                    }
                                    return;
                                }
                                // Preserve unsupported imported bits or manual
                                // button classes without passive coercion.
                                controls::label(ui, field.input.translate(page_origin.to_vec2()), "?")
                                    .on_hover_text("Imported checkbox state or button type is unsupported. Its raw bits remain editable at the right.");
                                let raw_rect = rect(page_origin, 259.0, field.input.top(), 102.0, 20.0);
                                let response = ui.add_enabled_ui(!self.worker.busy(), |ui| {
                                    ui.put(raw_rect, ui::DragValue::new(&mut value).hexadecimal(8, false, true))
                                }).inner.labelled_by(label.id);
                                track_label(ui, &response, &label, &mut self.scheme_panel);
                                response.widget_info(|| {
                                    let mut info = ui::WidgetInfo::drag_value(response.enabled(), f64::from(value));
                                    info.label = Some(format!("Checkbox word{} (raw bits)", word.index())); info
                                });
                                controls::control_hint(ui, &response, &self.menu_panel, control.input_id);
                                controls::focus(ui, &response);
                                if response.changed() && let Err(error) = self.weapon_editor.as_mut().unwrap().edit_words(&[(row, word, value)]) {
                                    self.data_message = error;
                                }
                            }
                        });
                    }
                    //42fd90 reorders these controls by ascending base ID.
                    //The parent200 group captures that runtime order rather
                    //than reintroducing the overlapping placeholder order.
                });
        }));
    }
}
