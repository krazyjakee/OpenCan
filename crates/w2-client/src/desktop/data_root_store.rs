//! The game-data folder last accepted, so the next launch finds it without
//! asking again. It sits in the trusted user settings directory beside the
//! other preference records and holds only the folder's path.
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use crate::shell::MAX_PATH_CHARS;
use std::path::{Path, PathBuf};

const PREFIX: &str = "opencan-data-folder\nversion=1\npath=";
/// The prefix, a 4096-character path of up to four UTF-8 bytes each, a newline.
const MAX_BYTES: usize = PREFIX.len() + 4 * MAX_PATH_CHARS + 1;
const RECORD: TextRecord = TextRecord {
    file_name: "data-folder-v1.conf",
    magic: "opencan-data-folder",
    max_bytes: MAX_BYTES,
    label: "Game-data folder",
    noun: "record",
};

#[derive(Debug, Clone)]
pub(super) struct DataRootStore {
    file: TextFile,
}

impl DataRootStore {
    pub(super) fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    /// Missing storage is `None`; a malformed record is refused intact.
    pub(super) fn load(&self) -> Result<Option<PathBuf>, String> {
        self.file.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    pub(super) fn save(&self, root: &Path) -> Result<(), String> {
        self.file.save(&encode(root)?)
    }
}

fn encode(root: &Path) -> Result<Vec<u8>, String> {
    let path = root
        .to_str()
        .ok_or("The game-data folder's path is not Unicode.")?;
    if !root.is_absolute()
        || path.is_empty()
        || path.chars().count() > MAX_PATH_CHARS
        || path.contains(['\n', '\r', '\0'])
    {
        return Err("The game-data folder's path cannot be remembered.".to_owned());
    }
    Ok(format!("{PREFIX}{path}\n").into_bytes())
}

fn decode(bytes: &[u8]) -> Result<PathBuf, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| "The saved game-data folder is not UTF-8.")?;
    let path = text
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix('\n'))
        .ok_or("The saved game-data folder has an invalid version or record layout.")?;
    let root = PathBuf::from(path);
    // Re-encoding rejects relative paths, extra lines and oversized paths.
    if encode(&root)? != bytes {
        return Err("The saved game-data folder has a noncanonical record layout.".to_owned());
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_an_absolute_folder() {
        let root = if cfg!(windows) {
            PathBuf::from(r"C:\GOG Games\Worms 2")
        } else {
            PathBuf::from("/home/player/Games/Worms 2")
        };
        assert_eq!(decode(&encode(&root).unwrap()).unwrap(), root);
    }

    #[test]
    fn refuses_relative_and_multiline_paths() {
        assert!(encode(Path::new("game")).is_err());
        assert!(decode(format!("{PREFIX}game\n").as_bytes()).is_err());
        assert!(decode(format!("{PREFIX}/a\n/b\n").as_bytes()).is_err());
        assert!(decode(b"opencan-data-folder\nversion=2\npath=/a\n").is_err());
    }

    #[test]
    fn saves_and_loads_in_a_settings_directory() {
        let directory = std::env::temp_dir().join(format!(
            "opencan-data-root-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        let store = DataRootStore::new(directory.clone()).unwrap();
        assert_eq!(store.load().unwrap(), None);
        let root = std::env::temp_dir().join("Worms 2");
        store.save(&root).unwrap();
        assert_eq!(store.load().unwrap(), Some(root));
        let _ = std::fs::remove_dir_all(&directory);
    }
}
