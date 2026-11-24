//! Terrain generation controls and shared terrain widget helpers.

use super::*;

impl DesktopShell {
    pub(super) fn terrain_generation_controls(&mut self, ui: &mut ui::Ui) {
        ui.heading("Generate terrain");
        ui.small("Imported landscapes do not contain their original source text. Code controls choose future generation; editing uses the retained drawing.");
        let old = self.terrain_panel.settings.clone();
        let old_code = self.terrain_panel.code.clone();
        let old_profile = self.terrain_panel.code_profile;
        let old_decor = self.terrain_panel.decoration.clone();
        terrain_code_profile(ui, &mut self.terrain_panel.code_profile);
        let label = ui.label(
            if self.terrain_panel.code_profile == TerrainCodeProfile::Numeric {
                "Numeric shape code"
            } else {
                "Landscape code"
            },
        );
        terrain_scroll(
            &ui.add(
                ui::TextEdit::singleline(&mut self.terrain_panel.code)
                    .id_salt("terrain-shape-code"),
            )
            .labelled_by(label.id),
        );
        if old_code != self.terrain_panel.code
            && self.terrain_panel.code_profile == TerrainCodeProfile::Canonical
        {
            self.terrain_panel.code_profile = TerrainCodeProfile::OriginalText;
        }
        ui.small("Original text keeps spaces and case, up to 32 encoded bytes; twelve hexadecimal characters restore shape and roughness. Select Windows-1252 for supported non-ASCII text. Decimal seed preserves the earlier numeric mode.");
        ui.horizontal_wrapped(|ui| {
            terrain_pick(
                ui,
                &mut self.terrain_panel.settings.kind,
                TerrainKind::Open,
                "Open terrain",
            );
            terrain_pick(
                ui,
                &mut self.terrain_panel.settings.kind,
                TerrainKind::Cavern,
                "Cavern terrain",
            );
        });
        if old_code != self.terrain_panel.code
            && self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
        {
            if let Ok(code) = crate::terrain_editor::parse_code(&self.terrain_panel.code) {
                self.terrain_panel.settings.kind = if code & 1 == 0 {
                    TerrainKind::Open
                } else {
                    TerrainKind::Cavern
                };
            }
        } else if old.kind != self.terrain_panel.settings.kind
            && self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
            && let Ok(code) = crate::terrain_editor::parse_code(&self.terrain_panel.code)
        {
            self.terrain_panel.code =
                w2_terrain::Request::shape_code(code, self.terrain_panel.settings.kind).to_string();
        }
        terrain_field(
            ui,
            "Decoration seed",
            "terrain-decoration-seed",
            &mut self.terrain_panel.decoration,
        );
        for index in 0..2 {
            let label = ui.label(if index == 0 {
                "Roughness at short segments"
            } else {
                "Roughness at long segments"
            });
            terrain_scroll(
                &ui.add(
                    ui::DragValue::new(&mut self.terrain_panel.settings.roughness[index])
                        .range(0..=100),
                )
                .labelled_by(label.id),
            );
        }
        let label = ui.label("Object amount (percent)");
        terrain_scroll(
            &ui.add(
                ui::DragValue::new(&mut self.terrain_panel.settings.object_amount).range(0..=100),
            )
            .labelled_by(label.id),
        );
        let themes = self.terrain_theme_choices(false);
        let waters: Vec<_> = self
            .source
            .as_ref()
            .map(|source| {
                source
                    .files()
                    .filter_map(|file| {
                        file.path
                            .rsplit_once('/')
                            .filter(|(_, name)| name.eq_ignore_ascii_case("Water.dir"))
                            .map(|(directory, _)| directory.to_owned())
                    })
                    .take(32)
                    .collect()
            })
            .unwrap_or_default();
        terrain_choice(
            ui,
            "Terrain theme",
            "terrain-theme",
            &mut self.terrain_panel.settings.theme,
            &themes,
        );
        terrain_choice(
            ui,
            "Water",
            "terrain-water",
            &mut self.terrain_panel.settings.water,
            &waters,
        );
        let mut border = self.terrain_panel.settings.border_scalar != 0;
        if terrain_check(ui, &mut border, "Top border for an edited drawing").changed() {
            self.terrain_panel.settings.border_scalar = u32::from(border);
        }
        if self.terrain_panel.settings.border_scalar > 1 {
            ui.small(format!(
                "Imported border scalar {} is retained exactly. Its legacy mode name is unknown; toggling this control explicitly replaces it with 0 or 1.",
                self.terrain_panel.settings.border_scalar
            ));
        }
        if old_code == self.terrain_panel.code
            && old.roughness != self.terrain_panel.settings.roughness
            && self.terrain_panel.code_profile != TerrainCodeProfile::Numeric
        {
            // A roughness edit is a new canonical code, rather than a false label
            // claiming the prior text still generated these different controls.
            self.terrain_panel.code = self.terrain_panel.settings.canonical_code();
            self.terrain_panel.code_profile = TerrainCodeProfile::Canonical;
        }
        if old.kind != self.terrain_panel.settings.kind
            || old.roughness != self.terrain_panel.settings.roughness
            || (self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
                && old_code != self.terrain_panel.code
                && crate::terrain_editor::parse_code(&self.terrain_panel.code).is_ok())
        {
            self.terrain_panel.settings.use_drawing = false;
        }
        if (old != self.terrain_panel.settings
            || old_code != self.terrain_panel.code
            || old_profile != self.terrain_panel.code_profile
            || old_decor != self.terrain_panel.decoration)
            && !self.terrain_reserved_code_entered()
            && !(self.terrain_panel.code_profile != TerrainCodeProfile::Numeric
                && (old_code != self.terrain_panel.code
                    || old_profile != self.terrain_panel.code_profile))
            && let Ok(settings) = self.terrain_panel.settings()
            && self.terrain_panel.editor.document().is_some()
        {
            self.terrain_panel.settings = settings.clone();
            if let Err(error) = self.terrain_panel.editor.edit_settings_with_code(
                settings,
                self.terrain_panel.code_profile,
                &self.terrain_panel.code,
            ) {
                self.terrain_panel.message = error;
            }
        }
        ui.horizontal_wrapped(|ui| {
            if terrain_button(ui, "Preview shape", true).clicked() {
                self.start_terrain_generation(Some(Mode::Preview), AfterGeneration::Preview);
            }
            if terrain_button(ui, "Preview thumbnail", true).clicked() {
                self.start_terrain_generation(Some(Mode::Thumbnail), AfterGeneration::Preview);
            }
            if terrain_button(ui, "Generate complete terrain from code", true).clicked() {
                self.start_terrain_generation(Some(Mode::Generate), AfterGeneration::Preview);
            }
        });
    }
}

