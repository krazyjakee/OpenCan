//! Actual Terrain Library/Setup route. The one shared worker owns resource IO,
//! import, generation and atomic saves; only explicit Apply commits Setup.
use super::*;
use crate::terrain_editor::{
    Brush, GenerationTicket, MASK_BYTES, TerrainCodeProfile, TerrainCodeProvenance,
    TerrainDocument, TerrainEditor, TerrainSave, TerrainSettings,
};
use crate::terrain_generation::{
    GenerationJobRequest, PreparedGeneration, PreparedTerrainAdoption, PreparedTerrainImport,
    StartTerrainChoice, StartTerrainGraphic, TerrainImportKind, TerrainImportPayload,
    TerrainImportRequest, ThemeSelection,
};
use w2_terrain::{HEIGHT, Mode, MonoImage, TerrainKind, WIDTH};

mod browser;
mod canvas;
mod family;
mod frontend;
mod jobs;
mod library;
// The textured canvas while painting.
mod live;
// The modern Terrain screen's bridge.
pub(in crate::desktop) mod menu_access;
// Setup terrain for the modern Play screen.
pub(in crate::desktop) mod modern_setup;
mod regeneration;
// The Setup landscape remembered between launches.
mod setup_memory;
mod storage;

mod themes;

pub(super) struct TerrainPanel {
    frontend: frontend::OriginalTerrain,
    library: library::LibraryPanel,
    family_dirty: bool,
    family_load_attempted: bool,
    family_storage_blocked: bool,
    editor: TerrainEditor,
    settings: TerrainSettings,
    code: String,
    code_profile: TerrainCodeProfile,
    // Explicit presentation/frontend stream. It never borrows match RNG and
    // remains live across editor Cancel, as the original global stream does.
    frontend_random: w2_content::FrontendRandom,
    setup_regeneration: bool,
    setup_browser: Option<browser::StartBrowser>,
    setup_preview: Option<(crate::preview::ResourcePreview, [u8; 32])>,
    decoration: String,
    import_path: String,
    user_root: String,
    import_kind: TerrainImportKind,
    message: String,
    pending: Option<Operation>,
    storage_initialized: bool,
    opening_import: bool,
    opening_controller: bool,
    back_after_save: bool,
    applied: Option<TerrainDocument>,
    applied_root: Option<PathBuf>,
    library_selection: Option<TerrainDocument>,
    brush: Brush,
    radius: u16,
    cursor: [i32; 2],
    previous_pointer: Option<[i32; 2]>,
    mask_texture: Option<ui::TextureHandle>,
    live: live::LiveCanvas,
    mask_revision: Option<u64>,
    color_texture: Option<ui::TextureHandle>,
    color_identity: Option<[u8; 32]>,
    preview_kind: TerrainPreviewKind,
    preview_landscape: Option<Arc<[u8]>>,
    preview_revision: u64,
    start_browser: Option<browser::StartBrowser>,
    pending_focus: Option<ui::Id>,
    opening_controls: Option<TerrainControlSnapshot>,
}

struct TerrainControlSnapshot {
    browser: Option<browser::StartBrowser>,
    settings: TerrainSettings,
    code: String,
    code_profile: TerrainCodeProfile,
    decoration: String,
}

