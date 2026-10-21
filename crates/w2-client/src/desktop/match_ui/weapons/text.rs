//! Proved bitmap selectors over retained runtime resources. Missing roles,
//! unsupported text have explicit modern fallbacks. Exact47f950 is%s(%d).
//! No font source is read or decoded by this consumer.
use super::{HotseatRuntime, paint};
use w2_ui::{self as ui, Painter, Rect};

const MAX_TEXT_BYTES: usize = 512;
const MAX_DIAGNOSTIC_CHARS: usize = 320;

fn diagnostic_id() -> ui::Id {
    ui::Id::new("compact-weapon-palette-diagnostic")
}

pub(super) fn begin_frame(ctx: &ui::Context) {
    ctx.data_mut(|data| data.insert_temp(diagnostic_id(), String::new()));
}

pub(super) fn diagnostic(ctx: &ui::Context) -> Option<String> {
    ctx.data(|data| data.get_temp::<String>(diagnostic_id()))
        .filter(|text| !text.is_empty())
}

fn remember(ctx: &ui::Context, reason: &str) {
    if diagnostic(ctx).is_none() {
        let bounded: String = reason.chars().take(MAX_DIAGNOSTIC_CHARS).collect();
        ctx.data_mut(|data| data.insert_temp(diagnostic_id(), bounded));
    }
}

///The caller supplies actual caption/delay data, never fabricated stock or a
///guessed font. Selectors7/8/9/15 are the checked453db0/453fe0 call arguments.
pub(super) fn paint_prepared_text(
    runtime: Option<&dyn HotseatRuntime>,
    painter: &Painter,
    rect: Rect,
    text: &str,
    role: paint::TextRole,
    scale: f32,
) {
    let prepared = prepare_text(text, role);
    let result = prepared
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|prepared| {
            runtime
                .ok_or_else(|| "Original palette font runtime unavailable.".to_owned())?
                .paint_weapon_palette_text(
                    painter,
                    prepared.selector,
                    &prepared.bytes,
                    rect.min,
                    scale,
                )
                .map(|_| ())
        });
    if let Err(reason) = result {
        remember(
            painter.ctx(),
            &format!("Weapon palette uses a readable modern fallback: {reason}"),
        );
        let display = prepared
            .as_ref()
            .map_or(text, |prepared| prepared.display.as_ref());
        paint::readable_modern_text(painter, rect, display, role, scale);
    }
}

struct PreparedText<'a> {
    selector: u8,
    bytes: Vec<u8>,
    display: std::borrow::Cow<'a, str>,
}

fn prepare_text(text: &str, role: paint::TextRole) -> Result<PreparedText<'_>, String> {
    if text.len() > MAX_TEXT_BYTES * 4 || text.contains('\0') {
        return Err("Caption exceeds the bounded original byte-text contract.".to_owned());
    }
    let selector = role.original_selector().ok_or_else(|| match role {
        paint::TextRole::MissingIcon => {
            "Original icon unavailable; '?' is a modern fallback.".to_owned()
        }
        _ => {
            "Actual palette delay is unavailable; no original caption role was assumed.".to_owned()
        }
    })?;
    //Independently NUL-bounded47f950 literal is%s(%d), with no extra space.
    //The signed%d argument is the exact observed415cf0 word, never a timer.
    let display = match role {
        paint::TextRole::Caption { delay: Some(delay) } if delay != 0 => {
            std::borrow::Cow::Owned(format!("{text}({delay})"))
        }
        _ => std::borrow::Cow::Borrowed(text),
    };
    let bytes = w2_formats::legacy_text::encode_windows1252(&display)
        .map_err(|error| format!("Caption cannot use original byte text: {error:?}"))?;
    if bytes.len() > MAX_TEXT_BYTES {
        return Err("Caption exceeds the bounded original byte-text contract.".to_owned());
    }
    Ok(PreparedText {
        selector,
        bytes,
        display,
    })
}
