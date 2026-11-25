//! One native application for setup, hotseat matches, editors and previews.

use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use w2_app::EditorKind;
use w2_assets::{AssetInfo, AssetPath, NativeDirectory};
use w2_formats::weapon_scheme::{WeaponRowId, weapon_controls};
use w2_platform::{
    audio::{AudioService, DeviceStatus, RodioBackend},
    audio_settings::{AudioChannel, AudioSettings, ChannelSettings},
    audio_store::AudioSettingsStore,
};
use w2_ui as ui;

use crate::bank_catalogue::{BankCatalogue, BankCue, SpeechPreviewPaths};
use crate::data_detection::Outcome;
use crate::legacy_inspection::{BlockInspection, LegacyFileKind, LegacyInspection, LegacyMetadata};
use crate::match_scene::{DEFAULT_WORM_ENTRY, SceneAnchor, WorldScene};
use crate::preview_preferences::{PreviewPreferences, PreviewPreferencesStore};
use crate::setup_import::SetupImport;
use crate::shell::{
    Destination, ENGINE_UNAVAILABLE, HOME_DESTINATIONS, MAX_NOTE_CHARS, MAX_PATH_CHARS, Shell,
    View, editor_label,
};
use crate::source::{
    DiscoveryPoll, DiscoveryProfile, DiscoveryStart, Inspection, SceneDataReport, SourceWorker,
    WorkerPoll,
};
use crate::viewer::{PixelSize, ScalingMode, ViewerCamera, Viewport};
use crate::weapon_editor::WeaponEditor;

mod bank_preview;
mod comfort;
mod data_root_store;
mod data_source;
mod navigation;
mod preferences;
mod scene_preview;
mod setup_ui;
use data_source::native_data_candidates;
use preferences::{audio_channel_label, canonical_user_location, native_preview_preferences_store};

mod controller_input;
pub use controller_input::gameplay::{Control, GameInput, InputCommand, InputContext, Shortcut};
mod bank_editor;
mod cue_audio_owner;
mod scheme_editor;
mod team_editor;
mod terrain_adoption;
mod terrain_editor;

mod action_replay;
mod frontend_ui;
pub mod hotseat;
mod job_storage_acceptance;
pub(crate) mod match_ui;
mod menu;
mod missions;

mod multiplayer;
mod network_match;
mod quick_start;
mod roster_seed;
mod strike_setup;
mod user_data;
mod window_store;

