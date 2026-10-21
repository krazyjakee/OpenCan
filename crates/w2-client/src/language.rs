//! Bounded user language selection; supplied resource text never enters gameplay state.
use crate::frontend_menu::DialogTemplate;
use crate::frontend_menu::languages::{LanguageCatalog, LanguageResources, MAX_CATALOG_BYTES};
use crate::profile_store::ContentStore;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

pub const MAX_DOCUMENT_BYTES: usize = MAX_CATALOG_BYTES + 64 * 1024;
pub const CACHE_NAME: &str = "language.w2lang";
const MAGIC: &[u8; 8] = b"W2LSEL\x01\0";
const MAX_ROOT_BYTES: usize = 4096;
const HEADER_BYTES: usize = 56;
const HASH_BYTES: usize = 32;
const MISSION_DIALOG_IDS: [u16; 4] = [2141, 2142, 2144, 2145];
const MAX_DIALOG_GROUP_BYTES: usize = 4 * (DialogTemplate::MAX_BYTES + 6);

#[derive(Clone, Debug, PartialEq, Eq)]
struct CachedDialog {
    raw: Vec<u8>,
    template: DialogTemplate,
}

/// The selected LANGID is independent of the explicit client-label switch.
/// In particular, LANGID zero remains a valid original resource selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageDocument {
    source_root: String,
    source_sha256: [u8; 32],
    catalog: LanguageCatalog,
    dialogs: BTreeMap<u16, CachedDialog>,
    uses_original: bool,
}

impl LanguageDocument {
    pub fn import(bytes: &[u8], root: &str, requested: Option<u16>) -> Result<Self, String> {
        validate_source_root(root)?;
        let available = LanguageCatalog::languages_in_pe(bytes)?;
        let selected = match requested {
            Some(selected) => selected,
            None if available.contains(&2057) => 2057,
            None => *available
                .first()
                .ok_or("Supplied frontend has no string languages.")?,
        };
        let catalog = LanguageCatalog::from_pe(bytes, selected)?;
        // String and dialog language coverage differ. Import each optional
        // mission template only from the selected LANGID; an absent selected
        // leaf uses explicit client text, never another original language.
        let resources = LanguageResources::from_pe(bytes)?;
        let mut dialogs = BTreeMap::new();
        for id in MISSION_DIALOG_IDS {
            if resources.dialog_languages_for(id)?.contains(&selected)
                && let Some(raw) = resources.dialog(id, selected)?
            {
                dialogs.insert(
                    id,
                    CachedDialog {
                        raw: raw.to_vec(),
                        template: DialogTemplate::from_bytes(raw)?,
                    },
                );
            }
        }
        let document = Self {
            source_root: root.to_owned(),
            source_sha256: Sha256::digest(bytes).into(),
            catalog,
            dialogs,
            uses_original: true,
        };
        document.encode()?;
        Ok(document)
    }

    pub fn source_sha256(&self) -> [u8; 32] {
        self.source_sha256
    }
    pub fn validate_root(&self, root: &str) -> Result<(), String> {
        validate_source_root(root)?;
        if self.source_root != root {
            return Err("Language cache belongs to a different source root.".to_owned());
        }
        Ok(())
    }
    pub fn language(&self) -> u16 {
        self.catalog.language()
    }
    pub fn available_languages(&self) -> &[u16] {
        self.catalog.available_languages()
    }
    pub fn uses_original(&self) -> bool {
        self.uses_original
    }
    pub fn set_uses_original(&mut self, enabled: bool) {
        self.uses_original = enabled;
    }
    pub fn text(&self, id: u16) -> Option<&str> {
        if self.uses_original {
            self.catalog.text(id)
        } else {
            None
        }
    }
    /// Selected-language title or control text. Client-label mode suppresses
    /// both sources; a missing selected template never borrows another locale.
    pub fn dialog_caption(&self, dialog: u16, control: Option<u32>) -> Option<&str> {
        if !self.uses_original {
            return None;
        }
        let template = &self.dialogs.get(&dialog)?.template;
        match control {
            Some(control) => template.control_text.get(&control).map(String::as_str),
            None => Some(template.title.as_str()),
        }
    }

    pub fn mission_label(&self, control: u32) -> Option<&str> {
        self.dialog_caption(2141, Some(control))
    }

