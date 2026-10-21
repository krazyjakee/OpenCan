//! Native read-only directory index; no executable detection or launch logic.

mod stream;
pub use stream::{AssetStream, MAX_STREAM_BYTES};

use crate::{AssetData, AssetError, AssetInfo, AssetPath, AssetSource, hint};
use std::collections::BTreeMap;
use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const MAX_INDEX_ENTRIES: usize = 65_536;
pub const MAX_INDEX_PATH_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_DIRECTORY_DEPTH: usize = 32;
pub const MAX_ASSET_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectoryLimits {
    /// Includes both directories and regular files, excluding the selected root.
    pub max_entries: usize,
    pub max_path_bytes: usize,
    pub max_depth: usize,
    pub max_file_bytes: usize,
}

impl Default for DirectoryLimits {
    fn default() -> Self {
        Self {
            max_entries: 16_384,
            max_path_bytes: 4 * 1024 * 1024,
            max_depth: MAX_DIRECTORY_DEPTH,
            max_file_bytes: MAX_ASSET_BYTES,
        }
    }
}

impl DirectoryLimits {
    fn validate(self) -> Result<Self, AssetError> {
        for (name, value, maximum) in [
            ("entries", self.max_entries, MAX_INDEX_ENTRIES),
            ("path bytes", self.max_path_bytes, MAX_INDEX_PATH_BYTES),
            ("depth", self.max_depth, MAX_DIRECTORY_DEPTH),
            ("file bytes", self.max_file_bytes, MAX_ASSET_BYTES),
        ] {
            if value > maximum {
                return Err(AssetError::InvalidLimits(name));
            }
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Fingerprint {
    bytes: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    directory: bool,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    #[cfg(unix)]
    changed: (i64, i64),
}

impl Fingerprint {
    fn of(metadata: &Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            bytes: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            directory: metadata.is_dir(),
            #[cfg(unix)]
            device: metadata.dev(),
            #[cfg(unix)]
            inode: metadata.ino(),
            #[cfg(unix)]
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }
}

#[derive(Debug)]
struct Entry {
    info: AssetInfo,
    fingerprint: Fingerprint,
}

#[derive(Debug)]
pub struct NativeDirectory {
    root: PathBuf,
    root_fingerprint: Fingerprint,
    entries: BTreeMap<String, Entry>,
    limits: DirectoryLimits,
}

fn path_hint(path: &Path) -> String {
    hint(&path.to_string_lossy())
}

fn io_error(path: &str, error: std::io::Error) -> AssetError {
    AssetError::Io {
        path: hint(path),
        kind: error.kind(),
        message: hint(&error.to_string()),
    }
}

fn metadata(path: &Path, label: &str) -> Result<Metadata, AssetError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| io_error(label, error))?;
    if metadata.file_type().is_symlink() {
        return Err(AssetError::Symlink { path: hint(label) });
    }
    if !metadata.is_dir() && !metadata.is_file() {
        return Err(AssetError::UnsupportedEntry { path: hint(label) });
    }
    Ok(metadata)
}

impl NativeDirectory {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, AssetError> {
        Self::with_limits(root, DirectoryLimits::default())
    }

