//! The original local Setup owns dialog288 from entry: its initial center and
//! preferred type come from start.dat, never from opaque Data/land.dat pixels.
use super::*;

impl DesktopShell {
    pub(super) fn start_setup_initial_terrain(&mut self, factor: u32) -> Result<(), String> {
        let source = Arc::clone(self.source.as_ref().ok_or("Choose original data first.")?);
        self.terrain_panel.editor.reopen(None);
        let ticket = self.terrain_panel.editor.begin_generation()?;
        let request = TerrainImportRequest {
            owner_revision: ticket.serial,
            path: "Levels/start.dat".to_owned(),
            kind: TerrainImportKind::StartLibrary,
        };
        if let Err(error) = self.worker.import_terrain(Arc::clone(&source), request) {
            self.terrain_panel.editor.cancel_job();
            return Err(error);
        }
        self.terrain_panel.setup_regeneration = true;
        self.terrain_panel.setup_browser = None;
        self.terrain_panel.setup_preview = None;
        let custom = self
            .terrain_panel
            .applied
            .as_ref()
            .filter(|document| document.settings().use_drawing)
            .cloned();
        self.terrain_panel.pending = Some(Operation::SetupImport {
            ticket,
            factor,
            source,
            root: self.selected_root.clone(),
            custom,
        });
        self.worker.bind_owner(self.job_owner_stamp());
        self.data_message = "Preparing the original selected terrain controller… Previous Setup retained until regeneration and adoption succeed.".to_owned();
        Ok(())
    }

    pub(in crate::desktop::terrain_editor) fn accept_setup_initial_terrain(
        &mut self,
        ctx: &ui::Context,
        result: PreparedTerrainImport,
    ) {
        let Some(Operation::SetupImport {
            ticket,
            factor,
            source,
            root,
            custom,
        }) = &self.terrain_panel.pending
        else {
            return;
        };
        if result.owner_revision != ticket.serial {
            return;
        }
        if self.terrain_panel.editor.pending() != Some(*ticket)
            || self.terrain_panel.editor.revision() != ticket.revision
            || root != &self.selected_root
            || !self
                .source
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, source))
        {
            self.terrain_panel.pending = None;
            self.terrain_panel.editor.cancel_job();
            self.terrain_panel.setup_regeneration = false;
            self.terrain_panel.setup_browser = None;
            return;
        }
        let factor = *factor;
        let source = Arc::clone(source);
        let custom = custom.clone();
        self.terrain_panel.pending = None;
        self.terrain_panel.editor.cancel_job();
        let attempt = (|| {
            let TerrainImportPayload::StartLibrary(choices) = result.payload else {
                return Err(
                    "The starting terrain library returned an unexpected format.".to_owned(),
                );
            };
            let mut browser = browser::StartBrowser::new(
                ctx,
                self.selected_root.clone(),
                result.identity,
                choices,
            )?;
            let mut center = browser.cards[0].clone();
            if let Some(custom) = custom {
                center.settings.use_drawing = true;
                center.settings.theme = custom.settings().theme.clone();
                center.settings.water = custom.settings().water.clone();
                center.drawing = Some(Arc::new(custom.drawing_image()));
            }
            let mut random = self.terrain_panel.frontend_random;
            center.settings =
                center
                    .settings
                    .regenerated_with_preference(factor, center.preference, &mut random);
            center.settings.border_scalar = u32::from(center.settings.kind == TerrainKind::Cavern);
            center.settings.validate()?;
            center.raw_label = Arc::from([]);
            browser.cards[0] = center.clone();
            browser.textures[0] = None;
            let code = TerrainCodeProvenance::parse_canonical(&center.settings.canonical_code())?;
            let math = crate::terrain_generation::accepted_math_profile()?;
            let ticket = self
                .terrain_panel
                .editor
                .begin_resolved_code_generation(code)?;
            let mode = if center.drawing.is_some() {
                Mode::Grafitti
            } else {
                Mode::Generate
            };
            let request = GenerationJobRequest {
                owner_revision: ticket.serial,
                generation: center.settings.request(mode, math),
                selection: ThemeSelection {
                    theme_path: center.settings.theme.clone(),
                    water_path: center.settings.water.clone(),
                },
                drawing: center.drawing,
            };
            self.worker.generate_terrain(Arc::clone(&source), request)?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.terrain_panel.setup_browser = Some(browser);
            self.terrain_panel.pending = Some(Operation::Generate {
                source,
                root: self.selected_root.clone(),
                ticket,
                settings: center.settings,
                after: AfterGeneration::RegenerateSetup,
                frontend_random: Some(random),
                preference: Some(center.preference),
            });
            Ok::<(), String>(())
        })();
        if let Err(error) = attempt {
            self.terrain_panel.editor.cancel_job();
            self.terrain_panel.setup_regeneration = false;
            self.terrain_panel.setup_browser = None;
            self.terrain_panel.message =
                format!("{error} Previous Setup and frontend random state retained.");
            self.data_message = self.terrain_panel.message.clone();
        }
    }
}
