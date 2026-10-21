use super::*;

impl DesktopShell {
    pub(super) fn start_editor_terrain_adoption(&mut self) {
        self.start_terrain_document_adoption(None);
    }

    fn start_terrain_document_adoption(
        &mut self,
        frontend_random: Option<w2_content::FrontendRandom>,
    ) {
        if self.worker.busy() {
            self.terrain_panel.message =
                "Wait for the current terrain operation or cancel it first.".to_owned();
            return;
        }
        let attempt = (|| {
            let bytes = self.terrain_panel.editor.checked_landscape()?;
            let document = self
                .terrain_panel
                .editor
                .document()
                .cloned()
                .ok_or("Choose or generate terrain first.")?;
            let source = Arc::clone(
                self.source
                    .as_ref()
                    .ok_or("Choose your original game-data folder first.")?,
            );
            let root = self.selected_root.clone();
            let ticket = self.terrain_panel.editor.begin_generation()?;
            self.begin_terrain_adoption(ticket.serial, bytes)?;
            self.terrain_panel.pending = Some(Operation::Adopt {
                ticket,
                document,
                source,
                root,
                frontend_random,
            });
            Ok::<(), String>(())
        })();
        self.terrain_panel.message=match attempt {
            Ok(())=>"Preparing terrain for Setup… Previous terrain remains selected until preparation succeeds.".to_owned(),
            Err(error)=>{self.terrain_panel.editor.cancel_job();error},
        };
    }

