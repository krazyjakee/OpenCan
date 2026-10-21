//! Bounded, nonrecursive folder metadata for the in-window data picker.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_FOLDER_ENTRIES: usize = 1024;
pub const MAX_FOLDER_NAME_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderSnapshot {
    pub path: PathBuf,
    pub directories: Vec<String>,
    pub skipped_links: usize,
    pub skipped_names: usize,
}

#[derive(Debug)]
pub enum FolderError {
    Io {
        path: PathBuf,
        error: std::io::Error,
    },
    NotDirectory(PathBuf),
    LinkedFolder(PathBuf),
    UnsupportedPath(PathBuf),
    EntryLimit(usize),
    NameLimit(usize),
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, error } if error.kind() == std::io::ErrorKind::PermissionDenied => {
                write!(
                    f,
                    "Could not browse {}: {error}. Grant this application access to the selected folder, or manually enter a readable game-data folder in Settings.",
                    path.display()
                )
            }
            Self::Io { path, error } => write!(f, "Could not browse {}: {error}", path.display()),
            Self::NotDirectory(path) => {
                write!(f, "Choose a folder rather than {}.", path.display())
            }
            Self::LinkedFolder(path) => write!(
                f,
                "{} is a linked folder. Choose its actual location.",
                path.display()
            ),
            Self::UnsupportedPath(path) => write!(
                f,
                "Folder {} needs a Unicode path of at most {} characters.",
                path.display(),
                crate::shell::MAX_PATH_CHARS
            ),
            Self::EntryLimit(limit) => write!(
                f,
                "Folder has more than {limit} items. Enter a narrower folder path."
            ),
            Self::NameLimit(limit) => write!(
                f,
                "Folder names exceed the {limit}-byte browsing limit. Enter a narrower folder path."
            ),
        }
    }
}

/// Read one directory only; child links and non-Unicode names are omitted.
pub fn list_folders(path: &Path) -> Result<FolderSnapshot, FolderError> {
    list_with_limits(path, MAX_FOLDER_ENTRIES, MAX_FOLDER_NAME_BYTES)
}

fn list_with_limits(
    path: &Path,
    entry_limit: usize,
    name_limit: usize,
) -> Result<FolderSnapshot, FolderError> {
    let io_error = |error| FolderError::Io {
        path: path.to_owned(),
        error,
    };
    check_path(path)?;
    let metadata = fs::symlink_metadata(path).map_err(io_error)?;
    if metadata.file_type().is_symlink() {
        return Err(FolderError::LinkedFolder(path.to_owned()));
    }
    if !metadata.is_dir() {
        return Err(FolderError::NotDirectory(path.to_owned()));
    }
    let path = path.canonicalize().map_err(io_error)?;
    check_path(&path)?;
    let mut snapshot = FolderSnapshot {
        path,
        directories: Vec::new(),
        skipped_links: 0,
        skipped_names: 0,
    };
    let mut name_bytes = 0_usize;
    let entries = fs::read_dir(&snapshot.path).map_err(io_error)?;
    for (index, entry) in entries.enumerate() {
        if index >= entry_limit {
            return Err(FolderError::EntryLimit(entry_limit));
        }
        let entry = entry.map_err(io_error)?;
        let kind = entry.file_type().map_err(io_error)?;
        if kind.is_symlink() {
            snapshot.skipped_links += 1;
            continue;
        }
        if !kind.is_dir() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            snapshot.skipped_names += 1;
            continue;
        };
        name_bytes = name_bytes
            .checked_add(name.len())
            .filter(|bytes| *bytes <= name_limit)
            .ok_or(FolderError::NameLimit(name_limit))?;
        snapshot.directories.push(name);
    }
    snapshot.directories.sort();
    Ok(snapshot)
}

fn check_path(path: &Path) -> Result<(), FolderError> {
    let valid = path.to_str().is_some_and(|text| {
        !text.is_empty() && text.chars().count() <= crate::shell::MAX_PATH_CHARS
    });
    if valid {
        Ok(())
    } else {
        Err(FolderError::UnsupportedPath(path.to_owned()))
    }
}

impl std::error::Error for FolderError {}