pub struct DesktopShell {
    shell: Shell,
    menu_panel: frontend_ui::MenuPanel,
    /// The modern full-window menu.
    menu: Box<menu::MenuUi>,
    /// Remembers the accepted game-data folder for the next launch.
    data_root_store: Option<crate::preview_preferences::settings_file::TextFile>,
    /// Remembers the last non-fullscreen window size and maximized state.
    window_store: Option<window_store::WindowStore>,
    window_state: window_store::WindowState,
    window_saved: Option<window_store::WindowState>,
    window_save_at: Option<std::time::Instant>,
    quick_start: quick_start::QuickStart,
    missions: missions::MissionUi,
    team_panel: team_editor::TeamPanel,
    scheme_panel: scheme_editor::SchemePanel,
    bank_panel: bank_editor::BankPanel,
    terrain_panel: terrain_editor::TerrainPanel,
    hotseat: hotseat::HotseatUi,
    multiplayer: multiplayer::MultiplayerState,
    hotseat_options: crate::hotseat_match::SupportedMatchOptions,
    graphics_lost: Arc<AtomicBool>,
    graphics_message: Option<&'static str>,
    audio: AudioService<RodioBackend>,
    audio_ui_frame: Option<(ui::Context, u64)>,
    #[cfg(test)]
    audio_progress_updates: usize,
    audio_draft: AudioSettings,
    audio_preferences: Option<AudioSettingsStore>,
    display_preferences: crate::ui_display::Selection,
    display_store: Option<crate::preview_preferences::settings_file::TextFile>,
    /// Comfort and accessibility choices (#101) and their store.
    comfort: crate::ui_display::Comfort,
    comfort_store: Option<comfort::ComfortStore>,
    audio_preferences_status: String,
    audio_path: String,
    audio_channel: AudioChannel,
    audio_message: String,
    audio_retry_requested: bool,
    audio_open_pending: bool,
    /// When a lost output device is next reopened; `None` while it is healthy.
    audio_reopen_at: Option<std::time::Instant>,
    /// Output reopened this frame: playing music restarts on the new device.
    audio_reopened: bool,
    /// The original plays sound from launch: open output without a user
    /// action at startup and when game data becomes active. Tests opt in.
    audio_autostart: bool,
    controller: Option<w2_platform::controller::GamepadInput>,
    controller_router: w2_platform::controller::MenuController,
    controller_message: String,
    controller_init_requested: bool,
    game_input: controller_input::gameplay::GameplayInput,
    #[cfg(test)]
    controller_test_events: std::collections::VecDeque<w2_platform::controller::PadEvent>,
    root_text: String,
    discovery_revision: u64,
    discovery_explicit: bool,
    discovery_cancelled: bool,
    discovery_pending: bool,
    discovery_inflight: bool,
    /// A native "Locate game" dialog is open.
    game_pick_pending: bool,
    relative_file: String,
    source: Option<Arc<NativeDirectory>>,
    selected_root: Option<PathBuf>,
    file_count: usize,
    data_health: Option<crate::data_health::DataHealth>,
    scene_data_report: Option<SceneDataReport>,
    worker: SourceWorker,
    data_message: String,
    focus_home: Option<Destination>,
    focus_hotseat: bool,
    focus_editor: Option<EditorKind>,
    text_scale: f32,
    walk_keys: WalkKeySettings,
    walk_preferences: Option<PreviewPreferencesStore>,
    roster_seed: Option<u32>,
    walk_preferences_status: String,
    preview_file: String,
    archive_entry: String,
    archive_entries: Vec<String>,
    archive_entry_count: usize,
    landscape_slot: usize,
    landscape_slots: usize,
    preview_summary: String,
    preview_texture: Option<ui::TextureHandle>,
    preview_pixels: Option<Arc<ui::ColorImage>>,
    preview_identity: Option<crate::resource_identity::PreviewResourceIdentity>,
    camera: Option<ViewerCamera>,
    scaling_mode: ScalingMode,
    focus_viewer: bool,
    scene_landscape_path: String,
    scene_loaded_landscape: Option<AssetPath>,
    scene_sprite_archive_path: String,
    scene_sprite_entry: String,
    scene_anchor: SceneAnchor,
    scene: Option<Box<WorldScene>>,
    scene_summary: String,
    scene_texture: Option<ui::TextureHandle>,
    scene_pixels: Option<Arc<ui::ColorImage>>,
    scene_atlas_texture: Option<ui::TextureHandle>,
    scene_atlas_pixels: Option<Arc<ui::ColorImage>>,
    scene_atlas_identity: Option<crate::resource_identity::SceneResourceIdentity>,
    scene_camera: Option<ViewerCamera>,
    scene_scaling_mode: ScalingMode,
    scene_sources_open: bool,
    focus_scene: bool,
    weapon_path: String,
    weapon_editor: Option<Box<WeaponEditor>>,
    weapon_back: Option<WeaponBackPrompt>,
    weapon_editor_focus: Option<ui::Id>,
    weapon_restore_focus: Option<ui::Id>,
    weapon_row: usize,
    weapon_summary: String,
    bank_file: String,
    bank_catalogue: Option<Box<BankCatalogue>>,
    bank_summary: String,
    bank_cue: usize,
    bank_directory: String,
    speech_open_pending: Option<PendingSpeechPreview>,
    speech_preview_playing: bool,
    setup_file: String,
    setup_import: Option<Box<SetupImport>>,
    setup_summary: String,
    options_path: String,
    options_summary: String,
    teams_path: String,
    teams_summary: String,
    team_choices: [i32; 6],
    legacy_session_path: String,
    legacy_stats_path: String,
    legacy_internet_path: String,
    legacy_inspection: Option<Box<LegacyInspection>>,
    legacy_summary: String,
    setup_worker_focus: Option<ui::Id>,
}

struct PendingSpeechPreview {
    paths: SpeechPreviewPaths,
    bank: String,
    cue: BankCue,
    view: View,
    fallback: bool,
    selected_error: Option<String>,
}

impl PendingSpeechPreview {
    fn path(&self) -> &AssetPath {
        if self.fallback {
            &self.paths.default
        } else {
            self.paths.selected.as_ref().unwrap_or(&self.paths.default)
        }
    }
}

struct ScenePreviewFocus {
    walking: [Option<ui::Id>; 3],
    editors: Option<[ui::Id; 5]>,
}

#[derive(Clone, Copy)]
struct WeaponBackPrompt {
    focus: Option<ui::Id>,
    focus_choice: bool,
}

enum WeaponBackChoice {
    Apply,
    Discard,
    Continue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WalkKeys {
    left: ui::Key,
    right: ui::Key,
}

impl Default for WalkKeys {
    fn default() -> Self {
        Self {
            left: ui::Key::A,
            right: ui::Key::D,
        }
    }
}

impl WalkKeys {
    fn from_preferences(preferences: &PreviewPreferences) -> Result<Self, String> {
        let key = |name: &str| {
            ui::Key::from_name(name)
                .filter(|key| key.name() == name)
                .ok_or_else(|| format!("Unknown or noncanonical preview key {name:?}"))
        };
        let result = Self {
            left: key(preferences.left())?,
            right: key(preferences.right())?,
        };
        result.validate().map_err(str::to_owned)?;
        Ok(result)
    }

