//! The modern Terrain screen's door into the original editor's retained
//! state: the same document and history, brush strokes, landscape codes,
//! five-card chooser, named library and Setup adoption the 636×431 editor
//! drives. Nothing here owns terrain; it only reads and asks.
use super::browser::{FamilyCard, StartCard};
use super::*;

/// What the modern editor shows this frame.
pub(in crate::desktop) struct MenuTerrain {
    /// The worker or a terrain operation is busy.
    pub busy: bool,
    pub ready: bool,
    /// The document's landscape matches its drawing and controls.
    pub complete: bool,
    pub unsaved: bool,
    pub theme: String,
    pub water: String,
    pub kind: TerrainKind,
    /// The landscape code as the original code dialog offers it.
    pub code: String,
    pub message: String,
    /// Saved terrain names, once the library has loaded.
    pub saved: Option<Vec<String>>,
    pub selected: Option<String>,
    /// A save waiting for Replace confirmation.
    pub replace: Option<String>,
    /// A save waiting for its name to be accepted.
    pub naming: bool,
}

/// One of the five chooser cards.
pub(in crate::desktop) struct MenuTerrainCard {
    pub texture: Option<(ui::TextureId, ui::Vec2)>,
    pub label: Option<String>,
    pub kind: TerrainKind,
    pub code: String,
    pub drawn: bool,
}

impl MenuTerrainCard {
    fn new(card: &FamilyCard, texture: Option<&ui::TextureHandle>) -> Self {
        Self {
            texture: texture.map(|texture| (texture.id(), texture.size_vec2())),
            label: printable(&card.raw_label),
            kind: card.settings.kind,
            code: card.settings.canonical_code(),
            drawn: card.drawing.is_some(),
        }
    }
}

/// An original label, when it is plain printable ASCII.
fn printable(bytes: &[u8]) -> Option<String> {
    (!bytes.is_empty() && bytes.iter().all(|byte| matches!(*byte, 0x20..=0x7e)))
        .then(|| String::from_utf8_lossy(bytes).into_owned())
}

/// Pointer → terrain pixel over a canvas drawn at `rect`, as the original
/// drawing surface maps it.
pub(in crate::desktop) fn terrain_point(rect: ui::Rect, point: ui::Pos2) -> [i32; 2] {
    super::canvas::canvas_point(rect, point)
}

/// The rows of a square brush of half-width `r` swept from `from` to `to`,
/// as `(y, x0, x1)` spans on the map. Strokes only paint disks, so each span
/// becomes a radius-1 stroke.
pub(in crate::desktop) fn square_rows(
    from: [i32; 2],
    to: [i32; 2],
    r: i32,
) -> Vec<(i32, i32, i32)> {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let top = (from[1].min(to[1]) - r).max(0);
    let bottom = (from[1].max(to[1]) + r).min(HEIGHT as i32 - 1);
    let mut rows = Vec::new();
    for y in top..=bottom {
        // The part of the sweep whose square reaches this row.
        let (t0, t1) = if dy == 0 {
            (0.0, 1.0)
        } else {
            let a = (y - r - from[1]) as f32 / dy as f32;
            let b = (y + r - from[1]) as f32 / dy as f32;
            (a.min(b).max(0.0), a.max(b).min(1.0))
        };
        if t0 > t1 {
            continue;
        }
        let xa = from[0] as f32 + dx as f32 * t0;
        let xb = from[0] as f32 + dx as f32 * t1;
        rows.push((
            y,
            xa.min(xb).round() as i32 - r,
            xa.max(xb).round() as i32 + r,
        ));
    }
    rows
}

/// One mission's landscape for the terrain browser: the generation request
/// its own preparation makes, and a small chooser-style preview.
pub(in crate::desktop) struct MissionTerrain {
    pub mission: u8,
    pub request: GenerationJobRequest,
    /// Tightly packed RGBA and its size.
    pub preview: Option<([usize; 2], Vec<u8>)>,
}

/// Widest mission preview kept (45 full-size drawings would be ~240 MB).
const MISSION_PREVIEW_WIDTH: usize = 480;

/// Read the 45 mission landscapes on their own thread, so neither the UI
/// nor the shared worker waits, sending each as it is ready. Dropping the
/// receiver stops the reading.
pub(in crate::desktop) fn mission_terrains(
    source: Arc<NativeDirectory>,
) -> std::sync::mpsc::Receiver<Result<MissionTerrain, String>> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("menu-mission-terrains".into())
        .spawn(move || {
            for mission in 1..=crate::missions::MISSION_COUNT {
                if sender.send(mission_terrain(&source, mission)).is_err() {
                    return;
                }
            }
        });
    receiver
}

