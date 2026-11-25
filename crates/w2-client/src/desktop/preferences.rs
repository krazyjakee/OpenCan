use super::*;
use crate::StringErr;

impl DesktopShell {
    pub(super) fn preview_storage_allowed(
        &self,
        store: &PreviewPreferencesStore,
    ) -> Result<(), String> {
        self.user_storage_allowed(store.directory())
    }

    pub(super) fn user_storage_allowed(&self, path: &Path) -> Result<(), String> {
        let directory = canonical_user_location(path)?;
        if self
            .original_data_roots()
            .iter()
            .any(|original| directory.starts_with(original))
        {
            return Err("User settings must be outside the original game-data folder".to_owned());
        }
        Ok(())
    }

    pub(super) fn load_walk_preferences(&mut self) {
        let Some(store) = &self.walk_preferences else {
            return;
        };
        let loaded = self
            .preview_storage_allowed(store)
            .and_then(|()| store.load().string_err());
        match loaded {
            Ok(Some(preferences)) => match WalkKeys::from_preferences(&preferences) {
                Ok(keys) => {
                    self.walk_keys.applied = keys;
                    self.walk_keys.draft = keys;
                    self.walk_keys.capture = None;
                    self.walk_preferences_status = "Saved preview keys loaded.".to_owned();
                }
                Err(error) => {
                    self.walk_preferences_status =
                        format!("Preview keys not loaded: {error}. Current keys retained.");
                }
            },
            Ok(None) => {
                self.walk_preferences_status =
                    "Preview keys will be saved when applied.".to_owned();
            }
            Err(error) => {
                self.walk_preferences_status =
                    format!("Preview keys not loaded: {error}. Current keys retained.");
            }
        }
    }

    pub(super) fn persist_walk_keys(&mut self) {
        let Some(store) = &self.walk_preferences else {
            self.walk_preferences_status = "Preview keys not saved: user storage is unavailable. Applied keys work for this run.".to_owned();
            return;
        };
        let saved = self.preview_storage_allowed(store).and_then(|()| {
            let keys = self.walk_keys.applied;
            keys.validate().map_err(str::to_owned)?;
            let preferences =
                PreviewPreferences::new(keys.left.name(), keys.right.name()).string_err()?;
            store.save(&preferences).string_err()
        });
        self.walk_preferences_status = match saved {
            Ok(()) => "Preview keys saved for future launches.".to_owned(),
            Err(error) => {
                format!("Preview keys not saved: {error}. Applied keys work for this run.")
            }
        };
    }

    pub(super) fn clear_walk_key_capture(&mut self) {
        self.walk_keys.capture = None;
    }

