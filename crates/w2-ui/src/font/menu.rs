//! The two faces the modern menu asks for by role: a heavy rounded display
//! face (**Lilita One**) for titles and a sturdy body face (**Nunito**) for
//! everything else.
//!
//! Both SIL OFL-1.1 fonts are embedded directly so the modern menu renders as
//! designed on Linux, Windows and macOS and a built-in fallback face is always
//! available even when no system fonts are installed.
use crate::{FontFamily, FontId};
use ab_glyph::FontArc;
use std::sync::OnceLock;

const PREFIX: &str = "menu:";
const DISPLAY_BYTES: &[u8] = include_bytes!("bundled/LilitaOne-Regular.ttf");
const BODY_BYTES: &[u8] = include_bytes!("bundled/Nunito-ExtraBold.ttf");

/// What a piece of menu text is for.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MenuFont {
    /// Titles, buttons and big numbers.
    Display,
    /// Labels, values and running text.
    Body,
}

impl MenuFont {
    const fn key(self) -> &'static str {
        match self {
            Self::Display => "menu:display",
            Self::Body => "menu:body",
        }
    }

    /// A font id for this role at `size` points.
    pub fn id(self, size: f32) -> FontId {
        FontId {
            size,
            family: FontFamily::Name(self.key().into()),
        }
    }
}

struct Faces {
    display: FontArc,
    body: FontArc,
}

static FACES: OnceLock<Faces> = OnceLock::new();

fn faces() -> &'static Faces {
    FACES.get_or_init(|| Faces {
        display: FontArc::try_from_slice(DISPLAY_BYTES)
            .expect("bundled Lilita One TTF must be valid"),
        body: FontArc::try_from_slice(BODY_BYTES).expect("bundled Nunito TTF must be valid"),
    })
}

/// Built-in body face, also used as a guaranteed fallback when no OS font is
/// installed.
pub(crate) fn bundled_body() -> &'static FontArc {
    &faces().body
}

pub(crate) fn font_for(id: &FontId) -> Option<&'static FontArc> {
    let FontFamily::Name(name) = &id.family else {
        return None;
    };
    let faces = faces();
    match name.strip_prefix(PREFIX)? {
        "display" => Some(&faces.display),
        "body" => Some(&faces.body),
        _ => None,
    }
}

/// Whether `id` names a menu role.
pub(crate) fn is_menu(id: &FontId) -> bool {
    matches!(&id.family, FontFamily::Name(name) if name.starts_with(PREFIX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ab_glyph::{Font, ScaleFont};

    #[test]
    fn bundled_menu_fonts_resolve_and_map_common_glyphs() {
        let display = font_for(&MenuFont::Display.id(28.0)).expect("display face");
        let body = font_for(&MenuFont::Body.id(16.0)).expect("body face");
        assert!(!std::ptr::eq(display, body));
        for ch in ['A', 'z', '0', '9', '!', '?', '.', '-'] {
            assert_ne!(display.glyph_id(ch).0, 0, "Lilita One missing {ch:?}");
            assert_ne!(body.glyph_id(ch).0, 0, "Nunito missing {ch:?}");
        }
        assert!(display.as_scaled(28.0).h_advance(display.glyph_id('W')) > 0.0);
        assert!(body.as_scaled(16.0).h_advance(body.glyph_id('W')) > 0.0);
    }
}
