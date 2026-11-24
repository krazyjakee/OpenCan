//! Checked frontend dialog roles, separate from the original bitmap HUD fonts.
//! A selected OS face does not establish original GDI control metrics.
use super::ui;
use std::sync::OnceLock;

const MAX_DIAGNOSTIC_BYTES: usize = 512;
const MODERN_FALLBACK_HEIGHT: f32 = 12.0;
const REQUEST: ui::FontRequest<'static> = ui::FontRequest {
    name: "MS Sans Serif",
    bold: false,
    italic: false,
    charset: 0,
    half_points: 16,
};
const SETUP_HEADING_REQUEST: ui::FontRequest<'static> = ui::FontRequest {
    bold: true,
    ..REQUEST
};

/// The Setup footer's observed request: "System", height 16, weight 700.
/// That is the Windows System raster face at 10 pt.
const SETUP_FOOTER_REQUEST: ui::FontRequest<'static> = ui::FontRequest {
    name: "System",
    bold: true,
    italic: false,
    charset: 0,
    half_points: 20,
};

#[derive(Clone, Debug)]
struct DialogFontProfile {
    font_id: ui::FontId,
    diagnostic: Option<String>,
}

impl DialogFontProfile {
    fn from_resolution(
        result: Result<ui::FrontendFontResolution, ui::FontResolutionError>,
    ) -> Self {
        match result {
            Ok(resolution) => Self {
                // The resolver already normalized this actual face's height/em.
                // Preserve its complete named ID, including size and charset.
                font_id: resolution.font_id,
                diagnostic: resolution.diagnostic.map(bounded_diagnostic),
            },
            Err(error) => Self {
                font_id: ui::FontId::proportional(MODERN_FALLBACK_HEIGHT),
                diagnostic: Some(bounded_diagnostic(format!(
                    "Frontend MS Sans Serif 8 uses the modern frontend fallback at height 12; original control metrics remain unverified. Resolver error: {error}"
                ))),
            },
        }
    }
}

pub(in crate::desktop) fn bounded_diagnostic(mut text: String) -> String {
    if text.len() > MAX_DIAGNOSTIC_BYTES {
        let mut end = MAX_DIAGNOSTIC_BYTES - 3;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("...");
    }
    text
}

fn profile() -> &'static DialogFontProfile {
    static PROFILE: OnceLock<DialogFontProfile> = OnceLock::new();
    PROFILE.get_or_init(|| DialogFontProfile::from_resolution(ui::resolve_frontend_font(REQUEST)))
}

/// Body, Button and their explicit frontend painter calls share this full ID.
/// Never rebuild it from the em size or adjust advances to fit reference ink.
pub(in crate::desktop) fn font_id() -> ui::FontId {
    profile().font_id.clone()
}

/// Only the selected Setup headings/labels have the observed weight-700 role.
/// Ordinary controls retain their independent regular dialog request.
pub(in crate::desktop) fn setup_heading_font_id() -> ui::FontId {
    static PROFILE: OnceLock<DialogFontProfile> = OnceLock::new();
    PROFILE
        .get_or_init(|| {
            DialogFontProfile::from_resolution(ui::resolve_frontend_font(SETUP_HEADING_REQUEST))
        })
        .font_id
        .clone()
}

/// The Setup speech footer's System role; without `vgasys.fon` the resolver
/// supplies its documented outline substitute.
pub(in crate::desktop) fn setup_footer_font_id() -> ui::FontId {
    static PROFILE: OnceLock<DialogFontProfile> = OnceLock::new();
    PROFILE
        .get_or_init(|| {
            DialogFontProfile::from_resolution(ui::resolve_frontend_font(SETUP_FOOTER_REQUEST))
        })
        .font_id
        .clone()
}

/// Retained once per installed process profile; substitution and resolution
/// failure remain explicit instead of becoming an unreported generic font.
pub(in crate::desktop) fn diagnostic() -> Option<&'static str> {
    profile().diagnostic.as_deref()
}

/// The existing modern Settings status owner places this outside the original
/// canvas. No original dialog row, input handler or widget scope is introduced.
pub(in crate::desktop) fn diagnostic_status(ui: &mut ui::Ui) -> Option<ui::Response> {
    let selected = ui
        .ctx()
        .data(|data| {
            data.get_temp::<Option<String>>(ui::Id::new("original-template-font-diagnostic"))
        })
        .flatten();
    selected
        .as_deref()
        .or(diagnostic())
        .map(|message| super::status(ui, message))
}

#[derive(Clone, Default)]
struct TemplateFonts(Vec<(crate::frontend_menu::DialogFont, DialogFontProfile)>);

/// Child Uis inherit this original dialog declaration. A parent or sibling's
/// style remains untouched; modern tools restore the Context styles as before.
pub(in crate::desktop) fn current(ui: &ui::Ui) -> ui::FontId {
    ui.style().override_font_id.clone().unwrap_or_else(font_id)
}

pub(in crate::desktop) fn template_font(
    ui: &mut ui::Ui,
    declaration: Option<&crate::frontend_menu::DialogFont>,
) {
    let selected = if let Some(font) = declaration {
        let key = ui::Id::new("original-template-fonts");
        let cached = ui
            .ctx()
            .data(|data| data.get_temp::<TemplateFonts>(key))
            .unwrap_or_default();
        if let Some((_, selected)) = cached.0.iter().find(|(request, _)| request == font) {
            selected.clone()
        } else {
            // DEFAULT_CHARSET1 selects the same checked ANSI role as0.
            let charset = font.charset.filter(|charset| *charset != 1).unwrap_or(0);
            let selected =
                DialogFontProfile::from_resolution(ui::resolve_frontend_font(ui::FontRequest {
                    name: &font.typeface,
                    bold: font.weight.is_some_and(|weight| weight >= 600),
                    italic: font.italic == Some(1),
                    charset,
                    half_points: font.point_size * 2,
                }));
            ui.ctx().data_mut(|data| {
                let mut cache = cached;
                // Resource declarations are bounded, and unusual supplied
                // declarations cannot grow the process cache indefinitely.
                if cache.0.len() == 16 {
                    cache.0.remove(0);
                }
                cache.0.push((font.clone(), selected.clone()));
                data.insert_temp(key, cache);
            });
            selected
        }
    } else {
        profile().clone()
    };
    ui.style_mut().override_font_id = Some(selected.font_id);
    // Preserve a readable diagnostic through the existing resource status path.
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            ui::Id::new("original-template-font-diagnostic"),
            selected.diagnostic,
        )
    });
}
