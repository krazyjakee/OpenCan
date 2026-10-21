//!Exact448dc0/448d80 registrations and independently NUL-bounded literals.
//!Reuse the same normal archive and checked42b150 decoder, not a frontend
//!loader, inferred font identity, palette slot, or Unicode conversion.
use super::super::BitmapFont;
use std::sync::Arc;
use w2_formats::{archive::Directory, palette_registry::PaletteRegistry};

//448dc0 registers1..7 directly and8/16..27 through448d80. The exact7/8/17..23
//literals are independently NUL-bounded in static-font-banner-once/RETURN.json.
pub(in crate::desktop::match_ui) const FONTS: [(u8, &str); 20] = [
    (1, r"data\fnt\smlred1.fnt"),
    (2, r"data\fnt\smlblu1.fnt"),
    (3, r"data\fnt\smlgrn1.fnt"),
    (4, r"data\fnt\smlyel1.fnt"),
    (5, r"data\fnt\smlppl1.fnt"),
    (6, r"data\fnt\smlcyn1.fnt"),
    (7, r"data\fnt\smlwht1.fnt"),
    (8, r"data\fnt\smlwht2.fnt"),
    (16, r"data\fnt\stdwht2.fnt"),
    (17, r"data\fnt\medred1.fnt"),
    (18, r"data\fnt\medblu1.fnt"),
    (19, r"data\fnt\medgrn1.fnt"),
    (20, r"data\fnt\medyel1.fnt"),
    (21, r"data\fnt\medppl1.fnt"),
    (22, r"data\fnt\medcyn1.fnt"),
    (23, r"data\fnt\medwht1.fnt"),
    (24, r"data\fnt\lnumred1.fnt"),
    (25, r"data\fnt\lnumwht1.fnt"),
    (26, r"data\fnt\lnumred2.fnt"),
    (27, r"data\fnt\lnumwht2.fnt"),
];
const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;
//Twenty exact optional roles, including the six network-status colours.
//Keep the4MiB per-source guard and a bounded32MiB combined budget.
const MAX_ALL_SOURCE_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct ClockFonts {
    fonts: [Option<Arc<BitmapFont>>; FONTS.len()],
    diagnostics: [Option<String>; FONTS.len()],
}

impl ClockFonts {
    pub(super) fn prepare(directory: &Directory<'_>) -> Self {
        let mut result = Self {
            fonts: core::array::from_fn(|_| None),
            diagnostics: core::array::from_fn(|_| None),
        };
        let mut total = 0usize;
        let mut palette = PaletteRegistry::new(1, 255).expect("ascending font palette range");
        for (index, (_, path)) in FONTS.into_iter().enumerate() {
            let parsed = (|| {
                let entry = directory.get(path).ok_or("missing original clock font")?;
                if entry.data.len() > MAX_SOURCE_BYTES
                    || total + entry.data.len() > MAX_ALL_SOURCE_BYTES
                {
                    return Err("Original clock fonts exceed the bounded source cache.".to_owned());
                }
                total += entry.data.len();
                BitmapFont::decode_source(entry.data, &mut palette)
            })();
            match parsed {
                Ok(font) => result.fonts[index] = Some(font),
                Err(reason) => result.diagnostics[index] = Some(format!("{path}: {reason}")),
            }
        }
        result
    }

    pub(super) fn font(&self, selector: u8) -> Option<&BitmapFont> {
        let index = FONTS.iter().position(|&(id, _)| id == selector)?;
        self.fonts[index].as_deref()
    }

    pub(super) fn diagnostic(&self, selector: u8) -> Option<&str> {
        let index = FONTS.iter().position(|&(id, _)| id == selector)?;
        self.diagnostics[index].as_deref()
    }
}
