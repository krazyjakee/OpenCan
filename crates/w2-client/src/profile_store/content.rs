use super::*;
use crate::StringErr;
use crate::preview_preferences::settings_file::{exists, read_bounded, replace_file};
use std::fs::{self, File};
use std::io::Write;

#[derive(Clone, Debug)]
pub struct ContentStore {
    directory: PathBuf,
    name: String,
    maximum: usize,
    original_roots: Vec<PathBuf>,
    /// Native `magic + u32 version` header and the newest version this build
    /// writes. A stored record with a newer version is never replaced.
    version_guard: Option<([u8; 8], u32)>,
}

fn regular(path: &Path) -> Result<bool, String> {
    exists(path, false).map_err(|error| match error {
        None => "Saved setup destination must be a regular file.".to_owned(),
        Some(error) => error.to_string(),
    })
}
impl ContentStore {
    pub fn new(
        directory: PathBuf,
        original_roots: Vec<PathBuf>,
        name: &str,
        max_bytes: usize,
    ) -> Result<Self, String> {
        crate::preview_preferences::PreviewPreferencesStore::new(&directory).string_err()?;
        w2_assets::AssetPath::parse(name).string_err()?;
        if name.contains(['/', '\\'])
            || name.starts_with('.')
            || name.len() > 128
            || max_bytes == 0
            || max_bytes > MAX_CONTENT_BYTES
            || original_roots.len() > 64
        {
            return Err("Invalid named content filename, bound or original-root count.".to_owned());
        }
        let store = Self {
            directory,
            name: name.to_owned(),
            maximum: max_bytes,
            original_roots,
            version_guard: None,
        };
        store.guard_originals()?;
        Ok(store)
    }
    /// Keep a record written by a newer build: saving over a stored
    /// `magic + version` header whose version exceeds `supported` is refused,
    /// so a downgrade cannot discard the newer content.
    pub(crate) fn with_version_guard(mut self, magic: [u8; 8], supported: u32) -> Self {
        self.version_guard = Some((magic, supported));
        self
    }
    fn keep_newer_record(&self) -> Result<(), String> {
        let Some((magic, supported)) = self.version_guard else {
            return Ok(());
        };
        let Some(existing) = self.load()? else {
            return Ok(());
        };
        if existing.len() >= 12
            && existing[..8] == magic
            && u32::from_le_bytes(existing[8..12].try_into().unwrap()) > supported
        {
            return Err(format!(
                "{} was saved by a newer version and has been kept unchanged. Move it aside to save from this version.",
                self.name
            ));
        }
        Ok(())
    }
    pub fn directory(&self) -> &Path {
        &self.directory
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn max_bytes(&self) -> usize {
        self.maximum
    }
    pub fn path(&self) -> PathBuf {
        self.directory.join(&self.name)
    }
    fn guard_originals(&self) -> Result<(), String> {
        let mut existing = self.directory.as_path();
        while !existing.exists() {
            existing = existing.parent().ok_or("Invalid content directory.")?;
        }
        let location = fs::canonicalize(existing).string_err()?;
        for root in &self.original_roots {
            let original = fs::canonicalize(root).string_err()?;
            if location.starts_with(original) {
                return Err("User content storage must be outside original game data.".to_owned());
            }
        }
        Ok(())
    }
    fn directory_exists(&self) -> Result<bool, String> {
        exists(&self.directory, true).map_err(|error| match error {
            None => "Profile storage must be a real directory.".to_owned(),
            Some(error) => error.to_string(),
        })
    }
    pub fn load(&self) -> Result<Option<Vec<u8>>, String> {
        self.guard_originals()?;
        if !self.directory_exists()? || !regular(&self.path())? {
            return Ok(None);
        }
        let bytes = File::open(self.path())
            .and_then(|file| read_bounded(file, self.maximum))
            .string_err()?;
        if bytes.len() > self.maximum {
            return Err("User content exceeds its storage limit.".to_owned());
        }
        Ok(Some(bytes))
    }
    pub fn save(&self, bytes: &[u8]) -> Result<(), String> {
        self.save_checked(bytes, || Ok(()))
    }
    pub(crate) fn save_checked(
        &self,
        bytes: &[u8],
        mut checkpoint: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        checkpoint()?;
        if bytes.len() > self.maximum {
            return Err("User content exceeds its storage limit.".to_owned());
        }
        self.guard_originals()?;
        if !self.directory_exists()? {
            fs::create_dir_all(&self.directory).string_err()?;
        }
        self.directory_exists()?;
        regular(&self.path())?;
        self.keep_newer_record()?;
        let destination = self.path();
        // One checkpoint follows slot creation and one precedes replacement.
        let checkpoint = std::cell::RefCell::new(checkpoint);
        replace_file(
            &destination,
            |file| {
                (checkpoint.borrow_mut())().map_err(std::io::Error::other)?;
                file.write_all(bytes)
            },
            || {
                regular(&destination)?;
                (checkpoint.borrow_mut())()?;
                self.keep_newer_record()
            },
            |from, to| fs::rename(from, to),
        )
        .map_err(|error| {
            error.into_message("Profile temporary slots are occupied; previous save retained.")
        })
    }
}
