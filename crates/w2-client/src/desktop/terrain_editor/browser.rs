//! Retained original choices, rendered by the same normal Terrain screen.
//! Raw legacy words/names remain in the checked host result; selection asks the
//! existing generator to make complete terrain, without enlarging a thumbnail.
use super::*;

#[derive(Clone)]
pub(super) struct StartBrowser {
    pub(super) root: Option<PathBuf>,
    pub(super) identity: [u8; 32],
    pub(super) choices: Option<Arc<[StartTerrainChoice; 5]>>,
    pub(super) textures: [Option<ui::TextureHandle>; 5],
    // Actual retained mono presentation, independent of recipe/custom-drawing intent.
    pub(super) mono: [Option<Arc<MonoImage>>; 5],
    pub(super) cards: [FamilyCard; 5],
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct FamilyCard {
    pub(super) settings: TerrainSettings,
    pub(super) preference: u8,
    pub(super) drawing: Option<Arc<MonoImage>>,
    pub(super) raw_label: Arc<[u8]>,
}

impl FamilyCard {
    pub(super) fn from_choice(choice: &StartTerrainChoice) -> Self {
        let drawing = match &choice.graphic {
            StartTerrainGraphic::Drawing(image) => Some(Arc::clone(image)),
            _ => None,
        };
        Self {
            settings: TerrainSettings {
                shape_seed: choice.intent.shape_seed,
                kind: choice.intent.kind,
                decoration_seed: choice.intent.decoration_seed,
                object_amount: choice.intent.object_amount,
                roughness: choice.intent.roughness,
                border_scalar: u32::from(choice.intent.kind == TerrainKind::Cavern),
                use_drawing: drawing.is_some(),
                theme: choice.selection.theme_path.clone(),
                water: choice.selection.water_path.clone(),
            },
            preference: choice.raw_modes[0],
            drawing,
            raw_label: Arc::clone(&choice.raw_label),
        }
    }
}
impl StartBrowser {
    pub(super) fn original_texture(&self, index: usize) -> Option<&ui::TextureHandle> {
        self.textures.get(index)?.as_ref()
    }
    pub(super) fn new(
        ctx: &ui::Context,
        root: Option<PathBuf>,
        identity: [u8; 32],
        choices: Arc<[StartTerrainChoice; 5]>,
    ) -> Result<Self, String> {
        let mut textures = std::array::from_fn(|_| None);
        for (index, choice) in choices.iter().enumerate() {
            if choice.raw_label.len() > 254 {
                return Err("Original terrain label exceeds its supported bound.".to_owned());
            }
            if let Some(image) = &choice.preview.image {
                let size = [usize::from(image.width), usize::from(image.height)];
                if size.contains(&0)
                    || size[0] * size[1] > crate::preview::MAX_PREVIEW_PIXELS
                    || image.rgba.len() != size[0] * size[1] * 4
                {
                    return Err("Original terrain preview has inconsistent dimensions.".to_owned());
                }
                if size
                    .iter()
                    .all(|side| *side <= ctx.input(|input| input.max_texture_side))
                {
                    textures[index] = Some(ctx.load_texture(
                        format!("original-terrain-choice-{index}"),
                        ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
                        ui::TextureOptions::NEAREST,
                    ));
                }
            }
        }
        Ok(Self {
            root,
            identity,
            cards: std::array::from_fn(|index| FamilyCard::from_choice(&choices[index])),
            mono: std::array::from_fn(|index| {
                Some(match &choices[index].graphic {
                    StartTerrainGraphic::Thumbnail(image) | StartTerrainGraphic::Drawing(image) => {
                        image.clone()
                    }
                })
            }),
            choices: Some(choices),
            textures,
        })
    }
}

impl DesktopShell {
    pub(super) fn ensure_terrain_family_center_texture(&mut self, ctx: &ui::Context) {
        let Some(browser) = &mut self.terrain_panel.start_browser else {
            return;
        };
        if browser.root != self.selected_root || browser.textures[0].is_some() {
            return;
        }
        let drawing = match browser.mono[0]
            .as_ref()
            .or(browser.cards[0].drawing.as_ref())
        {
            Some(drawing) => Arc::clone(drawing),
            None => {
                let Some(document) = self.terrain_panel.editor.document() else {
                    return;
                };
                let card = &browser.cards[0];
                if document.needs_render()
                    || document.settings() != &card.settings
                    || document.settings() != &self.terrain_panel.settings
                    || document.settings().use_drawing
                    || document
                        .generation_preference()
                        .is_some_and(|preference| preference != card.preference)
                {
                    return;
                }
                // Undo can restore a generated centre after its cached card
                // texture was invalidated. Its exact retained source geometry
                // is still available, independently of the textured landscape.
                Arc::new(document.drawing_image())
            }
        };
        let size = [usize::from(drawing.width), usize::from(drawing.height)];
        if size
            .iter()
            .any(|side| *side > ctx.input(|input| input.max_texture_side))
        {
            return;
        }
        browser.mono[0] = Some(drawing.clone());
        self.terrain_panel.family_dirty = true;
        let preview = match crate::terrain_generation::prepare_chooser_preview(&drawing, || Ok(()))
        {
            Ok(preview) => preview,
            Err(error) => {
                self.terrain_panel.message = error;
                return;
            }
        };
        let Some(image) = preview.image else {
            return;
        };
        browser.textures[0] = Some(ctx.load_texture(
            format!(
                "terrain-family-current-drawing-{:02x?}",
                crate::terrain_generation::CHOOSER_PRESENTATION
            ),
            ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
            ui::TextureOptions::NEAREST,
        ));
    }