    pub(super) fn capture_walk_key(&mut self, ctx: &ui::Context, input: &mut ui::RawInput) {
        let Some(capture) = self.walk_keys.capture else {
            return;
        };
        let window_focused = input.focused
            && !input
                .events
                .iter()
                .any(|event| matches!(event, ui::Event::WindowFocused(false)));
        let mut candidate = None;
        let mut multiple = false;
        // Key has a finite set of variants. Track held/released keys in event
        // order so host repeats cannot become a fresh capture before release.
        let mut held = ctx.input(|state| state.keys_down.clone());
        // The host runs this before w2-ui classifies focus navigation. Consume the
        // whole keyboard frame, including paired text and rejected shortcuts.
        input.events.retain(|event| {
            if let ui::Event::Key {
                key,
                pressed,
                repeat,
                modifiers,
                ..
            } = event
            {
                if *pressed {
                    let was_held = !held.insert(*key);
                    if !*repeat && !was_held {
                        if candidate.is_some() {
                            multiple = true;
                        } else {
                            candidate = Some((*key, *modifiers));
                        }
                    }
                } else {
                    held.remove(key);
                }
            }
            // Releases still clear w2-ui's held-key state; they cannot navigate
            // or issue walking commands. Presses and paired text belong here.
            !matches!(
                event,
                ui::Event::Key { pressed: true, .. }
                    | ui::Event::Text(_)
                    | ui::Event::Copy
                    | ui::Event::Cut
                    | ui::Event::Paste(_)
                    | ui::Event::Ime(_)
            )
        });
        // Keep physical hold/release history even though presses are consumed.
        // Otherwise w2-ui could classify a subsequent host repeat as a fresh press.
        ctx.input_mut(|state| state.keys_down = held);
        if !window_focused
            || self.shell.view() != View::Settings
            || ctx.memory(|memory| memory.focused()) != Some(capture.id)
        {
            self.clear_walk_key_capture();
            self.walk_keys.message = "Key capture canceled because focus changed.".to_owned();
        } else if let Some((key, modifiers)) = candidate {
            self.clear_walk_key_capture();
            if multiple || modifiers != ui::Modifiers::NONE {
                self.walk_keys.message =
                    "Press one key without modifiers. Bindings were retained.".to_owned();
            } else {
                let mut draft = self.walk_keys.draft;
                if capture.left {
                    draft.left = key;
                } else {
                    draft.right = key;
                }
                match draft.validate() {
                    Ok(()) => {
                        self.walk_keys.draft = draft;
                        self.walk_keys.message =
                            "Key selected. Apply to use these preview bindings.".to_owned();
                    }
                    Err(error) => self.walk_keys.message = error.to_owned(),
                }
            }
        }
    }

    pub(super) fn route_shortcuts(&mut self, ctx: &ui::Context) {
        // The live match menu owns Escape, including its confirmation popup.
        if self.shell.view() == View::Match && self.has_active_hotseat() {
            return;
        }
        if self.original_frontend_popup_escape(ctx) {
            return;
        }
        if self.multiplayer_dialog_escape(ctx) {
            return;
        }
        //The active mission child must interpret its declared cancel action
        //before the generic Play-page Back route sees Escape.
        if self.mission_dialog_owns_shortcuts() {
            return;
        }
        if self.weapon_back.is_some() || self.scheme_back_choice_open() {
            ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
            return;
        }
        if ctx.input(|input| input.key_pressed(ui::Key::Escape)) && self.shell.view() != View::Home
        {
            if self.original_team_escape()
                || self.original_scheme_escape()
                || self.original_terrain_escape(ctx)
                || self.original_bank_escape()
                || self.original_setup_back()
            {
                return;
            }
            self.request_back();
        }
    }

    pub(super) fn walk_key_settings(&mut self, ui: &mut ui::Ui) -> [ui::Id; 4] {
        ui.heading("Preview step keys");
        ui.label(format!(
            "Active: left {}, right {}",
            self.walk_keys.applied.left.name(),
            self.walk_keys.applied.right.name()
        ));
        let captures = ui
            .horizontal_wrapped(|ui| {
                let left = ui.button(format!(
                    "Change left ({})",
                    self.walk_keys.draft.left.name()
                ));
                let right = ui.button(format!(
                    "Change right ({})",
                    self.walk_keys.draft.right.name()
                ));
                [left, right]
            })
            .inner;
        for (index, response) in captures.iter().enumerate() {
            if response.clicked() {
                self.clear_walk_key_capture();
                response.request_focus();
                self.walk_keys.capture = Some(WalkKeyCapture {
                    left: index == 0,
                    id: response.id,
                });
                self.walk_keys.message =
                    "Press one unmodified key. Navigation and editing keys are reserved."
                        .to_owned();
            }
            if response.gained_focus() {
                response.scroll_to_me(Some(ui::Align::Center));
            }
        }
        if let Some(capture) = self.walk_keys.capture {
            ui.label(if capture.left {
                "Waiting for the Step left key…"
            } else {
                "Waiting for the Step right key…"
            });
        }
        ui.label(&self.walk_keys.message);
        let actions = ui
            .horizontal(|ui| {
                let apply = ui.add_enabled(
                    self.walk_keys.capture.is_none(),
                    ui::Button::new("Apply preview keys"),
                );
                let cancel = ui.button("Cancel key changes");
                [apply, cancel]
            })
            .inner;
        if actions[0].clicked() {
            match self.walk_keys.draft.validate() {
                Ok(()) => {
                    self.walk_keys.applied = self.walk_keys.draft;
                    self.walk_keys.message = "Preview keys applied.".to_owned();
                    self.persist_walk_keys();
                }
                Err(error) => self.walk_keys.message = error.to_owned(),
            }
        } else if actions[1].clicked() {
            self.clear_walk_key_capture();
            self.walk_keys.draft = self.walk_keys.applied;
            self.walk_keys.message =
                "Key changes canceled. Active bindings were retained.".to_owned();
        }
        ui.label(&self.walk_preferences_status);
        ui.small("Manual preview controls only. Apply saves these keys to your user settings.");
        [captures[0].id, captures[1].id, actions[0].id, actions[1].id]
    }

