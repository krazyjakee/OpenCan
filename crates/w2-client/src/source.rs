//! One bounded background filesystem operation at a time.
//!
//! Cancellation discards completion. Portable filesystem operations cannot be
//! interrupted mid-call, so a cancelled worker remains occupied until it exits.

use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use w2_assets::{AssetInfo, AssetSource, DirectoryLimits, NativeDirectory};

use crate::bank_catalogue::BankCatalogue;
use crate::data_detection::{self, Discovery, Gate, Outcome};
use crate::folder_browser::FolderSnapshot;
use crate::legacy_inspection::{LegacyFileKind, LegacyInspection};
use crate::match_scene::{SceneAnchor, WorldScene};
use crate::preview::{ResourcePreview, decode_preview};
use crate::resource_identity::{DECODER_REVISION, PreviewResourceIdentity, SceneResourceIdentity};
use crate::setup_import::SetupImport;
use crate::team_import::TeamImport;
use crate::weapon_editor::WeaponEditor;
use w2_formats::archive::Directory;
use w2_formats::option_rules::ImportedOptions;
mod bank_jobs;
mod frontend_language;
mod frontend_menu;
pub use frontend_language::LanguageOperation;
mod frontend_waveform;
pub use frontend_waveform::FrontendWaveformCue;
mod generation_jobs;
mod mission_jobs;
pub use mission_jobs::{MissionMenuData, PreparedMissionData};
mod jobs;
use crate::StringErr;
use w2_platform::{
    audio::{AudioFormat, AudioInput, MAX_CUE_BYTES, MAX_INPUT_BYTES},
    audio_settings::AudioChannel,
};

pub const SHELL_READ_BYTES: usize = 16 * 1024 * 1024;

const AIRBORNE_ENTRIES: [&str; 3] = [
    r"data\spr\wflydn.spr",
    r"data\spr\wland1.spr",
    r"data\spr\wland2.spr",
];

pub fn source_limits() -> DirectoryLimits {
    DirectoryLimits {
        max_entries: 16_384,
        max_path_bytes: 4 * 1024 * 1024,
        max_depth: 32,
        max_file_bytes: SHELL_READ_BYTES,
    }
}

/// Successful validation of one selected scene profile, retaining no asset bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneDataReport {
    pub landscape: AssetInfo,
    pub sprites: AssetInfo,
    pub sprite_entry: String,
    pub width: u16,
    pub height: u16,
    pub sprite_frames: u16,
    pub manual_walking: bool,
}

pub enum Inspection {
    MissionMenu(Box<MissionMenuData>),
    MissionPrepared(Box<PreparedMissionData>),
    MissionProgressSaved(crate::missions::MissionProgress),
    FrontendWaveform {
        cue: FrontendWaveformCue,
        request: u64,
        input: AudioInput,
        info: AssetInfo,
    },
    FrontendMenu {
        assets: Box<crate::frontend_menu::MenuAssets>,
        message: String,
    },
    FrontendLanguage {
        document: Option<Box<crate::language::LanguageDocument>>,
        request: u64,
    },
    FrontendAbout {
        document: crate::frontend_menu::document::Document,
        request: u64,
    },
    GeneratedTerrain(Box<crate::terrain_generation::PreparedGeneration>),
    TerrainImported(Box<crate::terrain_generation::PreparedTerrainImport>),
    TerrainPrepared(Box<crate::terrain_generation::PreparedTerrainAdoption>),
    BankAudioSource {
        source: Arc<NativeDirectory>,
        root: PathBuf,
    },
    BankSoundBytes {
        path: String,
        bytes: Vec<u8>,
    },
    ContentLoaded {
        name: String,
        bytes: Option<Vec<u8>>,
    },
    ContentSaved {
        name: String,
    },
    ProfileSaved,
    Profile {
        profile: Box<crate::profile_store::UserProfile>,
        shell: Box<crate::shell::Shell>,
        source: Arc<NativeDirectory>,
        migrated: bool,
    },
    Legacy {
        inspection: Box<LegacyInspection>,
        info: AssetInfo,
    },
    Audio {
        channel: AudioChannel,
        input: AudioInput,
        info: AssetInfo,
    },
    Folders(FolderSnapshot),
    Directory {
        source: Arc<NativeDirectory>,
        root: PathBuf,
        files: usize,
        /// Required-file report; `None` when a folder is re-selected without a check.
        health: Option<crate::data_health::DataHealth>,
    },
    File(AssetInfo),
    Banks {
        catalogue: Box<BankCatalogue>,
        info: AssetInfo,
    },
    Setup {
        import: Box<SetupImport>,
        info: AssetInfo,
    },
    Weapons {
        editor: Box<WeaponEditor>,
        info: AssetInfo,
    },
    Options {
        import: ImportedOptions,
        info: AssetInfo,
    },
    Teams {
        import: TeamImport,
        info: AssetInfo,
    },
    Preview {
        info: AssetInfo,
        resource: ResourcePreview,
    },
    Scene {
        scene: Box<WorldScene>,
        landscape: AssetInfo,
        sprites: AssetInfo,
    },
    SceneData(SceneDataReport),
}

