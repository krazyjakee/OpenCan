//! Read-only access to user-supplied data, independent of format decoding.
//!
//! Sources may be native directories or in-memory fixtures.
//! No source contract requires original executables, cache writes or networking.

use std::fmt;

pub mod native;
pub mod path;
pub mod theme_catalog;

pub use native::{AssetStream, DirectoryLimits, NativeDirectory};
pub use path::{AssetPath, PathProblem};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetError {
    InvalidPath {
        path: String,
        problem: PathProblem,
    },
    Missing {
        path: String,
    },
    NotAFile {
        path: String,
    },
    NotADirectory {
        path: String,
    },
    Symlink {
        path: String,
    },
    UnsupportedEntry {
        path: String,
    },
    CaseCollision {
        first: String,
        second: String,
    },
    SourceChanged {
        path: String,
    },
    FileTooLarge {
        path: String,
        bytes: u64,
        maximum: usize,
    },
    IndexLimit {
        limit: &'static str,
        path: String,
    },
    InvalidLimits(&'static str),
    AllocationFailed,
    Io {
        path: String,
        kind: std::io::ErrorKind,
        message: String,
    },
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPath { path, problem } => {
                write!(f, "Invalid asset path {path:?}: {problem:?}")
            }
            Self::Missing { path } => {
                write!(f, "Missing asset {path:?}; check the selected data folder")
            }
            Self::NotAFile { path } => write!(f, "Asset path {path:?} is a directory"),
            Self::NotADirectory { path } => {
                write!(f, "Selected asset root {path:?} is not a directory")
            }
            Self::Symlink { path } => write!(
                f,
                "Asset path {path:?} contains a symlink; supply regular data files"
            ),
            Self::UnsupportedEntry { path } => write!(
                f,
                "Asset entry {path:?} is not a supported regular file or directory"
            ),
            Self::CaseCollision { first, second } => write!(
                f,
                "Ambiguous asset names {first:?} and {second:?}; retain only one case-insensitive path"
            ),
            Self::SourceChanged { path } => write!(
                f,
                "Asset source changed at {path:?}; rebuild the directory index"
            ),
            Self::FileTooLarge {
                path,
                bytes,
                maximum,
            } => write!(
                f,
                "Asset {path:?} has {bytes} bytes, exceeding the {maximum}-byte read limit"
            ),
            Self::IndexLimit { limit, path } => {
                write!(f, "Asset index exceeds {limit} at {path:?}")
            }
            Self::InvalidLimits(limit) => write!(
                f,
                "Asset source limit {limit} exceeds the supported hard bound"
            ),
            Self::AllocationFailed => write!(f, "Could not allocate bounded asset storage"),
            Self::Io { path, message, .. } => {
                write!(f, "Could not read asset path {path:?}: {message}")
            }
        }
    }
}

impl std::error::Error for AssetError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInfo {
    /// Original relative filename and casing, normalized to slash separators.
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetData {
    pub info: AssetInfo,
    pub bytes: Vec<u8>,
}

/// Portable byte access. Implementations bound reads and return retained names.
///
/// Paths use the explicit Windows-1252 Windows-relative profile in `AssetPath`.
/// Format validity and minimum required content are responsibilities of callers.
pub trait AssetSource {
    fn read(&self, path: &str) -> Result<AssetData, AssetError>;
}

pub(crate) fn hint(path: &str) -> String {
    path.chars().take(160).collect()
}