    fn validate(self) -> Result<(), &'static str> {
        let reserved = |key| {
            matches!(
                key,
                ui::Key::ArrowLeft
                    | ui::Key::ArrowRight
                    | ui::Key::ArrowUp
                    | ui::Key::ArrowDown
                    | ui::Key::Tab
                    | ui::Key::Escape
                    | ui::Key::Enter
                    | ui::Key::Space
                    | ui::Key::Home
                    | ui::Key::End
                    | ui::Key::PageUp
                    | ui::Key::PageDown
                    | ui::Key::Backspace
                    | ui::Key::Delete
                    | ui::Key::Insert
                    | ui::Key::Copy
                    | ui::Key::Cut
                    | ui::Key::Paste
            )
        };
        if reserved(self.left) || reserved(self.right) {
            Err("Navigation and editing keys are reserved. Choose another key.")
        } else if self.left == self.right {
            Err("Step left and Step right must use different keys.")
        } else {
            Ok(())
        }
    }

    fn hint(self) -> String {
        format!(
            "{} / {}: one step per press",
            self.left.name(),
            self.right.name()
        )
    }

    fn scene_label(self) -> String {
        format!(
            "Terrain and worm scene preview; Ctrl-click places the worm, {} and {} step, arrow keys pan",
            self.left.name(),
            self.right.name()
        )
    }
}

#[derive(Clone, Copy)]
struct WalkKeyCapture {
    left: bool,
    id: ui::Id,
}

#[derive(Default)]
struct WalkKeySettings {
    applied: WalkKeys,
    draft: WalkKeys,
    capture: Option<WalkKeyCapture>,
    message: String,
}

impl DesktopShell {
    /// The ordinary application installs the data-backed match factory. Tests
    /// of a shell without an engine can still construct `new` explicitly.
    pub fn new_with_normal_match(asset_root: Option<String>) -> Self {
        let mut desktop = Self::new(asset_root);
        desktop.quick_start.enabled = true;
        desktop.game_input.immersive = true;
        desktop.game_input.applied = controller_input::gameplay::Bindings::modern();
        desktop.game_input.draft = desktop.game_input.applied.clone();
        desktop.hotseat.background_preparation = true;
        desktop
            .install_hotseat_factory()
            .expect("a new desktop has no active match");
        desktop
    }

    pub fn new(asset_root: Option<String>) -> Self {
        let explicit = asset_root.is_some();
        let preferences = native_preview_preferences_store();
        let user_directory = preferences
            .as_ref()
            .map(|store| store.as_ref().map(|store| store.directory().to_path_buf()))
            .map_err(Clone::clone);
        let mut result = Self::with_preferences(asset_root, preferences);
        result.configure_user_storage(user_directory);
        result.request_automatic_audio();
        if !explicit {
            let mut roots = native_data_candidates();
            // The folder accepted last time is checked first.
            if let Some(saved) = result
                .data_root_store
                .as_ref()
                .and_then(|store| data_root_store::load(store).ok().flatten())
            {
                roots.retain(|root| *root != saved);
                roots.insert(0, saved);
            }
            // Discovery checks a bounded list; the last usual place gives way.
            roots.truncate(crate::data_detection::MAX_CANDIDATES);
            if !roots.is_empty() {
                result.start_data_discovery(roots);
            }
        }
        result
    }

    /// Load every choice saved in the user settings `directory`: audio,
    /// music order, detail, display, comfort, the menu's own choices, the
    /// last battle setup, online identity and the game-data folder.
    fn configure_user_storage(&mut self, directory: Result<Option<PathBuf>, String>) {
        fn stores<T>(
            directory: &Result<Option<PathBuf>, String>,
            make: impl FnOnce(PathBuf) -> Result<T, String>,
        ) -> Result<Option<T>, String> {
            directory
                .clone()
                .and_then(|directory| directory.map(make).transpose())
        }
        self.configure_audio_preferences(stores(&directory, |directory| {
            AudioSettingsStore::new(directory.join("audio-settings.bin"))
                .map_err(|error| error.to_string())
        }));
        self.configure_original_cd_preferences(directory.clone());
        self.configure_display_preferences(stores(&directory, frontend_ui::open_display_store));
        self.configure_comfort(stores(&directory, comfort::ComfortStore::new));
        // The modern menu's own choices (menu size, live background, …).
        self.configure_menu_preferences(directory.clone());
        // The Play screen's last battle setup, restored when Setup opens.
        self.configure_play_setup(directory.clone());
        self.configure_multiplayer(stores(&directory, multiplayer::MultiplayerStore::new));
        self.configure_window_storage(directory.clone());
        self.data_root_store = directory
            .ok()
            .flatten()
            .and_then(|directory| data_root_store::open(directory).ok());
    }

    fn configure_window_storage(&mut self, directory: Result<Option<PathBuf>, String>) {
        let Ok(Some(directory)) = directory else {
            return;
        };
        let Ok(store) = window_store::WindowStore::new(directory) else {
            return;
        };
        if self.user_storage_allowed(store.directory()).is_err() {
            return;
        }
        if let Ok(Some(state)) = store.load() {
            self.window_state = state;
            self.window_saved = Some(state);
        }
        self.window_store = Some(store);
    }

