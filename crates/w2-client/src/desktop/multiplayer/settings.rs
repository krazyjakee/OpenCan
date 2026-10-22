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

/// A saved Nation 1 to 49, or 0 (Unknown, no nation); anything else is
/// Unknown too.
pub(super) fn effective_nation(saved: u32) -> u8 {
    u8::try_from(saved).map_or(0, crate::network_lobby::valid_nation)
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