    pub fn with_limits(
        root: impl AsRef<Path>,
        limits: DirectoryLimits,
    ) -> Result<Self, AssetError> {
        let limits = limits.validate()?;
        let supplied = root.as_ref();
        let supplied_metadata = metadata(supplied, &path_hint(supplied))?;
        if !supplied_metadata.is_dir() {
            return Err(AssetError::NotADirectory {
                path: path_hint(supplied),
            });
        }
        let root = supplied
            .canonicalize()
            .map_err(|error| io_error(&path_hint(supplied), error))?;
        let root_metadata = metadata(&root, &path_hint(&root))?;
        if Fingerprint::of(&supplied_metadata) != Fingerprint::of(&root_metadata) {
            return Err(AssetError::SourceChanged {
                path: path_hint(supplied),
            });
        }
        let mut result = Self {
            root,
            root_fingerprint: Fingerprint::of(&root_metadata),
            entries: BTreeMap::new(),
            limits,
        };
        let mut stack = vec![(String::new(), 0_usize)];
        let mut path_bytes = 0_usize;
        while let Some((parent, depth)) = stack.pop() {
            let directory = if parent.is_empty() {
                result.root.clone()
            } else {
                result.checked_path(&parent)?
            };
            let iterator = fs::read_dir(&directory).map_err(|error| io_error(&parent, error))?;
            for item in iterator {
                let item = item.map_err(|error| io_error(&parent, error))?;
                let native_name = item.file_name();
                let name = native_name
                    .to_str()
                    .ok_or_else(|| AssetError::UnsupportedEntry {
                        path: hint(&format!("{parent}/{}", native_name.to_string_lossy())),
                    })?;
                if name.contains('\\') {
                    return Err(AssetError::UnsupportedEntry { path: hint(name) });
                }
                let retained = if parent.is_empty() {
                    name.to_owned()
                } else {
                    format!("{parent}/{name}")
                };
                let path = AssetPath::parse(&retained)?;
                if depth + 1 > limits.max_depth {
                    return Err(AssetError::IndexLimit {
                        limit: "directory depth",
                        path: hint(&retained),
                    });
                }
                if result.entries.len() >= limits.max_entries {
                    return Err(AssetError::IndexLimit {
                        limit: "entry count",
                        path: hint(&retained),
                    });
                }
                path_bytes =
                    path_bytes
                        .checked_add(retained.len())
                        .ok_or(AssetError::IndexLimit {
                            limit: "path bytes",
                            path: hint(&retained),
                        })?;
                if path_bytes > limits.max_path_bytes {
                    return Err(AssetError::IndexLimit {
                        limit: "path bytes",
                        path: hint(&retained),
                    });
                }
                if let Some(previous) = result.entries.get(path.case_key()) {
                    let (first, second) = if previous.info.path <= retained {
                        (previous.info.path.clone(), retained)
                    } else {
                        (retained, previous.info.path.clone())
                    };
                    return Err(AssetError::CaseCollision { first, second });
                }
                let item_metadata = metadata(&item.path(), &retained)?;
                if item_metadata.is_dir() {
                    stack
                        .try_reserve(1)
                        .map_err(|_| AssetError::AllocationFailed)?;
                    stack.push((retained.clone(), depth + 1));
                }
                result.entries.insert(
                    path.case_key().to_owned(),
                    Entry {
                        info: AssetInfo {
                            path: retained,
                            bytes: if item_metadata.is_file() {
                                item_metadata.len()
                            } else {
                                0
                            },
                        },
                        fingerprint: Fingerprint::of(&item_metadata),
                    },
                );
            }
        }
        // A bounded metadata pass catches observable changes during enumeration.
        result.check_root()?;
        for entry in result.entries.values() {
            result.checked_path(&entry.info.path)?;
        }
        Ok(result)
    }

    pub fn files(&self) -> impl Iterator<Item = &AssetInfo> {
        self.entries
            .values()
            .filter(|entry| !entry.fingerprint.directory)
            .map(|entry| &entry.info)
    }

    pub fn info(&self, path: &str) -> Result<&AssetInfo, AssetError> {
        let path = AssetPath::parse(path)?;
        let entry = self
            .entries
            .get(path.case_key())
            .ok_or_else(|| AssetError::Missing {
                path: path.as_str().to_owned(),
            })?;
        if entry.fingerprint.directory {
            return Err(AssetError::NotAFile {
                path: entry.info.path.clone(),
            });
        }
        Ok(&entry.info)
    }

