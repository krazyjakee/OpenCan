//! Atomic replacement of one small settings file in a trusted per-user
//! directory: symbolic links and non-regular entries are refused, reads are
//! bounded, and a save writes an exclusive same-directory temporary slot,
//! syncs and closes it, then renames it over the destination.
//!
//! The caller chooses the directory and excludes original asset roots. This is
//! not a sandbox against another process racing changes in ancestor directories.
//! The native filesystem supplies rename semantics; directory-entry durability
//! across sudden power loss is not established.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

pub(crate) const TEMPORARY_SLOTS: usize = 8;
pub(super) const MAX_DIRECTORY_BYTES: usize = 4096;

/// An absolute, bounded directory with a final name and no `.`/`..` parts.
pub(crate) fn bounded_directory(directory: &Path) -> bool {
    directory.is_absolute()
        && directory.as_os_str().len() <= MAX_DIRECTORY_BYTES
        && directory.file_name().is_some()
        && directory.components().all(|component| {
            matches!(
                component,
                Component::Prefix(_) | Component::RootDir | Component::Normal(_)
            )
        })
}

/// Whether `path` exists as a directory (`directory`) or a regular file.
/// `Err(None)` is any other entry, symbolic links included.
pub(crate) fn exists(path: &Path, directory: bool) -> Result<bool, Option<io::Error>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if (directory && metadata.is_dir()) || (!directory && metadata.is_file()) => {
            Ok(true)
        }
        Ok(_) => Err(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(Some(error)),
    }
}

