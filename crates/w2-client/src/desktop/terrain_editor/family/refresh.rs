//! Dialog288 command1031: four fresh outer cards, then new theme/water.
use super::*;

const ORDER: &[usize] = &[1, 4, 3, 2];
mod types;

pub(in crate::desktop::terrain_editor) struct RefreshJob {
    ticket: GenerationTicket,
    root: Option<PathBuf>,
    source: Arc<NativeDirectory>,
    cards: [FamilyCard; 5],
    textures: [Option<ui::TextureHandle>; 5],
    mono: [Option<Arc<MonoImage>>; 5],
    random: w2_content::FrontendRandom,
    cursor: usize,
    theme: String,
    water: String,
    order: &'static [usize],
    render_center: bool,
    center_pending: bool,
}

impl DesktopShell {
    pub(in crate::desktop::terrain_editor) fn refresh_terrain_variations(
        &mut self,
        factors: [u32; 4],
        ctx: &ui::Context,
    ) -> Result<(), String> {
        if !self.in_terrain_editor() || self.worker.busy() || self.terrain_panel.pending.is_some() {
            return Err(
                "Finish the current terrain operation before refreshing variations.".to_owned(),
            );
        }
        let browser = self
            .terrain_panel
            .start_browser
            .as_ref()
            .ok_or("Load terrain choices first.")?;
        if browser.root != self.selected_root {
            return Err("Reload terrain choices for the selected data folder.".to_owned());
        }
        let mut cards = browser.cards.clone();
        let textures = browser.textures.clone();
        let mono = browser.mono.clone();
        let themes = self.terrain_theme_choices(true);
        let waters = self.terrain_resource_choices("Water.dir");
        // The original rejection loop needs at least two supplied entries.
        // Smaller user catalogues cannot satisfy this action's resource change.
        if themes.len() < 2 || waters.len() < 2 {
            return Err(
                "Refreshing all variations requires at least two supplied themes and two waters."
                    .to_owned(),
            );
        }
        let source = Arc::clone(self.source.as_ref().ok_or("Choose original data first.")?);
        let mut random = self.terrain_panel.frontend_random;
        for (index, factor) in ORDER.iter().copied().zip(factors) {
            cards[index].settings = cards[index].settings.regenerated_with_preference(
                factor,
                cards[index].preference,
                &mut random,
            );
            cards[index].settings.border_scalar =
                u32::from(cards[index].settings.kind == TerrainKind::Cavern);
            cards[index].raw_label = Arc::from([]);
        }
        let old_theme = &self.terrain_panel.settings.theme;
        let theme = replacement_resource(&themes, old_theme, &mut random);
        //444702 searches combo item-data. A locked '-' full-list index has no
        //visible item and leaves the previous selection unchanged.
        let theme = if !self.menu_panel.terrain_themes_unlocked()
            && Path::new(&theme)
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('-'))
        {
            old_theme.clone()
        } else {
            theme
        };
        let water = replacement_resource(&waters, &self.terrain_panel.settings.water, &mut random);
        let ticket = self.terrain_panel.editor.begin_generation()?;
        let result = self.queue_terrain_family_refresh(
            ctx,
            Box::new(RefreshJob {
                ticket,
                root: self.selected_root.clone(),
                source,
                cards,
                textures,
                mono,
                random,
                cursor: 0,
                theme,
                water,
                order: ORDER,
                render_center: false,
                center_pending: false,
            }),
        );
        if result.is_err() {
            self.terrain_panel.editor.cancel_job();
        } else {
            self.request_frontend_waveform(25);
        }
        result
    }

    fn queue_terrain_family_refresh(
        &mut self,
        ctx: &ui::Context,
        mut job: Box<RefreshJob>,
    ) -> Result<(), String> {
        while job.cursor < job.order.len() && job.cards[job.order[job.cursor]].drawing.is_some() {
            job.cursor += 1;
        }
        let (index, mode, drawing) = if job.cursor == job.order.len() {
            if !job.render_center {
                self.commit_terrain_family_refresh(*job);
                return Ok(());
            }
            job.center_pending = true;
            (
                0,
                if job.cards[0].drawing.is_some() {
                    Mode::Grafitti
                } else {
                    Mode::Generate
                },
                job.cards[0].drawing.clone(),
            )
        } else {
            (job.order[job.cursor], Mode::Thumbnail, None)
        };
        let card = &job.cards[index];
        let request = GenerationJobRequest {
            owner_revision: job.ticket.serial,
            generation: card
                .settings
                .request(mode, crate::terrain_generation::accepted_math_profile()?),
            selection: ThemeSelection {
                theme_path: card.settings.theme.clone(),
                water_path: card.settings.water.clone(),
            },
            drawing,
        };
        if let Err(error) = self
            .worker
            .generate_terrain(Arc::clone(&job.source), request)
        {
            self.terrain_panel.editor.cancel_job();
            return Err(error);
        }
        self.worker.bind_owner(self.job_owner_stamp());
        self.terrain_panel.pending = Some(Operation::RefreshFamily(job));
        self.terrain_panel.message = "Refreshing four terrain variations… Previous terrain and choices retained until all previews are ready.".to_owned();
        ctx.request_repaint();
        Ok(())
    }

    pub(in crate::desktop::terrain_editor) fn accept_terrain_family_refresh(
        &mut self,
        ctx: &ui::Context,
        result: PreparedGeneration,
    ) {
        let Some(Operation::RefreshFamily(mut job)) = self.terrain_panel.pending.take() else {
            return;
        };
        if result.owner_revision != job.ticket.serial {
            self.terrain_panel.pending = Some(Operation::RefreshFamily(job));
            return;
        }
        if !self.in_terrain_editor()
            || job.root != self.selected_root
            || !self
                .source
                .as_ref()
                .is_some_and(|source| Arc::ptr_eq(source, &job.source))
            || self.terrain_panel.editor.pending() != Some(job.ticket)
            || self.terrain_panel.editor.revision() != job.ticket.revision
        {
            self.terrain_panel.editor.cancel_job();
            return;
        }
        if job.center_pending {
            self.commit_terrain_family_type(ctx, *job, result);
            return;
        }
        let index = job.order[job.cursor];
        let attempt = (|| {
            if result.output.mode != Mode::Thumbnail {
                return Err("A refreshed variation did not produce its thumbnail.".to_owned());
            }
            job.mono[index] = Some(Arc::new(result.output.masks[0].clone()));
            let image = result
                .preview
                .image
                .ok_or("A refreshed variation has no preview image.")?;
            let size = [usize::from(image.width), usize::from(image.height)];
            if size != [160, 58]
                || image.rgba.len() != 160 * 58 * 4
                || size
                    .iter()
                    .any(|side| *side > ctx.input(|input| input.max_texture_side))
            {
                return Err("This display cannot show a refreshed terrain thumbnail.".to_owned());
            }
            job.textures[index] = Some(ctx.load_texture(
                format!("terrain-refresh-{}-{index}", job.ticket.serial),
                ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
                ui::TextureOptions::NEAREST,
            ));
            job.cursor += 1;
            self.queue_terrain_family_refresh(ctx, job)
        })();
        if let Err(error) = attempt {
            self.terrain_panel.editor.cancel_job();
            self.terrain_panel.message =
                format!("{error} Previous terrain and variations retained.");
        }
    }

    fn commit_terrain_family_refresh(&mut self, mut job: RefreshJob) {
        self.terrain_panel.editor.cancel_job();
        let mut settings = self
            .terrain_panel
            .editor
            .document()
            .map(|document| document.settings().clone())
            .unwrap_or_else(|| job.cards[0].settings.clone());
        settings.theme = job.theme.clone();
        settings.water = job.water.clone();
        if self.terrain_panel.editor.document().is_some()
            && let Err(error) = self.terrain_panel.editor.edit_settings(settings.clone())
        {
            self.terrain_panel.message = error;
            return;
        }
        for card in &mut job.cards {
            card.settings.theme = job.theme.clone();
            card.settings.water = job.water.clone();
        }
        if let Some(browser) = &mut self.terrain_panel.start_browser {
            browser.mono = job.mono;
            browser.cards = job.cards;
            browser.textures = job.textures;
        }
        self.terrain_panel.settings = settings;
        self.terrain_panel.frontend_random = job.random;
        self.terrain_panel.family_dirty = true;
        self.terrain_panel.message = "Four terrain variations refreshed. The center geometry is retained; update its appearance before Apply.".to_owned();
    }
}

fn replacement_resource(
    choices: &[String],
    current: &str,
    random: &mut w2_content::FrontendRandom,
) -> String {
    loop {
        let candidate = &choices[usize::from(random.next_u15()) % choices.len()];
        if !candidate.eq_ignore_ascii_case(current) {
            return candidate.clone();
        }
    }
}
