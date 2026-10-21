//! Combo1021: preference setters in0,4,3,2,1 order; rerender1,4,0,3,2.
use super::*;

impl DesktopShell {
    pub(in crate::desktop::terrain_editor) fn change_terrain_family_type(
        &mut self,
        preference: u8,
        ctx: &ui::Context,
    ) -> Result<(), String> {
        if !self.in_terrain_editor() || self.worker.busy() || self.terrain_panel.pending.is_some() {
            return Err("Finish the terrain operation before changing its type.".to_owned());
        }
        if preference > 2 {
            return Err("Choose Random, Open or Cavern terrain.".to_owned());
        }
        let browser = self
            .terrain_panel
            .start_browser
            .as_ref()
            .ok_or("Load terrain choices first.")?;
        if browser.root != self.selected_root {
            return Err("Reload choices for the selected data folder.".to_owned());
        }
        if browser.cards[0].preference == preference {
            return Ok(());
        }
        let mut cards = browser.cards.clone();
        let textures = browser.textures.clone();
        let mono = browser.mono.clone();
        let mut random = self.terrain_panel.frontend_random;
        let theme = self.terrain_panel.settings.theme.clone();
        let water = self.terrain_panel.settings.water.clone();
        for index in [0, 4, 3, 2, 1] {
            cards[index].preference = preference;
            cards[index].settings = cards[index]
                .settings
                .with_generation_preference(preference, &mut random);
            cards[index].settings.border_scalar =
                u32::from(cards[index].settings.kind == TerrainKind::Cavern);
            cards[index].settings.theme = theme.clone();
            cards[index].settings.water = water.clone();
        }
        let source = Arc::clone(self.source.as_ref().ok_or("Choose original data first.")?);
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
                order: &[1, 4, 0, 3, 2],
                render_center: true,
                center_pending: false,
            }),
        );
        if result.is_err() {
            self.terrain_panel.editor.cancel_job();
        } else {
            self.request_frontend_waveform(24);
        }
        result
    }

    pub(super) fn commit_terrain_family_type(
        &mut self,
        ctx: &ui::Context,
        mut job: RefreshJob,
        result: PreparedGeneration,
    ) {
        let Some(bytes) = result.landscape else {
            self.terrain_panel.editor.cancel_job();
            self.terrain_panel.message = "The new terrain type did not produce a complete landscape. Previous terrain retained.".to_owned();
            return;
        };
        let Some(drawing) = result.output.source_drawing.as_ref() else {
            self.terrain_panel.editor.cancel_job();
            self.terrain_panel.message =
                "The new terrain type has no editable source. Previous terrain retained."
                    .to_owned();
            return;
        };
        let mut settings = job.cards[0].settings.clone();
        settings.border_scalar = result.output.scalar;
        match self.terrain_panel.editor.complete_render_with_preference(
            job.ticket,
            bytes,
            settings.clone(),
            Some(drawing),
            Some(job.cards[0].preference),
        ) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                self.terrain_panel.editor.cancel_job();
                self.terrain_panel.message = error;
                return;
            }
        }
        job.cards[0].settings = settings;
        if let Some(browser) = &mut self.terrain_panel.start_browser {
            browser.mono = job.mono;
            browser.cards = job.cards;
            browser.textures = job.textures;
        }
        self.terrain_panel.frontend_random = job.random;
        self.terrain_panel.family_dirty = true;
        self.terrain_panel.sync_settings();
        self.terrain_panel.message = self.accept_terrain_appearance(ctx, result.preview, result.identity, TerrainPreviewKind::Complete)
            .map(|()| "Terrain type selected. Seeds and roughness retained; all five silhouettes updated. Apply selects the complete center for Setup.".to_owned())
            .unwrap_or_else(|error| error);
    }
}
