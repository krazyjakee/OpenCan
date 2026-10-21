//! Recovered444641/444a77 theme filtering and external reserved-caption action.
use super::*;

impl DesktopShell {
    pub(super) fn terrain_theme_choices(&self, include_locked: bool) -> Vec<String> {
        self.terrain_resource_choices("Level.dir")
            .into_iter()
            .filter(|path| {
                include_locked
                    || self.menu_panel.terrain_themes_unlocked()
                    || !Path::new(path)
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with('-'))
            })
            .collect()
    }

    pub(super) fn terrain_resource_choices(&self, archive: &str) -> Vec<String> {
        let Ok(archive) = AssetPath::parse(archive) else {
            return Vec::new();
        };
        self.source
            .as_ref()
            .map(|source| {
                let mut choices: Vec<_> = source
                    .files()
                    .filter_map(|file| {
                        let (directory, name) = file.path.rsplit_once('/')?;
                        let name = AssetPath::parse(name).ok()?;
                        if name.case_key() != archive.case_key() {
                            return None;
                        }
                        AssetPath::parse(directory).ok()
                    })
                    .take(64)
                    .collect();
                choices.sort_by(|a, b| a.case_key().cmp(b.case_key()));
                choices.dedup_by(|a, b| a.case_key() == b.case_key());
                choices
                    .into_iter()
                    .map(|path| path.as_str().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn terrain_reserved_code_entered(&self) -> bool {
        self.terrain_panel.code_profile != TerrainCodeProfile::Numeric
            && self
                .menu_panel
                .terrain_reserved_code()
                .is_some_and(|code| code == self.terrain_panel.code)
    }

    pub(super) fn accept_reserved_terrain_code(&mut self) -> bool {
        if !self.terrain_reserved_code_entered() {
            return false;
        }
        self.menu_panel.unlock_terrain_themes();
        //444a77's special branch never reaches447d13 or4487ce. Restore the
        //accepted spelling/controller, and select the rebuilt combo's first
        //visible theme without consuming RNG or clearing a custom drawing.
        if self.terrain_panel.editor.document().is_some() {
            self.terrain_panel.sync_settings();
        } else {
            self.terrain_panel.code = self.terrain_panel.settings.canonical_code();
            self.terrain_panel.code_profile = TerrainCodeProfile::Canonical;
        }
        if let Some(theme) = self.terrain_theme_choices(false).into_iter().next() {
            self.terrain_panel.settings.theme = theme;
            if self.terrain_panel.editor.document().is_some()
                && let Err(error) = self
                    .terrain_panel
                    .editor
                    .edit_settings(self.terrain_panel.settings.clone())
            {
                self.terrain_panel.message = error;
                return true;
            }
        }
        self.terrain_panel.message =
            "Additional supplied terrain themes are available. The current geometry is retained."
                .to_owned();
        true
    }
}

/// 488cf1 paints the supplied resource colour beside its sorted name. Retain
/// the name as the actual selection; a missing swatch has no fabricated colour.
pub(super) fn resource_choice(
    ui: &mut ui::Ui,
    value: &mut String,
    choice: String,
    colours: &std::collections::BTreeMap<String, [u8; 3]>,
) -> bool {
    let colour = AssetPath::parse(&choice)
        .ok()
        .and_then(|path| colours.get(path.case_key()).copied());
    let label = Path::new(&choice)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    ui.horizontal(|ui| {
        let (area, response) = ui.allocate_exact_size(ui::vec2(14.0, 14.0), ui::Sense::hover());
        let description = if let Some([r, g, b]) = colour {
            ui.painter()
                .rect_filled(area, 0.0, ui::Color32::from_rgb(r, g, b));
            format!("{label} colour: {r}, {g}, {b}")
        } else {
            ui.painter().rect_stroke(
                area,
                0.0,
                ui::Stroke::new(1.0, ui::Color32::GRAY),
                ui::StrokeKind::Inside,
            );
            format!("{label} colour unavailable")
        };
        response.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Image, ui.is_enabled(), &description)
        });
        response.on_hover_text(description);
        ui.selectable_value(value, choice, label).changed()
    })
    .inner
}