pub enum WorkerPoll {
    Pending,
    Finished(Result<Inspection, String>),
    Cancelled,
}

fn inspect_directory(root: PathBuf) -> Result<Inspection, String> {
    let source = NativeDirectory::with_limits(&root, source_limits()).string_err()?;
    let files = source.files().count();
    let health = crate::data_health::check(&source);
    Ok(Inspection::Directory {
        source: Arc::new(source),
        root,
        files,
        health: Some(health),
    })
}

fn inspect_file(source: &dyn AssetSource, path: &str) -> Result<Inspection, String> {
    let data = source.read(path).string_err()?;
    // Inspect only metadata; never retain decoded art or a file cache.
    Ok(Inspection::File(data.info))
}

fn inspect_legacy(
    source: &dyn AssetSource,
    path: &str,
    kind: LegacyFileKind,
) -> Result<Inspection, String> {
    let data = source.read(path).string_err()?;
    let inspection = LegacyInspection::from_bytes(kind, &data.bytes)?;
    Ok(Inspection::Legacy {
        inspection: Box::new(inspection),
        info: data.info,
    })
}

fn inspect_banks(source: &dyn AssetSource, path: &str) -> Result<Inspection, String> {
    let data = source.read(path).string_err()?;
    let catalogue = BankCatalogue::from_bytes(&data.bytes).string_err()?;
    Ok(Inspection::Banks {
        catalogue: Box::new(catalogue),
        info: data.info,
    })
}

fn inspect_setup(source: &dyn AssetSource, path: &str) -> Result<Inspection, String> {
    let data = source.read(path).string_err()?;
    let import = SetupImport::from_bytes(&data.bytes).string_err()?;
    Ok(Inspection::Setup {
        import: Box::new(import),
        info: data.info,
    })
}

fn inspect_weapons(source: &dyn AssetSource, path: &str) -> Result<Inspection, String> {
    let data = source.read(path).string_err()?;
    let editor = WeaponEditor::from_bytes(&data.bytes).map_err(|_| {
        "Could not load the weapon scheme. Choose a complete WEP file with a supported header."
            .to_owned()
    })?;
    Ok(Inspection::Weapons {
        editor: Box::new(editor),
        info: data.info,
    })
}

fn inspect_options(source: &dyn AssetSource, path: &str) -> Result<Inspection, String> {
    let data = source.read(path).string_err()?;
    let import = ImportedOptions::parse(&data.bytes).string_err()?;
    Ok(Inspection::Options {
        import,
        info: data.info,
    })
}

fn inspect_teams(source: &dyn AssetSource, path: &str) -> Result<Inspection, String> {
    let data = source.read(path).string_err()?;
    let import = TeamImport::from_bytes(&data.bytes)?;
    Ok(Inspection::Teams {
        import,
        info: data.info,
    })
}

fn inspect_audio(
    source: &NativeDirectory,
    path: &str,
    channel: AudioChannel,
) -> Result<Inspection, String> {
    let format = if path.to_ascii_lowercase().ends_with(".wav") {
        AudioFormat::Wav
    } else if path.to_ascii_lowercase().ends_with(".ogg") {
        AudioFormat::Vorbis
    } else {
        return Err("Choose a WAV or OGG file under the selected data folder.".to_owned());
    };
    let maximum = if channel == AudioChannel::Music {
        MAX_INPUT_BYTES
    } else {
        MAX_CUE_BYTES
    };
    let stream = source.open_stream(path, maximum).string_err()?;
    let info = stream.info().clone();
    let input = AudioInput::new(stream, info.bytes, format).string_err()?;
    Ok(Inspection::Audio {
        channel,
        input,
        info,
    })
}