    pub fn cache_store(directory: PathBuf, root: PathBuf) -> Result<ContentStore, String> {
        validate_source_root(root.to_str().ok_or("Language source root is not UTF8.")?)?;
        ContentStore::new(directory, vec![root], CACHE_NAME, MAX_DOCUMENT_BYTES)
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        validate_source_root(&self.source_root)?;
        let catalog = self.catalog.encode()?;
        // Flag4 distinguishes a bounded ordered record group from the legacy
        // single2141 raw template. The outer magic stays backward-readable.
        let mut dialog = Vec::new();
        for (&id, cached) in &self.dialogs {
            if !MISSION_DIALOG_IDS.contains(&id) {
                return Err("Language document has an unsupported mission dialog.".to_owned());
            }
            DialogTemplate::from_bytes(&cached.raw)?;
            dialog.extend_from_slice(&id.to_le_bytes());
            dialog.extend_from_slice(&(cached.raw.len() as u32).to_le_bytes());
            dialog.extend_from_slice(&cached.raw);
        }
        if dialog.len() > MAX_DIALOG_GROUP_BYTES {
            return Err("Language dialog group exceeds its bound.".to_owned());
        }
        let length =
            HEADER_BYTES + HASH_BYTES + self.source_root.len() + catalog.len() + dialog.len();
        if length > MAX_DOCUMENT_BYTES {
            return Err("Language document exceeds its bounded cache size.".to_owned());
        }
        let mut bytes = Vec::with_capacity(length);
        bytes.extend_from_slice(MAGIC);
        bytes.push(u8::from(self.uses_original) | if dialog.is_empty() { 0 } else { 2 | 4 });
        bytes.extend_from_slice(&[0; 3]);
        for size in [self.source_root.len(), catalog.len(), dialog.len()] {
            bytes.extend_from_slice(&(size as u32).to_le_bytes());
        }
        bytes.extend_from_slice(&self.source_sha256);
        bytes.extend_from_slice(self.source_root.as_bytes());
        bytes.extend_from_slice(&catalog);
        bytes.extend_from_slice(&dialog);
        let hash = Sha256::digest(&bytes);
        bytes.extend_from_slice(&hash);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < HEADER_BYTES + HASH_BYTES
            || bytes.len() > MAX_DOCUMENT_BYTES
            || bytes.get(..8) != Some(MAGIC.as_slice())
        {
            return Err("Unsupported, truncated or oversized language document.".to_owned());
        }
        let flags = bytes[8];
        if flags & !7 != 0 || bytes[9..12] != [0; 3] || (flags & 4 != 0 && flags & 2 == 0) {
            return Err("Language document has unsupported flags.".to_owned());
        }
        let size = |at: usize| {
            u32::from_le_bytes(
                bytes[at..at + 4]
                    .try_into()
                    .expect("checked language header"),
            ) as usize
        };
        let root_len = size(12);
        let catalog_len = size(16);
        let dialog_len = size(20);
        if root_len > MAX_ROOT_BYTES
            || catalog_len > MAX_CATALOG_BYTES
            || dialog_len
                > if flags & 4 == 0 {
                    DialogTemplate::MAX_BYTES
                } else {
                    MAX_DIALOG_GROUP_BYTES
                }
            || (flags & 2 == 0) != (dialog_len == 0)
        {
            return Err("Language document has invalid field lengths.".to_owned());
        }
        let content_end = HEADER_BYTES
            .checked_add(root_len)
            .and_then(|end| end.checked_add(catalog_len))
            .and_then(|end| end.checked_add(dialog_len))
            .ok_or("Language document lengths overflow.")?;
        if content_end.checked_add(HASH_BYTES) != Some(bytes.len())
            || Sha256::digest(&bytes[..content_end])[..] != bytes[content_end..]
        {
            return Err("Language document is truncated, trailing or corrupt.".to_owned());
        }
        let catalog_start = HEADER_BYTES + root_len;
        let dialog_start = catalog_start + catalog_len;
        let root = std::str::from_utf8(&bytes[HEADER_BYTES..catalog_start])
            .map_err(|_| "Language source root is not UTF8.")?;
        validate_source_root(root)?;
        let catalog = LanguageCatalog::decode(&bytes[catalog_start..dialog_start])?;
        let dialogs = decode_dialogs(&bytes[dialog_start..content_end], flags & 4 != 0)?;
        Ok(Self {
            source_root: root.to_owned(),
            source_sha256: bytes[24..HEADER_BYTES]
                .try_into()
                .expect("checked language header"),
            catalog,
            dialogs,
            uses_original: flags & 1 != 0,
        })
    }
}

fn decode_dialogs(bytes: &[u8], compound: bool) -> Result<BTreeMap<u16, CachedDialog>, String> {
    let mut dialogs = BTreeMap::new();
    if bytes.is_empty() {
        return Ok(dialogs);
    }
    if !compound {
        // Current pre-extension documents retain a single raw2141 template.
        dialogs.insert(
            2141,
            CachedDialog {
                raw: bytes.to_vec(),
                template: DialogTemplate::from_bytes(bytes)?,
            },
        );
        return Ok(dialogs);
    }
    let mut at = 0;
    let mut previous = None;
    while at < bytes.len() {
        let header = bytes
            .get(at..at + 6)
            .ok_or("Language dialog record is truncated.")?;
        let id = u16::from_le_bytes(header[..2].try_into().expect("checked dialog record"));
        let length =
            u32::from_le_bytes(header[2..].try_into().expect("checked dialog record")) as usize;
        if !MISSION_DIALOG_IDS.contains(&id)
            || previous.is_some_and(|previous| id <= previous)
            || length == 0
            || length > DialogTemplate::MAX_BYTES
        {
            return Err(
                "Language dialog records are unsupported, duplicate, unordered or oversized."
                    .to_owned(),
            );
        }
        at += 6;
        let end = at
            .checked_add(length)
            .ok_or("Language dialog record length overflows.")?;
        let raw = bytes
            .get(at..end)
            .ok_or("Language dialog record is truncated.")?;
        dialogs.insert(
            id,
            CachedDialog {
                raw: raw.to_vec(),
                template: DialogTemplate::from_bytes(raw)?,
            },
        );
        previous = Some(id);
        at = end;
    }
    Ok(dialogs)
}

fn validate_source_root(root: &str) -> Result<(), String> {
    let path = Path::new(root);
    if root.is_empty()
        || root.len() > MAX_ROOT_BYTES
        || root.contains('\0')
        || !path.is_absolute()
        || path.components().any(|part| part == Component::ParentDir)
    {
        return Err("Language source root is invalid or oversized.".to_owned());
    }
    Ok(())
}
