//! Bounded PE32 lookup for selected bitmap leaves and original DAT/133 defaults.

use super::{dword, region, word};
mod cd;
use std::collections::BTreeSet;

const MAX_RESOURCE_ENTRIES: usize = 65_536;
const MAX_RESOURCE_NAME_UNITS: usize = 65_536;
const MAX_ENUMERATED_PAYLOAD_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ResourceKey {
    Id(u16),
    Name(String),
}

#[derive(Default)]
struct ResourceBudget {
    entries: usize,
    name_units: usize,
    payload_bytes: usize,
}

pub(crate) struct LanguageResource<'a> {
    pub id: u16,
    pub language: u16,
    pub bytes: &'a [u8],
}

pub(crate) struct BitmapResources<'a> {
    bytes: &'a [u8],
    section_table: usize,
    section_count: usize,
    resource_rva: u32,
    resources: &'a [u8],
}

impl<'a> BitmapResources<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        if bytes.len() > 16 * 1024 * 1024 || bytes.get(..2) != Some(b"MZ") {
            return Err("Choose a supported original frontend data file.".to_owned());
        }
        let nt = dword(bytes, 0x3c)? as usize;
        if region(bytes, nt, 4)? != b"PE\0\0" || word(bytes, nt + 4)? != 0x14c {
            return Err("Original menu import supports PE32 x86 resources.".to_owned());
        }
        let section_count = usize::from(word(bytes, nt + 6)?);
        let optional_size = usize::from(word(bytes, nt + 20)?);
        if !(1..=96).contains(&section_count) || optional_size < 120 {
            return Err("Unsupported original frontend section table.".to_owned());
        }
        let optional = region(bytes, nt + 24, optional_size)?;
        if word(optional, 0)? != 0x10b || dword(optional, 92)? < 3 {
            return Err("Original frontend has no supported resource directory.".to_owned());
        }
        let resource_rva = dword(optional, 112)?;
        let resource_length = dword(optional, 116)? as usize;
        if resource_length == 0 || resource_length > 8 * 1024 * 1024 {
            return Err("Original frontend resource directory exceeds its bound.".to_owned());
        }
        let section_table = nt + 24 + optional_size;
        region(bytes, section_table, section_count * 40)?;
        let mut result = Self {
            bytes,
            section_table,
            section_count,
            resource_rva,
            resources: &[],
        };
        result.resources = result.map_rva(resource_rva, resource_length)?;
        Ok(result)
    }

    fn map_rva(&self, rva: u32, length: usize) -> Result<&'a [u8], String> {
        let end = u64::from(rva) + length as u64;
        if end > u64::from(u32::MAX) + 1 {
            return Err("Original frontend RVA range overflows.".to_owned());
        }
        let mut found = None;
        for index in 0..self.section_count {
            let at = self.section_table + index * 40;
            let start = dword(self.bytes, at + 12)?;
            let raw_size = dword(self.bytes, at + 16)?;
            if rva >= start && end <= u64::from(start) + u64::from(raw_size) {
                if found.is_some() {
                    return Err("Ambiguous original frontend resource mapping.".to_owned());
                }
                let offset = u64::from(dword(self.bytes, at + 20)?) + u64::from(rva - start);
                let offset = usize::try_from(offset).map_err(|_| "Menu file offset overflows.")?;
                found = Some(region(self.bytes, offset, length)?);
            }
        }
        found.ok_or_else(|| "Original frontend resource is outside its file sections.".to_owned())
    }

    fn entry(&self, table: usize, wanted: u32, directory: bool) -> Result<usize, String> {
        self.optional_entry(table, wanted, directory)?
            .ok_or_else(|| format!("Missing original frontend resource {wanted}."))
    }

    fn optional_entry(
        &self,
        table: usize,
        wanted: u32,
        directory: bool,
    ) -> Result<Option<usize>, String> {
        let named = usize::from(word(self.resources, table + 12)?);
        let numbered = usize::from(word(self.resources, table + 14)?);
        let count = named + numbered;
        if count > 4096 {
            return Err("Original frontend resource table exceeds its entry bound.".to_owned());
        }
        let entries = region(self.resources, table + 16, count * 8)?;
        let mut found = None;
        for index in 0..count {
            if dword(entries, index * 8)? == wanted {
                let value = dword(entries, index * 8 + 4)?;
                if (value & 0x8000_0000 != 0) != directory || found.is_some() {
                    return Err(
                        "Ambiguous or malformed original frontend resource tree.".to_owned()
                    );
                }
                found = Some((value & 0x7fff_ffff) as usize);
            }
        }
        Ok(found)
    }

    pub fn bitmap(&self, id: u16, language: u16) -> Result<&'a [u8], String> {
        self.optional_bitmap(id, language)?
            .ok_or_else(|| format!("Missing original frontend resource {id}."))
    }

    pub fn optional_bitmap(&self, id: u16, language: u16) -> Result<Option<&'a [u8]>, String> {
        // Exactly three levels: a cyclic/deeper tree cannot recurse or expand.
        let bitmap_table = self.entry(0, 2, true)?;
        self.typed_leaf(
            bitmap_table,
            id,
            language,
            "Menu bitmap precedes resources.",
        )
    }

    pub fn icon_group(&self, id: u16, language: u16) -> Result<Option<&'a [u8]>, String> {
        self.typed_resource(
            14,
            id,
            language,
            "Frontend icon precedes its resource section.",
        )
    }

    pub fn icon_leaf(&self, id: u16, language: u16) -> Result<Option<&'a [u8]>, String> {
        self.typed_resource(
            3,
            id,
            language,
            "Frontend icon precedes its resource section.",
        )
    }

    /// `kind/id/language`, where `None` takes the first language leaf. Any
    /// absent level, including the language, is `None`.
    pub fn resource(
        &self,
        kind: u32,
        id: u16,
        language: Option<u16>,
    ) -> Result<Option<&'a [u8]>, String> {
        let Some(table) = self.optional_entry(0, kind, true)? else {
            return Ok(None);
        };
        let Some(languages) = self.optional_entry(table, u32::from(id), true)? else {
            return Ok(None);
        };
        let leaf = match language {
            Some(language) => self.optional_entry(languages, u32::from(language), false)?,
            None => self.first_leaf(languages)?,
        };
        leaf.map(|leaf| self.leaf_bytes(leaf, "Frontend resource precedes its resource section."))
            .transpose()
    }

    fn first_leaf(&self, table: usize) -> Result<Option<usize>, String> {
        let count = usize::from(word(self.resources, table + 12)?)
            + usize::from(word(self.resources, table + 14)?);
        if count == 0 {
            return Ok(None);
        }
        let value = dword(self.resources, table + 20)?;
        if value & 0x8000_0000 != 0 {
            return Err("Ambiguous or malformed original frontend resource tree.".to_owned());
        }
        Ok(Some(value as usize))
    }

    /// `id/language` in a root-level `kind` table: an absent type or id is
    /// `None`; an absent language leaf is an error.
    fn typed_resource(
        &self,
        kind: u32,
        id: u16,
        language: u16,
        precedes: &str,
    ) -> Result<Option<&'a [u8]>, String> {
        let Some(table) = self.optional_entry(0, kind, true)? else {
            return Ok(None);
        };
        self.typed_leaf(table, id, language, precedes)
    }

    fn typed_leaf(
        &self,
        table: usize,
        id: u16,
        language: u16,
        precedes: &str,
    ) -> Result<Option<&'a [u8]>, String> {
        let Some(languages) = self.optional_entry(table, u32::from(id), true)? else {
            return Ok(None);
        };
        let leaf = self.entry(languages, u32::from(language), false)?;
        self.leaf_bytes(leaf, precedes).map(Some)
    }

    fn leaf_bytes(&self, leaf: usize, precedes: &str) -> Result<&'a [u8], String> {
        let rva = dword(self.resources, leaf)?;
        let length = dword(self.resources, leaf + 4)? as usize;
        let offset = rva.checked_sub(self.resource_rva).ok_or(precedes)?;
        region(self.resources, offset as usize, length)
    }

    /// The original frontend's default scheme is data resource DAT/133/2057.
    /// This bounded named-type lookup shares the same checked PE reader.
    pub fn weapon_defaults(&self) -> Result<Option<&'a [u8]>, String> {
        self.named_resource(b"D\0A\0T\0", 133, 2057)
    }

    pub fn waveform(&self, id: u16) -> Result<Option<&'a [u8]>, String> {
        self.named_resource(b"W\0A\0V\0E\0", id, 2057)
    }

    pub fn startup_labels(&self) -> Result<Option<&'a [u8]>, String> {
        self.named_resource(b"D\0A\0T\0", 298, 2057)
    }

    pub fn random_names(&self) -> Result<Option<&'a [u8]>, String> {
        self.named_resource(b"N\0A\0M\0E\0S\0", 224, 2057)
    }

    pub fn string_table(&self, block: u16) -> Result<Option<&'a [u8]>, String> {
        self.typed_resource(6, block, 2057, "Frontend text precedes resources.")
    }

    pub fn dialog(&self, id: u16) -> Result<Option<&'a [u8]>, String> {
        self.typed_resource(5, id, 2057, "Frontend dialog precedes resources.")
    }

    /// Explicit language lookup: a missing selected language is diagnosed,
    /// never replaced by2057, neutral language or another available leaf.
    pub fn dialog_in(&self, id: u16, language: u16) -> Result<Option<&'a [u8]>, String> {
        Self::select_language(self.language_resources(ResourceKey::Id(5))?, id, language)
    }

    pub fn string_languages(&self) -> Result<Vec<u16>, String> {
        Ok(Self::languages(self.string_resources()?))
    }

    pub fn dialog_languages_for(&self, id: u16) -> Result<Vec<u16>, String> {
        Ok(Self::languages(
            self.language_resources(ResourceKey::Id(5))?
                .into_iter()
                .filter(|row| row.id == id)
                .collect(),
        ))
    }

    pub fn string_resources(&self) -> Result<Vec<LanguageResource<'a>>, String> {
        let rows = self.language_resources(ResourceKey::Id(6))?;
        if rows.iter().any(|row| !(1..=4096).contains(&row.id)) {
            return Err("Frontend string-table block must be in1..=4096.".to_owned());
        }
        Ok(rows)
    }

    fn select_language(
        rows: Vec<LanguageResource<'a>>,
        id: u16,
        language: u16,
    ) -> Result<Option<&'a [u8]>, String> {
        let mut present = false;
        for row in rows {
            if row.id == id {
                present = true;
                if row.language == language {
                    return Ok(Some(row.bytes));
                }
            }
        }
        if present {
            Err(format!(
                "Missing frontend resource {id} language {language}."
            ))
        } else {
            Ok(None)
        }
    }

    fn languages(rows: Vec<LanguageResource<'_>>) -> Vec<u16> {
        rows.into_iter()
            .map(|row| row.language)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    // Enumerate exactly type/id/LANGID; never recurse. All entries in the
    // selected type are checked, including nonselected language leaves.
    fn language_resources(&self, kind: ResourceKey) -> Result<Vec<LanguageResource<'a>>, String> {
        let mut budget = ResourceBudget::default();
        let root = self.checked_entries(0, true, &[], &mut budget)?;
        let Some((_, table)) = root.into_iter().find(|(key, _)| *key == kind) else {
            return Ok(Vec::new());
        };
        let ids = self.checked_entries(table, true, &[0], &mut budget)?;
        let mut rows = Vec::new();
        for (key, languages) in ids {
            let ResourceKey::Id(id) = key else {
                return Err("Expected numbered frontend resource IDs.".to_owned());
            };
            let entries = self.checked_entries(languages, false, &[0, table], &mut budget)?;
            if entries.is_empty() {
                return Err("Frontend resource has no language leaves.".to_owned());
            }
            for (key, leaf) in entries {
                let ResourceKey::Id(language) = key else {
                    return Err("Expected a numeric frontend LANGID.".to_owned());
                };
                region(self.resources, leaf, 16)?;
                let rva = dword(self.resources, leaf)?;
                let length = dword(self.resources, leaf + 4)? as usize;
                if dword(self.resources, leaf + 12)? != 0 {
                    return Err("Frontend resource leaf has a nonzero reserved word.".to_owned());
                }
                budget.payload_bytes = budget
                    .payload_bytes
                    .checked_add(length)
                    .filter(|total| *total <= MAX_ENUMERATED_PAYLOAD_BYTES)
                    .ok_or("Frontend resource payloads exceed their total bound.")?;
                let offset = rva
                    .checked_sub(self.resource_rva)
                    .ok_or("Frontend resource precedes its resource section.")?;
                let bytes = region(self.resources, offset as usize, length)?;
                rows.push(LanguageResource {
                    id,
                    language,
                    bytes,
                });
            }
        }
        Ok(rows)
    }

    fn checked_entries(
        &self,
        table: usize,
        directories: bool,
        ancestors: &[usize],
        budget: &mut ResourceBudget,
    ) -> Result<Vec<(ResourceKey, usize)>, String> {
        if ancestors.contains(&table) {
            return Err("Cyclic frontend resource directory.".to_owned());
        }
        region(self.resources, table, 16)?;
        let named = usize::from(word(self.resources, table + 12)?);
        let count = named + usize::from(word(self.resources, table + 14)?);
        if count > 4096 {
            return Err("Frontend resource directory exceeds its entry bound.".to_owned());
        }
        budget.entries = budget
            .entries
            .checked_add(count)
            .filter(|total| *total <= MAX_RESOURCE_ENTRIES)
            .ok_or("Frontend resource tree exceeds its total entry bound.")?;
        let bytes = region(self.resources, table + 16, count * 8)?;
        let mut keys = BTreeSet::new();
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let name = dword(bytes, index * 8)?;
            let key = if name & 0x8000_0000 != 0 {
                if index >= named {
                    return Err("Malformed named frontend resource partition.".to_owned());
                }
                let offset = (name & 0x7fff_ffff) as usize;
                let length = usize::from(word(self.resources, offset)?);
                budget.name_units = budget
                    .name_units
                    .checked_add(length)
                    .filter(|total| *total <= MAX_RESOURCE_NAME_UNITS)
                    .ok_or("Frontend resource names exceed their total bound.")?;
                if length == 0 || length > 256 {
                    return Err("Frontend resource name exceeds its bound.".to_owned());
                }
                let raw = region(self.resources, offset + 2, length * 2)?;
                let units: Vec<_> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .collect();
                let text = String::from_utf16(&units)
                    .map_err(|_| "Frontend resource name contains invalid UTF16.")?;
                if text.contains('\0') {
                    return Err("Frontend resource name has an embedded terminator.".to_owned());
                }
                ResourceKey::Name(text)
            } else {
                if index < named || name > u32::from(u16::MAX) {
                    return Err("Invalid frontend resource ID or LANGID.".to_owned());
                }
                ResourceKey::Id(name as u16)
            };
            let value = dword(bytes, index * 8 + 4)?;
            let target = (value & 0x7fff_ffff) as usize;
            if !keys.insert(key.clone())
                || (value & 0x8000_0000 != 0) != directories
                || target == table
                || ancestors.contains(&target)
            {
                return Err("Duplicate, cyclic or malformed frontend resource tree.".to_owned());
            }
            entries.push((key, target));
        }
        Ok(entries)
    }

    /// Cached227 data-only extent: the two four-byte unit buffers referenced
    /// by43015d. Share the same checked section map; no code or imports load.
    pub fn readout_units(&self) -> Result<Option<&'a [u8]>, String> {
        let rva = 0x118440;
        for index in 0..self.section_count {
            let at = self.section_table + index * 40;
            let start = dword(self.bytes, at + 12)?;
            let size = dword(self.bytes, at + 16)?;
            if rva >= start && u64::from(rva) < u64::from(start) + u64::from(size) {
                return self.map_rva(rva, 8).map(Some);
            }
        }
        Ok(None)
    }

    fn named_resource(
        &self,
        kind: &[u8],
        id: u16,
        language: u16,
    ) -> Result<Option<&'a [u8]>, String> {
        let named = usize::from(word(self.resources, 12)?);
        if named > 4096 {
            return Err("Original resource names exceed their bound.".to_owned());
        }
        let entries = region(self.resources, 16, named * 8)?;
        let mut found = None;
        for index in 0..named {
            let name = dword(entries, index * 8)?;
            if name & 0x8000_0000 == 0 {
                return Err("Malformed original named resource.".to_owned());
            }
            let offset = (name & 0x7fff_ffff) as usize;
            let length = usize::from(word(self.resources, offset)?);
            if length > 256 {
                return Err("Original resource name exceeds its bound.".to_owned());
            }
            let text = region(self.resources, offset + 2, length * 2)?;
            if text != kind {
                continue;
            }
            let target = dword(entries, index * 8 + 4)?;
            if target & 0x8000_0000 == 0 || found.is_some() {
                return Err("Ambiguous original default scheme resource.".to_owned());
            }
            found = Some((target & 0x7fff_ffff) as usize);
        }
        let Some(table) = found else {
            return Ok(None);
        };
        self.typed_leaf(table, id, language, "Default scheme precedes resources.")
    }
}
