//! Native shell composition.
//!
//! Composes navigation, external data access and the supported hotseat runtime.

pub mod action_replay;
pub mod airborne_preview;
mod airborne_services;
pub mod bank_catalogue;
pub mod bank_library;
pub mod cue_audio;
mod data_detection;
mod data_health;
mod editor_history;
pub mod fixed_step;
pub mod frontend_cd;
pub mod frontend_menu;
pub mod hotseat_match;
pub mod indexed_preview;
pub mod interpolation;
pub mod language;
pub mod legacy_inspection;
pub mod match_scene;
pub mod menu_art;
pub mod missions;
pub mod network_chat;
pub mod network_discovery;
pub mod network_lan;
pub mod network_lobby;
pub mod network_replay;
pub mod network_session;
pub mod network_transport;
pub mod option_editor;
pub mod preview;
pub mod preview_preferences;
pub mod profile_store;
pub mod resource_identity;
pub mod round_series;
mod scene_atlas;
mod scene_batch;
mod scene_detail;
pub mod scene_placement;
pub mod scheme_library;
pub mod scheme_support;
pub mod setup_import;
pub mod shell;
pub mod source;
pub mod sprite_preview;
pub mod team_import;
pub mod team_library;
pub mod terrain_editor;
pub mod terrain_generation;
pub mod terrain_source;
pub mod viewer;
pub mod walk_preview;
pub mod weapon_editor;
pub mod world_pointer;

pub mod desktop;

mod comfort_flag;
#[cfg(test)]
mod test_support;
mod ui_display;

/// Turns a failure into its display text, the client's user-facing error form.
pub(crate) trait StringErr<T> {
    fn string_err(self) -> Result<T, String>;
}

impl<T, E: std::fmt::Display> StringErr<T> for Result<T, E> {
    fn string_err(self) -> Result<T, String> {
        self.map_err(|error| error.to_string())
    }
}