    pub(in crate::desktop) fn accept_terrain_adoption(
        &mut self,
        ctx: &ui::Context,
        prepared: PreparedTerrainAdoption,
    ) {
        if !self.in_terrain_editor() && !self.terrain_setup_regeneration_active() {
            return;
        }
        let Some(Operation::Adopt {
            ticket,
            document,
            source,
            root,
            frontend_random,
        }) = &self.terrain_panel.pending
        else {
            return;
        };
        if ticket.serial != prepared.request.owner_revision
            || self.terrain_panel.editor.pending() != Some(*ticket)
            || ticket.revision != self.terrain_panel.editor.revision()
            || self.terrain_panel.editor.document() != Some(document)
            || root != &self.selected_root
            || !self
                .source
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(source, current))
            || !Arc::ptr_eq(document.landscape(), &prepared.request.landscape)
        {
            return;
        }
        let document = document.clone();
        let frontend_random = *frontend_random;
        let from_setup = self.terrain_setup_regeneration_active();
        self.terrain_panel.pending = None;
        self.terrain_panel.editor.cancel_job();
        match self.finish_terrain_adoption(ctx, prepared) {
            Ok(()) => {
                self.terrain_panel.applied = Some(document);
                self.terrain_panel.applied_root = self.selected_root.clone();
                if let Some(random) = frontend_random {
                    self.terrain_panel.frontend_random = random;
                }
                if let Some(browser) = self.terrain_panel.setup_browser.take() {
                    self.terrain_panel.start_browser = Some(browser);
                }
                if from_setup {
                    self.terrain_panel.sync_settings();
                    if let Some((preview, identity)) = self.terrain_panel.setup_preview.take()
                        && let Err(error) = self.accept_terrain_appearance(
                            ctx,
                            preview,
                            identity,
                            TerrainPreviewKind::Complete,
                        )
                    {
                        self.terrain_panel.message = error;
                    }
                }
                self.terrain_panel.setup_regeneration = false;
                self.terrain_panel.pending_focus = None;
                if from_setup {
                    self.focus_scene = true;
                } else {
                    self.focus_editor = Some(EditorKind::Terrain);
                }
            }
            Err(error) => {
                self.terrain_panel.setup_regeneration = false;
                self.terrain_panel.setup_browser = None;
                self.terrain_panel.setup_preview = None;
                if from_setup {
                    self.data_message = error.clone();
                }
                self.terrain_panel.message = error;
            }
        }
    }

    pub(super) fn start_terrain_generation(&mut self, mode: Option<Mode>, after: AfterGeneration) {
        if self.worker.busy() {
            self.terrain_panel.message =
                "Wait for the current terrain operation or cancel it first.".to_owned();
            return;
        }
        if self.accept_reserved_terrain_code() {
            return;
        }
        let result = (|| {
            let mut frontend_random = self.terrain_panel.frontend_random;
            let blank_code = if self.terrain_panel.code.is_empty()
                && matches!(
                    self.terrain_panel.code_profile,
                    TerrainCodeProfile::OriginalText | TerrainCodeProfile::Windows1252
                ) {
                let retained = (mode != Some(Mode::Generate))
                    .then(|| {
                        self.terrain_panel
                            .editor
                            .document()
                            .and_then(|document| document.code_provenance())
                            .filter(|code| {
                                code.entered().is_empty()
                                    && code.profile() == self.terrain_panel.code_profile
                                    && code.resolved() == self.terrain_panel.settings.shape_seed
                                    && code.roughness()
                                        == Some(self.terrain_panel.settings.roughness)
                            })
                            .cloned()
                    })
                    .flatten();
                Some(match retained {
                    Some(code) => code,
                    None => TerrainCodeProvenance::with_frontend_random(
                        self.terrain_panel.code_profile,
                        "",
                        &mut frontend_random,
                    )?,
                })
            } else {
                None
            };
            let mut settings = if let Some(code) = &blank_code {
                let mut settings = self.terrain_panel.settings.clone();
                settings.shape_seed = code.resolved();
                settings.roughness = code.roughness().expect("blank codes supply roughness");
                settings.decoration_seed =
                    crate::terrain_editor::parse_code(&self.terrain_panel.decoration)?;
                settings.validate()?;
                settings
            } else {
                self.terrain_panel.settings()?
            };
            let mode = mode.unwrap_or(if settings.use_drawing {
                Mode::Grafitti
            } else {
                Mode::Generate
            });
            if mode == Mode::Generate {
                settings.use_drawing = false;
            }
            let math = crate::terrain_generation::accepted_math_profile()?;
            let drawing = if mode == Mode::Grafitti {
                Some(Arc::new(
                    self.terrain_panel
                        .editor
                        .document()
                        .ok_or("Choose or import a drawing first.")?
                        .drawing_image(),
                ))
            } else {
                None
            };
            let source = Arc::clone(
                self.source
                    .as_ref()
                    .ok_or("Choose your original game-data folder first.")?,
            );
            let ticket = if let Some(code) = blank_code {
                self.terrain_panel
                    .editor
                    .begin_resolved_code_generation(code)?
            } else {
                match self.terrain_panel.code_profile {
                    TerrainCodeProfile::Numeric => self
                        .terrain_panel
                        .editor
                        .begin_code_generation(&self.terrain_panel.code)?,
                    TerrainCodeProfile::Canonical => self
                        .terrain_panel
                        .editor
                        .begin_canonical_code_generation(&self.terrain_panel.code)?,
                    TerrainCodeProfile::OriginalText => self
                        .terrain_panel
                        .editor
                        .begin_text_code_generation(&self.terrain_panel.code)?,
                    TerrainCodeProfile::Windows1252 => self
                        .terrain_panel
                        .editor
                        .begin_windows1252_code_generation(&self.terrain_panel.code)?,
                }
            };
            let request = GenerationJobRequest {
                owner_revision: ticket.serial,
                generation: settings.request(mode, math),
                selection: ThemeSelection {
                    theme_path: settings.theme.clone(),
                    water_path: settings.water.clone(),
                },
                drawing,
            };
            self.worker.generate_terrain(Arc::clone(&source), request)?;
            self.worker.bind_owner(self.job_owner_stamp());
            let fixed_kind = if settings.kind == TerrainKind::Cavern {
                2
            } else {
                1
            };
            let preference = self
                .terrain_panel
                .editor
                .document()
                .and_then(|document| {
                    if document.settings().kind != settings.kind {
                        Some(fixed_kind)
                    } else {
                        document.generation_preference()
                    }
                })
                .or_else(|| (mode == Mode::Generate).then_some(fixed_kind));
            self.terrain_panel.pending = Some(Operation::Generate {
                source,
                root: self.selected_root.clone(),
                ticket,
                settings,
                after,
                frontend_random: (frontend_random != self.terrain_panel.frontend_random)
                    .then_some(frontend_random),
                preference,
            });
            Ok(())
        })();
        self.terrain_panel.message = match result {
            Ok(()) => "Preparing terrain preview… Setup remains unchanged until Apply.".to_owned(),
            Err(error) => {
                self.terrain_panel.editor.cancel_job();
                error
            }
        };
    }

    pub(super) fn import_terrain_document(&mut self) {
        if self.worker.busy() {
            self.terrain_panel.message =
                "Wait for the current terrain operation or cancel it first.".to_owned();
            return;
        }
        let result = (|| {
            if self.terrain_panel.import_kind == TerrainImportKind::StartLibrary
                && !self.terrain_panel.user_root.trim().is_empty()
            {
                return Err("Starting-terrain libraries use the selected game-data folder and its checked theme/water catalogue. Clear the user import folder for this format.".to_owned());
            }
            let ticket = self.terrain_panel.editor.begin_generation()?;
            let request = TerrainImportRequest {
                owner_revision: ticket.serial,
                path: self.terrain_panel.import_path.clone(),
                kind: self.terrain_panel.import_kind,
            };
            if self.terrain_panel.user_root.trim().is_empty() {
                let source = Arc::clone(self.source.as_ref().ok_or(
                    "Choose your original game-data folder or a user import folder first.",
                )?);
                self.worker.import_terrain(source, request)?;
            } else {
                self.worker.import_user_terrain(
                    PathBuf::from(self.terrain_panel.user_root.trim()),
                    request,
                )?;
            }
            self.worker.bind_owner(self.job_owner_stamp());
            self.terrain_panel.pending = Some(Operation::Import { ticket });
            Ok(())
        })();
        self.terrain_panel.message = match result {
            Ok(()) => {
                "Loading terrain or drawing… Current terrain retained on error or cancellation."
                    .to_owned()
            }
            Err(error) => {
                self.terrain_panel.editor.cancel_job();
                error
            }
        };
    }

    pub(in crate::desktop) fn accept_terrain_generation(
        &mut self,
        ctx: &ui::Context,
        result: PreparedGeneration,
    ) {
        if !self.in_terrain_editor() && !self.terrain_setup_regeneration_active() {
            return;
        }
        if matches!(
            self.terrain_panel.pending,
            Some(Operation::RefreshFamily(_))
        ) {
            self.accept_terrain_family_refresh(ctx, result);
            return;
        }
        if matches!(self.terrain_panel.pending, Some(Operation::Family(_))) {
            self.accept_terrain_family_generation(ctx, result);
            return;
        }
        let Some(Operation::Generate {
            ticket,
            source,
            root,
            settings,
            after,
            frontend_random,
            preference,
        }) = &self.terrain_panel.pending
        else {
            return;
        };
        if ticket.serial != result.owner_revision
            || self.terrain_panel.editor.pending() != Some(*ticket)
            || self.terrain_panel.editor.revision() != ticket.revision
        {
            return;
        }
        if root != &self.selected_root
            || !self
                .source
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, source))
        {
            self.terrain_panel.pending = None;
            self.terrain_panel.editor.cancel_job();
            self.terrain_panel.message =
                "The terrain source changed. Previous terrain and frontend random state retained."
                    .to_owned();
            return;
        }
        let (ticket, mut settings, after, frontend_random, preference) = (
            *ticket,
            settings.clone(),
            *after,
            *frontend_random,
            *preference,
        );
        self.terrain_panel.pending = None;
        match result.landscape {
            Some(bytes) => {
                settings.border_scalar = result.output.scalar;
                let Some(source_drawing) = result.output.source_drawing.as_ref() else {
                    self.terrain_panel.editor.cancel_job();
                    self.terrain_panel.message="Generated terrain has no retained source geometry. Previous terrain retained.".to_owned();
                    return;
                };
                match self.terrain_panel.editor.complete_render_with_preference(
                    ticket,
                    bytes,
                    settings,
                    Some(source_drawing),
                    preference,
                ) {
                    Ok(true) => {
                        if after == AfterGeneration::RegenerateSetup {
                            self.terrain_panel.setup_preview =
                                Some((result.preview, result.identity));
                            self.start_terrain_document_adoption(frontend_random);
                            return;
                        }
                        if let Some(random) = frontend_random {
                            self.terrain_panel.frontend_random = random;
                        }
                        self.terrain_panel.sync_settings();
                        let preview = self.accept_terrain_appearance(
                            ctx,
                            result.preview,
                            result.identity,
                            TerrainPreviewKind::Complete,
                        );
                        self.terrain_panel.message=preview.map(|()|"Terrain preview ready. Apply uses these exact complete landscape bytes.".to_owned()).unwrap_or_else(|error|error);
                        self.finish_terrain_action(after, ctx);
                    }
                    Ok(false) => {}
                    Err(error) => {
                        self.terrain_panel.editor.cancel_job();
                        self.terrain_panel.message = error;
                    }
                }
            }
            None => {
                self.terrain_panel.editor.cancel_job();
                let r = result.request.generation;
                let kind = if result.output.mode == Mode::Thumbnail {
                    TerrainPreviewKind::Thumbnail {
                        code: r.shape_seed,
                        roughness: r.roughness,
                    }
                } else {
                    TerrainPreviewKind::Shape {
                        code: r.shape_seed,
                        roughness: r.roughness,
                    }
                };
                let preview =
                    self.accept_terrain_appearance(ctx, result.preview, result.identity, kind);
                self.terrain_panel.message=preview.map(|()|"Shape preview ready. Generate complete terrain to include colors, objects and match placement.".to_owned()).unwrap_or_else(|error|error);
            }
        }
    }

    pub(in crate::desktop) fn accept_terrain_import(
        &mut self,
        ctx: &ui::Context,
        result: PreparedTerrainImport,
    ) {
        if self.terrain_setup_regeneration_active() {
            self.accept_setup_initial_terrain(ctx, result);
            return;
        }
        if !self.in_terrain_editor() {
            return;
        }
        let Some(Operation::Import { ticket }) = &self.terrain_panel.pending else {
            return;
        };
        if ticket.serial != result.owner_revision
            || self.terrain_panel.editor.pending() != Some(*ticket)
            || self.terrain_panel.editor.revision() != ticket.revision
        {
            return;
        }
        self.terrain_panel.pending = None;
        let identity = result.identity;
        let result = match result.payload {
            TerrainImportPayload::Drawing(drawing) => *drawing,
            TerrainImportPayload::StartLibrary(choices) => {
                self.terrain_panel.editor.cancel_job();
                self.terrain_panel.message=match self.accept_start_browser(ctx,identity,choices) {
                    Ok(())=>"Five original terrain choices loaded. Choose one to prepare a complete landscape; Setup remains unchanged.".to_owned(),
                    Err(error)=>error,
                };
                if self.terrain_panel.opening_controller
                    || (self.terrain_panel.frontend.browser
                        && self.terrain_panel.frontend.browser_requested)
                {
                    self.terrain_panel.opening_controller = false;
                    self.choose_start_terrain(0);
                }
                return;
            }
        };
        let complete = result.landscape.is_some();
        let attempt = (|| {
            let mut settings = self.terrain_panel.import_settings()?;
            settings.use_drawing = true;
            if let Some(names) = result.names {
                settings.theme = names.theme_path;
                settings.water = names.water_path;
            }
            if let Some(border) = result.border_scalar {
                settings.border_scalar = border;
                if border <= 1 {
                    settings.kind = if border == 0 {
                        TerrainKind::Open
                    } else {
                        TerrainKind::Cavern
                    };
                    settings.shape_seed =
                        w2_terrain::Request::shape_code(settings.shape_seed, settings.kind);
                }
            }
            let document = match result.landscape {
                Some(bytes) => TerrainDocument::from_landscape(bytes, settings)?,
                None => TerrainDocument::from_drawing(&result.drawing, settings)?,
            };
            self.terrain_panel.editor.cancel_job();
            let preference = self
                .terrain_panel
                .editor
                .document()
                .and_then(|document| document.generation_preference());
            self.terrain_panel
                .editor
                .select(document.with_generation_preference(preference));
            self.terrain_panel.sync_settings();
            self.accept_terrain_appearance(
                ctx,
                result.preview,
                identity,
                if complete {
                    TerrainPreviewKind::Complete
                } else {
                    TerrainPreviewKind::Drawing
                },
            )
        })();
        self.terrain_panel.message = match attempt {
            Ok(()) => {
                "Terrain imported into the editor. Setup remains unchanged until Apply.".to_owned()
            }
            Err(error) => {
                self.terrain_panel.editor.cancel_job();
                error
            }
        };
    }

    pub(super) fn in_terrain_editor(&self) -> bool {
        matches!(
            self.shell.view(),
            View::Editor(EditorKind::Terrain) | View::LibraryFeature(EditorKind::Terrain)
        )
    }
    pub(super) fn accept_terrain_appearance(
        &mut self,
        ctx: &ui::Context,
        preview: crate::preview::ResourcePreview,
        identity: [u8; 32],
        kind: TerrainPreviewKind,
    ) -> Result<(), String> {
        if let Some(image) = preview.image {
            let size = [usize::from(image.width), usize::from(image.height)];
            if size
                .iter()
                .any(|side| *side > ctx.input(|input| input.max_texture_side))
            {
                self.terrain_panel.color_texture = None;
                self.terrain_panel.color_identity = None;
                self.terrain_panel.preview_landscape = None;
                return Err("Terrain loaded, but this display cannot show its preview size. Previous Setup retained.".to_owned());
            }
            self.terrain_panel.preview_kind = kind;
            self.terrain_panel.preview_revision = self.terrain_panel.editor.revision();
            self.terrain_panel.preview_landscape = if matches!(kind, TerrainPreviewKind::Complete) {
                self.terrain_panel
                    .editor
                    .document()
                    .map(|document| Arc::clone(document.landscape()))
            } else {
                None
            };
            if self.terrain_panel.color_identity == Some(identity)
                && self.terrain_panel.color_texture.is_some()
            {
                return Ok(());
            }
            let image = ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba);
            let options = match self.scene_scaling_mode {
                ScalingMode::Classic => ui::TextureOptions::NEAREST,
                _ => ui::TextureOptions::LINEAR,
            };
            self.terrain_panel.color_texture =
                Some(ctx.load_texture("terrain-editor-appearance", image, options));
            self.terrain_panel.color_identity = Some(identity);
            Ok(())
        } else {
            self.terrain_panel.color_texture = None;
            self.terrain_panel.color_identity = None;
            self.terrain_panel.preview_landscape = None;
            Err(
                "Terrain loaded, but its visual preview is unavailable. Previous Setup retained."
                    .to_owned(),
            )
        }
    }

    pub(super) fn finish_terrain_error(&mut self) {
        if self.terrain_panel.pending.is_some() && !self.worker.busy() {
            let family_read = matches!(self.terrain_panel.pending.as_ref(), Some(Operation::FamilyStorage(operation)) if matches!(operation.as_ref(), storage::FamilyStorageOperation::Read { .. }));
            if matches!(
                self.terrain_panel.pending,
                Some(Operation::FamilyStorage(_))
            ) {
                self.terrain_panel.family_storage_blocked = true;
            }
            self.terrain_panel.pending = None;
            self.terrain_panel.editor.cancel_job();
            if !family_read {
                self.terrain_panel.opening_controller = false;
            }
            self.terrain_panel.setup_regeneration = false;
            self.terrain_panel.setup_browser = None;
            self.terrain_panel.setup_preview = None;
            self.terrain_panel.back_after_save = false;
            self.terrain_panel.message = format!(
                "{} Previous terrain and saved data retained.",
                self.data_message
            );
            if family_read {
                self.original_load_terrain_choices();
            }
        }
    }
    pub(in crate::desktop) fn terrain_editor_back(&mut self) -> bool {
        if !self.in_terrain_editor() {
            return true;
        }
        self.finish_terrain_error();
        if self.terrain_write_pending() {
            self.terrain_panel.back_after_save = true;
            self.terrain_panel.message = "Finishing the requested atomic terrain save…".to_owned();
            return false;
        }
        self.terrain_panel.pending = None;
        self.terrain_panel.opening_import = false;
        self.terrain_panel.opening_controller = false;
        self.terrain_panel.pending_focus = None;
        self.terrain_panel.editor.cancel();
        if let Some(opening) = self.terrain_panel.opening_controls.take() {
            self.terrain_panel.family_dirty |= self
                .terrain_panel
                .start_browser
                .as_ref()
                .map(|browser| (&browser.cards, &browser.mono))
                != opening
                    .browser
                    .as_ref()
                    .map(|browser| (&browser.cards, &browser.mono));
            self.terrain_panel.start_browser = opening.browser;
            self.terrain_panel.settings = opening.settings;
            self.terrain_panel.code = opening.code;
            self.terrain_panel.code_profile = opening.code_profile;
            self.terrain_panel.decoration = opening.decoration;
        } else {
            self.terrain_panel.sync_settings();
        }
        self.terrain_panel.mask_texture = None;
        self.terrain_panel.previous_pointer = None;
        if !self.worker.busy()
            && self.terrain_panel.start_browser.is_some()
            && self.terrain_panel.family_dirty
            && !self.terrain_panel.family_storage_blocked
            && self.walk_preferences.is_some()
        {
            self.save_terrain_family();
            if self.terrain_write_pending() {
                self.terrain_panel.back_after_save = true;
                return false;
            }
        }
        true
    }
}