/// The checked mission bundle and the same request `prepare_mission` makes;
/// the preview is the chooser's (a seeded thumbnail, or the drawing).
fn mission_terrain(source: &NativeDirectory, mission: u8) -> Result<MissionTerrain, String> {
    let mut checkpoint = || Ok::<(), String>(());
    let id = crate::missions::MissionId::new(mission)?;
    let bundle = crate::missions::MissionBundle::load_checked(source, id, &mut checkpoint)?;
    let border = u32::from(bundle.landscape().record().modes[1] == 2);
    let request = crate::terrain_generation::mission_generation_request(
        source,
        bundle.landscape(),
        0,
        border,
        &mut checkpoint,
    )?;
    let preview = match &request.drawing {
        Some(drawing) => crate::terrain_generation::prepare_chooser_preview(drawing, || Ok(())),
        None => {
            let mut thumbnail = request.clone();
            thumbnail.generation.mode = Mode::Thumbnail;
            thumbnail.drawing = None;
            crate::terrain_generation::prepare_generation(source, thumbnail, || Ok(()))
                .map(|prepared| prepared.preview)
        }
    };
    Ok(MissionTerrain {
        mission,
        request,
        // A missing preview still leaves the landscape choosable.
        preview: preview
            .ok()
            .and_then(|preview| preview.image)
            .and_then(|image| {
                shrink(
                    [usize::from(image.width), usize::from(image.height)],
                    &image.rgba,
                    MISSION_PREVIEW_WIDTH,
                )
            }),
    })
}

