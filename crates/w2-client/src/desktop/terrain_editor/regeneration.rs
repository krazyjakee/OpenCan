//! Patched Setup-thumbnail regeneration over the existing retained terrain,
//! source worker and atomic normal-factory adoption transaction.
use super::*;
mod initial;

impl DesktopShell {
    ///40a359 allocates a fresh446925 controller for Quick Game, then44881a
    ///takes five geometry draws followed by one catalog draw each for theme
    ///and water. Keep this distinct from regenerating an edited controller.
    pub(in crate::desktop) fn reset_quick_terrain(&mut self, factor: u32) -> Result<(), String> {
        if self.shell.view() != View::Setup
            || self.worker.busy()
            || self.has_active_hotseat()
            || self.terrain_panel.pending.is_some()
            || self.terrain_panel.setup_regeneration
        {
            return Err(
                "Finish the current operation before preparing a fresh Quick Game landscape."
                    .to_owned(),
            );
        }
        let source = Arc::clone(self.source.as_ref().ok_or("Choose original data first.")?);
        let themes = self.terrain_theme_choices(true);
        let waters = self.terrain_resource_choices("Water.dir");
        if themes.is_empty() || waters.is_empty() {
            return Err("Quick Game needs a supplied terrain theme and water catalog. Previous landscape retained.".to_owned());
        }
        let mut random = self.frontend_random_snapshot();
        let base = TerrainSettings {
            shape_seed: 0,
            kind: TerrainKind::Open,
            decoration_seed: 0,
            object_amount: 50,
            roughness: [0, 0],
            border_scalar: 0,
            use_drawing: false,
            theme: themes[0].clone(),
            water: waters[0].clone(),
        };
        let mut settings = base.regenerated_with_preference(factor, 0, &mut random);
        settings.theme = themes[usize::from(random.next_u15()) % themes.len()].clone();
        settings.water = waters[usize::from(random.next_u15()) % waters.len()].clone();
        settings.border_scalar = u32::from(settings.kind == TerrainKind::Cavern);
        settings.validate()?;
        let code = TerrainCodeProvenance::parse_canonical(&settings.canonical_code())?;
        let math = crate::terrain_generation::accepted_math_profile()?;
        self.terrain_panel
            .editor
            .reopen(self.terrain_panel.applied.clone());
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
            self.terrain_panel.editor.cancel_job();
            return Err(error);
        }
        self.terrain_panel.setup_regeneration = true;
        self.terrain_panel.setup_browser = None;
        self.terrain_panel.setup_preview = None;
        self.terrain_panel.pending = Some(Operation::Generate {
            source,
            root: self.selected_root.clone(),
            ticket,
            settings,
            after: AfterGeneration::RegenerateSetup,
            frontend_random: Some(random),
            preference: Some(0),
        });
        self.worker.bind_owner(self.job_owner_stamp());
        self.data_message =
            "Preparing a fresh Quick Game landscape… Previous landscape retained until ready."
                .to_owned();
        Ok(())
    }

    pub(in crate::desktop) fn terrain_frontend_audio_ready(&self) -> bool {
        self.terrain_panel.pending.is_none()
            && !self.terrain_panel.opening_import
            && !self.terrain_panel.opening_controller
            && !self.terrain_panel.setup_regeneration
    }

    pub(in crate::desktop) fn frontend_random_snapshot(&self) -> w2_content::FrontendRandom {
        self.terrain_panel.frontend_random
    }

    pub(in crate::desktop) fn commit_frontend_random(
        &mut self,
        expected: w2_content::FrontendRandom,
        next: w2_content::FrontendRandom,
    ) -> bool {
        if self.terrain_panel.frontend_random != expected {
            return false;
        }
        self.terrain_panel.frontend_random = next;
        true
    }

    /// 4ba1e9 -> 497cb0 -> 49db10 supplies current epoch seconds. Clock access
    /// stays in the desktop frontend; deterministic arithmetic receives this
    /// word explicitly and never reads simulation time or match randomness.
    pub(in crate::desktop) fn terrain_frontend_factor() -> Result<u32, String> {
        let elapsed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(
                |_| "The frontend clock is outside the supported epoch. Previous terrain retained.",
            )?;
        u32::try_from(elapsed.as_secs()).map_err(|_| {
            "The frontend clock exceeds its 32-bit word. Previous terrain retained.".to_owned()
        })
    }

    pub(in crate::desktop) fn terrain_setup_regeneration_active(&self) -> bool {
        self.shell.view() == View::Setup && self.terrain_panel.setup_regeneration
    }

    /// Local Setup retains its controller independently of current pixels.
    /// Unknown imported controls require the checked starting-library producer.
    pub(in crate::desktop) fn can_regenerate_selected_terrain(&self) -> bool {
        let idle = self.shell.view() == View::Setup
            && !self.worker.busy()
            && self.terrain_panel.pending.is_none()
            && !self.terrain_panel.setup_regeneration
            && !self.has_active_hotseat()
            && self.source.is_some();
        let retained = self.scene_landscape_path == "UserTerrain/Selected.lnd"
            && self.terrain_panel.applied_root == self.selected_root
            && self.terrain_panel.applied.as_ref().is_some_and(|document| {
                !document.needs_render()
                    && (document.generation_preference().is_some()
                        || (document.settings().use_drawing
                            && self
                                .source
                                .as_ref()
                                .is_some_and(|source| source.info("Levels/start.dat").is_ok())))
            });
        let initial = self
            .scene_landscape_path
            .eq_ignore_ascii_case("Data/land.dat")
            && self
                .source
                .as_ref()
                .is_some_and(|source| source.info("Levels/start.dat").is_ok());
        idle && (retained || initial)
    }

    /// The frontend caller supplies the original factor captured for this
    /// action. The document and frontend RNG commit only after complete terrain
    /// and normal match resources have both been prepared successfully.
    pub(in crate::desktop) fn regenerate_selected_terrain(
        &mut self,
        factor: u32,
    ) -> Result<(), String> {
        if !self.can_regenerate_selected_terrain() {
            return Err("Choose idle local terrain with retained controller data or the checked starting library before regenerating its thumbnail.".to_owned());
        }
        if self
            .scene_landscape_path
            .eq_ignore_ascii_case("Data/land.dat")
            || self.terrain_panel.applied.as_ref().is_some_and(|document| {
                document.settings().use_drawing && document.generation_preference().is_none()
            })
        {
            return self.start_setup_initial_terrain(factor);
        }
        let previous = self
            .terrain_panel
            .applied
            .clone()
            .ok_or("Choose generated terrain first.")?;
        let preference = previous
            .generation_preference()
            .ok_or("The selected terrain has no retained frontend type preference.")?;
        let mut random = self.terrain_panel.frontend_random;
        let mut settings =
            previous
                .settings()
                .regenerated_with_preference(factor, preference, &mut random);
        settings.border_scalar = u32::from(settings.kind == TerrainKind::Cavern);
        settings.validate()?;
        let text = settings.canonical_code();
        let code = TerrainCodeProvenance::parse_canonical(&text)?;
        let math = crate::terrain_generation::accepted_math_profile()?;
        let source = Arc::clone(
            self.source
                .as_ref()
                .ok_or("Choose your original data folder first.")?,
        );
        self.terrain_panel.editor.reopen(Some(previous.clone()));
        let ticket = self
            .terrain_panel
            .editor
            .begin_resolved_code_generation(code)?;
        let request = GenerationJobRequest {
            owner_revision: ticket.serial,
            generation: settings.request(
                if settings.use_drawing {
                    Mode::Grafitti
                } else {
                    Mode::Generate
                },
                math,
            ),
            selection: ThemeSelection {
                theme_path: settings.theme.clone(),
                water_path: settings.water.clone(),
            },
            drawing: settings
                .use_drawing
                .then(|| Arc::new(previous.drawing_image())),
        };
        if let Err(error) = self.worker.generate_terrain(Arc::clone(&source), request) {
            self.terrain_panel.editor.reopen(Some(previous));
            return Err(error);
        }
        self.terrain_panel.settings = settings.clone();
        self.terrain_panel.code = text;
        self.terrain_panel.code_profile = TerrainCodeProfile::Canonical;
        self.terrain_panel.decoration = settings.decoration_seed.to_string();
        self.terrain_panel.setup_regeneration = true;
        self.terrain_panel.pending = Some(Operation::Generate {
            source,
            root: self.selected_root.clone(),
            ticket,
            settings,
            after: AfterGeneration::RegenerateSetup,
            frontend_random: Some(random),
            preference: Some(preference),
        });
        self.worker.bind_owner(self.job_owner_stamp());
        self.data_message = "Regenerating the selected landscape… Previous terrain remains selected until preparation succeeds.".to_owned();
        Ok(())
    }

    pub(in crate::desktop) fn maintain_setup_terrain_regeneration(&mut self) {
        if !self.terrain_setup_regeneration_active() || self.worker.busy() {
            return;
        }
        self.finish_terrain_error();
        self.terrain_panel.setup_regeneration = false;
        self.terrain_panel.setup_browser = None;
        self.terrain_panel.setup_preview = None;
        self.data_message = self.terrain_panel.message.clone();
    }

    pub(in crate::desktop) fn cancel_setup_terrain_regeneration(&mut self) {
        if !self.terrain_setup_regeneration_active() {
            return;
        }
        self.worker.cancel();
        self.terrain_panel.pending = None;
        self.terrain_panel.setup_browser = None;
        self.terrain_panel.setup_preview = None;
        self.terrain_panel
            .editor
            .reopen(self.terrain_panel.applied.clone());
        self.terrain_panel.sync_settings();
        self.terrain_panel.setup_regeneration = false;
        self.data_message =
            "Terrain regeneration cancelled. Previous landscape retained.".to_owned();
        self.focus_scene = true;
    }
}