    pub(super) fn terrain_start_browser(&mut self, ui: &mut ui::Ui) {
        self.ensure_terrain_family_center_texture(ui.ctx());
        let Some(browser) = &self.terrain_panel.start_browser else {
            return;
        };
        ui.heading(format!(
            "Current terrain and {} variations",
            browser.cards.len() - 1
        ));
        ui.label("An outer choice becomes the center and receives a new replacement. Setup changes only when you Apply.");
        let previous_type = browser.cards[0].preference;
        let mut preferred_type = previous_type;
        let mut selected = None;
        let label = ui.label("Landscape type");
        let choice = ui::ComboBox::from_id_salt("terrain-family-type-fallback")
            .selected_text(match previous_type {
                0 => "Random type",
                2 => "Cavern terrain",
                _ => "Open terrain",
            })
            .show_ui(ui, |ui| {
                for (value, name) in [
                    (0, "Random type"),
                    (1, "Open terrain"),
                    (2, "Cavern terrain"),
                ] {
                    ui.selectable_value(&mut preferred_type, value, name);
                }
            })
            .response
            .labelled_by(label.id);
        terrain_scroll(&choice);
        for (index, choice) in browser.cards.iter().enumerate() {
            ui.push_id(("original-terrain-card",index),|ui| {
                ui.group(|ui| {
                    ui.label(format!("Original terrain {}",index+1));
                    match printable_label(&choice.raw_label) {
                        Some(label) if !label.is_empty()=>{ui.label(label);},
                        Some(_)=>{ui.label("No original display label.");},
                        _=>{ui.label("Original label uses an unsupported display encoding; raw bytes retained.");},
                    }
                    if let Some(texture)=&browser.textures[index] {
                        let width=ui.available_width().min(160.0);
                        ui.add(ui::Image::new(texture).fit_to_exact_size(ui::vec2(width,width*58.0/160.0)));
                    } else {ui.label("Thumbnail unavailable on this display; the checked choice is retained.");}
                    let intent=&choice.settings;
                    ui.label(format!("Code {} · decoration seed {}",intent.code(),intent.decoration_seed));
                    ui.label(format!("Theme {} · water {}",intent.theme,intent.water));
                    ui.label(if choice.drawing.is_some() {"Saved edited drawing; complete grafitti terrain will be prepared."} else {"Seeded thumbnail; complete terrain will be generated."});
                    if terrain_button(ui,&format!("Choose original terrain {}",index+1),true).clicked() {selected=Some(index);}
                });
            });
        }
        if preferred_type != previous_type {
            if let Err(error) = self.change_terrain_family_type(preferred_type, ui.ctx()) {
                self.terrain_panel.message = error;
            }
        } else if let Some(index) = selected {
            self.choose_terrain_family_card(index);
        }
    }

