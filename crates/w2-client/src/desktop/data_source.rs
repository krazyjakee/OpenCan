use super::*;

impl DesktopShell {
    pub(super) fn start_data_discovery(&mut self, roots: Vec<PathBuf>) {
        self.maintain_frontend_language();
        let suppressed = self.discovery_explicit || self.discovery_cancelled;
        let profile = DiscoveryProfile {
            landscape_path: self.scene_landscape_path.clone(),
            sprite_archive_path: self.scene_sprite_archive_path.clone(),
            sprite_entry: self.scene_sprite_entry.clone(),
            anchor: self.scene_anchor,
        };
        match self
            .worker
            .discover_roots(roots, self.discovery_revision, suppressed, profile)
        {
            Ok(DiscoveryStart::Started) => {
                self.discovery_pending = true;
                self.discovery_inflight = true;
                self.data_message =
                    "Looking for your Worms 2 folder… You can also choose it now.".to_owned();
            }
            Ok(DiscoveryStart::Suppressed) => {}
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn invalidate_data_discovery(&mut self, explicit: bool) {
        self.discovery_explicit |= explicit;
        self.discovery_cancelled |= !explicit;
        if let Some(next) = self.discovery_revision.checked_add(1) {
            self.discovery_revision = next;
        } else {
            self.discovery_cancelled = true;
        }
        if self.discovery_pending {
            self.worker.cancel();
            self.discovery_pending = false;
            if explicit {
                self.data_message = "Choose your data folder, then Inspect folder.".to_owned();
            }
        }
    }

    pub(super) fn accept_discovery_poll(&mut self, ctx: &ui::Context, result: DiscoveryPoll) {
        match result {
            DiscoveryPoll::Pending => {}
            DiscoveryPoll::Discarded => {
                self.discovery_pending = false;
                self.discovery_inflight = false;
            }
            DiscoveryPoll::Finished(result) => {
                self.discovery_pending = false;
                self.discovery_inflight = false;
                match result {
                    Ok(Outcome::Found { root, value }) => {
                        let summary = value.health.summary();
                        self.accept_worker_poll(
                            ctx,
                            WorkerPoll::Finished(Ok(Inspection::Directory {
                                source: value.source,
                                root: root.clone(),
                                files: value.files,
                                health: Some(value.health),
                            })),
                        );
                        self.root_text = root.to_string_lossy().into_owned();
                        self.scene_data_report = Some(value.report);
                        self.data_message =
                            format!("Found game data in {}. {}", root.display(), summary);
                    }
                    Ok(Outcome::Failed(failures)) => {
                        self.data_message = match failures
                            .iter()
                            .find(|failure| failure.diagnostic != crate::data_detection::ABSENT_ROOT)
                        {
                            Some(failure) => format!(
                                "No usable game-data folder found. {}: {} Choose your Worms 2 folder to continue.",
                                failure.root.display(),
                                failure.diagnostic
                            ),
                            None => "No game-data folder found in the usual locations. Choose your Worms 2 folder to continue.".to_owned(),
                        };
                    }
                    Ok(Outcome::InvalidPlan(error)) => {
                        self.data_message = format!(
                            "Could not check game-data folders: {error:?}. Choose your Worms 2 folder to continue."
                        );
                    }
                    Err(error) => self.data_message = error,
                }
            }
        }
    }

    pub(super) fn index_root(&mut self) {
        self.invalidate_data_discovery(true);
        if self.root_text.is_empty() || self.root_text.chars().count() > MAX_PATH_CHARS {
            self.data_message =
                "Enter a game-data folder path containing 1 through 4096 characters.".to_owned();
            return;
        }
        match self.worker.index(PathBuf::from(&self.root_text)) {
            Ok(()) => self.data_message = "Inspecting the selected folder…".to_owned(),
            Err(error) => self.data_message = error,
        }
    }

    /// Ask for the Worms 2 game folder in a native folder picker.
    pub(super) fn locate_game(&mut self, ctx: &ui::Context) {
        if self.game_pick_pending {
            return;
        }
        self.invalidate_data_discovery(true);
        let directory = if !self.root_text.is_empty() {
            Some(PathBuf::from(&self.root_text))
        } else {
            self.selected_root.clone()
        };
        ctx.send_viewport_cmd(ui::ViewportCommand::PickFolder(ui::FolderPickRequest {
            title: "Choose your Worms 2 folder".to_owned(),
            directory: directory.filter(|path| path.is_dir()),
        }));
        self.game_pick_pending = true;
        self.data_message = "Choose your Worms 2 folder in the dialog.".to_owned();
    }

    pub(super) fn poll_game_pick(&mut self, ctx: &ui::Context) {
        if !self.game_pick_pending {
            return;
        }
        let Some(result) = ctx.input(|input| input.file_dialog.clone()) else {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        };
        self.game_pick_pending = false;
        let ui::FileDialogResult::Chosen(path) = result else {
            self.data_message = "No folder selected.".to_owned();
            return;
        };
        match resolved_game_folder(&path).and_then(Path::to_str) {
            Some(folder) => {
                self.root_text = folder.to_owned();
                self.index_root();
            }
            None => {
                self.data_message =
                    "That game folder's path cannot be used. Type it below instead.".to_owned();
            }
        }
    }

    pub(super) fn read_file(&mut self) {
        let Some(source) = self.source.as_ref() else {
            self.data_message = "Select a data folder before checking a file.".to_owned();
            return;
        };
        match self
            .worker
            .read(Arc::clone(source), self.relative_file.clone())
        {
            Ok(()) => self.data_message = "Checking file access…".to_owned(),
            Err(error) => self.data_message = error,
        }
    }

    fn start_owned_source_job(
        &mut self,
        missing: &str,
        pending: &str,
        start: impl FnOnce(&mut Self, Arc<NativeDirectory>) -> Result<(), String>,
    ) {
        let Some(source) = self.source.as_ref().map(Arc::clone) else {
            self.data_message = missing.to_owned();
            return;
        };
        match start(self, source) {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.data_message = pending.to_owned();
            }
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn load_preview(&mut self) {
        self.start_owned_source_job(
            "Choose a game-data folder in Settings first.",
            "Loading resource…",
            |shell, source| {
                let entry = (!shell.archive_entry.is_empty()).then(|| shell.archive_entry.clone());
                shell.worker.preview(
                    source,
                    shell.preview_file.clone(),
                    entry,
                    shell.landscape_slot,
                )
            },
        );
    }

    pub(super) fn check_scene_data(&mut self) {
        self.start_owned_source_job(
            "Choose a game-data folder before checking scene resources.",
            "Checking terrain and worm resources…",
            |shell, source| {
                shell.worker.scene_data(
                    source,
                    shell.scene_landscape_path.clone(),
                    shell.scene_sprite_archive_path.clone(),
                    shell.scene_sprite_entry.clone(),
                    shell.scene_anchor,
                )
            },
        );
    }

    pub(super) fn load_scene(&mut self) {
        self.start_owned_source_job(
            "Choose a game-data folder in Settings first.",
            "Loading terrain and worm…",
            |shell, source| {
                shell.worker.scene(
                    source,
                    shell.scene_landscape_path.clone(),
                    shell.scene_sprite_archive_path.clone(),
                    shell.scene_sprite_entry.clone(),
                    shell.scene_anchor,
                )
            },
        );
    }

    pub(super) fn load_banks(&mut self) {
        self.start_owned_source_job(
            "Choose a game-data folder in Settings first.",
            "Loading speech cue catalogue…",
            |shell, source| shell.worker.banks(source, shell.bank_file.clone()),
        );
    }

    pub(super) fn load_setup(&mut self) {
        self.start_owned_source_job(
            "Choose a game-data folder in Settings first.",
            "Importing setup record…",
            |shell, source| shell.worker.setup(source, shell.setup_file.clone()),
        );
    }

    pub(super) fn accept_setup(&mut self, import: Box<SetupImport>, info: AssetInfo) {
        if self.shell.view() != View::Setup {
            self.data_message =
                "Setup import finished outside Setup. Previous setup retained.".to_owned();
            return;
        }
        if let Err(error) = self.shell.import_game_choices(import.raw_bytes()) {
            self.data_message = error;
            return;
        }
        self.team_choices = self.shell.team_selectors();
        let same_landscape = self
            .scene_loaded_landscape
            .as_ref()
            .is_some_and(|path| path.case_key() == import.landscape_path().case_key());
        self.scene_landscape_path = import.landscape_path().as_str().to_owned();
        if !same_landscape {
            self.scene = None;
            self.scene_loaded_landscape = None;
            self.scene_summary.clear();
            self.scene_texture = None;
            self.scene_pixels = None;
            self.scene_atlas_texture = None;
            self.scene_atlas_pixels = None;
            self.scene_atlas_identity = None;
            self.scene_camera = None;
        }
        self.setup_summary = format!(
            "{} ({} bytes): verified seed {}, terrain {}. Session filename (read only): {}.",
            info.path,
            info.bytes,
            import.seed(),
            import.landscape_path().as_str(),
            import.session_path().as_str(),
        );
        self.setup_import = Some(import);
        self.data_message = "Setup record imported. Match validation is pending.".to_owned();
    }

    pub(super) fn poll_worker(&mut self, ctx: &ui::Context) {
        let suppressed = self.discovery_explicit || self.discovery_cancelled;
        let discovery = self
            .worker
            .poll_discovery(self.discovery_revision, suppressed);
        self.accept_discovery_poll(ctx, discovery);
        let result = self.worker.poll_owned(self.job_owner_stamp());
        self.accept_worker_poll(ctx, result);
    }

    pub(super) fn accept_worker_poll(&mut self, ctx: &ui::Context, result: WorkerPoll) {
        if self.finish_mission_poll(&result) {
            return;
        }
        if self.finish_frontend_waveform_poll(&result) {
            return;
        }
        self.note_frontend_language_completion(&result);
        self.note_frontend_completion(&result);
        if !matches!(result, WorkerPoll::Pending)
            && let Some(id) = self.setup_worker_focus.take()
            && self.shell.view() == View::Setup
            && ctx.memory(|memory| memory.focused().is_none())
        {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        match result {
            WorkerPoll::Finished(Ok(Inspection::MissionMenu(data))) => {
                self.accept_mission_menu(*data)
            }
            WorkerPoll::Finished(Ok(Inspection::MissionPrepared(data))) => {
                self.accept_prepared_mission(data)
            }
            WorkerPoll::Finished(Ok(Inspection::MissionProgressSaved(progress))) => {
                self.accept_mission_progress(progress)
            }
            WorkerPoll::Finished(Ok(Inspection::FrontendWaveform {
                cue,
                request,
                input,
                info,
            })) => {
                self.accept_frontend_waveform(cue, request, input, info);
            }
            WorkerPoll::Finished(Ok(Inspection::FrontendMenu { assets, message })) => {
                self.accept_frontend_menu(ctx, *assets, message);
            }
            WorkerPoll::Finished(Ok(Inspection::FrontendLanguage { document, request })) => {
                self.accept_frontend_language(document.map(|value| *value), request);
            }
            WorkerPoll::Finished(Ok(Inspection::FrontendAbout { document, request })) => {
                self.accept_frontend_about(document, request);
            }
            WorkerPoll::Finished(Ok(Inspection::GeneratedTerrain(result))) => {
                self.accept_terrain_generation(ctx, *result)
            }
            WorkerPoll::Finished(Ok(Inspection::TerrainImported(result))) => {
                self.accept_terrain_import(ctx, *result)
            }
            WorkerPoll::Finished(Ok(Inspection::TerrainPrepared(prepared))) => {
                self.accept_terrain_adoption(ctx, *prepared)
            }
            WorkerPoll::Finished(Ok(
                content @ (Inspection::ContentLoaded { .. } | Inspection::ContentSaved { .. }),
            )) => {
                if !self.accept_team_library_content(&content)
                    && !self.accept_bank_library_content(&content)
                    && !self.accept_scheme_content(&content)
                    && !self.accept_terrain_content(ctx, &content)
                {
                    self.data_message =
                        "Named user-content operation finished. Previous setup retained."
                            .to_owned();
                }
            }
            WorkerPoll::Finished(Ok(Inspection::ProfileSaved)) => {
                self.data_message = "Applied setup profile saved atomically.".to_owned();
            }
            WorkerPoll::Finished(Ok(Inspection::Profile {
                profile,
                shell,
                source,
                migrated,
            })) => {
                self.accept_setup_profile(ctx, profile, shell, source, migrated);
            }
            WorkerPoll::Finished(Ok(Inspection::Legacy { inspection, info })) => {
                if !matches!(self.shell.view(), View::Setup) {
                    self.data_message =
                        "Legacy inspection finished outside its view. Previous record retained."
                            .to_owned();
                    return;
                }
                self.legacy_summary = match inspection.metadata() {
                    LegacyMetadata::Session {
                        seed,
                        stream_bytes,
                        blocks,
                        teams,
                        ..
                    } => {
                        let detail = match blocks {
                            BlockInspection::Complete { blocks, .. } => {
                                format!("{blocks} framed blocks")
                            }
                            BlockInspection::Diagnostic { message, .. } => message.clone(),
                        };
                        let selected = match teams {
                            Ok(teams) => format!("{} selected teams", teams.len()),
                            Err(error) => error.clone(),
                        };
                        format!(
                            "{}: session configuration seed {seed}, {selected}, {stream_bytes} retained stream bytes; {detail}. Match playback is unavailable.",
                            info.path
                        )
                    }
                    LegacyMetadata::Statistics { bytes } => format!(
                        "{}: {bytes} retained result bytes. Result interpretation is pending.",
                        info.path
                    ),
                    LegacyMetadata::InternetDirectory { records } => format!(
                        "{}: {records} stored server entries. Connection support is unavailable.",
                        info.path
                    ),
                };
                self.legacy_inspection = Some(inspection);
                self.data_message = "Legacy file inspection complete.".to_owned();
            }
            WorkerPoll::Pending => {}
            WorkerPoll::Cancelled => {
                if std::mem::take(&mut self.audio_open_pending) {
                    self.speech_open_pending = None;
                    self.audio_message =
                        "Audio opening cancelled. Previous playback retained.".to_owned();
                    return;
                }
                self.retry_cancelled_bank_load();
                self.retry_cancelled_team_load();
                self.data_message =
                    "Loading cancelled. Previous folder, setup and previews retained.".to_owned();
            }
            WorkerPoll::Finished(Err(error)) => {
                self.forget_scheme_load_over_draft();
                if self.speech_open_pending.is_some() {
                    self.accept_speech_audio(Err(error));
                } else if std::mem::take(&mut self.audio_open_pending) {
                    self.audio_message = error;
                } else {
                    self.data_message = error;
                }
            }
            WorkerPoll::Finished(Ok(Inspection::Audio {
                channel,
                input,
                info,
            })) => {
                if self.speech_open_pending.is_some() {
                    self.accept_speech_audio(Ok((channel, input, info)));
                    return;
                }
                if !self.audio_open_pending {
                    return;
                }
                self.audio_open_pending = false;
                if self.shell.view() != View::Settings {
                    self.audio_message =
                        "Audio finished opening outside Settings. Previous playback retained."
                            .to_owned();
                    return;
                }
                self.audio_message = match self.audio.play(channel, input) {
                    Ok(()) => format!("Playing {} on {}.", info.path, audio_channel_label(channel)),
                    Err(error) => error.to_string(),
                };
            }
            WorkerPoll::Finished(Ok(Inspection::Directory {
                source,
                root,
                files,
                health,
            })) => {
                for channel in AudioChannel::ALL {
                    self.audio.stop(channel);
                }
                self.speech_preview_playing = false;
                self.speech_open_pending = None;
                self.audio_open_pending = false;
                self.source = Some(source);
                if let Some(store) = &self.data_root_store
                    && let Err(error) = data_root_store::save(store, &root)
                {
                    self.data_message =
                        format!("The game-data folder will not be remembered: {error}");
                }
                self.selected_root = Some(root);
                self.file_count = files;
                self.scene_data_report = None;
                self.preview_texture = None;
                self.preview_pixels = None;
                self.preview_identity = None;
                self.camera = None;
                self.preview_summary.clear();
                self.archive_entries.clear();
                self.archive_entry.clear();
                self.archive_entry_count = 0;
                self.landscape_slots = 0;
                self.landscape_slot = 0;
                self.scene = None;
                self.scene_loaded_landscape = None;
                self.scene_summary.clear();
                self.scene_texture = None;
                self.scene_pixels = None;
                self.scene_atlas_texture = None;
                self.scene_atlas_pixels = None;
                self.scene_atlas_identity = None;
                self.scene_camera = None;
                self.scene_sources_open = true;
                self.weapon_editor = None;
                self.reset_scheme_source();
                self.weapon_summary.clear();
                self.bank_catalogue = None;
                self.bank_summary.clear();
                self.bank_cue = 0;
                self.bank_directory.clear();
                self.setup_import = None;
                self.setup_summary.clear();
                self.data_message = match &health {
                    Some(health) => format!("Indexed {files} data files. {}", health.summary()),
                    None => format!("Indexed {files} data files."),
                };
                self.data_health = health;
                self.request_automatic_audio();
            }
            WorkerPoll::Finished(Ok(Inspection::File(info))) => {
                self.data_message = format!(
                    "Read {} ({} bytes). Format validity has not been checked.",
                    info.path, info.bytes
                );
            }
            WorkerPoll::Finished(Ok(Inspection::SceneData(report))) => {
                if self.shell.view() != View::Settings {
                    return;
                }
                self.data_message =
                    "Selected terrain and worm resources are ready to preview.".to_owned();
                self.scene_data_report = Some(report);
            }
            WorkerPoll::Finished(Ok(Inspection::BankAudioSource { source, root })) => {
                self.accept_bank_audio_source(source, root);
            }
            WorkerPoll::Finished(Ok(Inspection::BankSoundBytes { path, bytes })) => {
                self.accept_bank_sound_bytes(path, bytes);
            }
            WorkerPoll::Finished(Ok(Inspection::Banks { catalogue, info })) => {
                if !matches!(
                    self.shell.view(),
                    View::Editor(EditorKind::SoundBanks)
                        | View::LibraryFeature(EditorKind::SoundBanks)
                ) {
                    self.data_message = "Catalogue finished loading outside Sound banks. Previous catalogue retained.".to_owned();
                    return;
                }
                self.bank_summary = format!(
                    "{} ({} bytes): {} speech cues.",
                    info.path,
                    info.bytes,
                    catalogue.cues().len()
                );
                self.bank_catalogue = Some(catalogue);
                self.bank_cue = 0;
                self.data_message = "Speech cue catalogue loaded.".to_owned();
            }
            WorkerPoll::Finished(Ok(Inspection::Setup { import, info })) => {
                self.accept_setup(import, info);
            }
            WorkerPoll::Finished(Ok(Inspection::Options { import, info })) => {
                if self.accept_scheme_options(&import) {
                    return;
                }
                match self.shell.import_options(import) {
                    Ok(()) => {
                        self.options_summary = format!(
                            "{} ({} bytes): option scheme selected.",
                            info.path, info.bytes
                        );
                        self.data_message = "Option scheme imported.".to_owned();
                        self.remember_frontend_scheme(
                            crate::scheme_library::SchemeKind::Options,
                            &info.path,
                        );
                    }
                    Err(error) => self.data_message = error,
                }
            }
            WorkerPoll::Finished(Ok(Inspection::Teams { import, info })) => {
                if matches!(
                    self.shell.view(),
                    View::Editor(EditorKind::Teams) | View::LibraryFeature(EditorKind::Teams)
                ) {
                    self.accept_team_library_import(&import);
                    return;
                }
                let records = import.pool().len();
                match self.shell.import_teams(import, [-1; 6]) {
                    Ok(()) => {
                        self.team_choices = [-1; 6];
                        self.teams_summary = format!(
                            "{} ({} bytes): {records} stored teams. Choose teams below.",
                            info.path, info.bytes
                        );
                        self.data_message =
                            "Team pool imported. No teams selected automatically.".to_owned();
                    }
                    Err(error) => self.data_message = error,
                }
            }
            WorkerPoll::Finished(Ok(Inspection::Weapons { editor, info })) => {
                if self.accept_quick_start_weapons(&editor) {
                    return;
                }
                if self.accept_scheme_weapons(&editor) {
                    return;
                }
                if !matches!(
                    self.shell.view(),
                    View::Setup
                        | View::Editor(EditorKind::Weapons)
                        | View::LibraryFeature(EditorKind::Weapons)
                ) {
                    self.data_message = "Weapon import finished outside its setup or editor. Previous scheme retained.".to_owned();
                    return;
                }
                if self.weapon_back.is_some() {
                    self.data_message = "Unapplied weapon changes retained. Load the other scheme again after finishing these edits.".to_owned();
                    return;
                }
                if self.shell.view() == View::Setup
                    && let Err(error) = self.shell.import_weapons(editor.bytes())
                {
                    self.data_message = error;
                    return;
                }
                self.weapon_editor = Some(editor);
                if self.shell.view() == View::Setup {
                    self.remember_frontend_scheme(
                        crate::scheme_library::SchemeKind::Weapons,
                        &info.path,
                    );
                }
                self.weapon_summary = format!("{} ({} bytes)", info.path, info.bytes);
                self.data_message =
                    "Weapon settings loaded. Changes are kept for this run.".to_owned();
            }
            WorkerPoll::Finished(Ok(Inspection::Preview { info, resource })) => {
                let max_side = ctx.input(|input| input.max_texture_side);
                if let Some(image) = &resource.image
                    && (usize::from(image.width) > max_side || usize::from(image.height) > max_side)
                {
                    self.data_message = format!(
                        "Image exceeds this display's {max_side}-pixel texture limit. Previous preview retained."
                    );
                    return;
                }
                let reuse_pixels = resource
                    .identity
                    .as_deref()
                    .is_some_and(|identity| self.preview_identity.as_ref() == Some(identity))
                    && self.preview_texture.is_some()
                    && self.preview_pixels.is_some()
                    && resource.image.as_ref().is_some_and(|image| {
                        self.preview_pixels.as_ref().is_some_and(|pixels| {
                            pixels.size == [usize::from(image.width), usize::from(image.height)]
                        })
                    });
                if !reuse_pixels {
                    self.preview_texture = None;
                    self.preview_pixels = None;
                    self.camera = None;
                }
                self.preview_identity = resource.identity.map(|identity| *identity);

                self.archive_entries = resource.archive_entries;
                self.archive_entry_count = resource.archive_entry_count;
                self.landscape_slots = resource.landscape_slots;
                self.preview_summary = format!("{}: {}", info.path, resource.summary);
                if let Some(image) = resource.image {
                    self.preview_summary.push_str(&format!(" {}", image.label));
                    if reuse_pixels {
                        self.data_message = "Resource loaded.".to_owned();
                        return;
                    }
                    let size = [usize::from(image.width), usize::from(image.height)];
                    let pixels =
                        Arc::new(ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba));
                    self.preview_texture = Some(ctx.load_texture(
                        "resource-preview",
                        Arc::clone(&pixels),
                        self.texture_options(),
                    ));
                    self.preview_pixels = Some(pixels);
                    self.camera = Some(ViewerCamera::new(
                        PixelSize::new(u32::from(image.width), u32::from(image.height))
                            .expect("validated preview dimensions"),
                        Viewport::new(640.0, 320.0, f64::from(ctx.pixels_per_point()))
                            .expect("valid viewport"),
                        self.scaling_mode,
                    ));
                }
                self.data_message = "Resource loaded.".to_owned();
            }
            WorkerPoll::Finished(Ok(Inspection::Scene {
                scene,
                landscape,
                sprites,
            })) => {
                let image = scene.image();
                let max_side = ctx.input(|input| input.max_texture_side);
                let atlas = scene.atlas().image();
                if [image.width, image.height, atlas.width, atlas.height]
                    .iter()
                    .any(|side| usize::from(*side) > max_side)
                {
                    self.data_message = format!(
                        "Scene exceeds this display's {max_side}-pixel texture limit. Previous scene retained."
                    );
                    return;
                }
                self.scene_summary = format!(
                    "Terrain: {}. Worm: {} from {}.",
                    landscape.path,
                    scene
                        .resource_identity()
                        .map_or(self.scene_sprite_entry.as_str(), |identity| identity
                            .selected_entry()),
                    sprites.path
                );
                self.scene_loaded_landscape = AssetPath::parse(&landscape.path).ok();
                self.clear_retained_hotseat_landscape();
                self.scene_anchor = scene.anchor();
                self.scene = Some(scene);
                self.update_scene_texture(ctx, true);
                self.scene_sources_open = false;
                self.data_message = "Terrain and worm loaded.".to_owned();
            }
        }
    }
}

/// Resolve a picker path to its game-data folder. Directories are used
/// directly; file paths (including `.exe` paths from older callers) resolve to
/// their parent directory.
fn resolved_game_folder(path: &Path) -> Option<&Path> {
    if path.is_dir() {
        Some(path)
    } else if path.is_file()
        || path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
    } else {
        Some(path)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Host {
    Linux,
    Windows,
    MacOs,
}

/// Locations the fixed candidate list is built from; absent bases are skipped.
#[derive(Default)]
pub(super) struct CandidateBases {
    pub(super) cwd: Option<PathBuf>,
    pub(super) home: Option<PathBuf>,
    /// Windows `%SystemDrive%` root, such as `C:\`.
    pub(super) system_drive: Option<PathBuf>,
    /// Windows `%ProgramFiles(x86)%`.
    pub(super) program_files_x86: Option<PathBuf>,
    /// Windows `%ProgramFiles%`.
    pub(super) program_files: Option<PathBuf>,
}

/// The usual install locations, checked in order without searching subfolders.
pub(super) fn data_candidates(host: Host, bases: &CandidateBases) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(cwd) = &bases.cwd {
        roots.push(cwd.join("game"));
        roots.push(cwd.join("Worms2"));
    }
    let home_relative: &[&[&str]] = match host {
        Host::Linux => &[
            &["Games", "worms2"],
            &["Games", "Worms2"],
            &["Games", "Worms 2"],
            &["Games", "worms2", "game"],
            &[".local", "share", "Steam", "steamapps", "common", "Worms 2"],
            &[".steam", "steam", "steamapps", "common", "Worms 2"],
            &[
                ".var",
                "app",
                "com.valvesoftware.Steam",
                ".local",
                "share",
                "Steam",
                "steamapps",
                "common",
                "Worms 2",
            ],
            &["Games", "Heroic", "Worms 2"],
            &["Games", "gog", "worms-2", "drive_c", "GOG Games", "Worms 2"],
            &[".wine", "drive_c", "GOG Games", "Worms 2"],
        ],
        Host::MacOs => &[
            &["Games", "Worms 2"],
            &["Games", "worms2"],
            &["Games", "Worms2"],
        ],
        Host::Windows => &[],
    };
    if let Some(home) = &bases.home {
        roots.extend(home_relative.iter().map(|parts| join(home, parts)));
    }
    if host == Host::Windows {
        if let Some(drive) = &bases.system_drive {
            roots.push(join(drive, &["GOG Games", "Worms 2"]));
        }
        if let Some(programs) = &bases.program_files_x86 {
            roots.push(join(programs, &["GOG Galaxy", "Games", "Worms 2"]));
            roots.push(join(programs, &["Steam", "steamapps", "common", "Worms 2"]));
        }
        if let Some(programs) = &bases.program_files {
            roots.push(join(programs, &["GOG Galaxy", "Games", "Worms 2"]));
            roots.push(join(programs, &["Worms 2"]));
        }
    }
    roots
}

fn join(base: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

pub(super) fn native_data_candidates() -> Vec<PathBuf> {
    let env_path = |name| std::env::var_os(name).map(PathBuf::from);
    let host = if cfg!(target_os = "windows") {
        Host::Windows
    } else if cfg!(target_os = "macos") {
        Host::MacOs
    } else {
        Host::Linux
    };
    let bases = CandidateBases {
        cwd: std::env::current_dir().ok(),
        home: env_path("HOME"),
        system_drive: std::env::var_os("SystemDrive").map(|drive| {
            let mut root = drive;
            root.push("\\");
            PathBuf::from(root)
        }),
        program_files_x86: env_path("ProgramFiles(x86)"),
        program_files: env_path("ProgramFiles"),
    };
    data_candidates(host, &bases)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_candidates_include_flatpak_heroic_lutris_wine_and_fit_budget() {
        let home = PathBuf::from("/home/player");
        let bases = CandidateBases {
            cwd: Some(PathBuf::from("/work")),
            home: Some(home.clone()),
            ..CandidateBases::default()
        };
        let roots = data_candidates(Host::Linux, &bases);
        assert!(roots.contains(&join(
            &home,
            &[
                ".var",
                "app",
                "com.valvesoftware.Steam",
                ".local",
                "share",
                "Steam",
                "steamapps",
                "common",
                "Worms 2",
            ]
        )));
        assert!(roots.contains(&join(&home, &["Games", "Heroic", "Worms 2"])));
        assert!(roots.contains(&join(
            &home,
            &["Games", "gog", "worms-2", "drive_c", "GOG Games", "Worms 2"]
        )));
        assert!(roots.contains(&join(&home, &[".wine", "drive_c", "GOG Games", "Worms 2"])));
        assert!(roots.len() + 1 <= crate::data_detection::MAX_CANDIDATES);
    }

    #[test]
    fn windows_candidates_include_program_files_and_fit_budget() {
        let programs = PathBuf::from(r"C:\Program Files");
        let bases = CandidateBases {
            cwd: Some(PathBuf::from(r"C:\work")),
            system_drive: Some(PathBuf::from(r"C:\")),
            program_files_x86: Some(PathBuf::from(r"C:\Program Files (x86)")),
            program_files: Some(programs.clone()),
            ..CandidateBases::default()
        };
        let roots = data_candidates(Host::Windows, &bases);
        assert!(roots.contains(&join(&programs, &["GOG Galaxy", "Games", "Worms 2"])));
        assert!(roots.contains(&join(&programs, &["Worms 2"])));
        assert!(roots.len() + 1 <= crate::data_detection::MAX_CANDIDATES);
    }

    #[test]
    fn locate_game_requests_folder_picker_and_resolves_folder_or_file() {
        let dir = crate::test_support::TestDirectory::new("w2-folder-pick");
        let folder = dir.join("Worms 2");
        std::fs::create_dir(&folder).unwrap();
        let data_file = folder.join("readme.txt");
        std::fs::write(&data_file, b"ok").unwrap();

        assert_eq!(resolved_game_folder(&folder), Some(folder.as_path()));
        assert_eq!(resolved_game_folder(&data_file), Some(folder.as_path()));
        assert_eq!(
            resolved_game_folder(&folder.join("FRONTEND.EXE")),
            Some(folder.as_path())
        );

        let mut desktop = DesktopShell::with_preferences(None, Ok(None));
        let ctx = ui::Context::default();
        let output = ctx.run_ui(ui::RawInput::default(), |ui| {
            desktop.locate_game(ui.ctx());
        });
        assert!(desktop.game_pick_pending);
        let picked_folder = output
            .viewport_output
            .values()
            .flat_map(|viewport| &viewport.commands)
            .any(|command| matches!(command, ui::ViewportCommand::PickFolder(_)));
        assert!(picked_folder, "locate_game should send PickFolder");
    }
}