#[derive(Clone, Copy)]
enum TerrainPreviewKind {
    Complete,
    Drawing,
    Shape { code: u32, roughness: [u8; 2] },
    Thumbnail { code: u32, roughness: [u8; 2] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterGeneration {
    Preview,
    Apply,
    Save,
    SaveNamed,
    KeepLibrary,
    RegenerateSetup,
}
enum Operation {
    Family(Box<family::FamilyJob>),
    RefreshFamily(Box<family::refresh::RefreshJob>),
    Generate {
        ticket: GenerationTicket,
        source: Arc<NativeDirectory>,
        root: Option<PathBuf>,
        settings: TerrainSettings,
        after: AfterGeneration,
        frontend_random: Option<w2_content::FrontendRandom>,
        preference: Option<u8>,
    },
    Import {
        ticket: GenerationTicket,
    },
    SetupImport {
        ticket: GenerationTicket,
        factor: u32,
        source: Arc<NativeDirectory>,
        root: Option<PathBuf>,
        custom: Option<TerrainDocument>,
    },
    Adopt {
        ticket: GenerationTicket,
        document: TerrainDocument,
        source: Arc<NativeDirectory>,
        root: Option<PathBuf>,
        frontend_random: Option<w2_content::FrontendRandom>,
    },
    Load {
        ticket: GenerationTicket,
        prepared: Arc<std::sync::Mutex<Option<TerrainRestore>>>,
    },
    Save(TerrainSave),
    Library(Box<library::LibraryOperation>),
    FamilyStorage(Box<storage::FamilyStorageOperation>),
}

struct TerrainRestore {
    snapshot: TerrainSave,
    preview: crate::preview::ResourcePreview,
    identity: [u8; 32],
    encoded_length: usize,
    checksum: [u8; 32],
}

impl TerrainPanel {
    fn with_frontend_seed(seed: u32) -> Self {
        Self {
            frontend: frontend::OriginalTerrain::default(),
            library: library::LibraryPanel::default(),
            family_dirty: false, family_load_attempted: false, family_storage_blocked: false,
            editor: TerrainEditor::default(),
            settings: TerrainSettings { shape_seed: 0, kind: TerrainKind::Open, decoration_seed: 0,
                object_amount: 100, roughness: [50,50], border_scalar: 0, use_drawing: false,
                theme: "Data/LEVEL/CHEESE".to_owned(), water: "Data/Water/Purple".to_owned() },
            code: "0".to_owned(), code_profile: TerrainCodeProfile::Numeric,
            frontend_random: w2_content::FrontendRandom::new(seed), decoration: "0".to_owned(),
            setup_regeneration: false, setup_browser: None, setup_preview: None,
            import_path: "Data/land.dat".to_owned(), user_root: String::new(),
            import_kind: TerrainImportKind::Landscape,
            message: "Choose original text or the compatible decimal seed profile, or import terrain. Apply returns the checked landscape to Setup.".to_owned(),
            pending: None, storage_initialized: false, opening_import: false, opening_controller: false, back_after_save: false,
            applied: None, applied_root: None, library_selection: None,
            brush: Brush::Paint, radius: 8, cursor: [WIDTH as i32/2, HEIGHT as i32/2], previous_pointer: None,
            mask_texture: None, live: Default::default(), mask_revision: None, color_texture: None, color_identity: None, preview_kind:TerrainPreviewKind::Complete, preview_landscape:None, preview_revision:0, start_browser:None, pending_focus:None, opening_controls:None,
        }
    }
}

impl Default for TerrainPanel {
    fn default() -> Self {
        // A deterministic port startup policy, not a recovered original seed.
        Self::with_frontend_seed(1)
    }
}

impl TerrainPanel {
    fn sync_settings(&mut self) {
        if let Some(document) = self.editor.document() {
            self.settings = document.settings().clone();
            if let Some(code) = document.code_provenance() {
                self.code = code.entered().to_owned();
                self.code_profile = code.profile();
            } else {
                //Imported/v1 records do not claim a recovered original label.
                self.code = self.settings.code().to_string();
                self.code_profile = TerrainCodeProfile::Numeric;
            }
            self.decoration = self.settings.decoration_seed.to_string();
        }
        self.sync_family_center();
        self.mask_revision = None;
    }
    fn sync_family_center(&mut self) {
        let Some(document) = self.editor.document() else {
            return;
        };
        let Some(browser) = &mut self.start_browser else {
            return;
        };
        let settings = document.settings();
        let drawing = settings
            .use_drawing
            .then(|| Arc::new(document.drawing_image()));
        let preference = document
            .generation_preference()
            .unwrap_or(browser.cards[0].preference);
        if browser.cards[0].settings != *settings
            || browser.cards[0].drawing != drawing
            || browser.cards[0].preference != preference
        {
            browser.cards[0].settings = settings.clone();
            browser.mono[0] = drawing.clone();
            browser.cards[0].drawing = drawing;
            browser.cards[0].preference = preference;
            browser.cards[0].raw_label = Arc::from([]);
            browser.textures[0] = None;
            self.family_dirty = true;
        }
    }
    fn settings(&self) -> Result<TerrainSettings, String> {
        let mut settings = self.settings.clone();
        let retained_blank = self.code.is_empty()
            && self
                .editor
                .document()
                .and_then(|document| document.code_provenance())
                .is_some_and(|code| {
                    code.entered().is_empty()
                        && code.profile() == self.code_profile
                        && code.resolved() == settings.shape_seed
                        && code.roughness() == Some(settings.roughness)
                });
        if !retained_blank {
            match self.code_profile {
                TerrainCodeProfile::Numeric => settings.set_code(&self.code)?,
                TerrainCodeProfile::Canonical => settings.set_canonical_code(&self.code)?,
                TerrainCodeProfile::OriginalText => settings.set_text_code(&self.code)?,
                TerrainCodeProfile::Windows1252 => settings.set_windows1252_code(&self.code)?,
            }
        }
        settings.decoration_seed = crate::terrain_editor::parse_code(&self.decoration)?;
        settings.validate()?;
        Ok(settings)
    }
    fn import_settings(&self) -> Result<TerrainSettings, String> {
        // Loading a checked resource can repair invalid generation text. It
        // does not depend on that text or invent the resource's unknown seeds.
        let settings = self.settings().unwrap_or_else(|_| {
            self.editor
                .document()
                .map(|document| document.settings().clone())
                .unwrap_or_else(|| self.settings.clone())
        });
        settings.validate()?;
        Ok(settings)
    }
}

impl DesktopShell {
    pub(in crate::desktop) fn take_demo_terrain_state(&mut self) -> TerrainPanel {
        let previous = std::mem::take(&mut self.terrain_panel);
        self.terrain_panel.frontend_random = previous.frontend_random;
        self.terrain_panel.storage_initialized = true;
        self.terrain_panel.opening_import = false;
        self.terrain_panel.opening_controller = false;
        previous
    }

    /// The terrain document applied to Setup for this game-data folder, which
    /// multiplayer shares as a rebuild recipe.
    pub(in crate::desktop) fn applied_terrain(&self) -> Option<&TerrainDocument> {
        self.terrain_panel
            .applied
            .as_ref()
            .filter(|_| self.terrain_panel.applied_root == self.selected_root)
    }
}

impl DesktopShell {
    pub(super) fn open_terrain_editor(&mut self) {
        self.terrain_panel.setup_regeneration = false;
        self.terrain_panel.opening_controller = false;
        self.terrain_panel.setup_browser = None;
        self.terrain_panel.setup_preview = None;
        self.terrain_panel.frontend = frontend::OriginalTerrain::default();
        if self
            .terrain_panel
            .start_browser
            .as_ref()
            .is_some_and(|browser| browser.root != self.selected_root)
        {
            self.terrain_panel.start_browser = None;
            self.terrain_panel.family_load_attempted = false;
            self.terrain_panel.family_storage_blocked = false;
            self.terrain_panel.family_dirty = false;
        }
        let document = if self.shell.view() == View::LibraryFeature(EditorKind::Terrain) {
            self.terrain_panel.library_selection.clone()
        } else if self.scene_landscape_path == "UserTerrain/Selected.lnd"
            && self.terrain_panel.applied_root == self.selected_root
        {
            self.terrain_panel.applied.clone()
        } else {
            None
        };
        let keep_appearance = document.as_ref().is_some_and(|document| {
            !document.needs_render()
                && self
                    .terrain_panel
                    .preview_landscape
                    .as_ref()
                    .is_some_and(|bytes| Arc::ptr_eq(bytes, document.landscape()))
        });
        self.terrain_panel.editor.reopen(document);
        self.terrain_panel.pending = None;
        self.terrain_panel.pending_focus = None;
        self.terrain_panel.back_after_save = false;
        self.terrain_panel.previous_pointer = None;
        self.terrain_panel.mask_texture = None;
        self.terrain_panel.live = Default::default();
        if !keep_appearance {
            self.terrain_panel.color_texture = None;
            self.terrain_panel.color_identity = None;
            self.terrain_panel.preview_landscape = None;
        }
        self.terrain_panel.import_path = self.scene_landscape_path.clone();
        self.terrain_panel.import_kind = TerrainImportKind::Landscape;
        self.terrain_panel.user_root.clear();
        self.terrain_panel.opening_import = self.terrain_panel.editor.document().is_none();
        self.terrain_panel.sync_settings();
        self.terrain_panel.opening_controls = Some(TerrainControlSnapshot {
            browser: self.terrain_panel.start_browser.clone(),
            settings: self.terrain_panel.settings.clone(),
            code: self.terrain_panel.code.clone(),
            code_profile: self.terrain_panel.code_profile,
            decoration: self.terrain_panel.decoration.clone(),
        });
    }

    fn invert_terrain_drawing(&mut self) {
        if self.worker.busy() {
            self.terrain_panel.message =
                "Wait for the current terrain operation or cancel it first.".to_owned();
            return;
        }
        match self.terrain_panel.editor.invert_drawing() {
            Ok(()) => {
                self.terrain_panel.settings.use_drawing = true;
                self.terrain_panel.sync_family_center();
                self.terrain_panel.mask_revision = None;
                self.terrain_panel.previous_pointer = None;
                self.terrain_panel.message = "Terrain inverted. Update preview to regenerate texture and placements. Setup changes only after Apply.".to_owned();
            }
            Err(error) => self.terrain_panel.message = error,
        }
    }

    pub(super) fn terrain_editor(&mut self, ui: &mut ui::Ui) {
        ui.heading("Terrain browser and editor");
        self.maintain_terrain_editor(ui.ctx());
        self.terrain_editor_contents(ui);
    }

    fn maintain_terrain_editor(&mut self, ctx: &ui::Context) {
        self.finish_terrain_error();
        if !self.worker.busy()
            && self.terrain_panel.pending.is_none()
            && let Some(id) = self.terrain_panel.pending_focus.take()
        {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        if !self.terrain_panel.storage_initialized && !self.worker.busy() {
            self.terrain_panel.storage_initialized = true;
            self.load_saved_terrain();
        } else if self.terrain_panel.opening_import
            && !self.worker.busy()
            && self.terrain_panel.pending.is_none()
        {
            self.terrain_panel.opening_import = false;
            if self.source.is_some() {
                if self.shell.view() == View::Editor(EditorKind::Terrain)
                    && self.terrain_panel.editor.document().is_none()
                    && self
                        .scene_landscape_path
                        .eq_ignore_ascii_case("Data/land.dat")
                {
                    self.terrain_panel.opening_controller = true;
                    self.load_initial_terrain_choices();
                } else {
                    self.import_terrain_document();
                }
            }
        }
        if !self.worker.busy()
            && self.terrain_panel.pending.is_none()
            && self.terrain_panel.start_browser.is_some()
            && self.terrain_panel.family_dirty
            && !self.terrain_panel.family_storage_blocked
            && self.walk_preferences.is_some()
        {
            self.save_terrain_family();
        }
    }

    fn terrain_editor_contents(&mut self, ui: &mut ui::Ui) {
        ui.label(&self.terrain_panel.message);
        self.named_terrain_library(ui);
        if self.worker.busy() {
            ui.label("Terrain operation in progress… Previous Setup terrain remains selected.");
            if self.terrain_panel.pending.is_some()
                && !self.terrain_write_pending()
                && terrain_button(ui, "Cancel terrain operation", true).clicked()
            {
                self.worker.cancel();
                self.terrain_panel.pending = None;
                self.terrain_panel.editor.cancel_job();
                self.terrain_panel.opening_controller = false;
                self.terrain_panel.message =
                    "Terrain operation cancelled. Previous terrain retained.".to_owned();
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let enabled = !self.worker.busy();
        ui.push_id("terrain-interactive-controls", |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                ui.push_id("terrain-browser", |ui| self.terrain_browser(ui));
                ui.push_id("terrain-generation-controls", |ui| {
                    self.terrain_generation_controls(ui)
                });
                ui.separator();
                ui.push_id("terrain-brush-toolbar", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        terrain_pick(
                            ui,
                            &mut self.terrain_panel.brush,
                            Brush::Paint,
                            "Paint solid terrain",
                        );
                        terrain_pick(
                            ui,
                            &mut self.terrain_panel.brush,
                            Brush::Erase,
                            "Erase terrain",
                        );
                        let label = ui.label("Brush radius (terrain pixels)");
                        terrain_scroll(
                            &ui.add(
                                ui::DragValue::new(&mut self.terrain_panel.radius).range(1..=80),
                            )
                            .labelled_by(label.id),
                        );
                        if terrain_button(
                            ui,
                            "Undo terrain change",
                            self.terrain_panel.editor.can_undo(),
                        )
                        .clicked()
                        {
                            self.terrain_panel.editor.undo();
                            self.terrain_panel.sync_settings();
                        }
                        if terrain_button(
                            ui,
                            "Redo terrain change",
                            self.terrain_panel.editor.can_redo(),
                        )
                        .clicked()
                        {
                            self.terrain_panel.editor.redo();
                            self.terrain_panel.sync_settings();
                        }
                        if terrain_button(
                            ui,
                            "Invert terrain",
                            !self.worker.busy() && self.terrain_panel.editor.document().is_some(),
                        )
                        .clicked()
                        {
                            self.invert_terrain_drawing();
                        }
                    });
                });
                ui.push_id("terrain-drawing", |ui| self.terrain_canvas(ui));
                ui.push_id("terrain-preview-actions", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if terrain_button(
                            ui,
                            "Update terrain preview",
                            self.terrain_panel.editor.document().is_some(),
                        )
                        .clicked()
                        {
                            self.start_terrain_generation(None, AfterGeneration::Preview);
                        }
                        if terrain_button(ui, "New empty drawing", true).clicked() {
                            let image = MonoImage {
                                width: WIDTH as u16,
                                height: HEIGHT as u16,
                                rows: vec![0; MASK_BYTES],
                            };
                            let result = self.terrain_panel.settings().and_then(|settings| {
                                TerrainDocument::from_drawing(&image, settings).map(|document| {
                                    document.with_generation_preference(
                                        self.terrain_panel
                                            .editor
                                            .document()
                                            .and_then(|document| document.generation_preference()),
                                    )
                                })
                            });
                            match result {
                                Ok(document) => {
                                    self.terrain_panel.editor.select(document);
                                    self.terrain_panel.sync_settings();
                                }
                                Err(error) => self.terrain_panel.message = error,
                            }
                        }
                    });
                });
                ui.separator();
                ui.push_id("terrain-primary-actions", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if terrain_button(ui, "Save terrain", true).clicked() {
                            self.terrain_action(AfterGeneration::Save, ui.ctx());
                        }
                        if terrain_button(ui, "Restore saved terrain", true).clicked() {
                            self.load_saved_terrain();
                        }
                        if self.shell.view() == View::Editor(EditorKind::Terrain) {
                            if terrain_button(
                                ui,
                                "Apply terrain to setup",
                                self.terrain_panel.editor.document().is_some(),
                            )
                            .clicked()
                            {
                                self.terrain_action(AfterGeneration::Apply, ui.ctx());
                            }
                        } else if terrain_button(
                            ui,
                            "Keep terrain and return to Library",
                            self.terrain_panel.editor.document().is_some(),
                        )
                        .clicked()
                        {
                            self.terrain_action(AfterGeneration::KeepLibrary, ui.ctx());
                        }
                        if terrain_button(ui, "Cancel terrain edits", true).clicked() {
                            self.back();
                        }
                    });
                });
            });
        });
        if enabled && self.worker.busy() {
            self.terrain_panel.pending_focus = ui.ctx().memory(|memory| memory.focused());
        }
        if let Some(document) = self.terrain_panel.editor.document() {
            ui.label(if document.needs_render() {
                "Drawing changed. Update preview, Apply or Save to texture these edits."
            } else {
                "Complete terrain ready for Setup."
            });
            ui.label(if self.terrain_panel.editor.unsaved() {
                "Terrain has not been saved to your user folder."
            } else {
                "Saved terrain unchanged."
            });
        }
        if let Some(texture) = &self.terrain_panel.color_texture {
            let current = self.terrain_panel.editor.document();
            let current_complete = current.is_some_and(|document| {
                !document.needs_render()
                    && self
                        .terrain_panel
                        .preview_landscape
                        .as_ref()
                        .is_some_and(|source| Arc::ptr_eq(source, document.landscape()))
            });
            let caption = match self.terrain_panel.preview_kind {
                TerrainPreviewKind::Complete if current_complete => {
                    "Complete terrain appearance".to_owned()
                }
                TerrainPreviewKind::Complete => {
                    "Previous complete appearance (the current terrain differs)".to_owned()
                }
                TerrainPreviewKind::Drawing
                    if self.terrain_panel.preview_revision
                        == self.terrain_panel.editor.revision() =>
                {
                    "Imported drawing preview (prepare complete terrain before Apply)".to_owned()
                }
                TerrainPreviewKind::Drawing => {
                    "Previous imported drawing preview (the drawing or controls changed)".to_owned()
                }
                TerrainPreviewKind::Shape { code, roughness } => format!(
                    "Shape preview from code {code}, roughness {}/{} (this preview does not select a complete landscape)",
                    roughness[0], roughness[1]
                ),
                TerrainPreviewKind::Thumbnail { code, roughness } => format!(
                    "Thumbnail preview from code {code}, roughness {}/{} (this preview does not select a complete landscape)",
                    roughness[0], roughness[1]
                ),
            };
            ui.label(caption);
            let width = ui.available_width().min(WIDTH as f32);
            ui.add(
                ui::Image::new(texture)
                    .fit_to_exact_size(ui::vec2(width, width * HEIGHT as f32 / WIDTH as f32)),
            );
        }
    }

    fn terrain_browser(&mut self, ui: &mut ui::Ui) {
        ui.heading("Browse and import");
        let candidates: Vec<String> = self
            .source
            .as_ref()
            .map(|source| {
                source
                    .files()
                    .filter(|file| {
                        let p = file.path.to_ascii_lowercase();
                        p.ends_with(".lnd")
                            || matches!(
                                p.as_str(),
                                "data/land.dat"
                                    | "levels/start.dat"
                                    | "levels/preview.dat"
                                    | "levels/grafitti.dat"
                            )
                    })
                    .take(128)
                    .map(|file| file.path.clone())
                    .collect()
            })
            .unwrap_or_default();
        ui.small("Browse up to 128 original entries, or enter another supported relative filename below.");
        let label = ui.label("Original terrain file");
        let mut selected = None;
        let browser = ui::ComboBox::from_id_salt("terrain-original-browser")
            .selected_text(&self.terrain_panel.import_path)
            .show_ui(ui, |ui| {
                for path in candidates {
                    if ui
                        .selectable_label(path == self.terrain_panel.import_path, &path)
                        .clicked()
                    {
                        selected = Some(path);
                    }
                }
            })
            .response
            .labelled_by(label.id);
        terrain_scroll(&browser);
        if let Some(path) = selected {
            self.terrain_panel.import_path = path;
            self.terrain_panel.user_root.clear();
            self.terrain_panel.import_kind =
                match self.terrain_panel.import_path.to_ascii_lowercase().as_str() {
                    "levels/start.dat" => TerrainImportKind::StartLibrary,
                    "levels/preview.dat" | "levels/grafitti.dat" => TerrainImportKind::MonoImg,
                    _ => TerrainImportKind::Landscape,
                };
        }
        terrain_field(
            ui,
            "Import filename (relative to the selected folder)",
            "terrain-import-file",
            &mut self.terrain_panel.import_path,
        );
        terrain_field(
            ui,
            "Optional user import folder (outside original data)",
            "terrain-import-root",
            &mut self.terrain_panel.user_root,
        );
        let label = ui.label("Import format");
        let format = ui::ComboBox::from_id_salt("terrain-import-kind")
            .selected_text(match self.terrain_panel.import_kind {
                TerrainImportKind::Landscape => "Complete landscape (LND)",
                TerrainImportKind::MonoImg => "Monochrome drawing (IMG)",
                TerrainImportKind::MonoBmp => "Monochrome bitmap (BMP)",
                TerrainImportKind::StartLibrary => "Original five-terrain library (start.dat)",
            })
            .show_ui(ui, |ui| {
                terrain_pick(
                    ui,
                    &mut self.terrain_panel.import_kind,
                    TerrainImportKind::Landscape,
                    "Complete landscape (LND)",
                );
                terrain_pick(
                    ui,
                    &mut self.terrain_panel.import_kind,
                    TerrainImportKind::MonoImg,
                    "Monochrome drawing (IMG)",
                );
                terrain_pick(
                    ui,
                    &mut self.terrain_panel.import_kind,
                    TerrainImportKind::MonoBmp,
                    "Monochrome bitmap (BMP)",
                );
                terrain_pick(
                    ui,
                    &mut self.terrain_panel.import_kind,
                    TerrainImportKind::StartLibrary,
                    "Original five-terrain library (start.dat)",
                );
            })
            .response
            .labelled_by(label.id);
        terrain_scroll(&format);
        if terrain_button(ui, "Load selected terrain or drawing", true).clicked() {
            self.import_terrain_document();
        }
        if terrain_button(
            ui,
            "Browse the five original starting terrains",
            self.source.is_some(),
        )
        .clicked()
        {
            self.terrain_panel.import_path = "Levels/start.dat".to_owned();
            self.terrain_panel.user_root.clear();
            self.terrain_panel.import_kind = TerrainImportKind::StartLibrary;
            self.import_terrain_document();
        }
        ui.small("Drawings use 1920×696 mono pixels. Conventional black/white BMPs can also enlarge by whole pixels to that size. Fractional scaling, reduction and other palettes are unsupported; invalid imports keep your current terrain.");
        if self.terrain_panel.library_selection.is_some()
            && terrain_button(ui, "Choose retained Library terrain", true).clicked()
        {
            self.terrain_panel
                .editor
                .select(self.terrain_panel.library_selection.clone().unwrap());
            self.terrain_panel.sync_settings();
        }
        self.terrain_start_browser(ui);
    }

    fn terrain_generation_controls(&mut self, ui: &mut ui::Ui) {
        ui.heading("Generate terrain");
        ui.small("Imported landscapes do not contain their original source text. Code controls choose future generation; editing uses the retained drawing.");
        let old = self.terrain_panel.settings.clone();
        let old_code = self.terrain_panel.code.clone();
        let old_profile = self.terrain_panel.code_profile;
        let old_decor = self.terrain_panel.decoration.clone();
        terrain_code_profile(ui, &mut self.terrain_panel.code_profile);
        let label = ui.label(
            if self.terrain_panel.code_profile == TerrainCodeProfile::Numeric {
                "Numeric shape code"
            } else {
                "Landscape code"
            },
        );
        terrain_scroll(
            &ui.add(
                ui::TextEdit::singleline(&mut self.terrain_panel.code)
                    .id_salt("terrain-shape-code"),
            )
            .labelled_by(label.id),
        );
        if old_code != self.terrain_panel.code
            && self.terrain_panel.code_profile == TerrainCodeProfile::Canonical
        {
            self.terrain_panel.code_profile = TerrainCodeProfile::OriginalText;
        }
        ui.small("Original text keeps spaces and case, up to 32 encoded bytes; twelve hexadecimal characters restore shape and roughness. Select Windows-1252 for supported non-ASCII text. Decimal seed preserves the earlier numeric mode.");
        ui.horizontal_wrapped(|ui| {
            terrain_pick(
                ui,
                &mut self.terrain_panel.settings.kind,
                TerrainKind::Open,
                "Open terrain",
            );
            terrain_pick(
                ui,
                &mut self.terrain_panel.settings.kind,
                TerrainKind::Cavern,
                "Cavern terrain",
            );
        });
        if old_code != self.terrain_panel.code
            && self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
        {
            if let Ok(code) = crate::terrain_editor::parse_code(&self.terrain_panel.code) {
                self.terrain_panel.settings.kind = if code & 1 == 0 {
                    TerrainKind::Open
                } else {
                    TerrainKind::Cavern
                };
            }
        } else if old.kind != self.terrain_panel.settings.kind
            && self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
            && let Ok(code) = crate::terrain_editor::parse_code(&self.terrain_panel.code)
        {
            self.terrain_panel.code =
                w2_terrain::Request::shape_code(code, self.terrain_panel.settings.kind).to_string();
        }
        terrain_field(
            ui,
            "Decoration seed",
            "terrain-decoration-seed",
            &mut self.terrain_panel.decoration,
        );
        for index in 0..2 {
            let label = ui.label(if index == 0 {
                "Roughness at short segments"
            } else {
                "Roughness at long segments"
            });
            terrain_scroll(
                &ui.add(
                    ui::DragValue::new(&mut self.terrain_panel.settings.roughness[index])
                        .range(0..=100),
                )
                .labelled_by(label.id),
            );
        }
        let label = ui.label("Object amount (percent)");
        terrain_scroll(
            &ui.add(
                ui::DragValue::new(&mut self.terrain_panel.settings.object_amount).range(0..=100),
            )
            .labelled_by(label.id),
        );
        let themes = self.terrain_theme_choices(false);
        let waters: Vec<_> = self
            .source
            .as_ref()
            .map(|source| {
                source
                    .files()
                    .filter_map(|file| {
                        file.path
                            .rsplit_once('/')
                            .filter(|(_, name)| name.eq_ignore_ascii_case("Water.dir"))
                            .map(|(directory, _)| directory.to_owned())
                    })
                    .take(32)
                    .collect()
            })
            .unwrap_or_default();
        terrain_choice(
            ui,
            "Terrain theme",
            "terrain-theme",
            &mut self.terrain_panel.settings.theme,
            &themes,
        );
        terrain_choice(
            ui,
            "Water",
            "terrain-water",
            &mut self.terrain_panel.settings.water,
            &waters,
        );
        let mut border = self.terrain_panel.settings.border_scalar != 0;
        if terrain_check(ui, &mut border, "Top border for an edited drawing").changed() {
            self.terrain_panel.settings.border_scalar = u32::from(border);
        }
        if self.terrain_panel.settings.border_scalar > 1 {
            ui.small(format!("Imported border scalar {} is retained exactly. Its legacy mode name is unknown; toggling this control explicitly replaces it with 0 or 1.",self.terrain_panel.settings.border_scalar));
        }
        if old_code == self.terrain_panel.code
            && old.roughness != self.terrain_panel.settings.roughness
            && self.terrain_panel.code_profile != TerrainCodeProfile::Numeric
        {
            //A roughness edit is a new canonical code, rather than a false label
            //claiming the prior text still generated these different controls.
            self.terrain_panel.code = self.terrain_panel.settings.canonical_code();
            self.terrain_panel.code_profile = TerrainCodeProfile::Canonical;
        }
        if old.kind != self.terrain_panel.settings.kind
            || old.roughness != self.terrain_panel.settings.roughness
            || (self.terrain_panel.code_profile == TerrainCodeProfile::Numeric
                && old_code != self.terrain_panel.code
                && crate::terrain_editor::parse_code(&self.terrain_panel.code).is_ok())
        {
            self.terrain_panel.settings.use_drawing = false;
        }
        if (old != self.terrain_panel.settings
            || old_code != self.terrain_panel.code
            || old_profile != self.terrain_panel.code_profile
            || old_decor != self.terrain_panel.decoration)
            && !self.terrain_reserved_code_entered()
            && !(self.terrain_panel.code_profile != TerrainCodeProfile::Numeric
                && (old_code != self.terrain_panel.code
                    || old_profile != self.terrain_panel.code_profile))
            && let Ok(settings) = self.terrain_panel.settings()
            && self.terrain_panel.editor.document().is_some()
        {
            self.terrain_panel.settings = settings.clone();
            if let Err(error) = self.terrain_panel.editor.edit_settings_with_code(
                settings,
                self.terrain_panel.code_profile,
                &self.terrain_panel.code,
            ) {
                self.terrain_panel.message = error;
            }
        }
        ui.horizontal_wrapped(|ui| {
            if terrain_button(ui, "Preview shape", true).clicked() {
                self.start_terrain_generation(Some(Mode::Preview), AfterGeneration::Preview);
            }
            if terrain_button(ui, "Preview thumbnail", true).clicked() {
                self.start_terrain_generation(Some(Mode::Thumbnail), AfterGeneration::Preview);
            }
            if terrain_button(ui, "Generate complete terrain from code", true).clicked() {
                self.start_terrain_generation(Some(Mode::Generate), AfterGeneration::Preview);
            }
        });
    }

    fn terrain_action(&mut self, action: AfterGeneration, ctx: &ui::Context) {
        let result = self.terrain_panel.settings().and_then(|settings| {
            let doc = self
                .terrain_panel
                .editor
                .document()
                .ok_or("Choose or generate terrain first.")?;
            if *doc.settings() != settings || doc.needs_render() {
                return Ok(false);
            }
            Ok(true)
        });
        match result {
            Ok(false) => self.start_terrain_generation(None, action),
            Ok(true) => self.finish_terrain_action(action, ctx),
            Err(error) => self.terrain_panel.message = error,
        }
    }
    fn finish_terrain_action(&mut self, action: AfterGeneration, _ctx: &ui::Context) {
        match action {
            AfterGeneration::Preview => {}
            AfterGeneration::Save => self.save_terrain(),
            AfterGeneration::SaveNamed => self.open_named_terrain_name(),
            AfterGeneration::Apply => {
                self.start_editor_terrain_adoption();
            }
            AfterGeneration::KeepLibrary => {
                self.terrain_panel.library_selection =
                    self.terrain_panel.editor.document().cloned();
                self.back();
            }
            AfterGeneration::RegenerateSetup => {}
        }
    }
}