    pub(super) fn accept_start_browser(
        &mut self,
        ctx: &ui::Context,
        identity: [u8; 32],
        choices: Arc<[StartTerrainChoice; 5]>,
    ) -> Result<(), String> {
        if self
            .terrain_panel
            .start_browser
            .as_ref()
            .is_some_and(|browser| {
                browser.identity == identity && browser.root == self.selected_root
            })
        {
            return Ok(());
        }
        let browser = StartBrowser::new(ctx, self.selected_root.clone(), identity, choices)?;
        self.terrain_panel.start_browser = Some(browser);
        self.terrain_panel.family_dirty = true;
        self.terrain_panel.opening_import = false;
        Ok(())
    }

    pub(super) fn choose_start_terrain(&mut self, index: usize) {
        let choice = self.start_terrain_card(|browser| browser.cards.get(index).cloned());
        self.generate_start_card(choice, StartCard::Original(index));
    }

    /// A card of the retained five-card browser for this data folder.
    pub(super) fn start_terrain_card(
        &self,
        card: impl FnOnce(&StartBrowser) -> Option<FamilyCard>,
    ) -> Result<FamilyCard, String> {
        let browser = self
            .terrain_panel
            .start_browser
            .as_ref()
            .ok_or("Load the original starting-terrain library first.")?;
        if browser.root != self.selected_root {
            return Err(
                "The starting-terrain library belongs to a different game-data folder.".to_owned(),
            );
        }
        card(browser).ok_or_else(|| "Choose one of the five original terrains.".to_owned())
    }

    /// Prepare complete terrain for one chooser card. The modern browser also
    /// passes an original start.dat choice the outer cards have since replaced.
    pub(super) fn generate_start_card(
        &mut self,
        card: Result<FamilyCard, String>,
        from: StartCard,
    ) {
        if self.worker.busy() {
            self.terrain_panel.message =
                "Wait for the current terrain operation or cancel it first.".to_owned();
            return;
        }
        let attempt = (|| {
            let choice = &card?;
            let preference = Some(choice.preference);
            let math = crate::terrain_generation::accepted_math_profile()?;
            let ticket = self.terrain_panel.editor.begin_generation()?;
            let mut settings = choice.settings.clone();
            // The verified frontend Grafitti caller passes kind==2 as its
            // separate border argument; no secondary-mode meaning is guessed.
            // A mission keeps the border its own LEV names.
            if let StartCard::Original(_) = from {
                settings.border_scalar = u32::from(choice.settings.kind == TerrainKind::Cavern);
            }
            let request = GenerationJobRequest {
                owner_revision: ticket.serial,
                generation: settings.request(
                    if choice.drawing.is_some() {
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
                drawing: choice.drawing.clone(),
            };
            settings.validate()?;
            let source = Arc::clone(
                self.source
                    .as_ref()
                    .ok_or("Choose your original game-data folder first.")?,
            );
            self.worker.generate_terrain(Arc::clone(&source), request)?;
            self.worker.bind_owner(self.job_owner_stamp());
            self.terrain_panel.pending = Some(Operation::Generate {
                source,
                root: self.selected_root.clone(),
                ticket,
                settings,
                after: AfterGeneration::Preview,
                frontend_random: None,
                preference,
            });
            Ok(())
        })();
        self.terrain_panel.message = match attempt {
            Ok(()) => match from {
                StartCard::Original(index) => format!(
                    "Preparing original terrain {}… Previous Setup retained until Apply.",
                    index + 1
                ),
                StartCard::Mission(mission) => format!(
                    "Preparing mission {mission}'s terrain… Previous Setup retained until Apply."
                ),
            },
            Err(error) => {
                self.terrain_panel.editor.cancel_job();
                error
            }
        };
    }
}

/// Where a prepared chooser card came from.
#[derive(Clone, Copy)]
pub(super) enum StartCard {
    /// One of the five original starting terrains.
    Original(usize),
    /// A mission's landscape (1..=45), from the modern browser.
    Mission(u8),
}

fn printable_label(bytes: &[u8]) -> Option<&str> {
    if !bytes.iter().all(|byte| matches!(*byte, 0x20..=0x7e)) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}