    fn sync_window_geometry(&mut self, ctx: &ui::Context, frame: &w2_ui::native::Frame) {
        let geometry = frame.window_geometry();
        if !geometry.minimized && !geometry.fullscreen && !self.menu.settings.fullscreen_active() {
            let mut next = self.window_state;
            next.maximized = geometry.maximized;
            let mut valid = true;
            if !geometry.maximized {
                let candidate = window_store::WindowState {
                    width: geometry.inner_size[0],
                    height: geometry.inner_size[1],
                    maximized: false,
                };
                if candidate.valid() {
                    next.width = candidate.width;
                    next.height = candidate.height;
                } else {
                    valid = false;
                }
            }
            if valid && next != self.window_state {
                let maximized_changed = next.maximized != self.window_state.maximized;
                self.window_state = next;
                if maximized_changed {
                    self.flush_window_state();
                } else {
                    let delay = Duration::from_millis(250);
                    self.window_save_at = Some(std::time::Instant::now() + delay);
                    ctx.request_repaint_after(delay);
                }
            }
        }
        if let Some(deadline) = self.window_save_at {
            let now = std::time::Instant::now();
            if now >= deadline {
                self.flush_window_state();
            } else {
                ctx.request_repaint_after(deadline.saturating_duration_since(now));
            }
        }
    }

    fn flush_window_state(&mut self) {
        self.window_save_at = None;
        let state = self.window_state;
        if self.window_saved == Some(state) {
            return;
        }
        let Some(store) = &self.window_store else {
            return;
        };
        if self
            .user_storage_allowed(store.directory())
            .and_then(|()| store.save(state))
            .is_ok()
        {
            self.window_saved = Some(state);
        }
    }

    fn with_preferences(
        asset_root: Option<String>,
        preferences: Result<Option<PreviewPreferencesStore>, String>,
    ) -> Self {
        let (walk_preferences, walk_preferences_status) = match preferences {
            Ok(store) => (store, "Preview keys apply for this run.".to_owned()),
            Err(error) => (
                None,
                format!("Preview keys not loaded: {error}. Keys apply for this run."),
            ),
        };
        let mut result = Self {
            shell: Shell::default(),
            menu_panel: frontend_ui::MenuPanel::default(),
            menu: Box::default(),
            data_root_store: None,
            window_store: None,
            window_state: window_store::WindowState::default(),
            window_saved: Some(window_store::WindowState::default()),
            window_save_at: None,
            quick_start: quick_start::QuickStart::default(),
            missions: missions::MissionUi::default(),
            team_panel: team_editor::TeamPanel::default(),
            scheme_panel: scheme_editor::SchemePanel::default(),
            bank_panel: bank_editor::BankPanel::default(),
            terrain_panel: terrain_editor::TerrainPanel::default(),
            hotseat: hotseat::HotseatUi::default(),
            multiplayer: multiplayer::MultiplayerState::default(),
            hotseat_options: crate::hotseat_match::SupportedMatchOptions {
                worms_per_team: [4, 4, 0, 0, 0, 0],
                first_team: 0,
                gravity_percent: 100,
                fuse_seconds: 3,
            },
            graphics_lost: Arc::new(AtomicBool::new(false)),
            graphics_message: None,
            audio: AudioService::new(RodioBackend::default(), AudioSettings::default()),
            audio_ui_frame: None,
            #[cfg(test)]
            audio_progress_updates: 0,
            audio_draft: AudioSettings::default(),
            audio_preferences: None,
            display_preferences: crate::ui_display::Selection::default(),
            display_store: None,
            comfort: crate::ui_display::Comfort::default(),
            comfort_store: None,
            audio_preferences_status: "Audio settings apply for this run.".to_owned(),
            audio_path: "Data/Wav/Effects/CursorSelect.wav".to_owned(),
            audio_channel: AudioChannel::Effects,
            audio_message: "Use Retry audio device to enable output.".to_owned(),
            audio_retry_requested: false,
            audio_open_pending: false,
            audio_reopen_at: None,
            audio_reopened: false,
            audio_autostart: !cfg!(test),
            controller: None,
            controller_router: w2_platform::controller::MenuController::default(),
            controller_message: "Controller input has not been opened.".to_owned(),
            controller_init_requested: !cfg!(test),
            game_input: controller_input::gameplay::GameplayInput::new(),
            #[cfg(test)]
            controller_test_events: std::collections::VecDeque::new(),
            root_text: asset_root.clone().unwrap_or_default(),
            discovery_revision: 0,
            discovery_explicit: asset_root.is_some(),
            discovery_cancelled: false,
            discovery_pending: false,
            discovery_inflight: false,
            game_pick_pending: false,
            relative_file: String::new(),
            source: None,
            selected_root: None,
            file_count: 0,
            data_health: None,
            scene_data_report: None,
            worker: SourceWorker::default(),
            data_message: "Choose your Worms 2 folder to begin.".to_owned(),
            focus_home: Some(Destination::Play),
            focus_hotseat: false,
            focus_editor: None,
            text_scale: 1.0,
            walk_keys: WalkKeySettings::default(),
            walk_preferences,
            roster_seed: None,
            walk_preferences_status,
            preview_file: String::new(),
            archive_entry: String::new(),
            archive_entries: Vec::new(),
            archive_entry_count: 0,
            landscape_slot: 0,
            landscape_slots: 0,
            preview_summary: String::new(),
            preview_texture: None,
            preview_pixels: None,
            preview_identity: None,
            camera: None,
            scaling_mode: ScalingMode::Classic,
            focus_viewer: false,
            scene_landscape_path: "Data/land.dat".to_owned(),
            scene_loaded_landscape: None,
            scene_sprite_archive_path: "Data/Gfx/Gfx.dir".to_owned(),
            scene_sprite_entry: DEFAULT_WORM_ENTRY.to_owned(),
            scene_anchor: SceneAnchor { x: 960, y: 100 },
            scene: None,
            scene_summary: String::new(),
            scene_texture: None,
            scene_pixels: None,
            scene_atlas_texture: None,
            scene_atlas_pixels: None,
            scene_atlas_identity: None,
            scene_camera: None,
            scene_scaling_mode: ScalingMode::Classic,
            scene_sources_open: true,
            focus_scene: false,
            weapon_path: "Weapons/Worms.wep".to_owned(),
            weapon_editor: None,
            weapon_back: None,
            weapon_editor_focus: None,
            weapon_restore_focus: None,
            weapon_row: 0,
            weapon_summary: String::new(),
            bank_file: "Data/Wav/names.wdb".to_owned(),
            bank_catalogue: None,
            bank_summary: String::new(),
            bank_cue: 0,
            bank_directory: String::new(),
            speech_open_pending: None,
            speech_preview_playing: false,
            setup_file: "Data/game.dat".to_owned(),
            setup_import: None,
            setup_summary: String::new(),
            options_path: "Options/Worms.opt".to_owned(),
            options_summary: String::new(),
            teams_path: "Teams/W2TEAM.st1".to_owned(),
            teams_summary: String::new(),
            team_choices: [-1; 6],
            legacy_session_path: "Data/session.dat".to_owned(),
            legacy_stats_path: "Data/stats.dat".to_owned(),
            legacy_internet_path: "Teams/Internet.dat".to_owned(),
            legacy_inspection: None,
            legacy_summary: String::new(),
            setup_worker_focus: None,
        };
        result.load_walk_preferences();
        if asset_root.is_some() {
            result.index_root();
        }
        result
    }
}

