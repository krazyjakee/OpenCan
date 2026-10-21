//! Checked style projection of the retained original 42b150 font loader.
//!
//! Eight opaque header bytes, a NUL name, an opaque u16, a u16 palette count
//! and byte RGB triples precede the 256-byte character map. Two more words
//! precede glyphs: the signed layout height and a signed glyph count. Each glyph has four u16
//! bounds, then tightly stored width*height source indices. Original surface
//! pitch is not file padding. 42b41c translates those indices through the
//! registry remap whose zero entry is zero and entries1..count are registered.
//!
//! The same bounded read retains glyphs for the recovered 42b4a0 byte-layout
//! consumer. It does not infer a code page, font role, alignment, signature or
//! header-length semantics. Ink-style equality remains equality of ink only.

use crate::desktop::match_ui::{BitmapFont, FontGlyph};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use w2_formats::palette_registry::PaletteRegistry;

pub(in crate::hotseat_match) const MAX_FONT_STYLE_BYTES: usize = 4 * 1024 * 1024;
const MAX_FONT_NAME_BYTES: usize = 32;
const MAX_FONT_GLYPHS: usize = 256;
const MAX_FONT_PIXELS: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct FontInk {
    pub(in crate::hotseat_match) rgb: [u8; 3],
    pub(in crate::hotseat_match) pixels: u32,
}

/// Every colour is associated with checked glyph pixels, not its filename or
/// global palette slot number. Equal registered colours are merged in native
/// first-registration order. No arbitrary single foreground is chosen.
#[derive(Clone, Debug)]
pub(in crate::hotseat_match) struct FontInkStyle {
    inks: Vec<FontInk>,
    bitmap: Arc<BitmapFont>,
}

// Preserve the established ink projection contract: opaque headers/suffixes
// and glyph identity are not new equality/admission gates for an ink style.
impl PartialEq for FontInkStyle {
    fn eq(&self, other: &Self) -> bool {
        self.inks == other.inks
    }
}

impl BitmapFont {
    ///448d80 and the direct448dc0 team registrations both pass the same
    ///archive entry to graphics VM34 with slot1/flag1. Reuse the already
    ///checked42b150 reader and its transactional palette; no second decoder.
    pub(crate) fn decode_source(
        bytes: &[u8],
        registry: &mut PaletteRegistry,
    ) -> Result<Arc<Self>, String> {
        Ok(FontInkStyle::parse(bytes, registry)?.bitmap)
    }
}

impl FontInkStyle {
    /// Pure bounded source reader. Complete validation precedes registration;
    /// failures, including palette exhaustion, retain the caller's registry.
    pub(in crate::hotseat_match) fn parse(
        bytes: &[u8],
        registry: &mut PaletteRegistry,
    ) -> Result<Self, String> {
        let source = source_font(bytes)?;
        let usage = source.usage;
        let mut next = registry.clone();
        let mut remap = [0u8; 256];
        for (ordinal, colour) in source.colours.iter().copied().enumerate() {
            remap[ordinal + 1] = next
                .register(colour.map(u16::from))
                .ok_or("Font palette registration has no free colour slot.")?;
        }
        let mut mapped_usage = [0u32; 256];
        for (index, pixels) in usage.into_iter().enumerate().skip(1) {
            // Usage has already been bounded by MAX_FONT_PIXELS and validated
            // against the source palette count before accessing this remap.
            mapped_usage[usize::from(remap[index])] += pixels;
        }
        let inks = next
            .used_slots()
            .iter()
            .filter_map(|&slot| {
                let pixels = mapped_usage[usize::from(slot)];
                if pixels == 0 {
                    return None;
                }
                // This slot matched or received a zero-extended source RGB byte
                // triplet, so each channel is known to fit in eight bits.
                let rgb = next
                    .slot_rgb(slot)
                    .expect("registered font colour")
                    .map(|c| c as u8);
                Some(FontInk { rgb, pixels })
            })
            .collect();
        let colours = source
            .colours
            .iter()
            .enumerate()
            .map(|(ordinal, _)| {
                next.slot_rgb(remap[ordinal + 1])
                    .expect("registered source font colour")
                    .map(|c| c as u8)
            })
            .collect();
        let bitmap = Arc::new(BitmapFont::prepared(
            source.height,
            source.map,
            colours,
            source.glyphs,
            Sha256::digest(bytes).into(),
        ));
        *registry = next;
        Ok(Self { inks, bitmap })
    }

    pub(in crate::hotseat_match) fn bitmap(&self) -> &BitmapFont {
        &self.bitmap
    }

    pub(in crate::hotseat_match) fn inks(&self) -> &[FontInk] {
        &self.inks
    }

