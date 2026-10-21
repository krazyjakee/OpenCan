//! Portable help for the supported client. No original WinHelp filename/topic
//! producer is bound; supplied About notes retain their existing Credits reader.
use w2_assets::{AssetInfo, NativeDirectory};

pub const ORIGINAL_HELP_DIAGNOSTIC: &str = "Original context Help is unavailable: its game-owned filename and topic route have not been recovered.";
pub const CLIENT_GUIDE: &str = "Choose your original data folder in Settings. Play opens the retained local setup. Choose human teams, terrain and compatible rules, then Start match. Missing or unsupported data keeps Setup available with a diagnostic.\n\nUse Tab and Shift+Tab to move through controls, Enter or Space to activate, and Escape to return. A controller uses its menu navigation and confirm/back controls. Settings shows the current gameplay bindings; remapped controls take precedence over defaults.\n\nThe selected terrain thumbnail regenerates from its retained type preference. Right click, F2 or Shift+F10 opens Terrain editor. Apply commits a prepared terrain; Cancel retains the selected landscape.\n\nDuring a match, Escape opens the match menu. Its Sudden death, Draw and Quit choices require confirmation. No returns to the menu. After a result, rematch prepares a fresh match from the retained setup.\n\nSupplied notes opens the original Credits document through the same read-only reader. It may contain patch notes rather than a manual. Original context Help and PDF rendering remain unavailable.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotesAvailability {
    Available(AssetInfo),
    Missing,
    Oversized(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpResources {
    pub notes: NotesAvailability,
    /// Presence only. A PDF is never parsed or passed to an external viewer.
    pub manual: Option<AssetInfo>,
}

impl HelpResources {
    pub fn inspect(source: &NativeDirectory) -> Self {
        let notes = match source.info(super::document::ABOUT_PATH) {
            Ok(info) if info.bytes <= super::document::MAX_DOCUMENT_BYTES as u64 => {
                NotesAvailability::Available(info.clone())
            }
            Ok(info) => NotesAvailability::Oversized(info.bytes),
            Err(_) => NotesAvailability::Missing,
        };
        Self {
            notes,
            manual: source.info("manual.pdf").ok().cloned(),
        }
    }
}