struct SceneCanvas {
    response: ui::Response,
    placement: Option<SceneAnchor>,
    image_rect: ui::Rect,
}

struct SceneSpriteLayer<'a> {
    texture: &'a mut ui::TextureHandle,
    pixels: &'a Arc<ui::ColorImage>,
    batch: &'a crate::scene_batch::SceneBatch,
}

impl Drop for DesktopShell {
    fn drop(&mut self) {
        if self.window_save_at.is_some() {
            self.flush_window_state();
        }
    }
}

fn is_fullscreen_shortcut(key: ui::Key, modifiers: ui::Modifiers) -> bool {
    #[cfg(target_os = "macos")]
    {
        key == ui::Key::F
            && modifiers.mac_cmd
            && modifiers.ctrl
            && !modifiers.alt
            && !modifiers.shift
    }
    #[cfg(not(target_os = "macos"))]
    {
        key == ui::Key::Enter
            && modifiers.alt
            && !modifiers.ctrl
            && !modifiers.shift
            && !modifiers.command
            && !modifiers.mac_cmd
    }
}

fn consume_fullscreen_shortcut_events(events: &mut Vec<ui::Event>) -> bool {
    let mut toggled = false;
    events.retain(|event| {
        if let ui::Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } = event
            && is_fullscreen_shortcut(*key, *modifiers)
        {
            if !*repeat {
                toggled = true;
            }
            return false;
        }
        true
    });
    toggled
}

impl w2_ui::native::App for DesktopShell {
    fn raw_input_hook(&mut self, ctx: &ui::Context, input: &mut ui::RawInput) {
        if consume_fullscreen_shortcut_events(&mut input.events) {
            self.toggle_fullscreen(ctx);
        }
        if !input.focused && self.window_save_at.is_some() {
            self.flush_window_state();
        }
        let attract_input = self.frontend_attract_input_pending(input);
        self.begin_game_input(ctx, input);
        if self.capture_frontend_attract_input(ctx, input, attract_input) {
            return;
        }
        if self.capture_hotseat_input(ctx, input) {
            return;
        }
        self.capture_walk_key(ctx, input);
    }

    fn logic(&mut self, ctx: &ui::Context, frame: &mut w2_ui::native::Frame) {
        self.sync_window_geometry(ctx, frame);
        self.hotseat_logic(ctx);
        self.multiplayer_logic();
    }