    /// Only a genuinely monochrome observed ink style has one resolved RGB.
    /// A multicolour style remains available in full through inks().
    pub(in crate::hotseat_match) fn single_rgb(&self) -> Option<[u8; 3]> {
        match self.inks.as_slice() {
            [ink] => Some(ink.rgb),
            _ => None,
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(count)
            .ok_or("Font field size overflow.")?;
        let field = self
            .bytes
            .get(self.at..end)
            .ok_or("Font style source is truncated.")?;
        self.at = end;
        Ok(field)
    }
    fn word(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(
            self.take(2)?.try_into().expect("word size"),
        ))
    }
}

struct SourceFont {
    colours: Vec<[u8; 3]>,
    usage: [u32; 256],
    map: [u8; 256],
    height: i16,
    glyphs: Vec<FontGlyph>,
}

fn source_font(bytes: &[u8]) -> Result<SourceFont, String> {
    if bytes.len() > MAX_FONT_STYLE_BYTES {
        return Err("Font style source exceeds four MiB.".to_owned());
    }
    let mut reader = Reader { bytes, at: 0 };
    reader.take(8)?;
    let name = reader
        .bytes
        .get(reader.at..)
        .ok_or("Font name is missing.")?;
    let terminator = name
        .iter()
        .take(MAX_FONT_NAME_BYTES)
        .position(|&b| b == 0)
        .ok_or("Font name needs a NUL within its 32-byte field.")?;
    reader.take(terminator + 1)?;
    reader.word()?; //42b1de opaque word, no guessed flag/colour semantics.
    let count = usize::from(reader.word()?);
    if count > 255 {
        return Err("Font source palette exceeds its 255 nonzero remap entries.".to_owned());
    }
    let colours = reader
        .take(count * 3)?
        .as_chunks::<3>()
        .0
        .iter()
        .map(|rgb| [rgb[0], rgb[1], rgb[2]])
        .collect();
    let map = reader
        .take(256)?
        .try_into()
        .expect("fixed byte character map");
    let height = reader.word()? as i16; //42b4a0 sign-extends wrapper+0 into height-out.
    let glyphs = reader.word()? as i16;
    if glyphs < 0 || glyphs as usize > MAX_FONT_GLYPHS {
        return Err("Font glyph count is outside the bounded 0..256 profile.".to_owned());
    }
    let mut usage = [0u32; 256];
    let mut retained = Vec::with_capacity(glyphs as usize);
    let mut total_pixels = 0usize;
    for _ in 0..glyphs {
        let left = reader.word()?;
        let top = reader.word()?;
        let right = reader.word()?;
        let bottom = reader.word()?;
        let width = usize::from(
            right
                .checked_sub(left)
                .ok_or("Font glyph bounds are reversed.")?,
        );
        let height = usize::from(
            bottom
                .checked_sub(top)
                .ok_or("Font glyph bounds are reversed.")?,
        );
        let pixels = width
            .checked_mul(height)
            .ok_or("Font glyph size overflow.")?;
        total_pixels = total_pixels
            .checked_add(pixels)
            .ok_or("Font pixel count overflow.")?;
        if total_pixels > MAX_FONT_PIXELS {
            return Err("Font glyph pixels exceed one MiB.".to_owned());
        }
        let indices = reader.take(pixels)?;
        for &index in indices {
            if usize::from(index) > count {
                return Err("Font glyph index has no source palette entry.".to_owned());
            }
            //Source zero has no RGB triplet. It is never guessed black or
            //counted as registered ink; no general alpha contract is inferred.
            if index != 0 {
                usage[usize::from(index)] += 1;
            }
        }
        retained.push(FontGlyph {
            bounds: [left, top, right, bottom],
            indices: indices.to_vec(),
        });
    }
    //The original does not require EOF here. A bounded unconsumed suffix is
    //not assigned a new field meaning or interpreted as glyph/palette data.
    Ok(SourceFont {
        colours,
        usage,
        map,
        height,
        glyphs: retained,
    })
}

#[cfg(test)]
pub(in crate::hotseat_match) fn synthetic_font_style_bytes(
    colours: &[[u8; 3]],
    pixels: &[u8],
) -> Vec<u8> {
    assert!(colours.len() <= 255);
    let width = u16::try_from(pixels.len()).expect("bounded synthetic glyph");
    let mut bytes = b"TEST0000Synthetic\0".to_vec();
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes.extend_from_slice(&(colours.len() as u16).to_le_bytes());
    for rgb in colours {
        bytes.extend_from_slice(rgb);
    }
    bytes.extend_from_slice(&[0; 256]);
    for word in [12u16, 1, 0, 0, width, 1] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(pixels);
    bytes
}

impl Eq for FontInkStyle {}