fn inspect_scene_data(
    source: &dyn AssetSource,
    landscape_path: &str,
    sprite_archive_path: &str,
    sprite_entry: &str,
    anchor: SceneAnchor,
) -> Result<Inspection, String> {
    let (scene, landscape, sprites) = prepare_scene(
        source,
        landscape_path,
        sprite_archive_path,
        sprite_entry,
        anchor,
    )?;
    Ok(Inspection::SceneData(SceneDataReport {
        landscape,
        sprites,
        sprite_entry: sprite_entry.to_owned(),
        width: scene.image().width,
        height: scene.image().height,
        sprite_frames: scene.sprite_info().frame_count,
        manual_walking: scene.walk_state().is_some(),
    }))
}

fn prepare_scene(
    source: &dyn AssetSource,
    landscape_path: &str,
    sprite_archive_path: &str,
    sprite_entry: &str,
    anchor: SceneAnchor,
) -> Result<(WorldScene, AssetInfo, AssetInfo), String> {
    prepare_scene_checked(
        source,
        landscape_path,
        sprite_archive_path,
        sprite_entry,
        anchor,
        || Ok(()),
    )
}

fn prepare_scene_checked(
    source: &dyn AssetSource,
    landscape_path: &str,
    sprite_archive_path: &str,
    sprite_entry: &str,
    anchor: SceneAnchor,
    mut checkpoint: impl FnMut() -> Result<(), String>,
) -> Result<(WorldScene, AssetInfo, AssetInfo), String> {
    checkpoint()?;
    if sprite_entry.is_empty() || sprite_entry.len() > w2_formats::archive::MAX_NAME_BYTES {
        return Err("Choose a sprite archive entry with 1 through 255 bytes.".to_owned());
    }
    let landscape = source.read(landscape_path).string_err()?;
    if landscape.bytes.len() > SHELL_READ_BYTES {
        return Err("Landscape exceeds the scene input limit.".to_owned());
    }
    checkpoint()?;
    let sprites = source.read(sprite_archive_path).string_err()?;
    if sprites.bytes.len() > SHELL_READ_BYTES {
        return Err("Sprite archive exceeds the scene input limit.".to_owned());
    }
    checkpoint()?;
    let directory = Directory::parse(&sprites.bytes).map_err(|error| {
        format!(
            "Could not decode sprite archive {}: {error}",
            sprites.info.path
        )
    })?;
    let entry = directory.get(sprite_entry).ok_or_else(|| {
        format!(
            "Sprite entry {sprite_entry:?} was not found in {}.",
            sprites.info.path
        )
    })?;
    let mut scene = if sprite_entry.eq_ignore_ascii_case(crate::match_scene::DEFAULT_WORM_ENTRY) {
        match directory.get(r"data\img\masks.img") {
            Some(masks) => match AIRBORNE_ENTRIES.map(|name| directory.get(name)) {
                [Some(flight), Some(landing), Some(impact)] => WorldScene::prepare_with_airborne(
                    &landscape.bytes,
                    entry.data,
                    masks.data,
                    [flight.data, landing.data, impact.data],
                    anchor,
                ),
                [None, None, None] => {
                    WorldScene::prepare_with_walk(&landscape.bytes, entry.data, masks.data, anchor)
                }
                available => {
                    let missing = AIRBORNE_ENTRIES
                        .iter()
                        .zip(available)
                        .filter_map(|(name, entry)| entry.is_none().then_some(*name))
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(format!(
                        "Incomplete airborne sprite set in {}. Missing archive entries: {missing}.",
                        sprites.info.path,
                    ));
                }
            },
            None => WorldScene::prepare(&landscape.bytes, entry.data, anchor),
        }
    } else {
        WorldScene::prepare(&landscape.bytes, entry.data, anchor)
    }
    .map_err(|error| {
        format!(
            "Could not prepare terrain {} and worm {sprite_entry:?} from {}: {error}",
            landscape.info.path, sprites.info.path,
        )
    })?;
    checkpoint()?;
    scene.bind_resource_identity(
        SceneResourceIdentity::from_digests(
            Sha256::digest(&landscape.bytes).into(),
            Sha256::digest(&sprites.bytes).into(),
            entry.name,
            DECODER_REVISION,
        )
        .string_err()?,
    );
    Ok((scene, landscape.info, sprites.info))
}