    fn ui(&mut self, ui: &mut ui::Ui, _frame: &mut w2_ui::native::Frame) {
        self.show_root_ui(ui);
        self.show_hotseat_preparation(ui.ctx());
    }
}

impl DesktopShell {
    fn show_root_ui(&mut self, ui: &mut ui::Ui) {
        if ui
            .ctx()
            .input_mut(|input| consume_fullscreen_shortcut_events(&mut input.events))
        {
            self.toggle_fullscreen(ui.ctx());
        }
        self.poll_game_pick(ui.ctx());
        self.sync_menu_preferences(ui.ctx());
        self.sync_menu_updates(ui.ctx());
        self.show_root_ui_contents(ui);
        //All pages, including data-only fallbacks and an artwork result that
        //arrives while327 is open, share the same final modal owner.
        self.show_frontend_pending_exit(ui.ctx());
    }

    fn show_root_ui_contents(&mut self, ui: &mut ui::Ui) {
        // Set again below only if the modern menu draws this frame.
        self.menu.last_screen = None;
        self.display_preferences.publish(ui.ctx());
        self.publish_comfort(ui.ctx());
        self.maintain_audio_once(ui.ctx());
        if self.original_attract_ui(ui) {
            return;
        }
        if let Some(controller) = &self.controller {
            let milliseconds = if controller.has_connected_pad() {
                20
            } else {
                100
            };
            ui.ctx()
                .request_repaint_after(Duration::from_millis(milliseconds));
        }
        if matches!(self.shell.view(), View::Match | View::Results) {
            // The match owns the music channel; the menu restarts its own after.
            self.menu.audio.music_on = false;
            self.poll_mission_save(ui.ctx());
            self.hotseat_ui(ui);
            return;
        }
        if self.graphics_lost.swap(false, Ordering::Relaxed) {
            self.graphics_message = Some(
                "Graphics device unavailable. Your scene and setup are retained; restart the application to restore rendering.",
            );
        }
        self.poll_worker(ui.ctx());
        self.maintain_setup_terrain_regeneration();
        self.finish_original_setup_terrain_request();
        self.maintain_frontend_art(ui.ctx());
        if self.worker.busy() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            // Original frontend file work runs under IDC_WAIT (#178); pages
            // disable their controls for the same active request.
            ui.ctx().set_cursor_wait();
        }
        //Escape belongs to327 while it is open; it must not also navigate
        //the fallback Library/editor beneath the confirmation.
        if !self.frontend_exit_pending() && self.modern_menu(ui) {
            return;
        }
        if !self.frontend_exit_pending() {
            self.route_shortcuts(ui.ctx());
        }
        if self.shell.view() == View::Home && self.original_home(ui) {
            return;
        }
        if self.shell.view() == View::Setup && self.original_setup(ui) {
            return;
        }
        if self.original_team_editor(ui) {
            return;
        }
        if self.original_scheme_editor(ui) {
            return;
        }
        if self.original_terrain_editor(ui) {
            return;
        }
        if self.original_bank_editor(ui) {
            return;
        }
        if self.original_settings(ui) {
            return;
        }
        if self.shell.view() == View::Multiplayer {
            self.original_multiplayer(ui);
            return;
        }
        let menu_content = if matches!(self.shell.view(), View::ScenePreview | View::ResourceViewer)
        {
            None
        } else {
            self.menu_panel.menu_content(ui)
        };
        if let Some(mut content) = menu_content {
            self.show_frontend_fallback_contents(&mut content);
        } else {
            // No prepared background, or a full-viewport modern tool: preserve
            // the existing native CentralPanel and its original contents.
            ui::CentralPanel::default().show(ui, |ui| self.show_frontend_fallback_contents(ui));
        }
        self.show_weapon_back_choice(ui.ctx());
        self.show_option_back_choice(ui.ctx());
    }

    fn show_frontend_fallback_contents(&mut self, ui: &mut ui::Ui) {
        if let Some(message) = self.graphics_message {
            ui.label(message);
        }
        if self.weapon_back.is_some()
            || self.scheme_back_choice_open()
            || self.frontend_exit_pending()
        {
            ui.disable();
        }
        // Without game data, Home offers only the folder setup, Exit and Help.
        let needs_data = self.shell.view() == View::Home && self.source.is_none();
        if self.shell.view() != View::ScenePreview {
            ui.heading("OpenCan");
            if !needs_data {
                ui.label("Hotseat preview · original data required · networking unavailable");
            }
            ui.separator();
        }
        let content_height = (ui.available_height() - 64.0).max(0.0);
        if self.shell.view() == View::ScenePreview {
            ui.allocate_ui_with_layout(
                ui::vec2(ui.available_width(), content_height),
                ui::Layout::top_down(ui::Align::Min),
                |ui| {
                    ui::ScrollArea::vertical()
                        .max_height(content_height)
                        .show(ui, |ui| {
                            ui.set_max_height(content_height);
                            self.scene_preview(ui);
                        });
                },
            );
        } else {
            ui::ScrollArea::vertical()
                .animated(self.shell.view() != View::Home)
                .max_height(content_height)
                .show(ui, |ui| match self.shell.view() {
                    View::Home => {
                        if needs_data {
                            self.home_data_setup(ui);
                        } else {
                            self.home(ui);
                        }
                        let exit = ui.add_sized([100.0, 36.0], ui::Button::new("Exit"));
                        if exit.gained_focus()
                            || (exit.has_focus() && !exit.interact_rect.contains_rect(exit.rect))
                        {
                            exit.scroll_to_me_animation(
                                Some(ui::Align::Center),
                                ui::style::ScrollAnimation::none(),
                            );
                        }
                        if exit.clicked() {
                            exit.request_focus();
                            self.request_frontend_exit(ui.ctx());
                        }
                        // Keep auxiliary controls after all five Home actions
                        // in the same scrollable, keyboard-reachable region.
                        if !needs_data {
                            self.frontend_art_settings(ui);
                        }
                        self.frontend_help_button(ui);
                    }
                    View::Play => self.play(ui),
                    View::Setup => self.setup(ui),
                    View::Match | View::Results => {
                        ui.label("Return to setup to start a match.");
                    }
                    // Drawn by `original_multiplayer` before this frame.
                    View::Multiplayer => {}
                    View::Library => {
                        ui.heading("Library");
                        ui.label("Teams, schemes, terrain and sound banks");
                        self.editor_buttons(ui);
                        ui.separator();
                        let response = ui.button("Resource viewer");
                        if self.focus_viewer {
                            response.request_focus();
                            self.focus_viewer = false;
                        }
                        if response.clicked() {
                            let _ = self.shell.open_resource_viewer();
                        }
                    }
                    View::ResourceViewer => self.resource_viewer(ui),
                    View::ScenePreview => {
                        self.scene_preview(ui);
                    }
                    View::Settings => {
                        self.settings(ui);
                    }
                    View::Editor(EditorKind::Weapons)
                    | View::LibraryFeature(EditorKind::Weapons) => self.weapons(ui),
                    View::Editor(EditorKind::Teams) | View::LibraryFeature(EditorKind::Teams) => {
                        self.teams(ui)
                    }
                    View::Editor(EditorKind::SoundBanks)
                    | View::LibraryFeature(EditorKind::SoundBanks) => self.bank_editor_ui(ui),
                    View::Editor(EditorKind::Options)
                    | View::LibraryFeature(EditorKind::Options) => {
                        self.schemes(ui, crate::scheme_library::SchemeKind::Options)
                    }
                    View::Editor(EditorKind::Terrain)
                    | View::LibraryFeature(EditorKind::Terrain) => self.terrain_editor(ui),
                });
        }
        ui.separator();
        ui.horizontal(|ui| {
            if self.shell.view() != View::Home {
                let label = if matches!(self.shell.view(), View::Editor(_)) {
                    "Cancel"
                } else if self.shell.view() == View::ScenePreview {
                    "Back to setup"
                } else {
                    "Back"
                };
                let back = ui.add_sized([100.0, 36.0], ui::Button::new(label));
                if matches!(
                    self.shell.view(),
                    View::Editor(EditorKind::Weapons) | View::LibraryFeature(EditorKind::Weapons)
                ) {
                    remember_weapon_focus(
                        ui,
                        &back,
                        &mut self.weapon_editor_focus,
                        &mut self.weapon_restore_focus,
                    );
                }
                if back.clicked() {
                    if matches!(self.shell.view(), View::Editor(_)) {
                        self.back();
                    } else {
                        self.request_back();
                    }
                }
            }
            if self.shell.view() != View::Home {
                let exit = ui.add_sized([100.0, 36.0], ui::Button::new("Exit"));
                if exit.clicked() {
                    exit.request_focus();
                    self.request_frontend_exit(ui.ctx());
                }
            }
        });
    }

    fn maintain_audio_once(&mut self, ctx: &ui::Context) {
        let frame = ctx.cumulative_frame_nr();
        if self
            .audio_ui_frame
            .as_ref()
            .is_some_and(|(previous, number)| previous == ctx && *number == frame)
        {
            return;
        }
        self.audio_ui_frame = Some((ctx.clone(), frame));
        self.maintain_audio(ctx);
        #[cfg(test)]
        {
            self.audio_progress_updates += 1;
        }
    }
}

