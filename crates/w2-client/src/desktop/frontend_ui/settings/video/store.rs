//! Bounded, portable user storage for one applied video-detail byte.
//! The desktop owns defaults and user_storage_allowed admission. This store
//! never reads or writes original game data or another preference's keys.
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use std::path::{Path, PathBuf};

const PREFIX: &[u8] = b"w2-video-detail\nversion=1\ndetail=";
const MAX_BYTES: usize = 64;
const RECORD: TextRecord = TextRecord {
    file_name: "video-detail-v1.conf",
    magic: "w2-video-detail",
    max_bytes: MAX_BYTES,
    label: "Video-detail",
    noun: "preferences",
};

#[derive(Debug, Clone)]
pub(in crate::desktop) struct VideoDetailStore {
    file: TextFile,
}

impl VideoDetailStore {
    pub(in crate::desktop) fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    pub(in crate::desktop) fn directory(&self) -> &Path {
        self.file.directory()
    }

    /// Missing storage returns `None` without creating a directory or choosing
    /// a default. Malformed records stay intact and the caller retains its value.
    pub(in crate::desktop) fn load(&self) -> Result<Option<u8>, String> {
        self.file.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    pub(in crate::desktop) fn save(&self, value: u8) -> Result<(), String> {
        self.file.save(&encode(value)?)
    }
}

fn encode(value: u8) -> Result<Vec<u8>, String> {
    if value > 5 {
        return Err("Video detail must be between 0 and 5.".to_owned());
    }
    let mut bytes = Vec::with_capacity(PREFIX.len() + 2);
    bytes.extend_from_slice(PREFIX);
    bytes.extend_from_slice(&[b'0' + value, b'\n']);
    Ok(bytes)
}
fn decode(bytes: &[u8]) -> Result<u8, String> {
    if bytes.len() > MAX_BYTES {
        return Err("Video-detail preferences exceed 64 bytes.".to_owned());
    }
    let value = bytes
        .strip_prefix(PREFIX)
        .ok_or("Video-detail preferences have an invalid version or record layout.")?;
    if value.len() != 2 || value[1] != b'\n' || !(b'0'..=b'5').contains(&value[0]) {
        return Err("Video-detail preferences have an invalid value or record layout.".to_owned());
    }
    Ok(value[0] - b'0')
}