    pub(super) fn configure_audio_preferences(
        &mut self,
        store: Result<Option<AudioSettingsStore>, String>,
    ) {
        match store {
            Ok(Some(store)) => {
                let loaded = self
                    .user_storage_allowed(store.path())
                    .and_then(|()| store.load(self.audio.settings()).string_err());
                match loaded {
                    Ok(settings) => {
                        self.audio.apply_settings(settings);
                        self.audio_draft = settings;
                        self.audio_preferences_status = "Audio settings loaded.".to_owned();
                    }
                    Err(error) => {
                        self.audio_preferences_status = format!(
                            "Audio settings not loaded: {error}. Current settings retained."
                        )
                    }
                }
                self.audio_preferences = Some(store);
            }
            Ok(None) => {}
            Err(error) => {
                self.audio_preferences_status =
                    format!("Audio storage unavailable: {error}. Settings apply for this run.")
            }
        }
    }

    pub(super) fn apply_audio_settings(&mut self) {
        if let Some(store) = &self.audio_preferences {
            let saved = self.user_storage_allowed(store.path()).and_then(|()| {
                let parent = store
                    .path()
                    .parent()
                    .expect("validated audio preferences path");
                std::fs::create_dir_all(parent).string_err()?;
                store.save(&self.audio_draft).string_err()
            });
            if let Err(error) = saved {
                self.audio_preferences_status = format!(
                    "Audio settings not saved or applied: {error}. Current settings retained."
                );
                return;
            }
            self.audio_preferences_status = "Audio settings saved.".to_owned();
        } else {
            self.audio_preferences_status =
                "Audio settings applied for this run; user storage unavailable.".to_owned();
        }
        self.audio.apply_settings(self.audio_draft);
    }

    pub(super) fn preview_audio(&mut self) {
        if self.audio_path.is_empty() || self.audio_path.chars().count() > MAX_PATH_CHARS {
            self.audio_message =
                "Enter a relative WAV or OGG filename with 1 through 4096 characters.".to_owned();
            return;
        }
        let Some(source) = &self.source else {
            self.audio_message = "Choose a game-data folder before previewing audio.".to_owned();
            return;
        };
        match self.worker.audio(
            Arc::clone(source),
            self.audio_path.clone(),
            self.audio_channel,
        ) {
            Ok(()) => {
                self.audio_open_pending = true;
                self.audio_message = "Opening audio…".to_owned();
            }
            Err(error) => self.audio_message = error,
        }
    }