    /// Revalidate an indexed file without reading its contents. A consumer may
    /// reuse checked immutable bytes only while the original index still owns
    /// the root, every parent and the opened file. Missing names also check
    /// their indexed parents, so adding an optional sidecar invalidates a cache.
    pub fn validate(&self, path: &str) -> Result<(), AssetError> {
        let path = AssetPath::parse(path)?;
        match self.info(path.as_str()) {
            Ok(info) => self.open_indexed_file(info).map(|_| ()),
            Err(error @ AssetError::Missing { .. }) => {
                self.check_root()?;
                let mut parent = path.as_str();
                let mut directory = self.root.clone();
                let mut absent = path.as_str().split('/').next().unwrap_or("");
                while let Some((prefix, _)) = parent.rsplit_once('/') {
                    if let Some(entry) = self.entries.get(&prefix.to_lowercase()) {
                        // Use retained casing on case-sensitive filesystems.
                        directory = self.checked_path(&entry.info.path)?;
                        absent = path.as_str()[prefix.len() + 1..]
                            .split('/')
                            .next()
                            .unwrap_or("");
                        break;
                    }
                    parent = prefix;
                }
                // Directory timestamps can have coarse resolution or cached
                // metadata. Do not let that conceal a newly supplied optional
                // file (including a differently cased alias) from this index.
                for (count, item) in fs::read_dir(directory)
                    .map_err(|e| io_error(path.as_str(), e))?
                    .enumerate()
                {
                    if count >= self.limits.max_entries {
                        return Err(AssetError::IndexLimit {
                            limit: "cached missing asset parent",
                            path: hint(path.as_str()),
                        });
                    }
                    let item = item.map_err(|e| io_error(path.as_str(), e))?;
                    if item
                        .file_name()
                        .to_str()
                        .is_some_and(|name| name.to_lowercase() == absent.to_lowercase())
                    {
                        return Err(AssetError::SourceChanged {
                            path: hint(path.as_str()),
                        });
                    }
                }
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    fn check_root(&self) -> Result<(), AssetError> {
        let metadata = metadata(&self.root, "asset root")?;
        if Fingerprint::of(&metadata) != self.root_fingerprint {
            return Err(AssetError::SourceChanged {
                path: "asset root".to_owned(),
            });
        }
        Ok(())
    }

    fn checked_path(&self, relative: &str) -> Result<PathBuf, AssetError> {
        self.check_root()?;
        let mut path = self.root.clone();
        let mut prefix = String::new();
        for part in relative.split('/') {
            path.push(part);
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            let current = metadata(&path, &prefix)?;
            let key = prefix.to_lowercase();
            let expected = self
                .entries
                .get(&key)
                .ok_or_else(|| AssetError::SourceChanged {
                    path: prefix.clone(),
                })?;
            if Fingerprint::of(&current) != expected.fingerprint {
                return Err(AssetError::SourceChanged { path: prefix });
            }
        }
        let canonical = path
            .canonicalize()
            .map_err(|error| io_error(relative, error))?;
        if !canonical.starts_with(&self.root) {
            return Err(AssetError::Symlink {
                path: hint(relative),
            });
        }
        Ok(canonical)
    }

    fn open_indexed_file(&self, info: &AssetInfo) -> Result<(File, Metadata), AssetError> {
        let expected = &self.entries[&info.path.to_lowercase()].fingerprint;
        let canonical = self.checked_path(&info.path)?;
        let file = File::open(&canonical).map_err(|error| io_error(&info.path, error))?;
        let opened = file
            .metadata()
            .map_err(|error| io_error(&info.path, error))?;
        if !opened.is_file() || Fingerprint::of(&opened) != *expected {
            return Err(AssetError::SourceChanged {
                path: info.path.clone(),
            });
        }
        Ok((file, opened))
    }
}

impl AssetSource for NativeDirectory {
    fn read(&self, path: &str) -> Result<AssetData, AssetError> {
        let info = self.info(path)?;
        let expected = &self.entries[&info.path.to_lowercase()].fingerprint;
        let (mut file, before) = self.open_indexed_file(info)?;
        if before.len() > self.limits.max_file_bytes as u64 {
            return Err(AssetError::FileTooLarge {
                path: info.path.clone(),
                bytes: before.len(),
                maximum: self.limits.max_file_bytes,
            });
        }
        let length = usize::try_from(before.len()).map_err(|_| AssetError::FileTooLarge {
            path: info.path.clone(),
            bytes: before.len(),
            maximum: self.limits.max_file_bytes,
        })?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(length)
            .map_err(|_| AssetError::AllocationFailed)?;
        bytes.resize(length, 0);
        file.read_exact(&mut bytes).map_err(|error| {
            if error.kind() == std::io::ErrorKind::UnexpectedEof {
                AssetError::SourceChanged {
                    path: info.path.clone(),
                }
            } else {
                io_error(&info.path, error)
            }
        })?;
        let mut extra = [0_u8; 1];
        if file
            .read(&mut extra)
            .map_err(|error| io_error(&info.path, error))?
            != 0
        {
            return Err(AssetError::SourceChanged {
                path: info.path.clone(),
            });
        }
        let after = file
            .metadata()
            .map_err(|error| io_error(&info.path, error))?;
        if Fingerprint::of(&after) != *expected {
            return Err(AssetError::SourceChanged {
                path: info.path.clone(),
            });
        }
        self.checked_path(&info.path)?;
        Ok(AssetData {
            info: info.clone(),
            bytes,
        })
    }
}
