//! Bounded audio preferences storage at an explicitly supplied user-owned path.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::audio_settings::{AudioSettings, RECORD_BYTES, SettingsError};

const TEMPORARY_ATTEMPTS: usize = 32;
static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct AudioSettingsStore {
    path: PathBuf,
}

impl AudioSettingsStore {
    /// The caller selects a path outside original data and owns directory creation.
    pub fn new(path: PathBuf) -> Result<Self, StoreError> {
        if !path.is_absolute()
            || path.file_name().is_none()
            || path
                .components()
                .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(StoreError::InvalidPath);
        }
        Ok(Self { path })
    }

    /// Caller-visible path for checking the user-storage boundary before I/O.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A missing record retains `current`; errors leave caller-owned settings intact.
    pub fn load(&self, current: AudioSettings) -> Result<AudioSettings, StoreError> {
        match fs::symlink_metadata(&self.path) {
            Ok(metadata) if !metadata.file_type().is_file() => {
                return Err(StoreError::NonRegularFile);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(current),
            Err(error) => return Err(StoreError::io(StoreOperation::Inspect, error)),
        }
        let file =
            File::open(&self.path).map_err(|error| StoreError::io(StoreOperation::Read, error))?;
        if !file
            .metadata()
            .map_err(|error| StoreError::io(StoreOperation::Inspect, error))?
            .is_file()
        {
            return Err(StoreError::NonRegularFile);
        }
        let mut bytes = Vec::with_capacity(RECORD_BYTES + 1);
        file.take((RECORD_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| StoreError::io(StoreOperation::Read, error))?;
        AudioSettings::decode(&bytes).map_err(StoreError::Settings)
    }

    /// Write and sync an exclusive same-directory temporary, then replace atomically.
    /// Any error before replacement preserves the old target and removes our temporary.
    pub fn save(&self, settings: &AudioSettings) -> Result<(), StoreError> {
        self.save_with(
            settings,
            |file, bytes| {
                file.write_all(bytes)
                    .map_err(|error| StoreError::io(StoreOperation::WriteTemporary, error))?;
                file.sync_all()
                    .map_err(|error| StoreError::io(StoreOperation::SyncTemporary, error))
            },
            |temporary, target| fs::rename(temporary, target),
        )
    }

    /// A record written by a newer build is kept rather than replaced.
    fn keep_newer_record(&self) -> Result<(), StoreError> {
        let mut bytes = Vec::new();
        if let Ok(file) = File::open(&self.path) {
            let _ = file.take(RECORD_BYTES as u64 + 1).read_to_end(&mut bytes);
        }
        match AudioSettings::newer_version(&bytes) {
            Some(version) => Err(StoreError::Settings(SettingsError::UnsupportedVersion(
                version,
            ))),
            None => Ok(()),
        }
    }

    fn save_with<W, R>(
        &self,
        settings: &AudioSettings,
        write_and_sync: W,
        replace: R,
    ) -> Result<(), StoreError>
    where
        W: FnOnce(&mut File, &[u8]) -> Result<(), StoreError>,
        R: FnOnce(&Path, &Path) -> io::Result<()>,
    {
        match fs::symlink_metadata(&self.path) {
            Ok(metadata) if !metadata.file_type().is_file() => {
                return Err(StoreError::NonRegularFile);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(StoreError::io(StoreOperation::Inspect, error)),
        }
        self.keep_newer_record()?;
        let parent = self.path.parent().ok_or(StoreError::InvalidPath)?;
        let (mut file, mut temporary) = create_temporary(parent)?;
        let write_result = write_and_sync(&mut file, &settings.encode());
        // Close before either cleanup or replacement, including on Windows.
        drop(file);
        write_result?;
        self.keep_newer_record()?;
        replace(temporary.path(), &self.path)
            .map_err(|error| StoreError::io(StoreOperation::Replace, error))?;
        temporary.disarm();
        Ok(())
    }
}

fn create_temporary(parent: &Path) -> Result<(File, OwnedTemporary), StoreError> {
    create_temporary_with_counter(parent, &NEXT_TEMPORARY)
}

fn create_temporary_with_counter(
    parent: &Path,
    counter: &AtomicU64,
) -> Result<(File, OwnedTemporary), StoreError> {
    for _ in 0..TEMPORARY_ATTEMPTS {
        let serial = counter.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".w2-audio-settings-{serial:016x}.tmp"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, OwnedTemporary(Some(path)))),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(StoreError::io(StoreOperation::CreateTemporary, error)),
        }
    }
    Err(StoreError::TemporaryNamesExhausted)
}

