//! Explicit, bounded user setup snapshots; no original graphics or simulation state.
use crate::shell::{Destination, Shell};
use std::path::{Path, PathBuf};

mod codec;
mod content;
pub use content::ContentStore;
mod disk;
use crate::StringErr;
pub use disk::ProfileStore;
pub const MAX_PROFILE_BYTES: usize = 1024 * 1024;
/// Generic content may include sound-bank records. Each codec keeps its own
/// smaller bound; setup profiles retain their one-MiB limit.
pub const MAX_CONTENT_BYTES: usize = 32 * 1024 * 1024;
pub const PROFILE_FILE: &str = "setup-profile.w2";
pub const PATH_FIELDS: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserProfile {
    pub data_root: String,
    /// Preview, terrain, sprite archive/entry, bank file/directory, setup, teams,
    /// options and weapons. Camera position and input/audio settings are separate.
    pub paths: [String; PATH_FIELDS],
    pub seed: String,
    pub notes: String,
    pub preview_entry: String,
    pub landscape_slot: u8,
    pub text_percent: u16,
    /// Six draft worm counts, starting team, gravity percent, initial fuse.
    /// Counts may be zero while editing; normal match admission applies limits.
    pub choices: [u8; 9],
    pub selectors: [i32; 6],
    pub teams: Option<Vec<u8>>,
    pub options: Option<Vec<u8>>,
    pub weapons: Option<Vec<u8>>,
    /// Applied GAME source for retained friction and starting inventories.
    pub setup: Option<Vec<u8>>,
}

impl UserProfile {
    pub fn match_options(&self) -> crate::hotseat_match::SupportedMatchOptions {
        let [a, b, c, d, e, f, first_team, gravity_percent, fuse_seconds] = self.choices;
        crate::hotseat_match::SupportedMatchOptions {
            worms_per_team: [a, b, c, d, e, f],
            first_team,
            gravity_percent,
            fuse_seconds,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        codec::encode(self)
    }
    pub fn decode(bytes: &[u8]) -> Result<(Self, bool), String> {
        codec::decode(bytes)
    }

    pub fn validate(&self) -> Result<(), String> {
        self.validate_fields()?;
        self.prepare_shell()?;
        Ok(())
    }
    fn validate_fields(&self) -> Result<(), String> {
        let content_bytes = [&self.teams, &self.options, &self.weapons, &self.setup]
            .iter()
            .map(|value| value.as_ref().map_or(0, Vec::len))
            .sum::<usize>();
        if content_bytes > MAX_PROFILE_BYTES {
            return Err("Saved content exceeds the one-MiB limit.".to_owned());
        }
        if self.data_root.is_empty()
            || self.data_root.len() > 4096
            || self.data_root.contains('\0')
            || !Path::new(&self.data_root).is_absolute()
            || Path::new(&self.data_root)
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
            || self
                .paths
                .iter()
                .any(|value| value.len() > 4096 || value.contains('\0'))
            || self.notes.chars().count() > crate::shell::MAX_NOTE_CHARS
            || self.preview_entry.len() > w2_formats::archive::MAX_NAME_BYTES
            || self.preview_entry.contains('\0')
            || self.landscape_slot > 3
            || self.paths[3].len() > w2_formats::archive::MAX_NAME_BYTES
            || self.seed.len() > 10
            || !(100..=200).contains(&self.text_percent)
            || self.choices[..6].iter().any(|count| *count > 8)
            || self.choices[6] > 6
            || !(1..=5).contains(&self.choices[8])
            || self.selectors.iter().any(|value| *value < -1)
        {
            return Err("Saved setup has invalid or oversized profile fields.".to_owned());
        }
        if !self.seed.is_empty() && self.seed.parse::<u32>().is_err() {
            return Err("Saved setup has an invalid seed.".to_owned());
        }
        for (index, path) in self.paths.iter().enumerate() {
            if !path.is_empty() && index != 3 {
                w2_assets::AssetPath::parse(path).string_err()?;
            }
        }
        Ok(())
    }

    pub fn prepare_shell(&self) -> Result<Shell, String> {
        let mut shell = Shell::default();
        shell.enter(Destination::Play).string_err()?;
        shell.hotseat().string_err()?;
        if let Some(bytes) = &self.setup {
            crate::setup_import::SetupImport::from_bytes(bytes).string_err()?;
            // Retain GAME friction/inventories before installing the current selected pool.
            shell.import_game_choices(bytes)?;
        }
        if let Some(bytes) = &self.teams {
            shell.import_teams(
                crate::team_import::TeamImport::from_bytes(bytes)?,
                self.selectors,
            )?;
        } else if self.selectors != [-1; 6] {
            return Err("Saved setup selects teams without a stored team pool.".to_owned());
        }
        if let Some(bytes) = &self.options {
            shell.import_options(
                w2_formats::option_rules::ImportedOptions::parse(bytes).string_err()?,
            )?;
        }
        if let Some(bytes) = &self.weapons {
            shell.import_weapons(bytes)?;
        }
        shell.edit_seed(&self.seed)?;
        shell.edit_notes(&self.notes);
        Ok(shell)
    }
    pub fn root(&self) -> PathBuf {
        PathBuf::from(&self.data_root)
    }
}
