//! Bounded user storage for the manual scene preview's applied step keys.
//!
//! The desktop adapter chooses a per-user directory outside original data and
//! validates decoded names against its supported key and reserved-key rules.
//! This module owns no input, navigation, scene, simulation or platform defaults.

pub(crate) mod settings_file;

use settings_file::ReplaceError;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "preview-keys-v1.conf";
pub const MAX_PREFERENCES_BYTES: usize = 256;
pub const MAX_KEY_NAME_BYTES: usize = 32;
const MAGIC: &str = "w2-preview-keys";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferenceFormatError {
    TooLarge,
    InvalidFormat,
    UnsupportedVersion,
    InvalidKeyName,
    DuplicateKeys,
}

impl fmt::Display for PreferenceFormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "Preview preferences exceed the 256-byte limit",
            Self::InvalidFormat => "Preview preferences have an invalid record layout",
            Self::UnsupportedVersion => "Preview preferences use an unsupported version",
            Self::InvalidKeyName => "Preview preferences contain an invalid logical key name",
            Self::DuplicateKeys => "Preview step keys must use different logical names",
        })
    }
}

/// Complete, immutable pair of logical key names, never enum discriminants.
///
/// Names contain 1 through 32 ASCII letters/digits, matching canonical w2-ui key
/// names. Membership and reserved-key checks belong to the input adapter; an
/// unknown name must not be activated merely because this record parses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewPreferences {
    left: String,
    right: String,
}

impl Default for PreviewPreferences {
    fn default() -> Self {
        Self {
            left: "A".to_owned(),
            right: "D".to_owned(),
        }
    }
}

impl PreviewPreferences {
    pub fn new(left: &str, right: &str) -> Result<Self, PreferenceFormatError> {
        for name in [left, right] {
            if name.is_empty()
                || name.len() > MAX_KEY_NAME_BYTES
                || !name.bytes().all(|byte| byte.is_ascii_alphanumeric())
            {
                return Err(PreferenceFormatError::InvalidKeyName);
            }
        }
        if left == right {
            return Err(PreferenceFormatError::DuplicateKeys);
        }
        Ok(Self {
            left: left.to_owned(),
            right: right.to_owned(),
        })
    }

    pub fn left(&self) -> &str {
        &self.left
    }

    pub fn right(&self) -> &str {
        &self.right
    }

    /// Encode the complete version-1 pair in canonical field order.
    pub fn encode(&self) -> Vec<u8> {
        format!(
            "{MAGIC}\nversion=1\nleft={}\nright={}\n",
            self.left, self.right
        )
        .into_bytes()
    }

    /// Reject oversized, truncated, reordered and extended records as a unit.
    pub fn decode(bytes: &[u8]) -> Result<Self, PreferenceFormatError> {
        if bytes.len() > MAX_PREFERENCES_BYTES {
            return Err(PreferenceFormatError::TooLarge);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| PreferenceFormatError::InvalidFormat)?;
        let mut lines = text.split('\n');
        if lines.next() != Some(MAGIC) {
            return Err(PreferenceFormatError::InvalidFormat);
        }
        let version = lines
            .next()
            .and_then(|line| line.strip_prefix("version="))
            .ok_or(PreferenceFormatError::InvalidFormat)?;
        let left = lines
            .next()
            .and_then(|line| line.strip_prefix("left="))
            .ok_or(PreferenceFormatError::InvalidFormat)?;
        let right = lines
            .next()
            .and_then(|line| line.strip_prefix("right="))
            .ok_or(PreferenceFormatError::InvalidFormat)?;
        if lines.next() != Some("") || lines.next().is_some() {
            return Err(PreferenceFormatError::InvalidFormat);
        }
        if version.is_empty() || !version.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(PreferenceFormatError::InvalidFormat);
        }
        if version != "1" {
            return Err(PreferenceFormatError::UnsupportedVersion);
        }
        Self::new(left, right)
    }
}

/// Version of a stored `<magic>\nversion=N\n…` text record when it is newer
/// than `supported`. Settings writers then keep that record instead of
/// replacing it, so a downgrade cannot discard a newer build's preferences.
pub(crate) fn newer_text_version(path: &Path, magic: &str, supported: u32) -> Option<u32> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(256)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.split('\n');
    if lines.next()? != magic {
        return None;
    }
    let version: u32 = lines.next()?.strip_prefix("version=")?.parse().ok()?;
    (version > supported).then_some(version)
}

#[derive(Debug)]
pub enum PreferenceStoreError {
    InvalidDirectory,
    NotRegularFile,
    TemporarySlotsFull,
    Format(PreferenceFormatError),
    Io {
        operation: &'static str,
        source: io::Error,
    },
}

