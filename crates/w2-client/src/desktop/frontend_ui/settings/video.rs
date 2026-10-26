//! Captured dialog195 selection; runtime/persistence use the existing host bridge.

pub(in crate::desktop) mod display;

/// English fallbacks for string ids 2002..2007 when resources are absent.
pub(super) const LEVELS: [&str; 6] = [
    "Simple detail.",
    "Additional water layers.",
    "Coloured sky.",
    "Gradient sky.",
    "Additional animation.",
    "Full, including parallax background.",
];

pub(super) const SELECTION_SCOPE: &str = "Matches always use the full detail level.";

/// Control1122 is an enabled automatic checkbox in the captured page. Its
/// consumer is the v1.01 incoming multiplayer chat filter.
pub(super) const CENSOR_SCOPE: &str =
    "Filters other players' multiplayer chat messages with the installation's word list.";

pub(super) struct VideoSettings {
    pub(super) censor: bool,
    pub(super) message: String,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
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
