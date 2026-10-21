//! Owned, read-only speech cue metadata from a supplied `names.wdb` record.
//!
//! Cue filenames are checked relative asset references. This catalogue does
//! does not select a team, read WAV files, or play audio. A cue can project
//! separately checked selected/default paths for the caller's preview.

use std::fmt;

use crate::StringErr;
use w2_assets::{AssetError, AssetPath};
use w2_formats::bank_names::{BankNames, BankNamesError};

pub const MAX_BANK_CATALOGUE_BYTES: usize = 64 * 1024;
pub const MAX_BANK_CATALOGUE_CUES: usize = 256;

#[derive(Debug)]
pub enum BankCatalogueError {
    TooManyBytes { bytes: usize, maximum: usize },
    TooManyCues { cues: usize, maximum: usize },
    Names(BankNamesError),
    InvalidWavPath { cue: usize, error: AssetError },
    AllocationFailed { bytes: usize },
}

impl fmt::Display for BankCatalogueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyBytes { bytes, maximum } => {
                write!(
                    f,
                    "Speech cue catalogue has {bytes} bytes; limit is {maximum}"
                )
            }
            Self::TooManyCues { cues, maximum } => {
                write!(
                    f,
                    "Speech cue catalogue has {cues} cues; limit is {maximum}"
                )
            }
            Self::Names(error) => write!(f, "Could not read speech cue catalogue: {error}"),
            Self::InvalidWavPath { cue, error } => {
                write!(f, "Speech cue {cue} has an invalid WAV reference: {error}")
            }
            Self::AllocationFailed { bytes } => {
                write!(
                    f,
                    "Could not allocate {bytes} bytes for speech cue metadata"
                )
            }
        }
    }
}

impl std::error::Error for BankCatalogueError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Names(error) => Some(error),
            Self::InvalidWavPath { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// Owned text and a validated WAV reference, in the source cue order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankCue {
    pub name: String,
    pub wav_filename: AssetPath,
    pub description: String,
}

/// Checked native-index paths for a selected-bank preview and its default cue.
/// These are filesystem projections, not original registry keys or sample IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechPreviewPaths {
    pub selected: Option<AssetPath>,
    pub default: AssetPath,
}

impl BankCue {
    pub fn preview_paths(&self, bank: &str) -> Result<SpeechPreviewPaths, String> {
        let filename = self.wav_filename.as_str();
        if filename.contains('/') || !filename.to_ascii_lowercase().ends_with(".wav") {
            return Err("Choose a speech cue with a single WAV filename.".to_owned());
        }
        let selected = if bank.is_empty() {
            None
        } else {
            let bank = AssetPath::parse(bank).string_err()?;
            if bank.as_str().contains('/') {
                return Err("Enter one speech bank folder name.".to_owned());
            }
            Some(
                AssetPath::parse(&format!("Data/Wav/Speech/{}/{filename}", bank.as_str()))
                    .string_err()?,
            )
        };
        let default = AssetPath::parse(&format!("Data/Wav/Speech/{filename}")).string_err()?;
        Ok(SpeechPreviewPaths { selected, default })
    }
}

/// A bounded metadata snapshot, independent of its input buffer's lifetime.
///
/// The opaque trailing word is preserved without assigning units or meaning.
/// All source bytes remain unchanged; normalized filenames are exposed only
/// as checked `AssetPath` values. No filesystem or original executable is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankCatalogue {
    bytes: Vec<u8>,
    cues: Vec<BankCue>,
}

impl BankCatalogue {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, BankCatalogueError> {
        if bytes.len() > MAX_BANK_CATALOGUE_BYTES {
            return Err(BankCatalogueError::TooManyBytes {
                bytes: bytes.len(),
                maximum: MAX_BANK_CATALOGUE_BYTES,
            });
        }
        let names = BankNames::parse(bytes).map_err(BankCatalogueError::Names)?;
        let count = names.cues().len();
        if count > MAX_BANK_CATALOGUE_CUES {
            return Err(BankCatalogueError::TooManyCues {
                cues: count,
                maximum: MAX_BANK_CATALOGUE_CUES,
            });
        }
        let mut cues = Vec::new();
        cues.try_reserve_exact(count)
            .map_err(|_| BankCatalogueError::AllocationFailed {
                bytes: count * std::mem::size_of::<BankCue>(),
            })?;
        for (index, cue) in names.cues().iter().enumerate() {
            let wav_filename = AssetPath::parse(cue.wav_filename)
                .map_err(|error| BankCatalogueError::InvalidWavPath { cue: index, error })?;
            cues.push(BankCue {
                name: owned_text(cue.name)?,
                wav_filename,
                description: owned_text(cue.description)?,
            });
        }
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(bytes.len())
            .map_err(|_| BankCatalogueError::AllocationFailed { bytes: bytes.len() })?;
        owned.extend_from_slice(bytes);
        Ok(Self { bytes: owned, cues })
    }

    pub fn cues(&self) -> &[BankCue] {
        &self.cues
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

fn owned_text(text: &str) -> Result<String, BankCatalogueError> {
    let mut owned = String::new();
    owned
        .try_reserve_exact(text.len())
        .map_err(|_| BankCatalogueError::AllocationFailed { bytes: text.len() })?;
    owned.push_str(text);
    Ok(owned)
}
