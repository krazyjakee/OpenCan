//! Selected original CD-title data, never executable code or a generic scan.
use super::{BitmapResources, dword};
use w2_formats::legacy_text::decode_windows1252;

const IMAGE_BASE: u32 = 0x400000;
const TITLE_TABLE_RVA: u32 = 0x116280;
//The native dialog count guard is128, but its physical editor has nine words.
//Do not silently truncate an external table to that smaller admitted domain.
const MAX_TITLES: usize = 9;
const MAX_C_STRING_BYTES: usize = 64;

impl BitmapResources<'_> {
    ///Optional data-only extension for the selected original frontend layout.
    ///An absent RVA keeps older resource-only bundles usable. Once any byte of
    ///that selected table is mapped, malformed data is an error, never absence.
    pub fn cd_titles(&self) -> Result<Option<Vec<String>>, String> {
        let mut present = false;
        for index in 0..self.section_count {
            let at = self.section_table + index * 40;
            let start = dword(self.bytes, at + 12)?;
            let size = dword(self.bytes, at + 16)?;
            if TITLE_TABLE_RVA >= start
                && u64::from(TITLE_TABLE_RVA) < u64::from(start) + u64::from(size)
            {
                present = true;
            }
        }
        if !present {
            return Ok(None);
        }
        let nt = dword(self.bytes, 0x3c)? as usize;
        if dword(self.bytes, nt + 24 + 28)? != IMAGE_BASE {
            return Err("Original CD titles require the selected0x400000 image base.".to_owned());
        }
        let mut titles = Vec::with_capacity(MAX_TITLES);
        for ordinal in 0..=MAX_TITLES {
            let rva = TITLE_TABLE_RVA + ordinal as u32 * 4;
            let pointer = dword(self.map_rva(rva, 4)?, 0)?;
            if pointer == 0 {
                if titles.is_empty() {
                    return Err("The mapped original CD-title table is empty.".to_owned());
                }
                return Ok(Some(titles));
            }
            if ordinal == MAX_TITLES {
                return Err("Original CD titles exceed the nine-word editor domain.".to_owned());
            }
            titles.push(self.cd_title(pointer, ordinal)?);
        }
        unreachable!("the bounded table loop returns at its null or domain guard")
    }

    fn cd_title(&self, pointer: u32, ordinal: usize) -> Result<String, String> {
        let rva = pointer.checked_sub(IMAGE_BASE).ok_or_else(|| {
            format!("CD title{ordinal} pointer precedes the selected image base.")
        })?;
        let mut bytes = [0; MAX_C_STRING_BYTES];
        let mut offset = 0;
        while offset < bytes.len() {
            let at = rva
                .checked_add(offset as u32)
                .ok_or_else(|| format!("CD title{ordinal} address overflows."))?;
            let byte = self
                .map_rva(at, 1)
                .map_err(|error| format!("CD title{ordinal}: {error}"))?[0];
            if byte == 0 {
                let text = decode_windows1252(&bytes[..offset])
                    .map_err(|error| format!("CD title{ordinal}: {error}"))?;
                if text.trim().is_empty() || text.chars().any(char::is_control) {
                    return Err(format!(
                        "CD title{ordinal} is empty or contains forbidden control text."
                    ));
                }
                return Ok(text);
            }
            bytes[offset] = byte;
            offset += 1;
        }
        Err(format!(
            "CD title{ordinal} has no terminator within its64-byte C-string bound."
        ))
    }
}