/// At most `max + 1` bytes, so a caller can detect a file that grew after its
/// size was inspected. Interrupted reads are retried.
pub(crate) fn read_bounded(reader: impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(max + 1);
    reader.take(max as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(crate) enum ReplaceError<E> {
    SlotsFull,
    /// `create temporary file for`, `write`, `sync` or `replace`.
    Io(&'static str, io::Error),
    Refused(E),
}

impl ReplaceError<String> {
    /// The message for a caller whose refusal is already a message.
    pub(crate) fn into_message(self, slots_full: &str) -> String {
        match self {
            Self::SlotsFull => slots_full.to_owned(),
            Self::Io(_, error) => error.to_string(),
            Self::Refused(error) => error,
        }
    }
}

/// Replace `destination` through the first free `.<name>.tmp.<slot>` file
/// beside it: create exclusively (owner-only on Unix), `write`, sync and
/// close, run `check`, then `replace`. No fallible work follows replacement.
/// Every failure removes only the slot this call created, never a stale slot
/// or the previous destination.
pub(crate) fn replace_file<E>(
    destination: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    check: impl FnOnce() -> Result<(), E>,
    replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<(), ReplaceError<E>> {
    let mut pending = PendingSave::create(destination)?;
    let file = pending.file.as_mut().expect("new temporary file is open");
    write(file).map_err(|error| ReplaceError::Io("write", error))?;
    file.sync_all()
        .map_err(|error| ReplaceError::Io("sync", error))?;
    // Windows replacement must not depend on an open temporary handle.
    drop(pending.file.take());
    check().map_err(ReplaceError::Refused)?;
    replace(&pending.path, destination).map_err(|error| ReplaceError::Io("replace", error))?;
    pending.committed = true;
    Ok(())
}

struct PendingSave {
    path: PathBuf,
    file: Option<File>,
    committed: bool,
}

impl PendingSave {
    fn create<E>(destination: &Path) -> Result<Self, ReplaceError<E>> {
        let name = destination.file_name().unwrap_or_default();
        for slot in 0..TEMPORARY_SLOTS {
            let mut temporary = OsString::from(".");
            temporary.push(name);
            temporary.push(format!(".tmp.{slot}"));
            let path = destination.with_file_name(temporary);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file: Some(file),
                        committed: false,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(ReplaceError::Io("create temporary file for", error)),
            }
        }
        Err(ReplaceError::SlotsFull)
    }
}

impl Drop for PendingSave {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.committed {
            // Cleanup failure leaves at most this bounded slot.
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// One versioned `<magic>\nversion=1\n…` text record and its message labels.
#[derive(Debug)]
pub(crate) struct TextRecord {
    pub file_name: &'static str,
    pub magic: &'static str,
    pub max_bytes: usize,
    /// Capitalised message subject, such as `Display`.
    pub label: &'static str,
    /// `preferences` or `settings`.
    pub noun: &'static str,
}

/// A text record in a caller-selected, trusted per-user directory. Missing
/// storage loads as `None` without creating anything; malformed, oversized and
/// newer-version records stay intact and are never replaced.
#[derive(Debug, Clone)]
pub(crate) struct TextFile {
    directory: PathBuf,
    record: &'static TextRecord,
    version: u32,
}

impl TextFile {
    pub(crate) fn new(directory: PathBuf, record: &'static TextRecord) -> Result<Self, String> {
        if !bounded_directory(&directory) {
            return Err(format!(
                "{} storage requires a bounded absolute user directory.",
                record.label
            ));
        }
        Ok(Self {
            directory,
            record,
            version: 1,
        })
    }

    pub(crate) fn with_version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    pub(crate) fn directory(&self) -> &Path {
        &self.directory
    }

    pub(crate) fn path(&self) -> PathBuf {
        self.directory.join(self.record.file_name)
    }

    pub(crate) fn load_with<T>(
        &self,
        decode: impl FnOnce(&[u8]) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        self.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    /// The bounded record bytes; decoding and its length check stay with the caller.
    pub(crate) fn load(&self) -> Result<Option<Vec<u8>>, String> {
        if !self.directory_exists()? {
            return Ok(None);
        }
        let path = self.path();
        if !self.destination_exists(&path)? {
            return Ok(None);
        }
        let file = File::open(&path).map_err(|error| self.io_error("open", error))?;
        let metadata = file
            .metadata()
            .map_err(|error| self.io_error("inspect", error))?;
        if !metadata.is_file() {
            return Err(format!(
                "{} storage refuses non-regular files.",
                self.record.label
            ));
        }
        if metadata.len() > self.record.max_bytes as u64 {
            return Err(format!(
                "{} {} exceed {} bytes.",
                self.record.label, self.record.noun, self.record.max_bytes
            ));
        }
        read_bounded(file, self.record.max_bytes)
            .map(Some)
            .map_err(|error| self.io_error("read", error))
    }

    pub(crate) fn save(&self, bytes: &[u8]) -> Result<(), String> {
        use std::io::Write;
        self.write_replacement(
            bytes,
            |file, bytes| file.write_all(bytes),
            |from, to| fs::rename(from, to),
        )
    }

    /// `save` with injectable write and rename steps for failure tests.
    pub(crate) fn write_replacement(
        &self,
        bytes: &[u8],
        write: impl FnOnce(&mut File, &[u8]) -> io::Result<()>,
        replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
    ) -> Result<(), String> {
        if !self.directory_exists()? {
            fs::create_dir_all(&self.directory)
                .map_err(|error| self.io_error("create directory for", error))?;
            self.directory_exists()?;
        }
        let destination = self.path();
        let check = || {
            self.destination_exists(&destination)?;
            match super::newer_text_version(&destination, self.record.magic, self.version) {
                Some(_) => Err(format!(
                    "{} {} were saved by a newer version and have been kept unchanged.",
                    self.record.label, self.record.noun
                )),
                None => Ok(()),
            }
        };
        check()?;
        replace_file(&destination, |file| write(file, bytes), check, replace).map_err(|error| {
            match error {
                ReplaceError::SlotsFull => format!(
                    "{} storage has no free temporary slot; saved value was retained.",
                    self.record.label
                ),
                ReplaceError::Io(operation, error) => self.io_error(operation, error),
                ReplaceError::Refused(error) => error,
            }
        })
    }

    fn directory_exists(&self) -> Result<bool, String> {
        exists(&self.directory, true).map_err(|error| match error {
            None => format!(
                "{} storage refuses directory symlinks and non-directories.",
                self.record.label
            ),
            Some(error) => self.io_error("inspect directory for", error),
        })
    }

    fn destination_exists(&self, path: &Path) -> Result<bool, String> {
        exists(path, false).map_err(|error| match error {
            None => format!(
                "{} storage refuses destination symlinks and non-regular files.",
                self.record.label
            ),
            Some(error) => self.io_error("inspect", error),
        })
    }

    fn io_error(&self, operation: &str, error: io::Error) -> String {
        format!(
            "Could not {operation} {} {}: {error}",
            self.record.label.to_ascii_lowercase(),
            self.record.noun
        )
    }
}