fn remember_weapon_focus(
    ui: &ui::Ui,
    response: &ui::Response,
    last: &mut Option<ui::Id>,
    restore: &mut Option<ui::Id>,
) {
    if last.is_none() {
        *last = Some(response.id);
    }
    if *restore == Some(response.id)
        && ui.is_enabled()
        && ui.ctx().memory(|memory| memory.top_modal_layer().is_none())
    {
        response.request_focus();
        response.scroll_to_me(Some(ui::Align::Center));
        *restore = None;
    }
    if response.has_focus() {
        *last = Some(response.id);
        if response.gained_focus() {
            response.scroll_to_me(Some(ui::Align::Center));
        }
    }
}

fn weapon_setting_label(field: w2_formats::weapon_scheme::WeaponControlField) -> &'static str {
    use w2_formats::weapon_scheme::WeaponControlField::*;
    match field {
        InitialStock => "Initial stock",
        WeaponDelay => "Weapon delay",
        RetreatTime => "Retreat time",
        NumberOfShots => "Number of shots",
        BulletCount => "Bullet count",
        AppearsInCrates => "Appears in crates",
        WeaponDamage => "Weapon damage",
        BlastPower => "Blast power",
        ExplosionBias => "Explosion bias",
        HomingDelay => "Homing delay",
        HomingTime => "Homing time",
        WindResponse => "Wind response",
        NumberOfClusters => "Number of clusters",
        ClusterPower => "Cluster power",
        ClusterAngle => "Cluster angle",
        ClusterDamage => "Cluster damage",
        OverrideFuse => "Override fuse",
        AmountOfFire => "Amount of fire",
        FireSpreadSpeed => "Fire spread speed",
        FirePeriod => "Fire period",
        PunchPower => "Punch power",
        PunchAngle => "Punch angle",
        PunchDamage => "Punch damage",
        JumpHeight => "Jump height",
        BallDamage => "Ball damage",
        PowerOfBallImpact => "Power of ball impact",
        AngleOfBallImpact => "Angle of ball impact",
        TimeOfBall => "Time of ball",
        DigTime => "Dig time",
        Bomblets => "Bomblets",
        BombDamage => "Bomb damage",
        BounceValue => "Bounce value",
        UnknownCheckbox => "Unidentified control",
    }
}

