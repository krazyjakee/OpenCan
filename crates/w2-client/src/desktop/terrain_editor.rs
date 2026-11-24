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
mod controls_ui;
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
mod panel_ui;
mod regeneration;
// The Setup landscape remembered between launches.
mod setup_memory;
mod storage;
mod themes;

use controls_ui::{terrain_button, terrain_field, terrain_pick, terrain_scroll};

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