impl fmt::Display for PreferenceStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDirectory => {
                f.write_str("Preview storage requires a bounded absolute user directory")
            }
            Self::NotRegularFile => {
                f.write_str("Preview storage refuses symbolic links and non-regular files")
            }
            Self::TemporarySlotsFull => {
                f.write_str("Preview storage has no free temporary slot; saved keys were retained")
            }
            Self::Format(error) => fmt::Display::fmt(error, f),
            Self::Io { operation, source } => {
                write!(f, "Could not {operation} preview preferences: {source}")
            }
        }
    }
}

impl std::error::Error for PreferenceStoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Format(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            Self::InvalidDirectory | Self::NotRegularFile | Self::TemporarySlotsFull => None,
        }
    }
}

fn io_error(operation: &'static str, source: io::Error) -> PreferenceStoreError {
    PreferenceStoreError::Io { operation, source }
}

/// Storage in a caller-selected, trusted per-user application directory.
///
/// The caller excludes original asset roots and chooses the native configuration
/// directory. Only this directory and its fixed preference/temporary files are
/// touched; `settings_file` documents the replacement contract.
#[derive(Debug, Clone)]
pub struct PreviewPreferencesStore {
    directory: PathBuf,
}

impl PreviewPreferencesStore {
    pub fn new(directory: impl Into<PathBuf>) -> Result<Self, PreferenceStoreError> {
        let directory = directory.into();
        if !settings_file::bounded_directory(&directory) {
            return Err(PreferenceStoreError::InvalidDirectory);
        }
        Ok(Self { directory })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn path(&self) -> PathBuf {
        self.directory.join(FILE_NAME)
    }

    /// Missing directory/file returns `None`, without creating user storage.
    ///
    /// Every other read failure is explicit; callers retain their current valid
    /// pair until both decoded names pass input-adapter validation.
    pub fn load(&self) -> Result<Option<PreviewPreferences>, PreferenceStoreError> {
        if !self.directory_exists()? {
            return Ok(None);
        }
        let path = self.path();
        if !regular_file_exists(&path)? {
            return Ok(None);
        }
        let file = File::open(&path).map_err(|error| io_error("open", error))?;
        let metadata = file
            .metadata()
            .map_err(|error| io_error("inspect", error))?;
        if !metadata.is_file() {
            return Err(PreferenceStoreError::NotRegularFile);
        }
        if metadata.len() > MAX_PREFERENCES_BYTES as u64 {
            return Err(PreferenceStoreError::Format(
                PreferenceFormatError::TooLarge,
            ));
        }
        let bytes = settings_file::read_bounded(file, MAX_PREFERENCES_BYTES)
            .map_err(|error| io_error("read", error))?;
        PreviewPreferences::decode(&bytes)
            .map(Some)
            .map_err(PreferenceStoreError::Format)
    }

    /// Save a complete pair without truncating or deleting the previous file.
    /// No error is returned after successful replacement; errors before
    /// replacement leave the previous file intact.
    pub fn save(&self, preferences: &PreviewPreferences) -> Result<(), PreferenceStoreError> {
        let bytes = preferences.encode();
        self.write_replacement(
            &bytes,
            |file, bytes| file.write_all(bytes),
            |from, to| fs::rename(from, to),
        )
    }

    fn directory_exists(&self) -> Result<bool, PreferenceStoreError> {
        settings_file::exists(&self.directory, true).map_err(|error| match error {
            None => PreferenceStoreError::InvalidDirectory,
            Some(error) => io_error("inspect directory for", error),
        })
    }

    fn write_replacement(
        &self,
        bytes: &[u8],
        write: impl FnOnce(&mut File, &[u8]) -> io::Result<()>,
        replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
    ) -> Result<(), PreferenceStoreError> {
        if !self.directory_exists()? {
            fs::create_dir_all(&self.directory)
                .map_err(|error| io_error("create directory for", error))?;
            self.directory_exists()?;
        }
        let destination = self.path();
        // Checked again after the temporary is written: a new symlink or
        // directory at the destination is refused as well.
        let check = || {
            regular_file_exists(&destination)?;
            match newer_text_version(&destination, MAGIC, 1) {
                Some(_) => Err(PreferenceStoreError::Format(
                    PreferenceFormatError::UnsupportedVersion,
                )),
                None => Ok(()),
            }
        };
        check()?;
        settings_file::replace_file(&destination, |file| write(file, bytes), check, replace)
            .map_err(|error| match error {
                ReplaceError::SlotsFull => PreferenceStoreError::TemporarySlotsFull,
                ReplaceError::Io(operation, source) => io_error(operation, source),
                ReplaceError::Refused(error) => error,
            })
    }
}

fn regular_file_exists(path: &Path) -> Result<bool, PreferenceStoreError> {
    settings_file::exists(path, false).map_err(|error| match error {
        None => PreferenceStoreError::NotRegularFile,
        Some(error) => io_error("inspect", error),
    })
}

impl std::error::Error for PreferenceFormatError {}