fn terrain_field(ui: &mut ui::Ui, label: &str, id: &str, value: &mut String) {
    let label = ui.label(label);
    terrain_scroll(
        &ui.add(
            ui::TextEdit::singleline(value)
                .id_salt(id)
                .char_limit(MAX_PATH_CHARS),
        )
        .labelled_by(label.id),
    );
}
fn terrain_choice(ui: &mut ui::Ui, label: &str, id: &str, value: &mut String, choices: &[String]) {
    let label = ui.label(label);
    let response = ui::ComboBox::from_id_salt(id)
        .selected_text(&*value)
        .show_ui(ui, |ui| {
            for choice in choices {
                terrain_pick(ui, value, choice.clone(), choice);
            }
        })
        .response
        .labelled_by(label.id);
    terrain_scroll(&response);
}
fn terrain_button(ui: &mut ui::Ui, label: &str, enabled: bool) -> ui::Response {
    // Keep the former scoped button's identity while allowing the surrounding
    // wrapped row to place the entire control before interaction and paint.
    let id = ui.id().with(("terrain-button", label)).with(0_u64);
    let response = ui.add_enabled(enabled, ui::Button::new(label).id(id).wrap());
    terrain_scroll(&response);
    response
}
fn terrain_pick<T: PartialEq>(
    ui: &mut ui::Ui,
    value: &mut T,
    selected: T,
    label: &str,
) -> ui::Response {
    let response = ui.selectable_value(value, selected, label);
    terrain_scroll(&response);
    response
}
fn terrain_check(ui: &mut ui::Ui, value: &mut bool, label: &str) -> ui::Response {
    let response = ui.checkbox(value, label);
    terrain_scroll(&response);
    response
}
fn terrain_scroll(response: &ui::Response) {
    if response.has_focus()
        && (response.gained_focus()
            || !response
                .interact_rect
                .expand(0.5)
                .contains_rect(response.rect))
    {
        // Keyboard/controller focus must reveal the complete control before it
        // can be activated. Recheck clipping after retained content reflows.
        response
            .scroll_to_me_animation(Some(ui::Align::Center), ui::style::ScrollAnimation::none());
    }
}

//Both original and fallback code-entry controls share one explicit profile.
fn terrain_code_profile(ui: &mut ui::Ui, profile: &mut TerrainCodeProfile) {
    let label = match profile {
        TerrainCodeProfile::Numeric => "Decimal seed",
        TerrainCodeProfile::Canonical | TerrainCodeProfile::OriginalText => "Original text",
        TerrainCodeProfile::Windows1252 => "Original text (Windows-1252)",
    };
    ui::ComboBox::from_id_salt("terrain-code-profile")
        .selected_text(label)
        .show_ui(ui, |ui| {
            terrain_pick(ui, profile, TerrainCodeProfile::Numeric, "Decimal seed");
            terrain_pick(
                ui,
                profile,
                TerrainCodeProfile::OriginalText,
                "Original text",
            );
            terrain_pick(
                ui,
                profile,
                TerrainCodeProfile::Windows1252,
                "Original text (Windows-1252)",
            );
        });
}
