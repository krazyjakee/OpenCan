//! Explicit, data-only language selection from supplied PE resources.
//!
//! Labels remain UTF16-derived Unicode and retain their original resource IDs.
//! No locale changes asset paths, match identity, numeric options or RNG. This
//! reader makes no claim about an original release absent from the supplied PE.

use super::{dword, pe::BitmapResources, region, word};
use std::collections::{BTreeMap, BTreeSet};

/// A selected catalog may consume one quarter of the existing8MiB resource
/// bound, including all16 lengths per RT_STRING block. At most65536 IDs exist;
/// UTF8 storage is separately bounded by its worst-case3/2 expansion.
pub const MAX_CATALOG_UTF16_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_CATALOG_TEXT_BYTES: usize = 3 * 1024 * 1024;
/// External user-cache bound: text3MiB +65536 six-byte records +65536
/// two-byte LANGIDs +18-byte header remain strictly below4MiB.
pub const MAX_CATALOG_BYTES: usize = 4 * 1024 * 1024;
const MAX_STRING_UNITS: usize = 4096;
const MAGIC: &[u8; 8] = b"W2LANG\x01\0";

/// Borrowed explicit-language access for the existing template/named-data
/// consumers. No code is loaded or executed, and no alternate language is used.
pub struct LanguageResources<'a> {
    resources: BitmapResources<'a>,
}

impl<'a> LanguageResources<'a> {
    pub fn from_pe(bytes: &'a [u8]) -> Result<Self, String> {
        Ok(Self {
            resources: BitmapResources::parse(bytes)?,
        })
    }

    pub fn string_languages(&self) -> Result<Vec<u16>, String> {
        self.resources.string_languages()
    }

    /// Exact optional-dialog coverage. A caller may keep its own explicit
    /// client label when this tag is absent, without borrowing another tag.
    pub fn dialog_languages_for(&self, id: u16) -> Result<Vec<u16>, String> {
        self.resources.dialog_languages_for(id)
    }

    pub fn dialog(&self, id: u16, language: u16) -> Result<Option<&'a [u8]>, String> {
        self.resources.dialog_in(id, language)
    }
}

/// Owned replacement built completely before the caller replaces its retained
/// catalog. Empty entries stay empty; a missing ID never borrows another locale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageCatalog {
    language: u16,
    available_languages: Vec<u16>,
    strings: BTreeMap<u16, String>,
}

impl LanguageCatalog {
    /// Actual RT_STRING LANGIDs, sorted and deduplicated. No RT_STRING type
    /// yields an empty list; malformed trees remain errors.
    pub fn languages_in_pe(bytes: &[u8]) -> Result<Vec<u16>, String> {
        LanguageResources::from_pe(bytes)?.string_languages()
    }

    pub fn from_pe(bytes: &[u8], language: u16) -> Result<Self, String> {
        let resources = LanguageResources::from_pe(bytes)?;
        let rows = resources.resources.string_resources()?;
        let available_languages: Vec<_> = rows
            .iter()
            .map(|row| row.language)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if !available_languages.contains(&language) {
            return Err(format!(
                "Frontend string language {language} is not present in this file."
            ));
        }
        let mut strings = BTreeMap::new();
        let mut raw_bytes = 0_usize;
        let mut text_bytes = 0_usize;
        for row in rows.into_iter().filter(|row| row.language == language) {
            raw_bytes = raw_bytes
                .checked_add(row.bytes.len())
                .filter(|total| *total <= MAX_CATALOG_UTF16_BYTES)
                .ok_or("Selected frontend string tables exceed their total bound.")?;
            decode_block(row.id, row.bytes, &mut strings, &mut text_bytes)?;
        }
        Ok(Self {
            language,
            available_languages,
            strings,
        })
    }

    pub fn language(&self) -> u16 {
        self.language
    }

    pub fn available_languages(&self) -> &[u16] {
        &self.available_languages
    }

    pub fn text(&self, id: u16) -> Option<&str> {
        self.strings.get(&id).map(String::as_str)
    }

