//! Keep the last finished network match as a shared replay, save it for
//! sharing, and verify a received one against this installation's own data.
//! A shared replay carries commands and metadata only
//! ([`crate::network_replay`]); verifying re-simulates it locally.
use super::*;
use crate::StringErr;
use crate::network_replay::{MAX_SHARED_REPLAY_BYTES, SharedReplay, VerifiedReplay};
use std::path::{Path, PathBuf};
use w2_assets::AssetSource;

/// `<user data>/worms2/replays`, beside the existing user preferences.
pub(super) fn replay_directory() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    let base = crate::desktop::preferences::preview_preferences_directory(
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )?;
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| "No absolute user application-data directory is available".to_owned())?
        .join("worms2");
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| "No absolute user home directory is available".to_owned())?
        .join("Library/Application Support/worms2");
    Ok(base.join("replays"))
}

/// A file name from the session identity: only ASCII letters and digits.
fn file_name(session: &str) -> String {
    let stem: String = session
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(48)
        .collect();
    format!("{}.w2sr", if stem.is_empty() { "match" } else { &stem })
}

/// Write the replay atomically into `directory` and return its path.
pub(super) fn save(
    directory: &Path,
    session: &str,
    replay: &SharedReplay,
) -> Result<PathBuf, String> {
    let bytes = replay.encode().string_err()?;
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let file = directory.join(file_name(session));
    let partial = file.with_extension("w2sr.part");
    std::fs::write(&partial, &bytes)
        .and_then(|()| std::fs::rename(&partial, &file))
        .map_err(|error| {
            let _ = std::fs::remove_file(&partial);
            format!("Could not save the shared replay: {error}")
        })?;
    Ok(file)
}

/// Read a bounded shared replay and re-simulate it from local game data.
pub(super) fn verify_file(path: &Path, source: &dyn AssetSource) -> Result<VerifiedReplay, String> {
    let length = std::fs::metadata(path)
        .map_err(|error| format!("Could not open {}: {error}", path.display()))?
        .len();
    if length > MAX_SHARED_REPLAY_BYTES as u64 {
        return Err("This replay is too large to load.".into());
    }
    let bytes = std::fs::read(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    SharedReplay::decode(&bytes)
        .and_then(|replay| replay.verify(source))
        .map_err(|error| capitalised(&error.to_string()))
}

/// The readable outcome shown after a verification.
pub(super) fn describe(verified: &VerifiedReplay) -> String {
    format!(
        "The shared replay reproduces its recorded result: {} ticks, {} commands.",
        verified.ticks, verified.commands
    )
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str() + "."
    })
}

impl DesktopShell {
    /// Lobby extension row: write the last completed match for sharing.
    pub(super) fn save_shared_replay(&mut self) {
        let Some((session, replay)) = &self.multiplayer.last_replay else {
            return;
        };
        let result = self
            .multiplayer
            .replay_dir
            .clone()
            .map_or_else(replay_directory, Ok)
            .and_then(|directory| {
                self.user_storage_allowed(&directory)?;
                save(&directory, session, replay)
            });
        self.multiplayer.message = match result {
            Ok(path) => format!("Saved the shared replay to {}.", path.display()),
            Err(error) => error,
        };
    }

    /// Connection extension row: verify a received shared replay against
    /// this installation's own game data.
    pub(super) fn verify_replay_row(&mut self, ui: &mut ui::Ui) {
        let mut verify = false;
        ui.horizontal(|ui| {
            let label = ui.label("Shared replay file");
            ui.add(ui::TextEdit::singleline(&mut self.multiplayer.replay_path).char_limit(400))
                .labelled_by(label.id);
            verify = ui.button("Verify shared replay").clicked();
        });
        if verify {
            self.verify_shared_replay();
        }
    }

    pub(super) fn verify_shared_replay(&mut self) {
        let path = PathBuf::from(self.multiplayer.replay_path.trim());
        self.multiplayer.message = match &self.source {
            None => "Choose the game data folder first.".into(),
            Some(_) if path.as_os_str().is_empty() => {
                "Type the path of a shared replay file.".into()
            }
            Some(source) => match verify_file(&path, source.as_ref()) {
                Ok(verified) => describe(&verified),
                Err(error) => error,
            },
        };
    }
}
