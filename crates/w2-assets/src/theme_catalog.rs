//! Lazy, bounded accounting of supplied Level and Water resources.
//!
//! This module reads metadata, not pixels or simulation coefficients.
//! The original `0x200000` class uses a separate checked plain-row reader;
//! metadata support never promises complete rendering or physics behavior.

mod metadata;

pub use metadata::{ThemeEntryDiagnostic, ThemeMetadata, ThemeRole};
use metadata::{describe_entry, describe_plain_entry, role_for};
use std::fmt;

use w2_formats::FileKind;
use w2_formats::archive::{ArchiveError, Directory};
use w2_formats::theme_sidecar::MAX_THEME_SIDECAR_BYTES;

use crate::{AssetData, AssetError, AssetInfo, AssetPath, AssetSource, NativeDirectory};

pub const MAX_THEME_ARCHIVE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_THEME_ENTRIES: usize = 4096;
pub const MAX_THEME_ENTRY_NAME_BYTES: usize = 512 * 1024;
pub const MAX_CATALOGUE_FILES: usize = 65_536;
pub const MAX_CATALOGUE_PATH_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_CATALOGUE_EXTRAS: usize = 256;

const LEVEL_NAMES: [&str; 16] = [
    "-BEACH",
    "-DESERT",
    "-FARM",
    "-FOREST",
    "-HELL",
    "ART",
    "CHEESE",
    "CONSTRUCTION",
    "GULF",
    "HELL",
    "MANHATTAN",
    "MEDIEVAL",
    "PIRATE",
    "SNOW",
    "SPORTS",
    "TIME",
];
const WATER_NAMES: [&str; 5] = ["Blue", "Green", "Purple", "Red", "Yellow"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Level,
    Water,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeCatalogError {
    Asset(AssetError),
    Archive(ArchiveError),
    UnknownVariant { kind: ThemeKind, name: String },
    LimitExceeded(&'static str),
    AllocationFailed,
}

impl From<AssetError> for ThemeCatalogError {
    fn from(error: AssetError) -> Self {
        Self::Asset(error)
    }
}

impl From<ArchiveError> for ThemeCatalogError {
    fn from(error: ArchiveError) -> Self {
        Self::Archive(error)
    }
}

impl fmt::Display for ThemeCatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot catalogue terrain resources: {self:?}")
    }
}

