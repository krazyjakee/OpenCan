//! The original's `Worms2` profile values `Logon`, `Connection` and `Nation`
//! : the multiplayer player name, the last Internet-or-Lan choice and
//! the player's Nation (1 to 49, 0 for none), kept in a
//! bounded port record beside the display choices. Canonical records only, no
//! original game data.
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use std::path::{Path, PathBuf};

const PREFIX: &str = "w2-multiplayer\nversion=1\n";
const MAX_BYTES: usize = 192;
const RECORD: TextRecord = TextRecord {
    file_name: "multiplayer-v1.conf",
    magic: "w2-multiplayer",
    max_bytes: MAX_BYTES,
    label: "Multiplayer",
    noun: "settings",
};
/// 0x40da70 limits the player name edit to sixteen characters.
pub(in crate::desktop) const NAME_CHARS: usize = 16;

/// 0x45344e reads `Connection`: 1 presses Internet, 2 presses Lan, and 0
/// (never chosen) presses Lan when a LAN is available, as it always is here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::desktop) enum Connection {
    #[default]
    Unset,
    Internet,
    Lan,
}

impl Connection {
    fn word(self) -> u8 {
        match self {
            Self::Unset => 0,
            Self::Internet => 1,
            Self::Lan => 2,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::desktop) struct MultiplayerSettings {
    pub(in crate::desktop) name: String,
    pub(in crate::desktop) connection: Connection,
    pub(in crate::desktop) nation: u8,
}

/// Frontend4200a0: derive the Nation from the low LCID word, then replace
/// the unrepresented result zero with Nation1. This is unrelated to the
/// resource language selected for labels.
pub(super) fn nation_from_lcid(lcid: u32) -> u8 {
    let sub = (lcid & 0xffff) >> 10;
    match lcid & 0x3ff {
        1 => match sub {
            2 => 24,
            6 => 34,
            _ => 1,
        },
        4 => match sub {
            3 => 18,
            4 => 43,
            _ => 1,
        },
        5 => 11,
        6 => 12,
        7 => match sub {
            2 => 47,
            3 => 4,
            4 => 30,
            5 => 29,
            _ => 16,
        },
        8 => 17,
        9 => match sub {
            1 => 49,
            3 => 3,
            4 => 7,
            5 => 36,
            6 => 25,
            7 => 44,
            _ => 1,
        },
        10 => match sub {
            2 => 33,
            11 => 2,
            20 => 40,
            _ => 45,
        },
        11 => 13,
        12 => match sub {
            2 => 5,
            3 => 7,
            4 => 47,
            _ => 14,
        },
        13 => 26,
        14 => 19,
        15 => 20,
        16 => {
            if sub == 2 {
                47
            } else {
                27
            }
        }
        17 => 28,
        19 => {
            if sub == 2 {
                5
            } else {
                35
            }
        }
        20 => 37,
        21 => 38,
        22 => {
            if sub == 1 {
                6
            } else {
                39
            }
        }
        24 => 41,
        25 => 42,
        26 => 8,
        29 => {
            if sub == 2 {
                13
            } else {
                46
            }
        }
        31 => 48,
        33 => 22,
        54 => 44,
        _ => 1,
    }
}

/// A saved Nation 1 to 49, or 0 (Unknown) when the player chose no nation in
/// the modern player card; anything else uses the locale's nation.
pub(super) fn effective_nation(saved: u32, derived: u8) -> u8 {
    if (0..=49).contains(&saved) {
        saved as u8
    } else {
        derived
    }
}

/// The selected Unix host exposes its locale through these standard
/// environment values. No process, filesystem locale scan or simulation
/// dependency is needed. Unset/unsupported locales use the original fallback.
pub(super) fn system_lcid() -> u32 {
    let values = ["LC_ALL", "LC_MESSAGES", "LANG"].map(|key| std::env::var(key).ok());
    locale_lcid(values.iter().map(Option::as_deref))
}

fn locale_lcid<'a>(values: impl IntoIterator<Item = Option<&'a str>>) -> u32 {
    let Some(locale) = values.into_iter().flatten().find(|value| !value.is_empty()) else {
        return 0;
    };
    if locale.len() > 96 || !locale.is_ascii() {
        return 0;
    }
    let tag = locale
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .replace('-', "_")
        .to_ascii_lowercase();
    let mut parts = tag.split('_');
    let language = parts.next().unwrap_or("");
    let region = parts.next_back().unwrap_or("");
    // Regional values only matter for the branches that 4200a0 distinguishes.
    // LCID/tag correspondences follow the host Python standard-library table.
    match (language, region) {
        ("ar", "iq") => 0x0801,
        ("ar", "ma") => 0x1801,
        ("zh", "hk") => 0x0c04,
        ("zh", "sg") => 0x1004,
        ("de", "ch") => 0x0807,
        ("de", "at") => 0x0c07,
        ("de", "lu") => 0x1007,
        ("de", "li") => 0x1407,
        ("en", "us") => 0x0409,
        ("en", "gb") => 0x0809,
        ("en", "au") => 0x0c09,
        ("en", "ca") => 0x1009,
        ("en", "nz") => 0x1409,
        ("en", "ie") => 0x1809,
        ("en", "za") => 0x1c09,
        ("es", "mx") => 0x080a,
        ("es", "ar") => 0x2c0a,
        ("es", "pr") => 0x500a,
        ("fr", "be") => 0x080c,
        ("fr", "ca") => 0x0c0c,
        ("fr", "ch") => 0x100c,
        ("it", "ch") => 0x0810,
        ("nl", "be") => 0x0813,
        ("pt", "br") => 0x0416,
        ("sv", "fi") => 0x081d,
        _ => match language {
            "ar" => 1,
            "zh" => 4,
            "cs" => 5,
            "da" => 6,
            "de" => 7,
            "el" => 8,
            "en" => 9,
            "es" => 10,
            "fi" => 11,
            "fr" => 12,
            "he" | "iw" => 13,
            "hu" => 14,
            "is" => 15,
            "it" => 16,
            "ja" => 17,
            "nl" => 19,
            "nb" | "nn" | "no" => 20,
            "pl" => 21,
            "pt" => 22,
            "ro" => 24,
            "ru" => 25,
            "hr" | "sr" | "bs" => 26,
            "sv" => 29,
            "tr" => 31,
            "id" | "in" => 33,
            "af" => 54,
            _ => 0,
        },
    }
}

/// 0x40da70/0x40db23: each edit turns spaces into dots and keeps at most
/// sixteen characters. Control characters cannot be part of a name.
pub(in crate::desktop) fn player_name(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .map(|character| if character == ' ' { '.' } else { character })
        .take(NAME_CHARS)
        .collect()
}

#[derive(Debug, Clone)]
pub(in crate::desktop) struct MultiplayerStore {
    file: TextFile,
}

impl MultiplayerStore {
    pub(in crate::desktop) fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    pub(in crate::desktop) fn directory(&self) -> &Path {
        self.file.directory()
    }

