use super::*;

impl DesktopShell {
    pub(super) fn start_data_discovery(&mut self, roots: Vec<PathBuf>) {
        self.maintain_frontend_language();
        let gate = Gate {
            revision: &self.discovery_revision,
            explicit_selection: self.discovery_explicit,
            cancelled: self.discovery_cancelled,
        };
        let profile = DiscoveryProfile {
            landscape_path: self.scene_landscape_path.clone(),
            sprite_archive_path: self.scene_sprite_archive_path.clone(),
            sprite_entry: self.scene_sprite_entry.clone(),
            anchor: self.scene_anchor,
        };
        match self.worker.discover_roots(roots, &gate, profile) {
            Ok(DiscoveryStart::Started) => {
                self.discovery_pending = true;
                self.discovery_inflight = true;
                self.data_message =
                    "Looking for your game-data folder… You can enter a folder in Settings."
                        .to_owned();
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
                    Ok(Outcome::Found(ready)) => {
                        let root = ready.root;
                        let value = ready.value;
                        self.accept_worker_poll(
                            ctx,
                            WorkerPoll::Finished(Ok(Inspection::Directory {
                                source: value.source,
                                root: root.clone(),
                                files: value.files,
                                health: None,
                            })),
                        );
                        self.root_text = root.to_string_lossy().into_owned();
                        self.scene_data_report = Some(value.report);
                        self.data_message = format!(
                            "Found game data in {}. {}",
                            root.display(),
                            value.health.summary()
                        );
                    }
                    Ok(Outcome::Failed(failures)) => {
                        self.data_message = match failures
                            .iter()
                            .find(|failure| failure.diagnostic != crate::data_detection::ABSENT_ROOT)
                        {
                            Some(failure) => format!(
                                "No usable game-data folder found. {}: {} Choose your folder in Settings.",
                                failure.root.display(),
                                failure.diagnostic
                            ),
                            None => "No game-data folder found in the usual locations. Choose your folder in Settings.".to_owned(),
                        };
                    }
                    Ok(Outcome::InvalidPlan(error)) => {
                        self.data_message = format!(
                            "Could not check game-data folders: {error:?}. Choose your folder in Settings."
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

    pub(super) fn open_folder_browser(&mut self) {
        self.invalidate_data_discovery(true);
        let path = if !self.root_text.is_empty() {
            PathBuf::from(&self.root_text)
        } else if let Some(path) = &self.selected_root {
            path.clone()
        } else {
            match std::env::current_dir() {
                Ok(path) => path,
                Err(error) => {
                    self.data_message = format!("Could not choose a starting folder: {error}");
                    return;
                }
            }
        };
        self.browse_folder(path);
    }

    pub(super) fn browse_folder(&mut self, path: PathBuf) {
        self.folder_browser_open = true;
        match self.worker.folders(path) {
            Ok(()) => self.data_message = "Reading folder names…".to_owned(),
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn close_folder_browser(&mut self) {
        self.folder_browser_open = false;
        self.worker.cancel();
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

    pub(super) fn load_preview(&mut self) {
        let Some(source) = self.source.as_ref() else {
            self.data_message = "Choose a game-data folder in Settings first.".to_owned();
            return;
        };
        let entry = (!self.archive_entry.is_empty()).then(|| self.archive_entry.clone());
        match self.worker.preview(
            Arc::clone(source),
            self.preview_file.clone(),
            entry,
            self.landscape_slot,
        ) {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.data_message = "Loading resource…".to_owned();
            }
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn check_scene_data(&mut self) {
        let Some(source) = self.source.as_ref() else {
            self.data_message =
                "Choose a game-data folder before checking scene resources.".to_owned();
            return;
        };
        match self.worker.scene_data(
            Arc::clone(source),
            self.scene_landscape_path.clone(),
            self.scene_sprite_archive_path.clone(),
            self.scene_sprite_entry.clone(),
            self.scene_anchor,
        ) {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.data_message = "Checking terrain and worm resources…".to_owned();
            }
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn load_scene(&mut self) {
        let Some(source) = self.source.as_ref() else {
            self.data_message = "Choose a game-data folder in Settings first.".to_owned();
            return;
        };
        match self.worker.scene(
            Arc::clone(source),
            self.scene_landscape_path.clone(),
            self.scene_sprite_archive_path.clone(),
            self.scene_sprite_entry.clone(),
            self.scene_anchor,
        ) {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.data_message = "Loading terrain and worm…".to_owned();
            }
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn load_banks(&mut self) {
        let Some(source) = self.source.as_ref() else {
            self.data_message = "Choose a game-data folder in Settings first.".to_owned();
            return;
        };
        match self
            .worker
            .banks(Arc::clone(source), self.bank_file.clone())
        {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.data_message = "Loading speech cue catalogue…".to_owned();
            }
            Err(error) => self.data_message = error,
        }
    }

    pub(super) fn load_setup(&mut self) {
        let Some(source) = self.source.as_ref() else {
            self.data_message = "Choose a game-data folder in Settings first.".to_owned();
            return;
        };
        match self
            .worker
            .setup(Arc::clone(source), self.setup_file.clone())
        {
            Ok(()) => {
                self.worker.bind_owner(self.job_owner_stamp());
                self.data_message = "Importing setup record…".to_owned();
            }
            Err(error) => self.data_message = error,
        }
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
        let gate = Gate {
            revision: &self.discovery_revision,
            explicit_selection: self.discovery_explicit,
            cancelled: self.discovery_cancelled,
        };
        let discovery = self.worker.poll_discovery(&gate);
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
                self.data_message =
                    "Loading cancelled. Previous folder, setup and previews retained.".to_owned();
            }
            WorkerPoll::Finished(Err(error)) => {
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
            WorkerPoll::Finished(Ok(Inspection::Folders(snapshot))) => {
                if self.shell.view() != View::Settings || !self.folder_browser_open {
                    return;
                }
                self.data_message = "Choose the folder containing your game data.".to_owned();
                self.folder_snapshot = Some(snapshot);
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
                self.selected_root = Some(root);
                self.file_count = files;
                self.folder_browser_open = false;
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
                self.data_message = match health {
                    Some(health) => format!("Indexed {files} data files. {}", health.summary()),
                    None => format!("Indexed {files} data files."),
                };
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
                self.select_original_hotseat_terrain();
                self.scene_anchor = scene.anchor();
                self.scene = Some(scene);
                self.update_scene_texture(ctx, true);
                self.scene_sources_open = false;
                self.data_message = "Terrain and worm loaded.".to_owned();
            }
        }
    }

    pub(super) fn folder_browser(&mut self, ui: &mut ui::Ui) {
        let mut browse = None;
        let mut selected = None;
        let mut close = false;
        ui.group(|ui| {
            ui.heading("Choose game-data folder");
            if let Some(snapshot) = &self.folder_snapshot {
                ui.label(snapshot.path.display().to_string());
                ui.horizontal(|ui| {
                    let parent = snapshot.path.parent();
                    if ui
                        .add_enabled(
                            !self.worker.busy() && parent.is_some(),
                            ui::Button::new("Up"),
                        )
                        .clicked()
                    {
                        browse = parent.map(PathBuf::from);
                    }
                    if ui
                        .add_enabled(!self.worker.busy(), ui::Button::new("Use this folder"))
                        .clicked()
                    {
                        selected = Some(snapshot.path.clone());
                    }
                });
                ui::ScrollArea::vertical()
                    .id_salt("data-folder-choices")
                    .max_height(200.0)
                    .show(ui, |ui| {
                        if snapshot.directories.is_empty() {
                            ui.label("No subfolders");
                        }
                        for name in &snapshot.directories {
                            if ui
                                .add_enabled(!self.worker.busy(), ui::Button::new(name))
                                .clicked()
                            {
                                browse = Some(snapshot.path.join(name));
                            }
                        }
                    });
                if snapshot.skipped_links != 0 {
                    ui.label("Linked folders are omitted. Choose their actual location.");
                }
                if snapshot.skipped_names != 0 {
                    ui.label("Some folder names are unavailable.");
                }
            } else {
                ui.label(if self.worker.busy() {
                    "Reading the starting folder…"
                } else {
                    "Cancel browsing to enter another folder path."
                });
            }
            if ui.button("Cancel browsing").clicked() {
                close = true;
            }
        });
        if close {
            self.close_folder_browser();
        } else if let Some(path) = selected {
            if let Some(path) = path.to_str() {
                self.root_text = path.to_owned();
                self.index_root();
            }
        } else if let Some(path) = browse {
            self.browse_folder(path);
        }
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
    };
    data_candidates(host, &bases)
}