pub(crate) struct DiscoveryProfile {
    pub(crate) landscape_path: String,
    pub(crate) sprite_archive_path: String,
    pub(crate) sprite_entry: String,
    pub(crate) anchor: SceneAnchor,
}

pub(crate) struct ValidatedRoot {
    pub(crate) source: Arc<NativeDirectory>,
    pub(crate) files: usize,
    pub(crate) report: SceneDataReport,
    pub(crate) health: crate::data_health::DataHealth,
}

pub(crate) enum DiscoveryStart {
    Started,
    Suppressed,
}

pub(crate) enum DiscoveryPoll {
    Pending,
    Discarded,
    Finished(Result<Outcome<ValidatedRoot>, String>),
}

enum ActiveJob {
    Inspection(mpsc::Receiver<Result<Inspection, String>>),
    Discovery {
        revision: u64,
        receiver: mpsc::Receiver<Result<Discovery<ValidatedRoot, u64>, String>>,
    },
}

#[derive(Default)]
pub struct SourceWorker {
    active: Option<ActiveJob>,
    cancelled: bool,
    context: jobs::JobContext,
    cancellation_owner: jobs::CancellationOwner,
    owner_stamp: Option<[u8; 32]>,
    #[cfg(test)]
    deferred_inspection: Option<mpsc::Receiver<Result<Inspection, String>>>,
}

fn spawn_source_job<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<mpsc::Receiver<Result<T, String>>, String> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let _handle = std::thread::Builder::new()
        .name("w2-data-inspection".to_owned())
        .spawn(move || {
            let _ = sender.send(operation());
        })
        .map_err(|error| format!("Could not start data inspection: {error}"))?;
    Ok(receiver)
}

