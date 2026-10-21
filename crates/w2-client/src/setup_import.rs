//! Owned import of the supported GAME setup record, without starting a match.

use std::fmt;
use w2_assets::{AssetError, AssetPath};
use w2_formats::game_config::{GameConfigError, GameConfigRecord, RECORD_BYTES};

const LANDSCAPE_OFFSET: usize = 0xc6e;
const LANDSCAPE_BYTES: usize = 48;
const SESSION_OFFSET: usize = 0xc9f;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupPathField {
    Landscape,
    Session,
}

impl fmt::Display for SetupPathField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Landscape => f.write_str("landscape"),
            Self::Session => f.write_str("session"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupImportError {
    Configuration(GameConfigError),
    UnterminatedPath(SetupPathField),
    NonAsciiPath(SetupPathField),
    InvalidPath {
        field: SetupPathField,
        error: AssetError,
    },
}

impl fmt::Display for SetupImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(error) => write!(f, "Could not import setup: {error}"),
            Self::UnterminatedPath(field) => {
                write!(
                    f,
                    "The setup {field} path has no terminator within its supported bounds"
                )
            }
            Self::NonAsciiPath(field) => {
                write!(
                    f,
                    "The setup {field} path uses unsupported non-ASCII characters"
                )
            }
            Self::InvalidPath { field, error } => {
                write!(f, "Could not import setup {field} path: {error}")
            }
        }
    }
}

impl std::error::Error for SetupImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Configuration(error) => Some(error),
            Self::InvalidPath { error, .. } => Some(error),
            Self::UnterminatedPath(_) | Self::NonAsciiPath(_) => None,
        }
    }
}

/// Retained configuration bytes and safe relative resource references.
///
/// Unknown fields and the raw signed mode byte remain unchanged. This import
/// supplies setup/preview data; it does not establish a playable or resumable
/// session. Path normalization affects only the returned `AssetPath` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupImport {
    bytes: [u8; RECORD_BYTES],
    seed: u32,
    landscape: AssetPath,
    session: AssetPath,
}

impl SetupImport {
    /// Accept exactly the checked `0xcd4` GAME record and validate both paths.
    ///
    /// The landscape field has a verified 48-byte bound. The session path is
    /// conservatively bounded by the checked record end; this is a safe import
    /// policy, not a recovered legacy pathname capacity.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SetupImportError> {
        let record = GameConfigRecord::parse(bytes).map_err(SetupImportError::Configuration)?;
        let raw = record.raw_bytes();
        let landscape = parse_path(
            &raw[LANDSCAPE_OFFSET..LANDSCAPE_OFFSET + LANDSCAPE_BYTES],
            SetupPathField::Landscape,
        )?;
        let session = parse_path(&raw[SESSION_OFFSET..], SetupPathField::Session)?;
        let mut owned = [0; RECORD_BYTES];
        owned.copy_from_slice(raw);
        Ok(Self {
            bytes: owned,
            seed: record.seed_word(),
            landscape,
            session,
        })
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    pub fn landscape_path(&self) -> &AssetPath {
        &self.landscape
    }

    pub fn session_path(&self) -> &AssetPath {
        &self.session
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

fn parse_path(region: &[u8], field: SetupPathField) -> Result<AssetPath, SetupImportError> {
    let end = region
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(SetupImportError::UnterminatedPath(field))?;
    let bytes = &region[..end];
    if !bytes.is_ascii() {
        return Err(SetupImportError::NonAsciiPath(field));
    }
    let path = std::str::from_utf8(bytes).map_err(|_| SetupImportError::NonAsciiPath(field))?;
    AssetPath::parse(path).map_err(|error| SetupImportError::InvalidPath { field, error })
}
