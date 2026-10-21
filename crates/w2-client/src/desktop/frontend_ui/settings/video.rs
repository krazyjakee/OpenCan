//! Captured dialog195 selection; runtime/persistence use the existing host bridge.

pub(in crate::desktop) mod display;
mod preferences;

pub(in crate::desktop) mod store;

/// English fallbacks for string ids 2002..2007 when resources are absent.
pub(super) const LEVELS: [&str; 6] = [
    "Simple detail.",
    "Additional water layers.",
    "Coloured sky.",
    "Gradient sky.",
    "Additional animation.",
    "Full, including parallax background.",
];

pub(super) const SELECTION_SCOPE: &str = "Video detail applies to normal match presentation.";

/// Control1122 is an enabled automatic checkbox in the captured page. Its
/// consumer is the v1.01 incoming multiplayer chat filter.
pub(super) const CENSOR_SCOPE: &str =
    "Filters other players' multiplayer chat messages with the installation's word list.";

pub(super) struct VideoSettings {
    pub(super) detail: u8,
    pub(super) censor: bool,
    pub(super) message: String,
}

impl Default for VideoSettings {
    fn default() -> Self {
        // 487e04 pushes3 as the original missing-profile fallback.
        Self {
            detail: 3,
            censor: true,
            message: SELECTION_SCOPE.to_owned(),
        }
    }
}

impl VideoSettings {
    pub(super) fn status(&self) -> &str {
        &self.message
    }
}