impl SourceWorker {
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }

    pub fn cancel(&mut self) {
        if self.busy() {
            self.cancelled = true;
            self.context.cancel();
        }
    }

    pub fn bind_owner(&mut self, stamp: [u8; 32]) {
        self.owner_stamp = Some(stamp);
    }

    pub fn poll_owned(&mut self, current: [u8; 32]) -> WorkerPoll {
        if self.owner_stamp.is_some_and(|stamp| stamp != current) {
            self.cancel();
        }
        let result = self.poll();
        if !matches!(result, WorkerPoll::Pending) {
            self.owner_stamp = None;
        }
        result
    }

    pub fn clear_preview_cache(&mut self) {
        self.context.clear_cache();
    }
    pub fn preview_cache_usage(&self) -> (usize, usize) {
        self.context.cache_usage()
    }

    fn start(
        &mut self,
        operation: impl FnOnce() -> Result<Inspection, String> + Send + 'static,
    ) -> Result<(), String> {
        self.start_context(move |_| operation())
    }

    fn start_context(
        &mut self,
        operation: impl FnOnce(&jobs::JobContext) -> Result<Inspection, String> + Send + 'static,
    ) -> Result<(), String> {
        if self.busy() {
            return Err(
                "The previous data operation is still finishing. Wait before retrying.".to_owned(),
            );
        }
        self.context = self.context.next();
        self.cancellation_owner = self.context.owner();
        self.owner_stamp = None;
        let context = self.context.clone();
        let operation = move || {
            context.checkpoint()?;
            let result = operation(&context);
            context.checkpoint()?;
            result
        };
        #[cfg(test)]
        let receiver = match self.deferred_inspection.take() {
            Some(receiver) => receiver,
            None => spawn_source_job(operation)?,
        };
        #[cfg(not(test))]
        let receiver = spawn_source_job(operation)?;
        self.active = Some(ActiveJob::Inspection(receiver));
        self.cancelled = false;
        Ok(())
    }

    pub(crate) fn discover_roots(
        &mut self,
        roots: Vec<PathBuf>,
        initial: &Gate<'_, u64>,
        profile: DiscoveryProfile,
    ) -> Result<DiscoveryStart, String> {
        if initial.explicit_selection || initial.cancelled {
            return Ok(DiscoveryStart::Suppressed);
        }
        if self.busy() {
            return Err(
                "The previous data operation is still finishing. Wait before retrying.".to_owned(),
            );
        }
        let revision = *initial.revision;
        if roots.len() > 64 {
            return Err("Data discovery exceeds the 64-root limit.".to_owned());
        }
        self.context = self.context.next();
        self.cancellation_owner = self.context.owner();
        let context = self.context.clone();
        let receiver = spawn_source_job(move || {
            let gate = Gate {
                revision: &revision,
                explicit_selection: false,
                cancelled: false,
            };
            Ok(data_detection::discover(&roots, &gate, |root| {
                context.checkpoint()?;
                if !root.is_dir() {
                    return Err(data_detection::ABSENT_ROOT.to_owned());
                }
                let source =
                    Arc::new(NativeDirectory::with_limits(root, source_limits()).string_err()?);
                let files = source.files().count();
                context.checkpoint()?;
                let Inspection::SceneData(report) = inspect_scene_data(
                    source.as_ref(),
                    &profile.landscape_path,
                    &profile.sprite_archive_path,
                    &profile.sprite_entry,
                    profile.anchor,
                )?
                else {
                    unreachable!("Scene-data inspection returns metadata")
                };
                context.checkpoint()?;
                let health = crate::data_health::check(source.as_ref());
                Ok::<_, String>(ValidatedRoot {
                    source,
                    files,
                    report,
                    health,
                })
            }))
        })?;
        self.active = Some(ActiveJob::Discovery { revision, receiver });
        self.cancelled = false;
        self.owner_stamp = None;
        Ok(DiscoveryStart::Started)
    }

    pub(crate) fn poll_discovery(&mut self, current: &Gate<'_, u64>) -> DiscoveryPoll {
        let Some(ActiveJob::Discovery { revision, receiver }) = self.active.as_ref() else {
            return DiscoveryPoll::Pending;
        };
        let revision = *revision;
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return DiscoveryPoll::Pending,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Data inspection stopped before returning a result.".to_owned())
            }
        };
        self.active = None;
        let cancelled = std::mem::take(&mut self.cancelled);
        if cancelled
            || current.cancelled
            || current.explicit_selection
            || revision != *current.revision
        {
            return DiscoveryPoll::Discarded;
        }
        match result {
            Ok(discovery) => match discovery.installable(current) {
                Some(outcome) => DiscoveryPoll::Finished(Ok(outcome)),
                None => DiscoveryPoll::Discarded,
            },
            Err(error) => DiscoveryPoll::Finished(Err(error)),
        }
    }

    pub fn index(&mut self, root: PathBuf) -> Result<(), String> {
        self.start(move || inspect_directory(root))
    }

    /// A codec owner validates bounded bytes on this worker before publication.
    pub fn load_content(
        &mut self,
        store: crate::profile_store::ContentStore,
        validate: impl FnOnce(&[u8]) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        self.start_context(move |job| {
            let bytes = store.load()?;
            job.checkpoint()?;
            if let Some(bytes) = &bytes {
                validate(bytes)?;
            }
            job.checkpoint()?;
            Ok(Inspection::ContentLoaded {
                name: store.name().to_owned(),
                bytes,
            })
        })
    }
    pub fn save_content(
        &mut self,
        store: crate::profile_store::ContentStore,
        bytes: Vec<u8>,
        validate: impl FnOnce(&[u8]) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        if bytes.len() > store.max_bytes() {
            return Err("User content exceeds its storage limit.".to_owned());
        }
        self.start_context(move |job| {
            validate(&bytes)?;
            job.checkpoint()?;
            store.save_checked(&bytes, || job.checkpoint())?;
            Ok(Inspection::ContentSaved {
                name: store.name().to_owned(),
            })
        })
    }

    pub fn save_profile(
        &mut self,
        store: crate::profile_store::ProfileStore,
        profile: crate::profile_store::UserProfile,
    ) -> Result<(), String> {
        self.start_context(move |job| {
            store.save_checked(&profile, || job.checkpoint())?;
            Ok(Inspection::ProfileSaved)
        })
    }

    pub fn restore_profile(
        &mut self,
        store: crate::profile_store::ProfileStore,
    ) -> Result<(), String> {
        self.start_context(move |job| {
            let (mut profile, migrated) =
                store.load()?.ok_or("No saved setup profile was found.")?;
            job.checkpoint()?;
            let source = Arc::new(
                NativeDirectory::with_limits(profile.root(), source_limits()).string_err()?,
            );
            if migrated {
                for (index, content) in [
                    (7, &mut profile.teams),
                    (8, &mut profile.options),
                    (9, &mut profile.weapons),
                    (6, &mut profile.setup),
                ] {
                    job.checkpoint()?;
                    if !profile.paths[index].is_empty() {
                        *content = Some(source.read(&profile.paths[index]).string_err()?.bytes);
                    }
                }
            }
            job.checkpoint()?;
            profile.validate()?;
            let shell = Box::new(profile.prepare_shell()?);
            Ok(Inspection::Profile {
                profile: Box::new(profile),
                shell,
                source,
                migrated,
            })
        })
    }

    pub fn folders(&mut self, path: PathBuf) -> Result<(), String> {
        self.start(move || {
            crate::folder_browser::list_folders(&path)
                .map(Inspection::Folders)
                .string_err()
        })
    }

    pub fn read(&mut self, source: Arc<NativeDirectory>, path: String) -> Result<(), String> {
        self.start(move || inspect_file(source.as_ref(), &path))
    }

    pub fn legacy(
        &mut self,
        source: Arc<NativeDirectory>,
        path: String,
        kind: LegacyFileKind,
    ) -> Result<(), String> {
        self.start(move || inspect_legacy(source.as_ref(), &path, kind))
    }

    pub fn banks(&mut self, source: Arc<NativeDirectory>, path: String) -> Result<(), String> {
        self.start(move || inspect_banks(source.as_ref(), &path))
    }

    pub fn setup(&mut self, source: Arc<NativeDirectory>, path: String) -> Result<(), String> {
        self.start(move || inspect_setup(source.as_ref(), &path))
    }

    pub fn weapons(&mut self, source: Arc<NativeDirectory>, path: String) -> Result<(), String> {
        self.start(move || inspect_weapons(source.as_ref(), &path))
    }

    pub fn options(&mut self, source: Arc<NativeDirectory>, path: String) -> Result<(), String> {
        self.start(move || inspect_options(source.as_ref(), &path))
    }

    pub fn teams(&mut self, source: Arc<NativeDirectory>, path: String) -> Result<(), String> {
        self.start(move || inspect_teams(source.as_ref(), &path))
    }

    pub fn audio(
        &mut self,
        source: Arc<NativeDirectory>,
        path: String,
        channel: AudioChannel,
    ) -> Result<(), String> {
        self.start(move || inspect_audio(source.as_ref(), &path, channel))
    }

    pub fn preview(
        &mut self,
        source: Arc<NativeDirectory>,
        path: String,
        entry: Option<String>,
        slot: usize,
    ) -> Result<(), String> {
        self.start_context(move |job| {
            jobs::preview(job, source.as_ref(), &path, entry.as_deref(), slot)
        })
    }

    pub fn scene(
        &mut self,
        source: Arc<NativeDirectory>,
        landscape_path: String,
        sprite_archive_path: String,
        sprite_entry: String,
        anchor: SceneAnchor,
    ) -> Result<(), String> {
        self.start_context(move |job| {
            let (scene, landscape, sprites) = prepare_scene_checked(
                source.as_ref(),
                &landscape_path,
                &sprite_archive_path,
                &sprite_entry,
                anchor,
                || job.checkpoint(),
            )?;
            Ok(Inspection::Scene {
                scene: Box::new(scene),
                landscape,
                sprites,
            })
        })
    }

    pub fn scene_data(
        &mut self,
        source: Arc<NativeDirectory>,
        landscape_path: String,
        sprite_archive_path: String,
        sprite_entry: String,
        anchor: SceneAnchor,
    ) -> Result<(), String> {
        self.start_context(move |job| {
            let (scene, landscape, sprites) = prepare_scene_checked(
                source.as_ref(),
                &landscape_path,
                &sprite_archive_path,
                &sprite_entry,
                anchor,
                || job.checkpoint(),
            )?;
            Ok(Inspection::SceneData(SceneDataReport {
                landscape,
                sprites,
                sprite_entry,
                width: scene.image().width,
                height: scene.image().height,
                sprite_frames: scene.sprite_info().frame_count,
                manual_walking: scene.walk_state().is_some(),
            }))
        })
    }

    pub fn poll(&mut self) -> WorkerPoll {
        let Some(ActiveJob::Inspection(receiver)) = self.active.as_ref() else {
            return WorkerPoll::Pending;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return WorkerPoll::Pending,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Data inspection stopped before returning a result.".to_owned())
            }
        };
        self.active = None;
        if std::mem::take(&mut self.cancelled) {
            WorkerPoll::Cancelled
        } else {
            WorkerPoll::Finished(result)
        }
    }
}