/// Nearest-neighbour reduction of packed RGBA to at most `width` across.
fn shrink(size: [usize; 2], rgba: &[u8], width: usize) -> Option<([usize; 2], Vec<u8>)> {
    let [w, h] = size;
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return None;
    }
    if w <= width {
        return Some((size, rgba.to_vec()));
    }
    let out = [width, (h * width).div_ceil(w).max(1)];
    let mut pixels = Vec::with_capacity(out[0] * out[1] * 4);
    for y in 0..out[1] {
        let row = (y * h / out[1]).min(h - 1);
        for x in 0..out[0] {
            let at = (row * w + (x * w / out[0]).min(w - 1)) * 4;
            pixels.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    Some((out, pixels))
}

impl DesktopShell {
    /// The upkeep the original editor does before drawing, plus the steps
    /// its Files dialog and name dialog would run for the modern controls.
    pub(in crate::desktop) fn menu_terrain_maintain(&mut self, ctx: &ui::Context) {
        self.maintain_terrain_editor(ctx);
        if self.worker.busy() || self.terrain_panel.pending.is_some() {
            return;
        }
        if !self.terrain_panel.library.attempted {
            self.read_named_terrains(None);
            return;
        }
        // Save asks through the original name dialog; its OK takes the Name
        // field's text.
        if self.terrain_panel.library.name_dialog.is_some() {
            self.accept_named_terrain_name();
            if self.terrain_panel.library.name_attention {
                self.dismiss_named_terrain_attention();
                self.cancel_named_terrain_name();
                self.terrain_panel.message = self.terrain_panel.library.name_error.clone();
            }
        }
    }

    pub(in crate::desktop) fn menu_terrain_state(&self) -> MenuTerrain {
        let panel = &self.terrain_panel;
        let document = panel.editor.document();
        let named = &panel.library;
        MenuTerrain {
            busy: self.worker.busy() || panel.pending.is_some(),
            ready: document.is_some(),
            complete: document.is_some_and(|document| !document.needs_render()),
            unsaved: panel.editor.unsaved(),
            theme: panel.settings.theme.clone(),
            water: panel.settings.water.clone(),
            kind: panel.settings.kind,
            code: if panel.code.is_empty() || panel.code_profile == TerrainCodeProfile::Numeric {
                panel.settings.canonical_code()
            } else {
                panel.code.clone()
            },
            message: panel.message.clone(),
            saved: named.loaded.then(|| {
                named
                    .content
                    .entries
                    .iter()
                    .map(|(name, _)| name.clone())
                    .collect()
            }),
            selected: named.selected.clone(),
            replace: match &named.confirmation {
                Some(library::Confirmation::Replace { name, .. }) => Some(name.clone()),
                _ => None,
            },
            naming: named.name_dialog.is_some(),
        }
    }

    /// The current landscape bytes, to tell when a chosen terrain lands.
    pub(in crate::desktop) fn menu_terrain_landscape(&self) -> Option<Arc<[u8]>> {
        self.terrain_panel
            .editor
            .document()
            .map(|document| Arc::clone(document.landscape()))
    }

    /// The canvas picture: the complete landscape while it matches the
    /// drawing, else the drawing textured in its theme, else the drawing
    /// itself (white solid, dark empty).
    pub(in crate::desktop) fn menu_terrain_canvas(
        &mut self,
        ctx: &ui::Context,
    ) -> Option<(ui::TextureId, ui::Vec2)> {
        let document = self.terrain_panel.editor.document()?;
        let complete = !document.needs_render()
            && self
                .terrain_panel
                .preview_landscape
                .as_ref()
                .is_some_and(|bytes| Arc::ptr_eq(bytes, document.landscape()));
        if complete && let Some(texture) = &self.terrain_panel.color_texture {
            let shown = (texture.id(), texture.size_vec2());
            self.note_complete_terrain();
            return Some(shown);
        }
        if let Some(live) = self.live_terrain_canvas(ctx) {
            return Some(live);
        }
        if !self.refresh_terrain_drawing_texture(ctx) {
            return None;
        }
        let texture = self.terrain_panel.mask_texture.as_ref()?;
        Some((texture.id(), texture.size_vec2()))
    }

    /// One brush segment in terrain pixels, a disk or a square of `radius`.
    pub(in crate::desktop) fn menu_terrain_paint(
        &mut self,
        from: [i32; 2],
        to: [i32; 2],
        radius: u16,
        brush: Brush,
        square: bool,
    ) {
        if self.worker.busy() {
            return;
        }
        let editor = &mut self.terrain_panel.editor;
        let result = if square {
            square_rows(from, to, i32::from(radius))
                .into_iter()
                .try_for_each(|(y, x0, x1)| editor.stroke([x0, y], [x1, y], 1, brush))
        } else {
            editor.stroke(from, to, radius, brush)
        };
        match result {
            Ok(()) => {
                if let Some(document) = self.terrain_panel.editor.document() {
                    self.terrain_panel.settings.use_drawing = document.settings().use_drawing;
                }
                self.terrain_panel.sync_family_center();
            }
            Err(error) => self.terrain_panel.message = error,
        }
    }

    /// The stroke ends: one Undo step.
    pub(in crate::desktop) fn menu_terrain_end_stroke(&mut self) {
        self.terrain_panel.editor.end_stroke();
        self.terrain_panel.previous_pointer = None;
    }

    pub(in crate::desktop) fn menu_terrain_themes(&self) -> Vec<String> {
        self.terrain_theme_choices(false)
    }

    pub(in crate::desktop) fn menu_terrain_waters(&self) -> Vec<String> {
        self.terrain_resource_choices("Water.dir")
    }

    /// A theme or water for the terrain and the chooser cards, as the
    /// chooser's resource lists set them.
    pub(in crate::desktop) fn menu_terrain_resources(
        &mut self,
        theme: Option<String>,
        water: Option<String>,
    ) -> Result<(), String> {
        let old = self.terrain_panel.settings.clone();
        if let Some(theme) = theme {
            self.terrain_panel.settings.theme = theme;
        }
        if let Some(water) = water {
            self.terrain_panel.settings.water = water;
        }
        let result = self.apply_terrain_family_resource_controls();
        if result.is_err() {
            self.terrain_panel.settings = old;
        }
        result
    }

    /// Open or Cavern for the drawing, as the original drawing page's type.
    pub(in crate::desktop) fn menu_terrain_kind(
        &mut self,
        kind: TerrainKind,
    ) -> Result<(), String> {
        if self.worker.busy() || self.terrain_panel.pending.is_some() {
            return Err("Wait for the current terrain operation first.".to_owned());
        }
        let (old_kind, old_code) = (
            self.terrain_panel.settings.kind,
            self.terrain_panel.code.clone(),
        );
        self.terrain_panel.settings.kind = kind;
        if self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
            && let Ok(code) = crate::terrain_editor::parse_code(&self.terrain_panel.code)
        {
            self.terrain_panel.code = w2_terrain::Request::shape_code(code, kind).to_string();
        }
        if self.terrain_panel.editor.document().is_some() {
            let mut settings = self.terrain_panel.settings.clone();
            settings.use_drawing = true;
            let panel = &mut self.terrain_panel;
            // A code that cannot describe the new type is dropped, as any
            // other settings edit drops a code that no longer matches.
            let result = panel
                .editor
                .edit_settings_with_code(settings.clone(), panel.code_profile, &panel.code)
                .or_else(|_| panel.editor.edit_settings(settings));
            if let Err(error) = result {
                panel.settings.kind = old_kind;
                panel.code = old_code;
                return Err(error);
            }
            self.terrain_panel.sync_settings();
        }
        Ok(())
    }

    /// Generate from a landscape code, as the original code dialog's OK.
    /// An empty code is a new random landscape of the current type.
    pub(in crate::desktop) fn menu_terrain_load_code(&mut self, text: &str) -> Result<(), String> {
        let profile = if text.is_ascii() {
            TerrainCodeProfile::OriginalText
        } else {
            TerrainCodeProfile::Windows1252
        };
        if !text.is_empty() {
            match profile {
                TerrainCodeProfile::Windows1252 => TerrainCodeProvenance::parse_windows1252(text),
                _ => TerrainCodeProvenance::parse_text(text),
            }?;
        }
        if self.worker.busy() {
            return Err("Wait for the current terrain operation first.".to_owned());
        }
        self.terrain_panel.code = text.to_owned();
        self.terrain_panel.code_profile = profile;
        self.start_terrain_generation(Some(Mode::Generate), AfterGeneration::Preview);
        self.menu_terrain_started()
    }

    /// Import a monochrome BMP drawing through the Files dialog's import.
    pub(in crate::desktop) fn menu_terrain_import_bitmap(
        &mut self,
        path: &std::path::Path,
    ) -> Result<(), String> {
        let (Some(folder), Some(name)) = (
            path.parent().and_then(std::path::Path::to_str),
            path.file_name().and_then(std::ffi::OsStr::to_str),
        ) else {
            return Err("That file's path cannot be used.".to_owned());
        };
        self.terrain_panel.import_path = name.to_owned();
        self.terrain_panel.user_root = folder.to_owned();
        self.terrain_panel.import_kind = TerrainImportKind::MonoBmp;
        self.import_terrain_document();
        self.menu_terrain_started()
    }

    /// Load a saved terrain into the editor, as the saved-terrain choice.
    pub(in crate::desktop) fn menu_terrain_load_saved(&mut self, name: String) {
        self.terrain_panel.library.selected = Some(name.clone());
        self.terrain_panel.library.name = name.clone();
        self.read_named_terrains(Some(name));
    }

    pub(in crate::desktop) fn menu_terrain_name(&mut self) -> &mut String {
        &mut self.terrain_panel.library.name
    }

    /// Save as the Name field, through the original Save As (preparing the
    /// complete landscape first when the drawing changed).
    pub(in crate::desktop) fn menu_terrain_save(
        &mut self,
        ctx: &ui::Context,
    ) -> Result<(), String> {
        let name = self.terrain_panel.library.name.trim().to_owned();
        if !library::valid_name(&name) {
            return Err(
                "Use 1–32 letters or digits; spaces may follow the first character.".to_owned(),
            );
        }
        if !self.terrain_panel.library.loaded {
            return Err("The saved terrain library is not available yet.".to_owned());
        }
        self.terrain_panel.library.name = name;
        self.terrain_action(AfterGeneration::SaveNamed, ctx);
        Ok(())
    }

    pub(in crate::desktop) fn menu_terrain_replace(&mut self, replace: bool) {
        self.confirm_named_terrain(replace);
    }

    /// Use terrain: Setup adopts it (from Play), or the Library keeps it
    /// (from the Workshop), as the original Use/Keep landscape.
    pub(in crate::desktop) fn menu_terrain_use(&mut self, ctx: &ui::Context) {
        self.terrain_action(
            if self.shell.view() == View::Editor(EditorKind::Terrain) {
                AfterGeneration::Apply
            } else {
                AfterGeneration::KeepLibrary
            },
            ctx,
        );
    }

    /// The five chooser cards; the first is the current terrain.
    pub(in crate::desktop) fn menu_terrain_family(
        &mut self,
        ctx: &ui::Context,
    ) -> Option<Vec<MenuTerrainCard>> {
        self.ensure_terrain_family_center_texture(ctx);
        let browser = self
            .terrain_panel
            .start_browser
            .as_ref()
            .filter(|browser| browser.root == self.selected_root)?;
        Some(
            browser
                .cards
                .iter()
                .zip(&browser.textures)
                .map(|(card, texture)| MenuTerrainCard::new(card, texture.as_ref()))
                .collect(),
        )
    }

    /// The original five start.dat terrains this session loaded (a restored
    /// chooser has only its saved cards), with their identity.
    pub(in crate::desktop) fn menu_terrain_classic(
        &self,
    ) -> Option<([u8; 32], Arc<[StartTerrainChoice; 5]>)> {
        let browser = self
            .terrain_panel
            .start_browser
            .as_ref()
            .filter(|browser| browser.root == self.selected_root)?;
        Some((browser.identity, Arc::clone(browser.choices.as_ref()?)))
    }

    pub(in crate::desktop) fn menu_terrain_classic_card(
        choice: &StartTerrainChoice,
    ) -> MenuTerrainCard {
        MenuTerrainCard::new(&FamilyCard::from_choice(choice), None)
    }

    /// Restore or load the chooser cards, as opening the chooser does.
    pub(in crate::desktop) fn menu_terrain_load_family(&mut self) {
        self.load_initial_terrain_choices();
    }

    /// Reload the original five, as the chooser's Reload landscapes.
    pub(in crate::desktop) fn menu_terrain_load_classic(&mut self) {
        self.original_load_terrain_choices();
    }

    /// Choose a chooser card: the current one is prepared again, an outer
    /// one becomes current and gets a new replacement.
    pub(in crate::desktop) fn menu_terrain_choose(&mut self, index: usize) -> Result<(), String> {
        self.choose_terrain_family_card(index);
        self.menu_terrain_started()
    }

    /// Prepare one of the original five start.dat terrains.
    pub(in crate::desktop) fn menu_terrain_choose_classic(
        &mut self,
        index: usize,
    ) -> Result<(), String> {
        let card = self.start_terrain_card(|browser| {
            browser
                .choices
                .as_ref()
                .and_then(|choices| choices.get(index))
                .map(FamilyCard::from_choice)
        });
        self.generate_start_card(card, StartCard::Original(index));
        self.menu_terrain_started()
    }

    /// Prepare a mission's landscape as a chooser card: the request's code
    /// carries its type in the low bit, and a drawing makes it Grafitti.
    pub(in crate::desktop) fn menu_terrain_choose_mission(
        &mut self,
        terrain: &MissionTerrain,
    ) -> Result<(), String> {
        let request = &terrain.request;
        let generation = &request.generation;
        let kind = if generation.shape_seed & 1 == 1 {
            TerrainKind::Cavern
        } else {
            TerrainKind::Open
        };
        let card = FamilyCard {
            settings: TerrainSettings {
                shape_seed: generation.shape_seed,
                kind,
                decoration_seed: generation.decoration_seed,
                object_amount: generation.object_amount,
                roughness: generation.roughness,
                border_scalar: generation.border_scalar,
                use_drawing: request.drawing.is_some(),
                theme: request.selection.theme_path.clone(),
                water: request.selection.water_path.clone(),
            },
            preference: if kind == TerrainKind::Cavern { 2 } else { 1 },
            drawing: request.drawing.clone(),
            raw_label: Arc::from([]),
        };
        self.generate_start_card(Ok(card), StartCard::Mission(terrain.mission));
        self.menu_terrain_started()
    }

    /// An operation asked for just now started, or the reason it did not.
    fn menu_terrain_started(&self) -> Result<(), String> {
        if self.terrain_panel.pending.is_some() {
            Ok(())
        } else {
            Err(self.terrain_panel.message.clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_brush_sweeps_cover_the_squares_between_their_ends() {
        let rows = square_rows([100, 100], [100, 100], 5);
        assert_eq!(rows.len(), 11);
        assert!(rows.iter().all(|row| (row.1, row.2) == (95, 105)));
        // A diagonal sweep: the ends' squares and the band between them.
        let rows = square_rows([10, 10], [20, 20], 2);
        let span = |y: i32| rows.iter().find(|row| row.0 == y).map(|row| (row.1, row.2));
        assert_eq!(span(8), Some((8, 12)));
        assert_eq!(span(15), Some((11, 19)));
        assert_eq!(span(22), Some((18, 22)));
        // Rows off the map are dropped rather than clamped onto its edge.
        assert!(square_rows([5, 0], [5, 0], 3).iter().all(|row| row.0 >= 0));
    }
}