    /// Missing storage is `None`; a malformed record is refused intact.
    pub(in crate::desktop) fn load(&self) -> Result<Option<MultiplayerSettings>, String> {
        self.file.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    pub(in crate::desktop) fn save(&self, settings: &MultiplayerSettings) -> Result<(), String> {
        self.file.save(&encode(settings)?)
    }
}

fn encode(settings: &MultiplayerSettings) -> Result<Vec<u8>, String> {
    if crate::network_lobby::valid_nation(settings.nation) != settings.nation {
        return Err("The multiplayer Nation is outside 1 to 49.".to_owned());
    }
    encode_record(settings)
}

fn encode_record(settings: &MultiplayerSettings) -> Result<Vec<u8>, String> {
    if player_name(&settings.name) != settings.name {
        return Err("The multiplayer player name is not canonical.".to_owned());
    }
    Ok(format!(
        "{PREFIX}name={}\nconnection={}\nnation={}\n",
        settings.name,
        settings.connection.word(),
        settings.nation
    )
    .into_bytes())
}

fn decode(bytes: &[u8]) -> Result<MultiplayerSettings, String> {
    if bytes.len() > MAX_BYTES {
        return Err("Multiplayer settings exceed 192 bytes.".to_owned());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Multiplayer settings are not UTF-8.")?;
    let fields = text
        .strip_prefix(PREFIX)
        .ok_or("Multiplayer settings have an invalid version or record layout.")?;
    let mut values = fields
        .split_terminator('\n')
        .map(|line| line.split_once('='));
    let mut field = |name: &str| -> Result<String, String> {
        match values.next() {
            Some(Some((key, value))) if key == name => Ok(value.to_owned()),
            _ => Err(format!("Multiplayer settings lack {name}.")),
        }
    };
    let name = field("name")?;
    let connection = match field("connection")?.as_str() {
        "0" => Connection::Unset,
        "1" => Connection::Internet,
        "2" => Connection::Lan,
        _ => return Err("Multiplayer settings hold an invalid connection.".to_owned()),
    };
    let nation = field("nation")?
        .parse()
        .map_err(|_| "Multiplayer settings hold an invalid Nation.")?;
    let settings = MultiplayerSettings {
        name,
        connection,
        nation,
    };
    // Re-encoding rejects extra fields, uncanonical names and numbers.
    // A canonical byte-sized Nation outside the original range is a saved
    // profile value to repair at startup; malformed records remain refused.
    if encode_record(&settings)? != bytes {
        return Err("Multiplayer settings have a noncanonical record layout.".to_owned());
    }
    Ok(settings)
}
