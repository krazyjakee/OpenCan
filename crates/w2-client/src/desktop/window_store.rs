//! The desktop window's last non-fullscreen logical size and maximized state,
//! kept in the same trusted user settings directory as the other preferences.
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use std::path::{Path, PathBuf};

const PREFIX: &str = "opencan-window\nversion=1\n";
const MAX_BYTES: usize = 96;
const RECORD: TextRecord = TextRecord {
    file_name: "window-v1.conf",
    magic: "opencan-window",
    max_bytes: MAX_BYTES,
    label: "Window",
    noun: "preferences",
};

pub const MIN_WIDTH: u32 = 480;
pub const MAX_WIDTH: u32 = 16384;
pub const MIN_HEIGHT: u32 = 360;
pub const MAX_HEIGHT: u32 = 16384;
pub const DEFAULT_WIDTH: u32 = 1280;
pub const DEFAULT_HEIGHT: u32 = 800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowState {
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            maximized: false,
        }
    }
}

impl WindowState {
    pub fn valid(self) -> bool {
        (MIN_WIDTH..=MAX_WIDTH).contains(&self.width)
            && (MIN_HEIGHT..=MAX_HEIGHT).contains(&self.height)
    }
}

#[derive(Debug, Clone)]
pub struct WindowStore {
    file: TextFile,
}

impl WindowStore {
    pub fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    pub fn directory(&self) -> &Path {
        self.file.directory()
    }

    /// Missing storage is `None`; a malformed or out-of-range record is refused intact.
    pub fn load(&self) -> Result<Option<WindowState>, String> {
        self.file.load_with(decode)
    }

    pub fn save(&self, state: WindowState) -> Result<(), String> {
        self.file.save(&encode(state)?)
    }
}

fn flag(value: bool) -> char {
    if value { '1' } else { '0' }
}

fn encode(state: WindowState) -> Result<Vec<u8>, String> {
    if !state.valid() {
        return Err(format!(
            "Window size must be {MIN_WIDTH}..={MAX_WIDTH} by {MIN_HEIGHT}..={MAX_HEIGHT}."
        ));
    }
    Ok(format!(
        "{PREFIX}width={}\nheight={}\nmaximized={}\n",
        state.width,
        state.height,
        flag(state.maximized),
    )
    .into_bytes())
}

fn decode(bytes: &[u8]) -> Result<WindowState, String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!("Window preferences exceed {MAX_BYTES} bytes."));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Window preferences are not UTF-8.")?;
    let fields = text
        .strip_prefix(PREFIX)
        .ok_or("Window preferences have an invalid version or record layout.")?;
    let mut values = fields.lines().map(|line| line.split_once('='));
    let mut field = |name: &str| -> Result<String, String> {
        match values.next() {
            Some(Some((key, value))) if key == name => Ok(value.to_owned()),
            _ => Err(format!("Window preferences lack {name}.")),
        }
    };
    let width = field("width")?
        .parse()
        .map_err(|_| "Window preferences hold an invalid width.")?;
    let height = field("height")?
        .parse()
        .map_err(|_| "Window preferences hold an invalid height.")?;
    let maximized = match field("maximized")?.as_str() {
        "0" => false,
        "1" => true,
        _ => return Err("Window preferences hold an invalid maximized flag.".to_owned()),
    };
    if values.next().is_some() {
        return Err("Window preferences hold an unknown field.".to_owned());
    }
    let state = WindowState {
        width,
        height,
        maximized,
    };
    // Re-encoding rejects out-of-range sizes, leading zeros, and whitespace.
    if encode(state)? != bytes {
        return Err("Window preferences have a noncanonical record layout.".to_owned());
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_valid_window_states() {
        for state in [
            WindowState::default(),
            WindowState {
                width: MIN_WIDTH,
                height: MIN_HEIGHT,
                maximized: false,
            },
            WindowState {
                width: MAX_WIDTH,
                height: MAX_HEIGHT,
                maximized: true,
            },
        ] {
            let encoded = encode(state).unwrap();
            assert_eq!(decode(&encoded).unwrap(), state);
        }
    }

    #[test]
    fn rejects_malformed_and_out_of_range_records() {
        for invalid in [
            WindowState {
                width: MIN_WIDTH - 1,
                height: DEFAULT_HEIGHT,
                maximized: false,
            },
            WindowState {
                width: MAX_WIDTH + 1,
                height: DEFAULT_HEIGHT,
                maximized: false,
            },
            WindowState {
                width: DEFAULT_WIDTH,
                height: MIN_HEIGHT - 1,
                maximized: false,
            },
            WindowState {
                width: DEFAULT_WIDTH,
                height: MAX_HEIGHT + 1,
                maximized: false,
            },
        ] {
            assert!(encode(invalid).is_err());
        }
        let good = String::from_utf8(encode(WindowState::default()).unwrap()).unwrap();
        for bad in [
            good.replace("width=1280", "width=479"),
            good.replace("width=1280", "width=16385"),
            good.replace("width=1280", "width=01280"),
            good.replace("height=800", "height=359"),
            good.replace("height=800", "height=16385"),
            good.replace("maximized=0", "maximized=true"),
            good.replace("version=1", "version=2"),
            good.replace("maximized=0\n", ""),
            format!("{good}extra=1\n"),
            good.trim_end().to_owned(),
        ] {
            assert!(decode(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn saves_and_loads_in_a_user_directory() {
        let directory = std::env::temp_dir().join(format!(
            "opencan-window-store-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        let store = WindowStore::new(directory.clone()).unwrap();
        assert_eq!(store.load().unwrap(), None);
        let state = WindowState {
            width: 1440,
            height: 900,
            maximized: true,
        };
        store.save(state).unwrap();
        assert_eq!(store.load().unwrap(), Some(state));
        let _ = std::fs::remove_dir_all(&directory);
    }
}
