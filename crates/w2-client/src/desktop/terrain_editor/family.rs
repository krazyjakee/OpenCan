//! The five retained original terrain cards. Selecting an outer card clones it
//! into the center and regenerates that outer card only, as44366e..443c1d do.
use super::browser::FamilyCard;
use super::*;
pub(super) mod refresh;

pub(super) struct FamilyJob {
    ticket: GenerationTicket,
    root: Option<PathBuf>,
    source: Arc<NativeDirectory>,
    index: usize,
    selected: FamilyCard,
    replacement: FamilyCard,
    selected_texture: Option<ui::TextureHandle>,
    old_texture: Option<ui::TextureHandle>,
    random: w2_content::FrontendRandom,
    complete: Option<Box<PreparedGeneration>>,
}

impl DesktopShell {
    pub(super) fn apply_terrain_family_resource_controls(&mut self) -> Result<(), String> {
        if self.worker.busy() || self.terrain_panel.pending.is_some() {
            return Err("Finish the terrain operation before changing its resources.".to_owned());
        }
        let theme = self.terrain_panel.settings.theme.clone();
        let water = self.terrain_panel.settings.water.clone();
        if let Some(document) = self.terrain_panel.editor.document() {
            let mut settings = document.settings().clone();
            settings.theme = theme.clone();
            settings.water = water.clone();
            self.terrain_panel.editor.edit_settings(settings)?;
        }
        if let Some(browser) = &mut self.terrain_panel.start_browser {
            for card in &mut browser.cards {
                card.settings.theme = theme.clone();
                card.settings.water = water.clone();
            }
        }
        self.terrain_panel.message =
            "Terrain resources selected. Update the center appearance before Apply.".to_owned();
        Ok(())
    }
    pub(super) fn choose_terrain_family_card(&mut self, index: usize) {
        if index == 0 {
            self.choose_start_terrain(0);
            return;
        }
        match Self::terrain_frontend_factor()
            .and_then(|factor| self.choose_terrain_variation(index, factor))
        {
            Ok(()) => {}
            Err(error) => self.terrain_panel.message = error,
        }
    }

    pub(super) fn choose_terrain_variation(
        &mut self,
        index: usize,
        factor: u32,
    ) -> Result<(), String> {
        if !self.in_terrain_editor() || self.worker.busy() || self.terrain_panel.pending.is_some() {
            return Err(
                "Finish the current terrain operation before choosing another variation."
                    .to_owned(),
            );
        }
        if !(1..5).contains(&index) {
            return Err("Choose one of the four outer terrain variations.".to_owned());
        }
        let browser = self
            .terrain_panel
            .start_browser
            .as_ref()
            .ok_or("Load the terrain choices first.")?;
        if browser.root != self.selected_root {
            return Err("Reload terrain choices for the selected data folder.".to_owned());
        }
        let mut selected = browser.cards[index].clone();
        //444752 propagates the currently selected global theme/water to all five
        //controllers after the center clone. Candidate geometry remains its own.
        selected.settings.theme = self.terrain_panel.settings.theme.clone();
        selected.settings.water = self.terrain_panel.settings.water.clone();
        selected.settings.border_scalar = u32::from(selected.settings.kind == TerrainKind::Cavern);
        selected.settings.validate()?;
        let mut random = self.terrain_panel.frontend_random;
        let mut replacement = selected.clone();
        replacement.settings = replacement.settings.regenerated_with_preference(
            factor,
            replacement.preference,
            &mut random,
        );
        replacement.settings.border_scalar =
            u32::from(replacement.settings.kind == TerrainKind::Cavern);
        replacement.raw_label = Arc::from([]);
        let source = Arc::clone(self.source.as_ref().ok_or("Choose original data first.")?);
        let selected_texture = browser.textures[index].clone();
        let math = crate::terrain_generation::accepted_math_profile()?;
        let ticket = self.terrain_panel.editor.begin_generation()?;
        let request = GenerationJobRequest {
            owner_revision: ticket.serial,
            generation: selected.settings.request(
                if selected.drawing.is_some() {
                    Mode::Grafitti
                } else {
                    Mode::Generate
                },
                math,
            ),
            selection: ThemeSelection {
                theme_path: selected.settings.theme.clone(),
                water_path: selected.settings.water.clone(),
            },
            drawing: selected.drawing.clone(),
        };
        if let Err(error) = self.worker.generate_terrain(Arc::clone(&source), request) {
            self.terrain_panel.editor.cancel_job();
            return Err(error);
        }
        self.worker.bind_owner(self.job_owner_stamp());
        self.terrain_panel.pending = Some(Operation::Family(Box::new(FamilyJob {
            ticket,
            root: self.selected_root.clone(),
            source,
            index,
            selected,
            replacement,
            old_texture: selected_texture.clone(),
            selected_texture,
            random,
            complete: None,
        })));
        self.terrain_panel.message = "Preparing the selected landscape and its replacement variation… Previous terrain retained until both are ready.".to_owned();
        self.request_frontend_waveform(24);
        Ok(())
    }