impl std::error::Error for ThemeCatalogError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeFileStatus {
    Missing,
    Ready,
    Oversized,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeFile {
    pub expected_path: String,
    /// The original supplied path and size, including its casing.
    pub found: Option<AssetInfo>,
    pub maximum_bytes: usize,
}

impl ThemeFile {
    pub fn status(&self) -> ThemeFileStatus {
        match &self.found {
            None => ThemeFileStatus::Missing,
            Some(info) if info.bytes > self.maximum_bytes as u64 => ThemeFileStatus::Oversized,
            Some(_) => ThemeFileStatus::Ready,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeVariant {
    pub kind: ThemeKind,
    pub name: &'static str,
    pub archive: ThemeFile,
    pub sidecar: ThemeFile,
}

/// Indexing retains small file descriptors; it never invokes `AssetSource::read`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeCatalog {
    variants: Vec<ThemeVariant>,
    extras: Vec<AssetInfo>,
}

impl ThemeCatalog {
    pub fn from_directory(directory: &NativeDirectory) -> Result<Self, ThemeCatalogError> {
        Self::from_files(directory.files())
    }

    pub fn from_files<'a>(
        files: impl IntoIterator<Item = &'a AssetInfo>,
    ) -> Result<Self, ThemeCatalogError> {
        let mut variants = Vec::new();
        variants
            .try_reserve_exact(21)
            .map_err(|_| ThemeCatalogError::AllocationFailed)?;
        for (kind, names, folder, archive, sidecar) in [
            (
                ThemeKind::Level,
                LEVEL_NAMES.as_slice(),
                "LEVEL",
                "LEVEL.DIR",
                "FRICTION.TXT",
            ),
            (
                ThemeKind::Water,
                WATER_NAMES.as_slice(),
                "Water",
                "Water.dir",
                "colour.txt",
            ),
        ] {
            for &name in names {
                variants.push(ThemeVariant {
                    kind,
                    name,
                    archive: ThemeFile {
                        expected_path: format!("Data/{folder}/{name}/{archive}"),
                        found: None,
                        maximum_bytes: MAX_THEME_ARCHIVE_BYTES,
                    },
                    sidecar: ThemeFile {
                        expected_path: format!("Data/{folder}/{name}/{sidecar}"),
                        found: None,
                        maximum_bytes: MAX_THEME_SIDECAR_BYTES,
                    },
                });
            }
        }
        let mut extras: Vec<AssetInfo> = Vec::new();
        let mut path_bytes = 0_usize;
        for (index, info) in files.into_iter().enumerate() {
            if index >= MAX_CATALOGUE_FILES {
                return Err(ThemeCatalogError::LimitExceeded("catalogue files"));
            }
            path_bytes = path_bytes
                .checked_add(info.path.len())
                .filter(|bytes| *bytes <= MAX_CATALOGUE_PATH_BYTES)
                .ok_or(ThemeCatalogError::LimitExceeded("catalogue path bytes"))?;
            let path = AssetPath::parse(&info.path)?;
            let key = path.case_key();
            if !key.starts_with("data/level/") && !key.starts_with("data/water/") {
                continue;
            }
            let target = variants
                .iter_mut()
                .flat_map(|variant| [&mut variant.archive, &mut variant.sidecar])
                .find(|file| file.expected_path.eq_ignore_ascii_case(path.as_str()));
            if let Some(file) = target {
                if let Some(previous) = &file.found {
                    return Err(AssetError::CaseCollision {
                        first: previous.path.clone(),
                        second: info.path.clone(),
                    }
                    .into());
                }
                file.found = Some(info.clone());
            } else {
                if let Some(previous) = extras.iter().find(|extra| {
                    AssetPath::parse(&extra.path).is_ok_and(|previous| previous.case_key() == key)
                }) {
                    return Err(AssetError::CaseCollision {
                        first: previous.path.clone(),
                        second: info.path.clone(),
                    }
                    .into());
                }
                if extras.len() >= MAX_CATALOGUE_EXTRAS {
                    return Err(ThemeCatalogError::LimitExceeded("extra theme files"));
                }
                extras
                    .try_reserve(1)
                    .map_err(|_| ThemeCatalogError::AllocationFailed)?;
                extras.push(info.clone());
            }
        }
        Ok(Self { variants, extras })
    }

    pub fn variants(&self) -> &[ThemeVariant] {
        &self.variants
    }

    pub fn variant(&self, kind: ThemeKind, name: &str) -> Option<&ThemeVariant> {
        self.variants
            .iter()
            .find(|variant| variant.kind == kind && variant.name.eq_ignore_ascii_case(name))
    }

    /// Unrecognized files inside either theme namespace, retained explicitly.
    pub fn extras(&self) -> &[AssetInfo] {
        &self.extras
    }

    fn required_variant(
        &self,
        kind: ThemeKind,
        name: &str,
    ) -> Result<&ThemeVariant, ThemeCatalogError> {
        self.variant(kind, name)
            .ok_or_else(|| ThemeCatalogError::UnknownVariant {
                kind,
                name: name.chars().take(255).collect(),
            })
    }

    pub fn load_archive(
        &self,
        source: &impl AssetSource,
        kind: ThemeKind,
        name: &str,
    ) -> Result<ThemeArchive, ThemeCatalogError> {
        let variant = self.required_variant(kind, name)?;
        let data = read_file(source, &variant.archive)?;
        let directory = Directory::parse(&data.bytes)?;
        if directory.entries().len() > MAX_THEME_ENTRIES {
            return Err(ThemeCatalogError::LimitExceeded("theme archive entries"));
        }
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(directory.entries().len())
            .map_err(|_| ThemeCatalogError::AllocationFailed)?;
        let mut name_bytes = 0_usize;
        for entry in directory.entries() {
            name_bytes = name_bytes
                .checked_add(entry.name.len())
                .filter(|bytes| *bytes <= MAX_THEME_ENTRY_NAME_BYTES)
                .ok_or(ThemeCatalogError::LimitExceeded("theme entry name bytes"))?;
            let mut name = String::new();
            name.try_reserve_exact(entry.name.len())
                .map_err(|_| ThemeCatalogError::AllocationFailed)?;
            name.push_str(entry.name);
            let role = role_for(kind, entry.name);
            let plain_class = matches!(role, ThemeRole::Background | ThemeRole::WaterLayer);
            let (metadata, diagnostic) = if plain_class {
                describe_plain_entry(entry.data)
            } else {
                describe_entry(kind, role, entry.kind, entry.name, entry.data)
            };
            let class_diagnostic = (plain_class && diagnostic.is_some())
                .then_some(ThemeEntryDiagnostic::UnsupportedResourceClass(0x200000));
            entries.push(ThemeEntry {
                name,
                offset: entry.offset,
                length: entry.data.len(),
                kind: entry.kind,
                role,
                metadata,
                diagnostics: [diagnostic, class_diagnostic],
            });
        }
        let required: &[ThemeRole] = match kind {
            ThemeKind::Level => &[
                ThemeRole::Soil,
                ThemeRole::GrassSample,
                ThemeRole::Gradient,
                ThemeRole::Background,
                ThemeRole::Debris,
            ],
            ThemeKind::Water => &[ThemeRole::WaterLayer, ThemeRole::WaterFillSample],
        };
        let mut missing = Vec::new();
        missing
            .try_reserve_exact(required.len())
            .map_err(|_| ThemeCatalogError::AllocationFailed)?;
        missing.extend(
            required
                .iter()
                .copied()
                .filter(|role| !entries.iter().any(|entry| entry.role == *role)),
        );
        drop(directory);
        Ok(ThemeArchive {
            data,
            entries,
            missing,
        })
    }
}

fn read_file(source: &impl AssetSource, file: &ThemeFile) -> Result<AssetData, ThemeCatalogError> {
    let info = file.found.as_ref().ok_or_else(|| AssetError::Missing {
        path: file.expected_path.clone(),
    })?;
    if info.bytes > file.maximum_bytes as u64 {
        return Err(AssetError::FileTooLarge {
            path: info.path.clone(),
            bytes: info.bytes,
            maximum: file.maximum_bytes,
        }
        .into());
    }
    let data = source.read(&info.path)?;
    if data.bytes.len() > file.maximum_bytes {
        return Err(AssetError::FileTooLarge {
            path: info.path.clone(),
            bytes: data.bytes.len() as u64,
            maximum: file.maximum_bytes,
        }
        .into());
    }
    if data.info.bytes != info.bytes
        || data.bytes.len() as u64 != info.bytes
        || AssetPath::parse(&data.info.path)?.case_key() != AssetPath::parse(&info.path)?.case_key()
    {
        return Err(AssetError::SourceChanged {
            path: info.path.clone(),
        }
        .into());
    }
    Ok(data)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeEntry {
    pub name: String,
    pub offset: usize,
    pub length: usize,
    pub kind: FileKind,
    pub role: ThemeRole,
    /// Checked structural metadata; it does not promise decoded pixels.
    pub metadata: ThemeMetadata,
    pub diagnostics: [Option<ThemeEntryDiagnostic>; 2],
}

#[derive(Debug)]
pub struct ThemeArchive {
    data: AssetData,
    entries: Vec<ThemeEntry>,
    missing: Vec<ThemeRole>,
}

impl ThemeArchive {
    pub fn info(&self) -> &AssetInfo {
        &self.data.info
    }

    pub fn entries(&self) -> &[ThemeEntry] {
        &self.entries
    }

    pub fn entry_bytes(&self, index: usize) -> Option<&[u8]> {
        let entry = self.entries.get(index)?;
        self.data
            .bytes
            .get(entry.offset..entry.offset.checked_add(entry.length)?)
    }

    /// Missing named entries only; present entries may still be unsupported.
    pub fn missing_required_roles(&self) -> &[ThemeRole] {
        &self.missing
    }
}

#[cfg(test)]
mod tests;