pub(super) fn terrain_field(ui: &mut ui::Ui, label: &str, id: &str, value: &mut String) {
    let label = ui.label(label);
    terrain_scroll(
        &ui.add(
            ui::TextEdit::singleline(value)
                .id_salt(id)
                .char_limit(MAX_PATH_CHARS),
        )
        .labelled_by(label.id),
    );
}

fn terrain_choice(ui: &mut ui::Ui, label: &str, id: &str, value: &mut String, choices: &[String]) {
    let label = ui.label(label);
    let response = ui::ComboBox::from_id_salt(id)
        .selected_text(&*value)
        .show_ui(ui, |ui| {
            for choice in choices {
                terrain_pick(ui, value, choice.clone(), choice);
            }
        })
        .response
        .labelled_by(label.id);
    terrain_scroll(&response);
}

pub(super) fn terrain_button(ui: &mut ui::Ui, label: &str, enabled: bool) -> ui::Response {
    // Keep the former scoped button's identity while allowing the surrounding
    // wrapped row to place the entire control before interaction and paint.
    let id = ui.id().with(("terrain-button", label)).with(0_u64);
    let response = ui.add_enabled(enabled, ui::Button::new(label).id(id).wrap());
    terrain_scroll(&response);
    response
}

pub(super) fn terrain_pick<T: PartialEq>(
    ui: &mut ui::Ui,
    value: &mut T,
    selected: T,
    label: &str,
) -> ui::Response {
    let response = ui.selectable_value(value, selected, label);
    terrain_scroll(&response);
    response
}

fn terrain_check(ui: &mut ui::Ui, value: &mut bool, label: &str) -> ui::Response {
    let response = ui.checkbox(value, label);
    terrain_scroll(&response);
    response
}

pub(super) fn terrain_scroll(response: &ui::Response) {
    if response.has_focus()
        && (response.gained_focus()
            || !response
                .interact_rect
                .expand(0.5)
                .contains_rect(response.rect))
    {
        // Keyboard/controller focus must reveal the complete control before it
        // can be activated. Recheck clipping after retained content reflows.
        response
            .scroll_to_me_animation(Some(ui::Align::Center), ui::style::ScrollAnimation::none());
    }
}

// Both original and fallback code-entry controls share one explicit profile.
fn terrain_code_profile(ui: &mut ui::Ui, profile: &mut TerrainCodeProfile) {
    let label = match profile {
        TerrainCodeProfile::Numeric => "Decimal seed",
        TerrainCodeProfile::Canonical | TerrainCodeProfile::OriginalText => "Original text",
        TerrainCodeProfile::Windows1252 => "Original text (Windows-1252)",
    };
    ui::ComboBox::from_id_salt("terrain-code-profile")
        .selected_text(label)
        .show_ui(ui, |ui| {
            terrain_pick(ui, profile, TerrainCodeProfile::Numeric, "Decimal seed");
            terrain_pick(
                ui,
                profile,
                TerrainCodeProfile::OriginalText,
                "Original text",
            );
            terrain_pick(
                ui,
                profile,
                TerrainCodeProfile::Windows1252,
                "Original text (Windows-1252)",
            );
        });
}
