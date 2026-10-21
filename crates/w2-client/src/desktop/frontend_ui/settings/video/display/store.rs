//! Bounded display preferences in the same trusted user directory as video detail.
//! The desktop owns defaults and user_storage_allowed admission. This store
//! never reads or writes original game data or another preference's keys.
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use crate::ui_display::{Selection, UiSize, WorldZoom};
use std::path::{Path, PathBuf};

const PREFIX: &str = "w2-display\nversion=1\nui=";
const MAX_BYTES: usize = 96;
const RECORD: TextRecord = TextRecord {
    file_name: "display-v1.conf",
    magic: "w2-display",
    max_bytes: MAX_BYTES,
    label: "Display",
    noun: "preferences",
};

#[derive(Debug, Clone)]
pub(in crate::desktop) struct DisplayStore {
    file: TextFile,
}

impl DisplayStore {
    pub(in crate::desktop) fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    pub(in crate::desktop) fn directory(&self) -> &Path {
        self.file.directory()
    }

    /// Missing storage returns `None` without creating a directory or choosing
    /// a default. Malformed records stay intact and the caller retains its value.
    pub(in crate::desktop) fn load(&self) -> Result<Option<(UiSize, WorldZoom)>, String> {
        self.file.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    pub(in crate::desktop) fn save(&self, size: UiSize, zoom: WorldZoom) -> Result<(), String> {
        self.file.save(&encode(size, zoom)?)
    }
}

fn encode(size: UiSize, zoom: WorldZoom) -> Result<Vec<u8>, String> {
    // Share the public range validation, including rejected Integer(0).
    Selection::default().changed(size, zoom)?;
    let size = match size {
        UiSize::Auto => "auto".to_owned(),
        UiSize::Integer(value) => value.to_string(),
    };
    let zoom = match zoom {
        WorldZoom::Original => "original",
        WorldZoom::MoreLandscape => "more",
        WorldZoom::Wide => "wide",
    };
    Ok(format!("{PREFIX}{size}\nworld={zoom}\n").into_bytes())
}
fn decode(bytes: &[u8]) -> Result<(UiSize, WorldZoom), String> {
    if bytes.len() > MAX_BYTES {
        return Err("Display preferences exceed 96 bytes.".to_owned());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Display preferences are not UTF-8.")?;
    let fields = text
        .strip_prefix(PREFIX)
        .ok_or("Display preferences have an invalid version or record layout.")?;
    let (size, zoom) = fields
        .split_once("\nworld=")
        .ok_or("Display preferences have an invalid record layout.")?;
    let size = if size == "auto" {
        UiSize::Auto
    } else {
        UiSize::Integer(size.parse::<u8>().map_err(|_| "Invalid display UI size.")?)
    };
    let zoom = match zoom {
        "original\n" => WorldZoom::Original,
        "more\n" => WorldZoom::MoreLandscape,
        "wide\n" => WorldZoom::Wide,
        _ => return Err("Invalid display world zoom or record layout.".to_owned()),
    };
    // Re-encoding rejects whitespace, signs, leading zeros, extra fields and
    // unknown values; there is exactly one portable record per choice.
    if encode(size, zoom)? != bytes {
        return Err("Display preferences have a noncanonical record layout.".to_owned());
    }
    Ok((size, zoom))
}
