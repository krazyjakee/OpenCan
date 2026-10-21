//! Versioned native user-copy collection. Legacy payloads use the published
//! OPT/WEP parsers; this format does not reproduce an original ABI or schema.
use crate::StringErr;
use crate::profile_store::ContentStore;
use std::path::PathBuf;
mod codec;

pub const FILE_NAME: &str = "schemes-v1.w2schemes";
pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_SCHEMES: usize = 128;
const MAX_NAME_BYTES: usize = 48;
const MAX_NAME_UTF8_BYTES: usize = MAX_NAME_BYTES * 3;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemeKind {
    Options,
    Weapons,
}
impl SchemeKind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Options => "opt",
            Self::Weapons => "wep",
        }
    }
    pub fn validate(self, bytes: &[u8]) -> Result<(), String> {
        match self {
            Self::Options => crate::option_editor::OptionEditor::from_bytes(bytes).map(|_| ()),
            Self::Weapons => crate::weapon_editor::WeaponEditor::from_bytes(bytes)
                .map(|_| ())
                .string_err(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemeCopy {
    pub name: String,
    pub kind: SchemeKind,
    bytes: Vec<u8>,
}
impl SchemeCopy {
    pub fn new(name: &str, kind: SchemeKind, bytes: &[u8]) -> Result<Self, String> {
        safe_name(name)?;
        kind.validate(bytes)?;
        Ok(Self {
            name: name.to_owned(),
            kind,
            bytes: bytes.to_vec(),
        })
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn legacy_filename(&self) -> String {
        format!("{}.{}", self.name, self.kind.extension())
    }
}
pub fn safe_name(name: &str) -> Result<(), String> {
    checked_name(name).map(|_| ())
}
fn checked_name(name: &str) -> Result<w2_assets::AssetPath, String> {
    if name.is_empty() || name.len() > MAX_NAME_UTF8_BYTES {
        return Err(
            "Use 1–48 Windows-1252 letters, digits, underscores or hyphens for a user-copy name."
                .to_owned(),
        );
    }
    let encoded = w2_formats::legacy_text::encode_windows1252(name)
        .map_err(|error| format!("User-copy names use Windows-1252: {error}"))?;
    if encoded.len() > MAX_NAME_BYTES
        || !name
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '_' | '-'))
    {
        return Err(
            "Use 1–48 Windows-1252 letters, digits, underscores or hyphens for a user-copy name."
                .to_owned(),
        );
    }
    // The shared checked Windows policy rejects device aliases (including
    // superscript COM/LPT numbers) before native or legacy filenames are made.
    w2_assets::AssetPath::parse(name).string_err()
}
fn name_case_key(name: &str) -> Result<String, String> {
    Ok(checked_name(name)?.case_key().to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SchemeLibrary {
    copies: Vec<SchemeCopy>,
}
impl SchemeLibrary {
    pub fn copies(&self) -> &[SchemeCopy] {
        &self.copies
    }
    /// Replace by case-insensitive name+kind, avoiding cross-platform aliases.
    /// Full candidate encoding is checked before changing the collection.
    pub fn put(&mut self, copy: SchemeCopy) -> Result<(), String> {
        let mut next = self.clone();
        let key = name_case_key(&copy.name)?;
        let mut matching = None;
        for (index, previous) in next.copies.iter().enumerate() {
            if previous.kind == copy.kind && name_case_key(&previous.name)? == key {
                matching = Some(index);
                break;
            }
        }
        if let Some(slot) = matching {
            next.copies[slot] = copy;
        } else {
            if next.copies.len() == MAX_SCHEMES {
                return Err("Scheme library is full (128 user copies).".to_owned());
            }
            next.copies.push(copy);
        }
        next.encode()?;
        *self = next;
        Ok(())
    }
    pub fn store(directory: PathBuf, original_roots: Vec<PathBuf>) -> Result<ContentStore, String> {
        let (magic, newest) = codec::NATIVE_HEADER;
        ContentStore::new(directory, original_roots, FILE_NAME, MAX_BYTES)
            .map(|store| store.with_version_guard(magic, newest))
    }
    pub fn legacy_store(
        directory: PathBuf,
        original_roots: Vec<PathBuf>,
        copy: &SchemeCopy,
    ) -> Result<ContentStore, String> {
        safe_name(&copy.name)?;
        copy.kind.validate(copy.bytes())?;
        ContentStore::new(directory, original_roots, &copy.legacy_filename(), 5344)
    }
}