    pub(super) fn audio_settings(&mut self, ui: &mut ui::Ui) {
        ui.heading("Audio");
        for channel in AudioChannel::ALL {
            let current = self.audio_draft.channel(channel);
            let mut volume = current.volume();
            let mut muted = current.muted();
            let changed = ui
                .horizontal_wrapped(|ui| {
                    ui.label(audio_channel_label(channel));
                    let volume = ui.add(ui::Slider::new(&mut volume, 0..=100).text("Volume"));
                    let muted = ui.checkbox(&mut muted, "Mute");
                    if muted.gained_focus()
                        || (muted.has_focus() && !muted.interact_rect.contains_rect(muted.rect))
                    {
                        muted.scroll_to_me(Some(ui::Align::Center));
                    }
                    volume.changed() || muted.changed()
                })
                .inner;
            if changed {
                self.audio_draft = self.audio_draft.with_channel(
                    channel,
                    ChannelSettings::new(volume, muted).expect("bounded audio volume"),
                );
            }
        }
        ui.horizontal(|ui| {
            if ui.button("Apply audio settings").clicked() {
                self.apply_audio_settings();
            }
            if ui.button("Cancel audio changes").clicked() {
                self.audio_draft = self.audio.settings();
            }
        });
        ui.label(&self.audio_preferences_status);
        let status = self.audio.status();
        ui.label(format!("Output: {:?}", status.device));
        ui.horizontal(|ui| {
            let retry = ui.button("Retry audio device");
            if retry.gained_focus()
                || (retry.has_focus() && !ui.clip_rect().contains_rect(retry.rect))
            {
                retry.scroll_to_me(Some(ui::Align::Center));
            }
            if retry.clicked() {
                self.audio_retry_requested = true;
                ui.ctx().request_repaint();
            }
            if ui.button("Pause audio").clicked() {
                self.audio.suspend();
            }
            if ui.button("Resume audio").clicked() {
                self.audio.resume();
            }
            if ui.button("Stop all audio").clicked() {
                self.cancel_audio_open();
                for channel in AudioChannel::ALL {
                    self.audio.stop(channel);
                }
            }
        });
        ui.label("Preview a WAV or OGG from your selected data folder.");
        ui.add_enabled(
            !self.worker.busy(),
            ui::TextEdit::singleline(&mut self.audio_path).char_limit(MAX_PATH_CHARS),
        );
        ui.horizontal(|ui| {
            for channel in AudioChannel::ALL {
                ui.selectable_value(
                    &mut self.audio_channel,
                    channel,
                    audio_channel_label(channel),
                );
            }
            if ui
                .add_enabled(
                    !self.worker.busy()
                        && matches!(status.device, DeviceStatus::Ready | DeviceStatus::Suspended),
                    ui::Button::new("Preview audio"),
                )
                .clicked()
            {
                self.preview_audio();
            }
        });
        ui.label(&self.audio_message);
        if let Some(error) = status.last_error {
            ui.label(error.to_string());
        }
    }

    pub(super) fn data_root_input(&mut self, ui: &mut ui::Ui) -> ui::Response {
        let response = ui.add_enabled(
            (!self.worker.busy() || self.discovery_inflight) && !self.game_pick_pending,
            ui::TextEdit::singleline(&mut self.root_text)
                .char_limit(MAX_PATH_CHARS)
                .hint_text("Type a folder path"),
        );
        if response.changed()
            || response.gained_focus()
            || (self.discovery_pending && response.has_focus())
        {
            self.invalidate_data_discovery(true);
        }
        if response.gained_focus()
            || (response.has_focus() && !response.interact_rect.contains_rect(response.rect))
        {
            response.scroll_to_me(Some(ui::Align::Center));
        }
        response
    }

    pub(super) fn locate_game_button(&mut self, ui: &mut ui::Ui, size: Option<[f32; 2]>) {
        let idle = !self.worker.busy() && !self.game_pick_pending;
        let button = ui::Button::new("Locate game…");
        let response = ui.add_enabled_ui(idle, |ui| match size {
            Some(size) => ui.add_sized(size, button),
            None => ui.add(button),
        });
        if response.inner.clicked() {
            self.locate_game(ui.ctx());
        }
    }

    pub(super) fn data_path_entry(&mut self, ui: &mut ui::Ui) {
        ui.label("Game-data folder");
        self.data_root_input(ui);
        if ui
            .add_enabled(
                !self.worker.busy() && !self.game_pick_pending,
                ui::Button::new("Inspect folder"),
            )
            .clicked()
        {
            self.index_root();
        }
    }

