//! Ordinary match HUD and Results composition. All values are observations of
//! the existing match owner; painting never advances a clock, RNG or actor.
//!
//! The first baseline follows the saved 1024x768 match and 638x431 Results
//! captures. Missing bitmap typography/icon bindings remain explicit gaps;
//! the readable text fallback does not establish original visual parity.

mod announcements;
mod clock;
mod compositor;
mod events;
mod glyphs;
mod health_bar;
mod hud;
mod layout;
mod menu;
mod normal;
mod palette;
mod replay_overlay;
mod resources;
mod results;
mod weapons;
mod wind;

pub(crate) use clock::{ClockControls, ClockState};
pub(super) use events::CaptionLog;
pub(crate) use events::{CaptionEvent, CaptionOrigin, GameplayNotice, project_gameplay_notices};
pub(crate) use glyphs::{BitmapFont, FontGlyph, TextCacheStyle, paint_name_health};
pub(crate) use hud::{HudFrame, HudPresentation, HudTeamRow, WindDirection, paint_hud_at};
pub(super) use menu::{
    MatchMenuCommand, MatchMenuRequest, close_match_menu, match_menu, match_menu_is_open,
    match_menu_marker, set_match_menu_open, take_match_menu_cue,
};
pub(crate) use normal::observe_normal;
pub(crate) use replay_overlay::{ReplayOverlay, ReplaySubmission};
pub(crate) use resources::MatchUiArt;
pub(super) use results::{
    BetweenRoundView, ResultsCommand, ResultsOwner, ResultsRequest, ResultsView,
    finish_results_request, rematch_seed, request_results, results_controls, results_details,
    results_progress, take_between_round_cue,
};
pub(super) use weapons::{
    weapon_palette, weapon_palette_at, weapon_palette_diagnostic, weapon_palette_panel_at,
};
pub(crate) use wind::WindGaugeSnapshot;

pub(crate) use clock::ClockMotion;

pub(crate) use announcements::{
    Announcement, PreActionBanner, PreparedPreActionSuffix, announcement_diagnostic,
    begin_announcement_frame, format_pre_action, paint_announcement, paint_pre_action_banner,
    record_announcement_diagnostic,
};
