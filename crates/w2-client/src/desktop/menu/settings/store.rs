//! The modern menu's own choices, in the same trusted user directory as the
//! comfort and display records: canonical records only, no game data.
//! Reduce motion and high contrast are comfort choices and live there.
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use std::path::{Path, PathBuf};

const PREFIX: &str = "opencan-menu\nversion=1\n";
const MAX_BYTES: usize = 128;
const RECORD: TextRecord = TextRecord {
    file_name: "menu-v1.conf",
    magic: "opencan-menu",
    max_bytes: MAX_BYTES,
    label: "Menu",
    noun: "preferences",
};

/// Menu size choices, in percent.
pub const SIZES: [u16; 5] = [90, 100, 110, 125, 150];

/// Which face draws menu titles and buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitleFont {
    /// The game's font, unless Lilita One (the face the menu was designed
    /// around) is installed.
    #[default]
    Auto,
    Game,
    System,
}

impl TitleFont {
    pub fn game(self) -> bool {
        match self {
            Self::Auto => !w2_ui::menu_font_files()
                .0
                .is_some_and(|file| file.starts_with("lilitaone")),
            Self::Game => true,
            Self::System => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuPrefs {
    /// Menu size in percent, one of `SIZES`.
    pub size: u16,
    pub live_background: bool,
    pub fullscreen: bool,
    /// The original censor checkbox, which the original pages keep only for
    /// the session.
    pub censor_chat: bool,
    pub rumble: bool,
    /// The original screens draw Home instead of the modern menu.
    pub classic: bool,
    pub titles: TitleFont,
}

impl Default for MenuPrefs {
    fn default() -> Self {
        Self {
            size: 100,
            live_background: true,
            fullscreen: false,
            censor_chat: true,
            rumble: true,
            classic: false,
            titles: TitleFont::Auto,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MenuStore {
    file: TextFile,
}

impl MenuStore {
    pub fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    pub fn directory(&self) -> &Path {
        self.file.directory()
    }

    /// Missing storage is `None`; a malformed record is refused intact.
    pub fn load(&self) -> Result<Option<MenuPrefs>, String> {
        self.file.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    pub fn save(&self, prefs: MenuPrefs) -> Result<(), String> {
        self.file.save(&encode(prefs)?)
    }
}

fn flag(value: bool) -> char {
    if value { '1' } else { '0' }
}

fn encode(prefs: MenuPrefs) -> Result<Vec<u8>, String> {
    if !SIZES.contains(&prefs.size) {
        return Err("Menu size must be 90, 100, 110, 125 or 150%.".to_owned());
    }
    // Auto writes no line, so records from before the choice still load.
    let titles = match prefs.titles {
        TitleFont::Auto => "",
        TitleFont::Game => "titles=game\n",
        TitleFont::System => "titles=system\n",
    };
    Ok(format!(
        "{PREFIX}size={}\nlive={}\nfullscreen={}\ncensor={}\nrumble={}\nclassic={}\n{titles}",
        prefs.size,
        flag(prefs.live_background),
        flag(prefs.fullscreen),
        flag(prefs.censor_chat),
        flag(prefs.rumble),
        flag(prefs.classic),
    )
    .into_bytes())
}

fn decode(bytes: &[u8]) -> Result<MenuPrefs, String> {
    if bytes.len() > MAX_BYTES {
        return Err("Menu preferences exceed 128 bytes.".to_owned());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Menu preferences are not UTF-8.")?;
    let fields = text
        .strip_prefix(PREFIX)
        .ok_or("Menu preferences have an invalid version or record layout.")?;
    let mut values = fields.lines().map(|line| line.split_once('='));
    let mut field = |name: &str| -> Result<String, String> {
        match values.next() {
            Some(Some((key, value))) if key == name => Ok(value.to_owned()),
            _ => Err(format!("Menu preferences lack {name}.")),
        }
    };
    let boolean = |value: String| match value.as_str() {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err("Menu preferences hold an invalid choice.".to_owned()),
    };
    let mut prefs = MenuPrefs {
        size: field("size")?
            .parse()
            .map_err(|_| "Menu preferences hold an invalid menu size.")?,
        live_background: boolean(field("live")?)?,
        fullscreen: boolean(field("fullscreen")?)?,
        censor_chat: boolean(field("censor")?)?,
        rumble: boolean(field("rumble")?)?,
        classic: boolean(field("classic")?)?,
        titles: TitleFont::Auto,
    };
    prefs.titles = match values.next() {
        None => TitleFont::Auto,
        Some(Some(("titles", "game"))) => TitleFont::Game,
        Some(Some(("titles", "system"))) => TitleFont::System,
        _ => return Err("Menu preferences hold an invalid title font.".to_owned()),
    };
    // Re-encoding rejects extra fields, whitespace and noncanonical numbers.
    if encode(prefs)? != bytes {
        return Err("Menu preferences have a noncanonical record layout.".to_owned());
    }
    Ok(prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_choice() {
        let prefs = MenuPrefs {
            size: 125,
            live_background: false,
            fullscreen: true,
            censor_chat: false,
            rumble: false,
            classic: true,
            titles: TitleFont::System,
        };
        assert_eq!(decode(&encode(prefs).unwrap()).unwrap(), prefs);
        let default = MenuPrefs::default();
        assert_eq!(decode(&encode(default).unwrap()).unwrap(), default);
    }

    #[test]
    fn refuses_bad_records() {
        assert!(
            encode(MenuPrefs {
                size: 95,
                ..MenuPrefs::default()
            })
            .is_err()
        );
        let good = String::from_utf8(encode(MenuPrefs::default()).unwrap()).unwrap();
        for bad in [
            good.replace("size=100", "size=95"),
            good.replace("size=100", "size=0100"),
            good.replace("live=1", "live=yes"),
            good.replace("version=1", "version=2"),
            format!("{good}extra=1\n"),
            format!("{good}titles=auto\n"),
            good.replace("classic=0\n", ""),
        ] {
            assert!(decode(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn saves_and_loads_in_a_user_directory() {
        let directory = std::env::temp_dir().join(format!(
            "opencan-menu-store-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        let store = MenuStore::new(directory.clone()).unwrap();
        assert_eq!(store.load().unwrap(), None);
        let prefs = MenuPrefs {
            size: 90,
            ..MenuPrefs::default()
        };
        store.save(prefs).unwrap();
        assert_eq!(store.load().unwrap(), Some(prefs));
        let _ = std::fs::remove_dir_all(&directory);
    }
}