    pub(super) fn data_status(&mut self, ui: &mut ui::Ui) {
        ui.add(ui::Label::new(&self.data_message).wrap());
        if self.worker.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                if ui.button("Cancel data operation").clicked() {
                    self.invalidate_data_discovery(false);
                    self.worker.cancel();
                    self.data_message =
                        "Cancellation requested. Waiting for the filesystem operation to finish."
                            .to_owned();
                }
            });
        }
    }

    pub(super) fn settings(&mut self, ui: &mut ui::Ui) -> [ui::Id; 4] {
        self.frontend_art_settings(ui);
        self.frontend_language_settings(ui);
        ui.heading("Settings");
        let key_controls = self.walk_key_settings(ui);
        ui.separator();
        self.game_control_settings(ui);
        ui.separator();
        self.audio_settings(ui);
        ui.separator();
        ui.heading("Controller");
        ui.label(&self.controller_message);
        if ui.button("Retry controller input").clicked() {
            self.controller_init_requested = true;
            ui.ctx().request_repaint();
        }
        ui.separator();
        self.locate_game_button(ui, None);
        self.data_path_entry(ui);
        ui.label("The game's executable only marks its folder; it is never opened or launched. Only metadata and bounded file reads are used.");
        if let Some(root) = &self.selected_root {
            ui.label(format!(
                "Selected: {} ({} files)",
                root.display(),
                self.file_count
            ));
        }
        self.data_status(ui);
        ui.separator();
        ui.label("Check access to one relative data filename (optional)");
        ui.add_enabled(
            !self.worker.busy() && !self.game_pick_pending,
            ui::TextEdit::singleline(&mut self.relative_file).char_limit(MAX_PATH_CHARS),
        );
        if ui
            .add_enabled(
                self.source.is_some() && !self.worker.busy() && !self.game_pick_pending,
                ui::Button::new("Check file access"),
            )
            .clicked()
        {
            self.read_file();
        }
        ui.label("Reads at most 16 MiB; reports the preserved filename. This does not validate the format or required match assets.");
        ui.separator();
        ui.heading("Scene resources");
        ui.label(format!("Terrain: {}", self.scene_landscape_path));
        ui.label(format!("Worm archive: {}", self.scene_sprite_archive_path));
        ui.label(format!("Worm entry: {}", self.scene_sprite_entry));
        if ui
            .add_enabled(
                self.source.is_some() && !self.worker.busy() && !self.game_pick_pending,
                ui::Button::new("Check scene resources"),
            )
            .clicked()
        {
            self.check_scene_data();
        }
        ui.label("Checks the selection from Scene preview. This does not validate a playable match or ground support.");
        if let Some(report) = &self.scene_data_report {
            ui.label("Last successful scene check");
            ui.label(format!(
                "{} ({} × {}); {}: {} ({} frames).",
                report.landscape.path,
                report.width,
                report.height,
                report.sprites.path,
                report.sprite_entry,
                report.sprite_frames,
            ));
            ui.label(if report.manual_walking {
                "Manual walking resources are supported."
            } else {
                "For manual walking, select data\\spr\\wwalk.spr with data\\img\\masks.img in the archive."
            });
        }
        ui.separator();
        self.display_settings(ui);
        self.display_status(ui);
        ui.label(
            "Game controls, preview keys and audio settings can be saved. Draft edits are retained for this run.",
        );
        key_controls
    }
}

/// Prefer `<base>/opencan`, falling back to legacy `<base>/worms2` when
/// `<base>/opencan` does not exist yet and `<base>/worms2` already exists
/// as a directory so existing players keep their settings and progress.
fn user_data_directory(base: &Path) -> PathBuf {
    let current = base.join("opencan");
    let legacy = base.join("worms2");
    if !current.exists() && legacy.is_dir() {
        legacy
    } else {
        current
    }
}

