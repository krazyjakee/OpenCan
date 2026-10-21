//! Bounded comfort preferences in the same trusted user directory as the
//! display choices: canonical records only, no original game data.
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use crate::ui_display::Comfort;
use std::path::{Path, PathBuf};

const PREFIX: &str = "w2-comfort\nversion=1\n";
const MAX_BYTES: usize = 128;
const RECORD: TextRecord = TextRecord {
    file_name: "comfort-v1.conf",
    magic: "w2-comfort",
    max_bytes: MAX_BYTES,
    label: "Comfort",
    noun: "preferences",
};

#[derive(Debug, Clone)]
pub(in crate::desktop) struct ComfortStore {
    file: TextFile,
}

impl ComfortStore {
    pub(in crate::desktop) fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    pub(in crate::desktop) fn directory(&self) -> &Path {
        self.file.directory()
    }

    /// Missing storage is `None`; a malformed record is refused intact.
    pub(in crate::desktop) fn load(&self) -> Result<Option<Comfort>, String> {
        self.file.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    pub(in crate::desktop) fn save(&self, comfort: Comfort) -> Result<(), String> {
        self.file.save(&encode(comfort)?)
    }
}

fn flag(value: bool) -> char {
    if value { '1' } else { '0' }
}

fn encode(comfort: Comfort) -> Result<Vec<u8>, String> {
    Comfort::default().changed(comfort)?;
    Ok(format!(
        "{PREFIX}motion={}\nflashing={}\ncaptions={}\nsmooth={}\nfollow={}\ncontrast={}\ntext={}\n",
        flag(comfort.reduced_motion),
        flag(comfort.reduce_flashing),
        flag(comfort.captions),
        flag(comfort.smooth_motion),
        flag(comfort.follow_action),
        flag(comfort.high_contrast),
        comfort.text_percent,
    )
    .into_bytes())
}

fn decode(bytes: &[u8]) -> Result<Comfort, String> {
    if bytes.len() > MAX_BYTES {
        return Err("Comfort preferences exceed 128 bytes.".to_owned());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Comfort preferences are not UTF-8.")?;
    let fields = text
        .strip_prefix(PREFIX)
        .ok_or("Comfort preferences have an invalid version or record layout.")?;
    let mut values = fields.lines().map(|line| line.split_once('='));
    let mut field = |name: &str| -> Result<String, String> {
        match values.next() {
            Some(Some((key, value))) if key == name => Ok(value.to_owned()),
            _ => Err(format!("Comfort preferences lack {name}.")),
        }
    };
    let boolean = |value: String| match value.as_str() {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err("Comfort preferences hold an invalid choice.".to_owned()),
    };
    let comfort = Comfort {
        reduced_motion: boolean(field("motion")?)?,
        reduce_flashing: boolean(field("flashing")?)?,
        captions: boolean(field("captions")?)?,
        smooth_motion: boolean(field("smooth")?)?,
        follow_action: boolean(field("follow")?)?,
        high_contrast: boolean(field("contrast")?)?,
        text_percent: field("text")?
            .parse()
            .map_err(|_| "Comfort preferences hold an invalid text size.")?,
        ..Comfort::default()
    };
    // Re-encoding rejects extra fields, whitespace and noncanonical numbers.
    if encode(comfort)? != bytes {
        return Err("Comfort preferences have a noncanonical record layout.".to_owned());
    }
    Ok(comfort)
}
