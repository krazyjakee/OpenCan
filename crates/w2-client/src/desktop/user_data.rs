//! Settings → Game data resets of the user settings folder's own files.
//!
//! The game-data folder choice and the cached original menu artwork are kept,
//! so the game still finds its data afterwards. Settings and everything else
//! are spread across many owners, so those resets erase the files and close
//! the game: the next start loads defaults through the ordinary startup path.
use super::*;
use std::path::Path;

/// Preferences: audio, music order and files, display, detail, comfort,
/// the menu's own choices, gameplay controls and preview keys.
const SETTINGS: [&str; 9] = [
    "audio-settings.bin",
    "cd-order-v1.bin",
    "music-files-v1.txt",
    "display-v1.conf",
    "video-detail-v1.conf",
    "comfort-v1.conf",
    "menu-v1.conf",
    "gameplay-controls.conf",
    crate::preview_preferences::FILE_NAME,
];

/// Everything else the client saves: mission progress, the team, scheme,
/// terrain and sound-bank libraries, the last and saved Setup, the online
/// identity and servers, and language and seed state.
const SAVED: [&str; 15] = [
    "missions-v1.w2progress",
    crate::team_library::FILE_NAME,
    crate::scheme_library::FILE_NAME,
    crate::terrain_editor::FILE_NAME,
    "terrain-library-v1.w2terrains",
    "terrain-family-v1.w2family",
    crate::bank_library::FILE_NAME,
    "bank-editor-wave-directory.txt",
    "play-setup-v1.conf",
    crate::profile_store::PROFILE_FILE,
    "multiplayer-v1.conf",
    "multiplayer-servers-v1.conf",
    "language.w2lang",
    "logic-seed-v1.bin",
    "replays",
];

/// What a Game data reset clears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum Reset {
    /// Mission progress only, at once.
    Missions,
    /// Every preference; the game then closes.
    Settings,
    /// Preferences, progress and every saved library; the game then closes.
    Everything,
}

impl Reset {
    /// Whether the game must close to finish this reset.
    pub(in crate::desktop) fn closes(self) -> bool {
        self != Self::Missions
    }
}

/// Remove each named file, or folder, that exists in `directory`. A missing
/// one is already reset. Returns how many were removed.
fn erase(directory: &Path, names: &[&str]) -> Result<usize, String> {
    let mut removed = 0;
    for name in names {
        let path = directory.join(name);
        let result = match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&path),
            Ok(_) => std::fs::remove_file(&path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => Err(error),
        };
        result.map_err(|error| format!("Could not remove {name}: {error}"))?;
        removed += 1;
    }
    Ok(removed)
}

impl DesktopShell {
    /// Carry out `reset`, returning the message to show. The caller closes
    /// the game afterwards when [`Reset::closes`].
    pub(in crate::desktop) fn reset_user_data(&mut self, reset: Reset) -> Result<String, String> {
        if self.has_active_hotseat() {
            return Err("Leave the current match before resetting game data.".to_owned());
        }
        if self.worker.busy() {
            return Err("Wait for the current load or save to finish, then try again.".to_owned());
        }
        if reset == Reset::Missions {
            self.reset_mission_progress()?;
            return Ok(
                "Mission progress reset. Each tier starts again from its first mission.".to_owned(),
            );
        }
        let (directory, _) =
            self.editor_storage("The user settings folder is unavailable; nothing was reset.")?;
        erase(&directory, &SETTINGS)?;
        if reset == Reset::Everything {
            erase(&directory, &SAVED)?;
        }
        Ok("Reset. OpenCan is closing; start it again to finish.".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_distinct_and_keep_the_data_folder_and_artwork() {
        let mut names: Vec<_> = SETTINGS.iter().chain(&SAVED).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(!names.contains(&&"data-folder-v1.conf"));
        assert!(!names.contains(&&"ui"));
    }

    #[test]
    fn erase_removes_only_the_named_files_and_folders() {
        let directory = crate::test_support::TestDirectory::new("w2-user-data-erase");
        for name in [
            "audio-settings.bin",
            "teams-v1.w2lib",
            "data-folder-v1.conf",
        ] {
            std::fs::write(directory.join(name), b"x").unwrap();
        }
        std::fs::create_dir_all(directory.join("replays")).unwrap();
        std::fs::write(directory.join("replays/match.w2sr"), b"x").unwrap();
        std::fs::create_dir_all(directory.join("ui")).unwrap();
        std::fs::write(directory.join("ui/frontend-menu-2057.w2ui"), b"x").unwrap();

        assert_eq!(erase(&directory, &SETTINGS).unwrap(), 1);
        assert!(!directory.join("audio-settings.bin").exists());
        assert!(directory.join("teams-v1.w2lib").exists());

        assert_eq!(erase(&directory, &SAVED).unwrap(), 2);
        assert!(!directory.join("teams-v1.w2lib").exists());
        assert!(!directory.join("replays").exists());
        assert!(directory.join("data-folder-v1.conf").exists());
        assert!(directory.join("ui/frontend-menu-2057.w2ui").exists());
        // Erasing again finds nothing left to remove.
        assert_eq!(erase(&directory, &SAVED).unwrap(), 0);
    }
}