/// Location of the bounded crash report written on startup failure or panic.
pub fn crash_log_path() -> Option<PathBuf> {
    preferences::native_user_data_directory()
        .ok()
        .map(|directory| directory.join("crash-last.log"))
}

/// Open exactly one native root viewport; assets are supplied externally.
pub fn run(asset_root: Option<String>) -> w2_ui::native::Result {
    let saved_window = preferences::native_user_data_directory()
        .ok()
        .and_then(|directory| window_store::WindowStore::new(directory).ok())
        .and_then(|store| store.load().ok().flatten())
        .unwrap_or_default();
    let options = w2_ui::native::NativeOptions {
        viewport: ui::ViewportBuilder::default()
            .with_title("OpenCan")
            // The modern menu is laid out for a large window; below about
            // 1000 points wide its text stops scaling down and crowds. The
            // minimum keeps the classic 640×480 pages whole.
            .with_inner_size([saved_window.width as f32, saved_window.height as f32])
            .with_min_inner_size([640.0, 480.0])
            .with_maximized(saved_window.maximized),
        renderer: w2_ui::native::Renderer::Wgpu,
    };
    w2_ui::native::run_native(
        "opencan",
        options,
        Box::new(move |context| {
            let shell = DesktopShell::new_with_normal_match(asset_root);
            if let Some(render) = &context.wgpu_render_state {
                let lost = Arc::clone(&shell.graphics_lost);
                let ctx = context.ui_ctx.clone();
                render.device.set_device_lost_callback(move |reason, _message| {
                    if reason != w2_ui::native::wgpu::DeviceLostReason::Destroyed {
                        lost.store(true, Ordering::Relaxed);
                        ctx.request_repaint();
                        eprintln!("Graphics device lost. Scene and setup retained; restart the application to restore rendering.");
                    }
                });
            }
            Ok(Box::new(shell))
        }),
    )
}

#[cfg(test)]
mod integrated_shell_acceptance;

#[cfg(test)]
mod fullscreen_shortcut_tests {
    use super::*;

    fn shortcut_event(repeat: bool) -> ui::Event {
        #[cfg(target_os = "macos")]
        let (key, modifiers) = (
            ui::Key::F,
            ui::Modifiers {
                ctrl: true,
                mac_cmd: true,
                command: true,
                ..ui::Modifiers::NONE
            },
        );
        #[cfg(not(target_os = "macos"))]
        let (key, modifiers) = (
            ui::Key::Enter,
            ui::Modifiers {
                alt: true,
                ..ui::Modifiers::NONE
            },
        );
        ui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        }
    }

    #[test]
    fn consumes_fullscreen_shortcut_without_leaking_key_or_toggling_on_repeat() {
        let mut events = vec![
            shortcut_event(false),
            ui::Event::Key {
                key: ui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: ui::Modifiers::NONE,
            },
        ];
        assert!(consume_fullscreen_shortcut_events(&mut events));
        assert_eq!(events.len(), 1);
        assert!(matches!(
            events[0],
            ui::Event::Key {
                key: ui::Key::Enter,
                modifiers: ui::Modifiers::NONE,
                ..
            }
        ));

        let mut repeated = vec![shortcut_event(true)];
        assert!(!consume_fullscreen_shortcut_events(&mut repeated));
        assert!(repeated.is_empty());
    }
}