/// Select a Linux configuration directory without relying on the working directory.
#[cfg(target_os = "linux")]
pub(super) fn preview_preferences_directory(
    config: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Result<PathBuf, String> {
    let base = config
        .filter(|path| path.is_absolute())
        .or_else(|| {
            home.filter(|path| path.is_absolute())
                .map(|path| path.join(".config"))
        })
        .ok_or_else(|| "No absolute user configuration directory is available".to_owned())?;
    Ok(user_data_directory(&base))
}

pub(super) fn audio_channel_label(channel: AudioChannel) -> &'static str {
    match channel {
        AudioChannel::Music => "Music",
        AudioChannel::Effects => "Effects",
        AudioChannel::Speech => "Speech",
    }
}

pub(in crate::desktop) fn native_user_data_directory() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    let directory = preview_preferences_directory(
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )?;
    #[cfg(target_os = "windows")]
    let directory = user_data_directory(
        &std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| "No absolute user application-data directory is available".to_owned())?,
    );
    #[cfg(target_os = "macos")]
    let directory = user_data_directory(
        &std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| "No absolute user home directory is available".to_owned())?
            .join("Library/Application Support"),
    );
    Ok(directory)
}

pub(super) fn native_preview_preferences_store() -> Result<Option<PreviewPreferencesStore>, String>
{
    let directory = native_user_data_directory()?;
    PreviewPreferencesStore::new(directory)
        .map(Some)
        .string_err()
}

/// Resolve existing symlink ancestors before checking the original-data boundary.
/// Missing components are retained without creating any directory.
pub(super) fn canonical_user_location(path: &Path) -> Result<PathBuf, String> {
    let mut candidate = path;
    let mut missing = Vec::new();
    loop {
        match std::fs::canonicalize(candidate) {
            Ok(mut canonical) => {
                for component in missing.into_iter().rev() {
                    canonical.push(component);
                }
                return Ok(canonical);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let name = candidate
                    .file_name()
                    .ok_or_else(|| "User configuration path has no existing ancestor".to_owned())?;
                missing.push(name.to_owned());
                candidate = candidate
                    .parent()
                    .ok_or_else(|| "User configuration path has no existing ancestor".to_owned())?;
            }
            Err(error) => {
                return Err(format!(
                    "Could not resolve user configuration path: {error}"
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_data_directory_prefers_opencan_and_falls_back_to_legacy_worms2() {
        let base = crate::test_support::TestDirectory::new("w2-user-data-dir");
        // Fresh install uses opencan.
        assert_eq!(user_data_directory(&base), base.join("opencan"));

        // A stray non-directory file named worms2 does not trigger fallback.
        std::fs::write(base.join("worms2"), b"not a dir").unwrap();
        assert_eq!(user_data_directory(&base), base.join("opencan"));
        std::fs::remove_file(base.join("worms2")).unwrap();

        // An existing legacy worms2 directory is preserved transparently.
        std::fs::create_dir(base.join("worms2")).unwrap();
        assert_eq!(user_data_directory(&base), base.join("worms2"));

        // Once opencan exists, opencan takes precedence.
        std::fs::create_dir(base.join("opencan")).unwrap();
        assert_eq!(user_data_directory(&base), base.join("opencan"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_preferences_directory_supports_new_and_legacy_layouts() {
        let root = crate::test_support::TestDirectory::new("w2-linux-prefs-dir");
        let config = root.join("config");
        std::fs::create_dir(&config).unwrap();
        assert_eq!(
            preview_preferences_directory(Some(config.clone()), None).unwrap(),
            config.join("opencan")
        );

        let home = root.join("home");
        std::fs::create_dir_all(home.join(".config/worms2")).unwrap();
        assert_eq!(
            preview_preferences_directory(None, Some(home.clone())).unwrap(),
            home.join(".config/worms2")
        );
    }
}
