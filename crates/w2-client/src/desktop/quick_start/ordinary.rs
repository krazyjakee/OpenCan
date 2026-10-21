//! Ordinary initialization preserves the recovered complete rule initializer
//! and the supplied WEP. The narrower historical preview requires an explicit
//! user choice; it is never a fallback after a failed normal Start.
use super::{OwnedWeaponScheme, starter_weapons};
use crate::StringErr;
use w2_formats::option_rules::ImportedOptions;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Preset {
    #[default]
    Ordinary,
    Preview,
}

impl Preset {
    pub(super) fn options(self) -> Result<ImportedOptions, String> {
        match self {
            Self::Ordinary => ImportedOptions::frontend_defaults().string_err(),
            Self::Preview => crate::hotseat_match::SupportedMatchOptions::preview_rules(100),
        }
    }

    pub(super) fn weapons(self, bytes: &[u8]) -> Result<OwnedWeaponScheme, String> {
        match self {
            Self::Ordinary => OwnedWeaponScheme::parse(bytes).string_err(),
            Self::Preview => starter_weapons(bytes),
        }
    }

    pub(super) fn first_team(self) -> u8 {
        match self {
            Self::Ordinary => 0,
            Self::Preview => 1,
        }
    }

    pub(super) fn options_summary(self) -> &'static str {
        match self {
            Self::Ordinary => {
                "Recovered frontend defaults: complete rules, including wind, hazards, manual selection and between-turn pause."
            }
            Self::Preview => {
                "Preview preset: 100 health, 60-second turns, calm wind, no starting hazards."
            }
        }
    }

    pub(super) fn weapons_summary(self) -> &'static str {
        match self {
            Self::Ordinary => {
                "Supplied Worms weapon scheme: all stocks, delays and weapon settings retained."
            }
            Self::Preview => "Preview weapons: unlimited bazooka and grenade, ready immediately.",
        }
    }

    pub(super) fn ready_message(self) -> &'static str {
        match self {
            Self::Ordinary => {
                "Ordinary hotseat setup ready. Start validates the complete selected schemes; a diagnostic retains them unchanged."
            }
            Self::Preview => "Preview preset ready: two human teams, bazooka and grenade.",
        }
    }
}
