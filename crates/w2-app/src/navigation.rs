//! Screen, focus and bounded validation messages shared by the app owner.

use crate::{MAX_MESSAGE_CHARS, SessionId, TeamId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeAction {
    LocalHotseat,
    Multiplayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiplayerAction {
    Host,
    Join,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorKind {
    Teams,
    Options,
    Weapons,
    Terrain,
    SoundBanks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Setup,
    Editor(EditorKind),
    Multiplayer,
    Match(SessionId),
    Results(SessionId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    Home(HomeAction),
    Multiplayer(MultiplayerAction),
    Teams,
    Options,
    Weapons,
    Terrain,
    Seed,
    SoundBank(TeamId),
    Editor(EditorKind),
    Match,
    Results,
    General,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub field: FocusTarget,
    message: String,
}

impl ValidationIssue {
    pub fn new(field: FocusTarget, message: &str) -> Self {
        Self {
            field,
            message: message.chars().take(MAX_MESSAGE_CHARS).collect(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}