    pub(super) fn accept_terrain_family_generation(
        &mut self,
        ctx: &ui::Context,
        result: PreparedGeneration,
    ) {
        let Some(Operation::Family(mut job)) = self.terrain_panel.pending.take() else {
            return;
        };
        if result.owner_revision != job.ticket.serial {
            self.terrain_panel.pending = Some(Operation::Family(job));
            return;
        }
        if !self.in_terrain_editor()
            || job.root != self.selected_root
            || !self
                .source
                .as_ref()
                .is_some_and(|source| Arc::ptr_eq(source, &job.source))
            || result.owner_revision != job.ticket.serial
            || self.terrain_panel.editor.pending() != Some(job.ticket)
            || self.terrain_panel.editor.revision() != job.ticket.revision
        {
            self.terrain_panel.editor.cancel_job();
            return;
        }
        if job.complete.is_none() {
            if result.landscape.is_none() {
                self.fail_terrain_family(
                    "The selected variation did not produce a complete landscape.".to_owned(),
                );
                return;
            }
            job.complete = Some(Box::new(result));
            if job.replacement.drawing.is_none() {
                let request = GenerationJobRequest {
                    owner_revision: job.ticket.serial,
                    generation: job.replacement.settings.request(
                        Mode::Thumbnail,
                        match crate::terrain_generation::accepted_math_profile() {
                            Ok(math) => math,
                            Err(error) => {
                                self.fail_terrain_family(error);
                                return;
                            }
                        },
                    ),
                    selection: ThemeSelection {
                        theme_path: job.replacement.settings.theme.clone(),
                        water_path: job.replacement.settings.water.clone(),
                    },
                    drawing: None,
                };
                match self
                    .worker
                    .generate_terrain(Arc::clone(&job.source), request)
                {
                    Ok(()) => {
                        self.worker.bind_owner(self.job_owner_stamp());
                        self.terrain_panel.pending = Some(Operation::Family(job));
                    }
                    Err(error) => self.fail_terrain_family(error),
                }
                return;
            }
            //48540f copies the retained source drawing for custom controllers;
            //the numeric random words do not change those thumbnail pixels.
            let texture = job.old_texture.clone();
            self.commit_terrain_family(ctx, *job, texture, None);
            return;
        }
        if result.output.mode != Mode::Thumbnail {
            self.fail_terrain_family(
                "The replacement variation did not produce a thumbnail.".to_owned(),
            );
            return;
        }
        let mono = Arc::new(result.output.masks[0].clone());
        let Some(image) = result.preview.image else {
            self.fail_terrain_family("The replacement variation has no preview image.".to_owned());
            return;
        };
        let size = [usize::from(image.width), usize::from(image.height)];
        if size != [160, 58]
            || image.rgba.len() != 160 * 58 * 4
            || size
                .iter()
                .any(|side| *side > ctx.input(|input| input.max_texture_side))
        {
            self.fail_terrain_family(
                "This display cannot show the replacement terrain thumbnail.".to_owned(),
            );
            return;
        }
        let texture = ctx.load_texture(
            format!("terrain-variation-{}-{}", job.ticket.serial, job.index),
            ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
            ui::TextureOptions::NEAREST,
        );
        self.commit_terrain_family(ctx, *job, Some(texture), Some(mono));
    }

    fn fail_terrain_family(&mut self, error: String) {
        self.terrain_panel.editor.cancel_job();
        self.terrain_panel.message = format!("{error} Previous terrain and variations retained.");
    }

    fn commit_terrain_family(
        &mut self,
        ctx: &ui::Context,
        mut job: FamilyJob,
        texture: Option<ui::TextureHandle>,
        replacement_mono: Option<Arc<MonoImage>>,
    ) {
        let Some(complete) = job.complete.take() else {
            return;
        };
        let Some(bytes) = complete.landscape else {
            return;
        };
        let mut settings = job.selected.settings.clone();
        settings.border_scalar = complete.output.scalar;
        let Some(drawing) = complete.output.source_drawing.as_ref() else {
            self.fail_terrain_family(
                "The selected variation has no editable source geometry.".to_owned(),
            );
            return;
        };
        match self.terrain_panel.editor.complete_render_with_preference(
            job.ticket,
            bytes,
            settings,
            Some(drawing),
            Some(job.selected.preference),
        ) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                self.fail_terrain_family(error);
                return;
            }
        }
        if let Some(browser) = &mut self.terrain_panel.start_browser {
            browser.mono[0] = browser.mono[job.index].clone();
            if let Some(mono) = replacement_mono {
                browser.mono[job.index] = Some(mono);
            }
            browser.cards[0] = job.selected;
            browser.textures[0] = job.selected_texture;
            browser.cards[job.index] = job.replacement;
            browser.textures[job.index] = texture;
            let theme = browser.cards[0].settings.theme.clone();
            let water = browser.cards[0].settings.water.clone();
            for card in &mut browser.cards {
                card.settings.theme = theme.clone();
                card.settings.water = water.clone();
            }
        }
        self.terrain_panel.frontend_random = job.random;
        self.terrain_panel.family_dirty = true;
        self.terrain_panel.sync_settings();
        let preview = self.accept_terrain_appearance(
            ctx,
            complete.preview,
            complete.identity,
            TerrainPreviewKind::Complete,
        );
        self.terrain_panel.message = preview.map(|()| "Variation selected. The chosen outer card has been regenerated; Apply selects the complete landscape for Setup.".to_owned()).unwrap_or_else(|error| error);
    }
}
