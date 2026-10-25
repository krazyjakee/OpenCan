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
    /// No saved choice: the system font, since the game's bitmap lettering
    /// blurs at menu sizes. The game's font stays an explicit choice.
    #[default]
    Auto,
    Game,
    System,
}

impl TitleFont {
    pub fn game(self) -> bool {
        self == Self::Game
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
    /// Look for a newer release at launch.
    pub updates: bool,
    /// The first-run controls choice has been made (onboarding.rs). Records
    /// from before it load as not made, so existing installs are asked once.
    pub onboarded: bool,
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
            updates: true,
            onboarded: false,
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
    // Defaults write no line, so records from before each choice still load.
    let titles = match prefs.titles {
        TitleFont::Auto => "",
        TitleFont::Game => "titles=game\n",
        TitleFont::System => "titles=system\n",
    };
    let updates = if prefs.updates { "" } else { "updates=0\n" };
    let onboarded = if prefs.onboarded { "onboarded=1\n" } else { "" };
    Ok(format!(
        "{PREFIX}size={}\nlive={}\nfullscreen={}\ncensor={}\nrumble={}\nclassic={}\n{titles}{updates}{onboarded}",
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
        updates: true,
        onboarded: false,
    };
    let mut next = values.next();
    if let Some(Some(("titles", font))) = next {
        prefs.titles = match font {
            "game" => TitleFont::Game,
            "system" => TitleFont::System,
            _ => return Err("Menu preferences hold an invalid title font.".to_owned()),
        };
        next = values.next();
    }
    if let Some(Some(("updates", "0"))) = next {
        prefs.updates = false;
        next = values.next();
    }
    match next {
        None => {}
        Some(Some(("onboarded", "1"))) => prefs.onboarded = true,
        _ => return Err("Menu preferences hold an unknown choice.".to_owned()),
    }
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
            updates: false,
            onboarded: true,
        };
        // The longest record still fits the size limit.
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
            format!("{good}onboarded=0\n"),
            format!("{good}onboarded=1\nupdates=0\n"),
        ] {
            assert!(decode(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn records_from_before_onboarding_still_load() {
        let old = "opencan-menu\nversion=1\nsize=110\nlive=1\nfullscreen=0\ncensor=1\nrumble=1\nclassic=0\nupdates=0\n";
        let prefs = decode(old.as_bytes()).unwrap();
        assert!(!prefs.onboarded);
        assert!(!prefs.updates);
        assert_eq!(prefs.size, 110);
        let done = MenuPrefs {
            onboarded: true,
            ..prefs
        };
        assert_eq!(
            encode(done).unwrap(),
            format!("{old}onboarded=1\n").into_bytes()
        );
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