struct OwnedTemporary(Option<PathBuf>);

impl OwnedTemporary {
    fn path(&self) -> &Path {
        self.0
            .as_deref()
            .expect("temporary remains owned until replacement")
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for OwnedTemporary {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreOperation {
    Inspect,
    Read,
    CreateTemporary,
    WriteTemporary,
    SyncTemporary,
    Replace,
}

#[derive(Debug)]
pub enum StoreError {
    InvalidPath,
    NonRegularFile,
    Settings(SettingsError),
    TemporaryNamesExhausted,
    Io {
        operation: StoreOperation,
        source: io::Error,
    },
}

impl StoreError {
    fn io(operation: StoreOperation, source: io::Error) -> Self {
        Self::Io { operation, source }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath => formatter
                .write_str("audio settings require an absolute file path without parent traversal"),
            Self::NonRegularFile => {
                formatter.write_str("audio settings path is not a regular file")
            }
            Self::Settings(error) => write!(formatter, "invalid saved audio settings: {error}"),
            Self::TemporaryNamesExhausted => {
                formatter.write_str("audio settings temporary name attempts exhausted")
            }
            Self::Io { operation, source } => {
                write!(formatter, "audio settings {operation:?} failed: {source}")
            }
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Settings(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_settings::{AudioChannel, ChannelSettings};

    static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            for _ in 0..128 {
                let serial = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!("w2-audio-store-{serial:016x}"));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("create isolated test directory: {error}"),
                }
            }
            panic!("isolated test directory attempts exhausted");
        }

        fn store(&self) -> AudioSettingsStore {
            AudioSettingsStore::new(self.0.join("audio.settings")).unwrap()
        }

        fn entries(&self) -> Vec<std::ffi::OsString> {
            let mut names: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn custom_settings() -> AudioSettings {
        AudioSettings::default()
            .with_channel(AudioChannel::Music, ChannelSettings::new(23, true).unwrap())
            .with_channel(
                AudioChannel::Speech,
                ChannelSettings::new(67, false).unwrap(),
            )
    }

    #[test]
    fn rejects_relative_root_and_parent_traversal_paths() {
        assert!(matches!(
            AudioSettingsStore::new(PathBuf::from("audio.settings")),
            Err(StoreError::InvalidPath)
        ));
        let directory = TestDirectory::new();
        assert!(matches!(
            AudioSettingsStore::new(directory.0.join("..").join("audio.settings")),
            Err(StoreError::InvalidPath)
        ));
        let root = directory.0.ancestors().last().unwrap().to_path_buf();
        assert!(matches!(
            AudioSettingsStore::new(root),
            Err(StoreError::InvalidPath)
        ));
    }

    #[test]
    fn missing_file_retains_current_and_saved_channels_round_trip() {
        let directory = TestDirectory::new();
        let store = directory.store();
        let settings = custom_settings();
        assert_eq!(store.load(settings).unwrap(), settings);
        assert!(directory.entries().is_empty());
        store.save(&settings).unwrap();
        assert_eq!(fs::read(&store.path).unwrap(), settings.encode());
        assert_eq!(store.load(AudioSettings::default()).unwrap(), settings);
        let replacement = AudioSettings::default();
        store.save(&replacement).unwrap();
        assert_eq!(store.load(settings).unwrap(), replacement);
        assert_eq!(
            directory.entries(),
            vec![std::ffi::OsString::from("audio.settings")]
        );
    }

    #[test]
    fn malformed_load_keeps_current_and_saved_bytes_unchanged() {
        let directory = TestDirectory::new();
        let store = directory.store();
        let current = custom_settings();
        let mut unsupported = current.encode().to_vec();
        unsupported[4] = 99;
        for bytes in [vec![0; 2], unsupported, vec![0; RECORD_BYTES + 4096]] {
            fs::write(&store.path, &bytes).unwrap();
            assert!(matches!(store.load(current), Err(StoreError::Settings(_))));
            assert_eq!(current, custom_settings());
            assert_eq!(fs::read(&store.path).unwrap(), bytes);
        }
    }

    #[test]
    fn partial_write_failure_preserves_prior_bytes_and_only_cleans_owned_temporary() {
        let directory = TestDirectory::new();
        let store = directory.store();
        store.save(&custom_settings()).unwrap();
        let prior = fs::read(&store.path).unwrap();
        let unrelated = directory.0.join(".w2-audio-settings-unrelated.tmp");
        fs::write(&unrelated, b"retained unrelated temporary").unwrap();
        let entries = directory.entries();
        let result = store.save_with(
            &AudioSettings::default(),
            |file, bytes| {
                file.write_all(&bytes[..3]).unwrap();
                Err(StoreError::io(
                    StoreOperation::WriteTemporary,
                    io::Error::other("injected partial write failure"),
                ))
            },
            |_, _| panic!("replacement must not run after a write failure"),
        );
        assert!(matches!(
            result,
            Err(StoreError::Io {
                operation: StoreOperation::WriteTemporary,
                ..
            })
        ));
        assert_eq!(fs::read(&store.path).unwrap(), prior);
        assert_eq!(directory.entries(), entries);
        assert_eq!(
            fs::read(unrelated).unwrap(),
            b"retained unrelated temporary"
        );
    }

    #[test]
    fn a_record_from_a_newer_version_is_kept_and_the_save_is_refused() {
        let directory = TestDirectory::new();
        let store = directory.store();
        store.save(&custom_settings()).unwrap();
        let mut newer = fs::read(&store.path).unwrap();
        newer[4] = 2;
        fs::write(&store.path, &newer).unwrap();
        let entries = directory.entries();
        assert!(matches!(
            store.save(&AudioSettings::default()),
            Err(StoreError::Settings(SettingsError::UnsupportedVersion(2)))
        ));
        assert_eq!(fs::read(&store.path).unwrap(), newer);
        assert_eq!(directory.entries(), entries);
        newer[..4].copy_from_slice(b"OTHR");
        fs::write(&store.path, &newer).unwrap();
        store.save(&AudioSettings::default()).unwrap();
    }

    #[test]
    fn sync_failure_does_not_replace_the_previous_record() {
        let directory = TestDirectory::new();
        let store = directory.store();
        store.save(&custom_settings()).unwrap();
        let prior = fs::read(&store.path).unwrap();
        let entries = directory.entries();
        let result = store.save_with(
            &AudioSettings::default(),
            |file, bytes| {
                file.write_all(bytes).unwrap();
                Err(StoreError::io(
                    StoreOperation::SyncTemporary,
                    io::Error::other("injected sync failure"),
                ))
            },
            |_, _| panic!("replacement must not run after a sync failure"),
        );
        assert!(matches!(
            result,
            Err(StoreError::Io {
                operation: StoreOperation::SyncTemporary,
                ..
            })
        ));
        assert_eq!(fs::read(&store.path).unwrap(), prior);
        assert_eq!(directory.entries(), entries);
    }

    #[test]
    fn replacement_failure_preserves_prior_bytes_and_cleans_owned_temporary() {
        let directory = TestDirectory::new();
        let store = directory.store();
        store.save(&custom_settings()).unwrap();
        let prior = fs::read(&store.path).unwrap();
        let unrelated = directory.0.join("unrelated.settings");
        fs::write(&unrelated, b"unrelated settings").unwrap();
        let entries = directory.entries();
        let result = store.save_with(
            &AudioSettings::default(),
            |file, bytes| {
                file.write_all(bytes).unwrap();
                file.sync_all().unwrap();
                Ok(())
            },
            |temporary, target| {
                assert_eq!(temporary.parent(), target.parent());
                assert_eq!(
                    fs::read(temporary).unwrap(),
                    AudioSettings::default().encode()
                );
                Err(io::Error::other("injected replacement failure"))
            },
        );
        assert!(matches!(
            result,
            Err(StoreError::Io {
                operation: StoreOperation::Replace,
                ..
            })
        ));
        assert_eq!(fs::read(&store.path).unwrap(), prior);
        assert_eq!(directory.entries(), entries);
        assert_eq!(fs::read(unrelated).unwrap(), b"unrelated settings");
    }

    #[test]
    fn nonexistent_parent_is_not_created_by_save() {
        let directory = TestDirectory::new();
        let missing = directory.0.join("missing");
        let store = AudioSettingsStore::new(missing.join("audio.settings")).unwrap();
        assert!(matches!(
            store.save(&custom_settings()),
            Err(StoreError::Io {
                operation: StoreOperation::CreateTemporary,
                ..
            })
        ));
        assert!(!missing.exists());
        assert!(directory.entries().is_empty());
    }

    #[test]
    fn exclusive_temporary_collision_retains_the_preexisting_file() {
        let directory = TestDirectory::new();
        let occupied = directory.0.join(".w2-audio-settings-0000000000000000.tmp");
        fs::write(&occupied, b"other writer owns this file").unwrap();
        let counter = AtomicU64::new(0);
        let (file, temporary) = create_temporary_with_counter(&directory.0, &counter).unwrap();
        assert_ne!(temporary.path(), occupied);
        assert_eq!(counter.load(Ordering::Relaxed), 2);
        drop(file);
        drop(temporary);
        assert_eq!(fs::read(occupied).unwrap(), b"other writer owns this file");
        assert_eq!(directory.entries().len(), 1);
    }

    #[test]
    fn temporary_collisions_stop_at_the_attempt_bound_without_cleanup_of_other_files() {
        let directory = TestDirectory::new();
        for serial in 0..TEMPORARY_ATTEMPTS {
            fs::write(
                directory
                    .0
                    .join(format!(".w2-audio-settings-{serial:016x}.tmp")),
                b"owned by another writer",
            )
            .unwrap();
        }
        let before = directory.entries();
        let counter = AtomicU64::new(0);
        assert!(matches!(
            create_temporary_with_counter(&directory.0, &counter),
            Err(StoreError::TemporaryNamesExhausted)
        ));
        assert_eq!(counter.load(Ordering::Relaxed), TEMPORARY_ATTEMPTS as u64);
        assert_eq!(directory.entries(), before);
        for entry in before {
            assert_eq!(
                fs::read(directory.0.join(entry)).unwrap(),
                b"owned by another writer"
            );
        }
    }

    #[test]
    fn directory_target_is_preserved_on_load_and_save() {
        let directory = TestDirectory::new();
        let store = directory.store();
        fs::create_dir(&store.path).unwrap();
        let child = store.path.join("keep");
        fs::write(&child, b"retained child").unwrap();
        assert!(matches!(
            store.load(custom_settings()),
            Err(StoreError::NonRegularFile)
        ));
        assert!(matches!(
            store.save(&custom_settings()),
            Err(StoreError::NonRegularFile)
        ));
        assert_eq!(fs::read(child).unwrap(), b"retained child");
    }

    #[cfg(unix)]
    #[test]
    fn symlink_target_is_preserved_without_reading_or_writing_its_destination() {
        let directory = TestDirectory::new();
        let store = directory.store();
        let destination = directory.0.join("destination");
        fs::write(&destination, b"retained destination").unwrap();
        std::os::unix::fs::symlink(&destination, &store.path).unwrap();
        assert!(matches!(
            store.load(custom_settings()),
            Err(StoreError::NonRegularFile)
        ));
        assert!(matches!(
            store.save(&custom_settings()),
            Err(StoreError::NonRegularFile)
        ));
        assert!(
            fs::symlink_metadata(&store.path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(destination).unwrap(), b"retained destination");
    }
}