    /// Encode only imported/checked Unicode labels and stable resource IDs.
    /// This versioned data cache contains no executable or asset-path override.
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let length = self.checked_encoded_length()?;
        let mut bytes = Vec::with_capacity(length);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.language.to_le_bytes());
        bytes.extend_from_slice(&(self.available_languages.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(self.strings.len() as u32).to_le_bytes());
        for language in &self.available_languages {
            bytes.extend_from_slice(&language.to_le_bytes());
        }
        for (id, text) in &self.strings {
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&(text.len() as u32).to_le_bytes());
            bytes.extend_from_slice(text.as_bytes());
        }
        Ok(bytes)
    }

    /// Build a complete replacement before the caller changes retained state.
    /// Versions, duplicates, UTF8/UTF16 bounds and trailing bytes fail closed.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_CATALOG_BYTES || bytes.get(..8) != Some(MAGIC.as_slice()) {
            return Err("Unsupported or oversized frontend language cache.".to_owned());
        }
        let language = word(bytes, 8)?;
        let language_count = dword(bytes, 10)? as usize;
        let string_count = dword(bytes, 14)? as usize;
        if !(1..=65_536).contains(&language_count) || !(1..=65_536).contains(&string_count) {
            return Err("Frontend language cache counts exceed their bounds.".to_owned());
        }
        let mut at = 18;
        let languages = region(bytes, at, language_count * 2)?;
        let available_languages: Vec<_> = languages
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        at += language_count * 2;
        if available_languages
            .windows(2)
            .any(|pair| pair[0] >= pair[1])
            || !available_languages.contains(&language)
        {
            return Err(
                "Frontend language cache has duplicate, unordered or missing LANGIDs.".to_owned(),
            );
        }
        let mut strings = BTreeMap::new();
        let mut previous = None;
        let mut text_bytes = 0_usize;
        let mut utf16_bytes = string_count * 2;
        for _ in 0..string_count {
            let id = word(bytes, at)?;
            let length = dword(bytes, at + 2)? as usize;
            if previous.is_some_and(|previous| id <= previous) || length > MAX_STRING_UNITS * 3 {
                return Err(
                    "Frontend language cache has unordered IDs or oversized text.".to_owned(),
                );
            }
            at += 6;
            let text = std::str::from_utf8(region(bytes, at, length)?)
                .map_err(|_| "Frontend language cache contains invalid UTF8.")?;
            let units = label_units(text)?;
            text_bytes += text.len();
            utf16_bytes += units * 2;
            if text_bytes > MAX_CATALOG_TEXT_BYTES || utf16_bytes > MAX_CATALOG_UTF16_BYTES {
                return Err("Frontend language cache text exceeds its total bound.".to_owned());
            }
            strings.insert(id, text.to_owned());
            previous = Some(id);
            at += length;
        }
        if at != bytes.len() {
            return Err("Unexpected trailing frontend language cache data.".to_owned());
        }
        let catalog = Self {
            language,
            available_languages,
            strings,
        };
        catalog.checked_encoded_length()?;
        Ok(catalog)
    }

    fn checked_encoded_length(&self) -> Result<usize, String> {
        if self.available_languages.is_empty()
            || self.available_languages.len() > 65_536
            || self
                .available_languages
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
            || !self.available_languages.contains(&self.language)
            || self.strings.is_empty()
            || self.strings.len() > 65_536
        {
            return Err(
                "Frontend language catalog has invalid language or string identities.".to_owned(),
            );
        }
        let mut text_bytes = 0;
        let mut utf16_bytes = self.strings.len() * 2;
        for text in self.strings.values() {
            utf16_bytes += label_units(text)? * 2;
            text_bytes += text.len();
            if utf16_bytes > MAX_CATALOG_UTF16_BYTES || text_bytes > MAX_CATALOG_TEXT_BYTES {
                return Err("Frontend language catalog text exceeds its total bound.".to_owned());
            }
        }
        let length = 18 + self.available_languages.len() * 2 + self.strings.len() * 6 + text_bytes;
        if length > MAX_CATALOG_BYTES {
            return Err("Frontend language catalog exceeds its cache bound.".to_owned());
        }
        Ok(length)
    }
}

fn label_units(text: &str) -> Result<usize, String> {
    let units = text.encode_utf16().count();
    if units > MAX_STRING_UNITS || text.contains('\0') {
        return Err(
            "Frontend language label has excessive UTF16 units or an embedded terminator."
                .to_owned(),
        );
    }
    Ok(units)
}

fn decode_block(
    block: u16,
    bytes: &[u8],
    strings: &mut BTreeMap<u16, String>,
    text_bytes: &mut usize,
) -> Result<(), String> {
    // Independently keep the numeric-ID arithmetic checked at the decoder.
    let base = block
        .checked_sub(1)
        .and_then(|id| id.checked_mul(16))
        .ok_or("Frontend string block exceeds the16-bit ID namespace.")?;
    let mut at = 0;
    for slot in 0..16_u16 {
        let count = usize::from(word(bytes, at)?);
        if count > MAX_STRING_UNITS {
            return Err("Frontend resource text exceeds its bounded string size.".to_owned());
        }
        at += 2;
        let raw = region(bytes, at, count * 2)?;
        let units: Vec<_> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        let text = String::from_utf16(&units)
            .map_err(|_| "Frontend resource text contains invalid UTF16.")?;
        if text.contains('\0') {
            return Err("Frontend resource text has an embedded terminator.".to_owned());
        }
        *text_bytes = text_bytes
            .checked_add(text.len())
            .filter(|total| *total <= MAX_CATALOG_TEXT_BYTES)
            .ok_or("Selected frontend text exceeds its owned byte bound.")?;
        let id = base
            .checked_add(slot)
            .ok_or("Frontend string ID overflows.")?;
        if strings.len() == 65_536 || strings.insert(id, text).is_some() {
            return Err("Duplicate or excessive frontend string IDs.".to_owned());
        }
        at += count * 2;
    }
    if at != bytes.len() {
        return Err("Unexpected trailing frontend string-table data.".to_owned());
    }
    Ok(())
}
