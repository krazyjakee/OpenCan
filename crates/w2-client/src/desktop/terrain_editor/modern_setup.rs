//! Setup terrain for the modern Play screen: theme, Open/Cavern and New
//! terrain over the same retained controller, frontend random stream, worker
//! generation and atomic Setup adoption the original thumbnail uses.
use super::*;

/// The Setup landscape as the Play screen shows it.
#[derive(Clone, Debug, Default)]
pub(in crate::desktop) struct SetupTerrain {
    /// Shareable code of generated terrain.
    pub code: Option<String>,
    pub kind: Option<TerrainKind>,
    /// `Data/LEVEL/<THEME>` of the selected (or requested) terrain.
    pub theme: Option<String>,
    /// `Data/Water/<Colour>`.
    pub water: Option<String>,
    /// A new landscape is being prepared.
    pub preparing: bool,
    /// Hand-drawn terrain (Grafitti).
    pub drawn: bool,
}

/// A change the Play screen asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum SetupTerrainChange {
    /// A different terrain of the retained type preference.
    New,
    /// A different terrain of this kind.
    Kind(TerrainKind),
    /// The same shape in another theme.
    Theme(String),
}

impl DesktopShell {
    fn modern_retained_terrain(&self) -> Option<&TerrainDocument> {
        (self.scene_landscape_path == "UserTerrain/Selected.lnd")
            .then(|| self.applied_terrain())
            .flatten()
            .filter(|document| !document.needs_render())
    }

    pub(in crate::desktop) fn modern_setup_terrain(&self) -> SetupTerrain {
        let preparing = self.terrain_setup_regeneration_active();
        let describe = |settings: &TerrainSettings, code: Option<String>| SetupTerrain {
            code,
            kind: Some(settings.kind),
            theme: Some(settings.theme.clone()),
            water: Some(settings.water.clone()),
            preparing,
            drawn: settings.use_drawing,
        };
        if preparing && let Some(Operation::Generate { settings, .. }) = &self.terrain_panel.pending
        {
            return describe(settings, Some(settings.canonical_code()));
        }
        match self.modern_retained_terrain() {
            Some(document) => {
                let code = document
                    .code_provenance()
                    .map(|code| code.entered().to_owned())
                    .filter(|code| !code.is_empty())
                    .unwrap_or_else(|| document.settings().canonical_code());
                describe(document.settings(), Some(code))
            }
            None => SetupTerrain {
                preparing,
                ..SetupTerrain::default()
            },
        }
    }

    /// Theme folders the frontend offers (locked themes stay hidden until
    /// unlocked, as in the original landscape page).
    pub(in crate::desktop) fn modern_setup_themes(&self) -> Vec<String> {
        self.terrain_theme_choices(false)
    }

    fn modern_terrain_idle(&self) -> Result<Arc<NativeDirectory>, String> {
        if self.shell.view() != View::Setup
            || self.worker.busy()
            || self.terrain_panel.pending.is_some()
            || self.terrain_panel.setup_regeneration
            || self.has_active_hotseat()
        {
            return Err("Wait for the current terrain to finish preparing.".to_owned());
        }
        self.source
            .clone()
            .ok_or_else(|| "Choose original data in Settings first.".to_owned())
    }

    /// Ask for a new Setup landscape. The previous landscape stays selected
    /// until the new one is generated and adopted.
    pub(in crate::desktop) fn modern_change_setup_terrain(
        &mut self,
        change: SetupTerrainChange,
    ) -> Result<(), String> {
        let factor = Self::terrain_frontend_factor()?;
        if change == SetupTerrainChange::New && self.can_regenerate_selected_terrain() {
            // The original thumbnail click.
            return self.regenerate_selected_terrain(factor);
        }
        let source = self.modern_terrain_idle()?;
        let previous = self.modern_retained_terrain().cloned();
        let mut random = self.terrain_panel.frontend_random;
        let (settings, preference, reshaped) = match (&previous, &change) {
            (Some(document), SetupTerrainChange::Theme(theme)) => {
                let mut settings = document.settings().clone();
                settings.theme = theme.clone();
                (settings, document.generation_preference(), false)
            }
            (Some(document), _) => {
                let preference = match change {
                    SetupTerrainChange::Kind(TerrainKind::Cavern) => 2,
                    SetupTerrainChange::Kind(TerrainKind::Open) => 1,
                    _ => document.generation_preference().unwrap_or(0),
                };
                let mut settings = document.settings().clone();
                settings.use_drawing = false;
                (
                    settings.regenerated_with_preference(factor, preference, &mut random),
                    Some(preference),
                    true,
                )
            }
            (None, _) => {
                // No retained controller yet (the initial Data/land.dat):
                // a fresh one, as Quick Game prepares.
                let themes = self.terrain_theme_choices(false);
                let waters = self.terrain_resource_choices("Water.dir");
                if themes.is_empty() || waters.is_empty() {
                    return Err("This data folder has no terrain themes or water.".to_owned());
                }
                let theme = match &change {
                    SetupTerrainChange::Theme(theme) => theme.clone(),
                    _ => themes[usize::from(random.next_u15()) % themes.len()].clone(),
                };
                let water = waters[usize::from(random.next_u15()) % waters.len()].clone();
                let preference = match change {
                    SetupTerrainChange::Kind(TerrainKind::Cavern) => 2,
                    SetupTerrainChange::Kind(TerrainKind::Open) => 1,
                    _ => 0,
                };
                let base = TerrainSettings {
                    shape_seed: 0,
                    kind: TerrainKind::Open,
                    decoration_seed: 0,
                    object_amount: 50,
                    roughness: [0, 0],
                    border_scalar: 0,
                    use_drawing: false,
                    theme,
                    water,
                };
                (
                    base.regenerated_with_preference(factor, preference, &mut random),
                    Some(preference),
                    true,
                )
            }
        };
        self.submit_setup_terrain_generation(regeneration::SetupGenerationSubmission {
            source,
            previous,
            settings,
            frontend_random: reshaped.then_some(random),
            preference,
            update_panel_fields: true,
            clear_setup_browser: true,
            message: "Preparing terrain… Previous landscape retained until it is ready.",
        })
    }
}
