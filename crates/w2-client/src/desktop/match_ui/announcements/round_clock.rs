//!43a6c7..43a7a6 round row. Numeric bytes, guard and cache only; the
//!existing caller owns the admitted timer, position, font lifetime and palette.
use super::super::{BitmapFont, ClockState, TextCacheStyle};
use w2_ui::{Painter, Pos2, Rect};

///The complete479b78 C format is %02d:%02d. Both IDIV operations are signed;
///width2 is a minimum including sign, not a clamp or unsigned turn formatter.
pub(crate) fn round_text(milliseconds: i32) -> String {
    let seconds = milliseconds.wrapping_add(999) / 1000;
    let minutes = seconds / 60;
    let remainder = seconds % 60;
    format!("{minutes:02}:{remainder:02}")
}

fn selector(state: ClockState, milliseconds: i32) -> Result<Option<u8>, &'static str> {
    if state.milliseconds().is_none() {
        return Ok(None);
    }
    if milliseconds == 0 {
        return Ok(Some(9));
    }
    //The same43a714..43a763 conjunction as the turn row. Keep a known false
    //term decisive even when another committed operand is unavailable. Do not
    //borrow the turn selector: its separate zero/250ms flash branches differ.
    let controls = state.controls;
    let terms = [
        controls.controls_ended.map(|word| word == 0),
        controls.shooting_acknowledgement.map(|word| word == 0),
        controls.retreat_countdown.map(|word| word == 0),
        controls.current_actor.map(|actor| actor[0] != 0),
        controls.input_block.map(|word| word == 0),
        controls.roster_guard.map(|word| word == 0),
    ];
    if terms.contains(&Some(false)) {
        Ok(Some(16))
    } else if terms.iter().all(|term| *term == Some(true)) {
        Ok(Some(15))
    } else {
        Err("Original nonzero round-clock font needs an unavailable committed controller operand.")
    }
}

pub(crate) fn paint_round_text_with_colours<'a>(
    painter: &Painter,
    state: ClockState,
    milliseconds: i32,
    center: Pos2,
    scale: f32,
    font: &impl Fn(u8) -> Option<&'a BitmapFont>,
    map_colour: &dyn Fn([u8; 3]) -> [u8; 3],
) -> Result<Rect, String> {
    let selected = selector(state, milliseconds)
        .map_err(str::to_owned)?
        .ok_or("No accepted attribution owner supplies an original round clock.")?;
    let face = font(selected).ok_or("The selected original round-clock font is unavailable.")?;
    //438b50 constructs544 with selector15 and width64.45b8a0 changes the
    //selected font, preserving that initial face height+1 and allocated width.
    let initial = font(15).ok_or("Original initial round-clock font15 is unavailable.")?;
    let height = initial
        .layout(b" ", [0, 0])
        .map_err(str::to_owned)?
        .height
        .wrapping_add(1);
    let colours: Vec<_> = face.colours().iter().copied().map(map_colour).collect();
    face.paint_cached_with_colours(
        painter,
        selected,
        round_text(milliseconds).as_bytes(),
        center,
        scale,
        (
            TextCacheStyle {
                limits: [64, height],
                background: None,
                border: None,
            },
            &colours,
        ),
    )
    .map_err(str::to_owned)
}
