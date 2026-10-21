//! Immutable original-font ink, prepared with the same checked resource source.
//! These presentation values never affect match state or simulation RNG.
use crate::hotseat_match::runtime::{FontInkStyle, MAX_FONT_STYLE_BYTES, font_resource};
use w2_formats::{archive::Directory, palette_registry::PaletteRegistry};

#[derive(Clone)]
pub(in crate::hotseat_match) struct TeamFontStyles {
    styles: [Option<FontInkStyle>; 7],
    diagnostics: [Option<String>; 7],
}

impl TeamFontStyles {
    pub(in crate::hotseat_match) fn prepare(directory: &Directory<'_>) -> Self {
        let mut result = Self {
            styles: core::array::from_fn(|_| None),
            diagnostics: core::array::from_fn(|_| None),
        };
        // A private RGB association context; native global palette slot numbers
        // and excluded-slot colours are not inferred from this chosen range.
        let mut palette = PaletteRegistry::new(1, 255).expect("ascending font palette range");
        for selector in 9..=15 {
            let index = usize::from(selector - 9);
            let path = font_resource(selector).expect("checked registered selector");
            let prepared = directory
                .get(path)
                .ok_or_else(|| format!("The sprite archive is missing {path}."))
                .and_then(|entry| {
                    if entry.data.len() > MAX_FONT_STYLE_BYTES {
                        return Err("Font style exceeds four MiB.".to_owned());
                    }
                    FontInkStyle::parse(entry.data, &mut palette)
                });
            match prepared {
                Ok(style) => result.styles[index] = Some(style),
                Err(error) => {
                    result.diagnostics[index] = Some(format!(
                        "Original team font palette {path} is unavailable: {error}"
                    ))
                }
            }
        }
        result
    }
    pub(in crate::hotseat_match) fn style(&self, selector: u8) -> Option<&FontInkStyle> {
        self.styles
            .get(usize::from(selector.checked_sub(9)?))?
            .as_ref()
    }
    pub(in crate::hotseat_match) fn diagnostic(&self, selector: u8) -> Option<&str> {
        self.diagnostics
            .get(usize::from(selector.checked_sub(9)?))?
            .as_deref()
    }
}
