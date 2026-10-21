//!43a500 formats its authoritative timer input after ADD999, signed IDIV1000.
//!No independent countdown, elapsed sample, saturation or rendering update.

///Preserve the exact narrowed add before signed truncating division. For
///negative/overflow-shaped inputs this is deliberately not mathematical ceil.
pub(super) fn seconds(milliseconds: i32) -> i32 {
    milliseconds.wrapping_add(999) / 1000
}

///403ca0 uses unsigned DIV10 and never emits a minus sign. Preserve the
///entire result word from43a500, including negative/overflow-shaped inputs.
pub(super) fn text(milliseconds: i32) -> String {
    (seconds(milliseconds) as u32).to_string()
}

//The checked round formatter/cache shares the same prepared bitmap owner.
pub(super) use super::announcements::{paint_round_text_with_colours, round_text};

mod state;
pub(crate) use state::{ClockControls, ClockState};

pub(super) fn paint_text_with_colours(
    painter: &w2_ui::Painter,
    state: ClockState,
    center: w2_ui::Pos2,
    scale: f32,
    art: &super::MatchUiArt,
    map_colour: &dyn Fn([u8; 3]) -> [u8; 3],
) -> Result<w2_ui::Rect, String> {
    let selector = state
        .selector()
        .map_err(str::to_owned)?
        .ok_or("No accepted attribution owner supplies an original clock.")?;
    let font = art.clock_font(selector).ok_or_else(|| {
        art.clock_font_diagnostic(selector)
            .unwrap_or("The selected original clock font is unavailable.")
            .to_owned()
    })?;
    //438b50 constructs the cache with selector25 and width64. Its height
    //stays that initial face height+1 even if45b8a0 later selects24/26/27.
    let initial = art.clock_font(25).ok_or_else(|| {
        art.clock_font_diagnostic(25)
            .unwrap_or("Original initial clock-cache font is unavailable.")
            .to_owned()
    })?;
    let height = initial
        .layout(b" ", [0, 0])
        .map_err(str::to_owned)?
        .height
        .wrapping_add(1);
    let colours: Vec<_> = font.colours().iter().copied().map(map_colour).collect();
    font.paint_cached_with_colours(
        painter,
        selector,
        text(state.milliseconds).as_bytes(),
        center,
        scale,
        (
            super::TextCacheStyle {
                limits: [64, height],
                background: None,
                border: None,
            },
            &colours,
        ),
    )
    .map_err(str::to_owned)
}

mod background;
pub(super) use background::paint_with_colours as paint_background_with_colours;

mod motion;
pub(crate) use motion::ClockMotion;
