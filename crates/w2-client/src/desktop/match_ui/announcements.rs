//! Original428340 queued announcements and409330 pre-action banner painting.
//! The caller supplies committed observations and source bytes. This module
//! owns no caption ring, countdown, presentation counter or replay envelope.
use super::{BitmapFont, TextCacheStyle, layout::MatchLayout, palette};
use w2_sim::fixed_word::fixed_mul;
use w2_ui::{self as ui, Color32, Rect};

const INITIAL_SELECTOR: u8 = 23;
const CAPTION_BYTES: usize = 80;
const BANNER_BYTES: usize = 512;

mod round_clock;
mod text;
pub(crate) use round_clock::{paint_round_text_with_colours, round_text};
pub(crate) use text::{PreparedPreActionSuffix, format_pre_action};

///Borrowed42d/428410 observation. The replay owner supplies its existing
///42865010c word; neither a synthetic clock nor another fade is introduced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Announcement<'a> {
    pub(crate) selector: u32,
    pub(crate) text: &'a [u8],
    pub(crate) phase_12c: u32,
    pub(crate) fraction_134: i32,
    pub(crate) vertical_10c: i32,
}

///409330 receives bytes formatted with the checked4700c0%s : %d %s.
///The admitted GAME profile supplies checked suffix bytes. The observed English
///normal profile is explicit; the initial pointer alone proves no localization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreActionBanner<'a> {
    pub(crate) raw_team: u32,
    pub(crate) remaining_a8: i32,
    pub(crate) outer_counter_9dd8: i32,
    pub(crate) text: &'a [u8],
}

impl PreActionBanner<'_> {
    ///40936c..409378: narrowed ADD999 precedes signed IDIV1000.
    pub(crate) fn seconds(self) -> i32 {
        self.remaining_a8.wrapping_add(999) / 1000
    }

    fn selector(self) -> Result<u8, &'static str> {
        if !(1..=6).contains(&self.raw_team) {
            return Err("The pre-action banner has no supported physical team.");
        }
        //40934e..409363 uses signed division, not a u32 counter or wall time.
        // Reduce flashing holds the first colour instead of alternating.
        Ok(
            if crate::comfort_flag::flashing_reduced() || (self.outer_counter_9dd8 / 25) & 1 == 0 {
                INITIAL_SELECTOR
            } else {
                self.raw_team as u8 + 16
            },
        )
    }
}

fn bounded_text(text: &[u8], maximum: usize) -> Result<&[u8], &'static str> {
    let length = text[..text.len().min(maximum + 1)]
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(text.len());
    if length > maximum {
        return Err("The original announcement text exceeds its source bound.");
    }
    Ok(&text[..length])
}

fn source_scale(viewport: Rect, source_extent: [i32; 2]) -> Result<f32, &'static str> {
    if !viewport.is_positive()
        || !viewport.is_finite()
        || source_extent
            .iter()
            .any(|extent| !(1..=4096).contains(extent))
        || source_extent[1] != 480
    {
        return Err("The original announcement surface is invalid.");
    }
    //The host owns integer pixels-per-point and anchors the original
    //640x480 packet reference at the real top/centre; it does not fit that
    //reference again or claim a new dynamic-height original packet producer.
    Ok(MatchLayout::new(viewport).source_scale())
}

fn caption_position(snapshot: Announcement<'_>, source_height: i32) -> [i32; 2] {
    //428367..428387 shifts before signed halving.4023fc remains the shared
    //full-product fixed multiply; every following operation narrows as x86.
    let y = fixed_mul(24 << 16, snapshot.fraction_134)
        .wrapping_sub(source_height.wrapping_shl(16) / 2)
        .wrapping_add(snapshot.vertical_10c.wrapping_shl(2).wrapping_mul(5))
        .wrapping_sub(8 << 16);
    [0, y]
}

fn banner_position(source_height: i32) -> [i32; 2] {
    //4093e9..4093f6 halves the integer height BEFORE shifting the difference.
    [0, 64_i32.wrapping_sub(source_height / 2).wrapping_shl(16)]
}

struct CachedText<'a> {
    selector: u8,
    text: &'a [u8],
    position: [i32; 2],
    width: i32,
    semantic_id: &'static str,
    semantic_owner: u32,
    semantic_fallback: &'static str,
    /// A live label that stays the same while the visible text counts
    /// ; the counting text becomes the description instead.
    stable_label: Option<String>,
}

