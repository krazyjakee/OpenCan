//! The Setup landscape remembered between launches: the generator settings
//! of the retained terrain, and a fresh generation of exactly those settings
//! at the next launch. Generation is deterministic, so the same landscape
//! returns without storing its pixels. Hand-drawn and imported landscapes
//! have no generator to replay and are not remembered.
use super::*;

impl DesktopShell {
    /// The retained Setup terrain's generator settings and type preference,
    /// `Some(None)` for a landscape that cannot be regenerated (drawn or
    /// imported), `None` while Setup still shows the game's own landscape.
    pub(in crate::desktop) fn setup_terrain_memory(
        &self,
    ) -> Option<Option<(TerrainSettings, Option<u8>)>> {
        if self.scene_landscape_path != "UserTerrain/Selected.lnd" {
            return None;
        }
        let document = self.applied_terrain()?;
        let settings = document.settings();
        Some(
            (!settings.use_drawing && document.generation_preference().is_some())
                .then(|| (settings.clone(), document.generation_preference())),
        )
    }

    /// Whether a remembered landscape could be regenerated now: Setup is
    /// idle and still shows the game's own landscape.
    pub(in crate::desktop) fn setup_terrain_memory_idle(&self) -> bool {
        self.shell.view() == View::Setup
            && !self.worker.busy()
            && self.terrain_panel.pending.is_none()
            && !self.terrain_panel.setup_regeneration
            && !self.has_active_hotseat()
            && self.source.is_some()
    }

    /// Generate `settings` and adopt them as the Setup landscape, as a Play
    /// screen terrain change does, without drawing on the frontend random
    /// stream. The game's own landscape stays until generation succeeds.
    pub(in crate::desktop) fn restore_setup_terrain(
        &mut self,
        mut settings: TerrainSettings,
        preference: Option<u8>,
    ) -> Result<(), String> {
        if !self.setup_terrain_memory_idle() {
            return Err("Setup is busy.".to_owned());
        }
        let source = self
            .source
            .clone()
            .ok_or("Choose original data in Settings first.")?;
        for (name, archive) in [
            (&settings.theme, "Level.dir"),
            (&settings.water, "Water.dir"),
        ] {
            if !self.terrain_resource_choices(archive).contains(name) {
                return Err(format!("{name} is not in this game-data folder."));
            }
        }
        settings.use_drawing = false;
        settings.border_scalar = u32::from(settings.kind == TerrainKind::Cavern);
        settings.validate()?;
        let text = settings.canonical_code();
        let code = TerrainCodeProvenance::parse_canonical(&text)?;
        let math = crate::terrain_generation::accepted_math_profile()?;
        let previous = self.applied_terrain().cloned();
        self.terrain_panel.editor.reopen(previous.clone());
        let ticket = self
            .terrain_panel
            .editor
            .begin_resolved_code_generation(code)?;
        let request = GenerationJobRequest {
            owner_revision: ticket.serial,
            generation: settings.request(Mode::Generate, math),
            selection: ThemeSelection {
                theme_path: settings.theme.clone(),
                water_path: settings.water.clone(),
            },
            drawing: None,
        };
        if let Err(error) = self.worker.generate_terrain(Arc::clone(&source), request) {
            self.terrain_panel.editor.reopen(previous);
            return Err(error);
        }
        self.terrain_panel.settings = settings.clone();
        self.terrain_panel.code = text;
        self.terrain_panel.code_profile = TerrainCodeProfile::Canonical;
        self.terrain_panel.decoration = settings.decoration_seed.to_string();
        self.terrain_panel.setup_regeneration = true;
        self.terrain_panel.setup_browser = None;
        self.terrain_panel.setup_preview = None;
        self.terrain_panel.pending = Some(Operation::Generate {
            source,
            root: self.selected_root.clone(),
            ticket,
            settings,
            after: AfterGeneration::RegenerateSetup,
            frontend_random: None,
            preference,
        });
        self.worker.bind_owner(self.job_owner_stamp());
        self.data_message = "Preparing your last landscape…".to_owned();
        Ok(())
    }
}