fn paint_cached<'a>(
    ui: &ui::Ui,
    viewport: Rect,
    source_extent: [i32; 2],
    text: CachedText<'_>,
    font: &impl Fn(u8) -> Option<&'a BitmapFont>,
    map_colour: &dyn Fn([u8; 3]) -> [u8; 3],
) -> Result<Rect, &'static str> {
    let scale = source_scale(viewport, source_extent)?;
    let initial =
        font(INITIAL_SELECTOR).ok_or("Original announcement initial font23 is unavailable.")?;
    let selected =
        font(text.selector).ok_or("The selected original announcement font is unavailable.")?;
    //4269d0 root46c and4072c0 team144 retain their initial23-face height+1.
    //Later45b8d0 selector changes affect glyphs, not that allocated height.
    let height = initial.layout(b" ", [0, 0])?.height.wrapping_add(1);
    //MatchLayout's reference centre is (real viewport centre x, top+240).
    //Using viewport.center() here would move the unchanged480-height packets
    //down on a taller logical surface. Width alone expands the Root cache.
    let centre = MatchLayout::new(viewport).bounds.center()
        + ui::vec2(
            super::compositor::screen_bitmap_delta(text.position[0], 0) as f32,
            super::compositor::screen_bitmap_delta(text.position[1], 0) as f32,
        ) * scale;
    let colours = selected
        .colours()
        .iter()
        .copied()
        .map(map_colour)
        .collect::<Vec<_>>();
    let colour = |value: Color32| {
        let [r, g, b, _] = value.to_array();
        let [r, g, b] = map_colour([r, g, b]);
        Color32::from_rgb(r, g, b)
    };
    let rect = selected.paint_cached_with_colours(
        &ui.painter()
            .with_clip_rect(viewport.intersect(ui.clip_rect())),
        text.selector,
        text.text,
        centre,
        scale,
        (
            TextCacheStyle {
                limits: [text.width, height],
                background: Some(colour(palette::BACKGROUND)),
                border: Some(colour(palette::BORDER)),
            },
            &colours,
        ),
    )?;
    let response = ui.interact(
        rect,
        ui.id().with((text.semantic_id, text.semantic_owner)),
        ui::Sense::hover(),
    );
    // ASCII has an unambiguous textual equivalent. Other source bytes stay
    //opaque until the font/charset owner supplies their verified translation.
    let description = if text.text.is_ascii() {
        std::str::from_utf8(text.text).unwrap_or(text.semantic_fallback)
    } else {
        text.semantic_fallback
    };
    let label = text.stable_label.as_deref().unwrap_or(description);
    response.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, label));
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(label);
        if text.stable_label.is_some() {
            node.set_description(description);
        }
        node.set_live(ui::accesskit::Live::Polite);
        node.set_live_atomic();
    });
    Ok(rect)
}

///Call exactly at the existing sorted Draw::Root(Caption) admission, not as an
///additional HUD overlay. phase12c is the guard even when fraction134 is zero.
///source_extent is [actual viewport point width,480]: height remains the
///original packet reference under the top-centre placement policy.
pub(crate) fn paint_announcement<'a>(
    ui: &ui::Ui,
    viewport: Rect,
    source_extent: [i32; 2],
    snapshot: Announcement<'_>,
    font: impl Fn(u8) -> Option<&'a BitmapFont>,
    map_colour: &dyn Fn([u8; 3]) -> [u8; 3],
) -> Result<Option<Rect>, &'static str> {
    if snapshot.phase_12c == 0 {
        return Ok(None);
    }
    let selector = u8::try_from(snapshot.selector)
        .ok()
        .filter(|selector| (17..=23).contains(selector))
        .ok_or("The original announcement selector is outside the supported17..23 roles.")?;
    let text = bounded_text(snapshot.text, CAPTION_BYTES)?;
    paint_cached(
        ui,
        viewport,
        source_extent,
        CachedText {
            selector,
            text,
            position: caption_position(snapshot, source_extent[1]),
            width: source_extent[0],
            semantic_id: "original-queued-announcement",
            semantic_owner: 0,
            semantic_fallback: "Game announcement",
            stable_label: None,
        },
        &font,
        map_colour,
    )
    .map(Some)
}

///Separate409330 pre-action surface. A zeroA8 paints nothing; neither the
///ordinary turn clock nor a phase description can substitute for this owner.
pub(crate) fn paint_pre_action_banner<'a>(
    ui: &ui::Ui,
    viewport: Rect,
    source_extent: [i32; 2],
    snapshot: PreActionBanner<'_>,
    font: impl Fn(u8) -> Option<&'a BitmapFont>,
    map_colour: &dyn Fn([u8; 3]) -> [u8; 3],
) -> Result<Option<Rect>, &'static str> {
    if snapshot.remaining_a8 == 0 {
        return Ok(None);
    }
    let selector = snapshot.selector()?;
    let text = bounded_text(snapshot.text, BANNER_BYTES)?;
    paint_cached(
        ui,
        viewport,
        source_extent,
        CachedText {
            selector,
            text,
            position: banner_position(source_extent[1]),
            width: 480,
            semantic_id: "original-pre-action-banner",
            semantic_owner: snapshot.raw_team,
            semantic_fallback: "Pre-action countdown",
            stable_label: Some(stable_banner_label(text)),
        },
        &font,
        map_colour,
    )
    .map(Some)
}

/// The banner's live label without its per-second count: announced
/// once when the countdown appears, not every second. The visible text and
/// the node description keep the count.
fn stable_banner_label(text: &[u8]) -> String {
    let name = text
        .windows(3)
        .position(|window| window == b" : ")
        .map_or(text, |end| &text[..end]);
    match std::str::from_utf8(name) {
        Ok(name) if name.is_ascii() && !name.is_empty() => format!("{name} : get ready"),
        _ => "Pre-action countdown".to_owned(),
    }
}

///View diagnostics live outside the original bitmap canvas. A missing role or
///unit resource never becomes a host-font banner or a gameplay fault.
fn diagnostic_id() -> ui::Id {
    ui::Id::new("original-announcement-diagnostic")
}

pub(crate) fn begin_announcement_frame(ctx: &ui::Context) {
    ctx.data_mut(|data| data.insert_temp(diagnostic_id(), String::new()));
}

pub(crate) fn announcement_diagnostic(ctx: &ui::Context) -> Option<String> {
    ctx.data(|data| data.get_temp::<String>(diagnostic_id()))
        .filter(|text| !text.is_empty())
}

pub(crate) fn record_announcement_diagnostic(ctx: &ui::Context, reason: &str) {
    if announcement_diagnostic(ctx).is_none() {
        let bounded: String = reason.chars().take(320).collect();
        ctx.data_mut(|data| data.insert_temp(diagnostic_id(), bounded));
    }
}
