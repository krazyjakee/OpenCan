//! Bounded, atomic storage for portable `W2REPLAY` action replay files.
//!
//! Files live in `<user_data_dir>/replays/` with the `.w2replay` extension.
//! Symlinks, path traversal, non-regular entries, and oversized payloads are
//! rejected; writes go to an exclusive temporary file in the same directory,
//! are synced with `sync_all`, closed, and atomically renamed into place.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// File extension (without leading dot) for saved action replays.
pub const REPLAY_EXTENSION: &str = "w2replay";
const REPLAY_SUFFIX: &str = ".w2replay";
/// Bounded maximum file size for saved action replays (4 MiB).
pub const MAX_REPLAY_FILE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum number of saved replay file names returned by [`list_replays`].
pub const MAX_LISTED_REPLAYS: usize = 256;
const MAX_SCANNED_ENTRIES: usize = 4096;
const MAX_STEM_BYTES: usize = 64;
const MAX_FILE_NAME_BYTES: usize = MAX_STEM_BYTES + REPLAY_SUFFIX.len();
const TEMPORARY_SLOTS: usize = 32;

const _: () = assert!(MAX_REPLAY_FILE_BYTES <= w2_replay::MAX_LOG_BYTES);

/// Generate a sortable, collision-resistant default stem for a saved replay.
pub fn default_replay_stem(seed: u32) -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed) % 10_000;
    format!("replay-{millis:013}-s{seed}-{seq:04}")
}

fn is_windows_reserved_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn validate_stem(stem: &str) -> Result<(), String> {
    if stem.is_empty() {
        return Err("Replay file name cannot be empty.".into());
    }
    if stem.len() > MAX_STEM_BYTES {
        return Err(format!(
            "Replay file name exceeds {MAX_STEM_BYTES} characters."
        ));
    }
    if !stem
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err("Replay file name must use only ASCII letters, digits, '-' or '_'.".into());
    }
    if is_windows_reserved_name(stem) {
        return Err("Replay file name uses a reserved system name.".into());
    }
    Ok(())
}

fn validate_file_name(file_name: &str) -> Result<(), String> {
    if file_name.is_empty() || file_name.len() > MAX_FILE_NAME_BYTES {
        return Err("Replay file name is empty or exceeds the maximum length.".into());
    }
    let mut components = Path::new(file_name).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(name)), None) if name == file_name => {}
        _ => return Err("Replay file name must not contain path separators or traversal.".into()),
    }
    let stem = file_name
        .strip_suffix(REPLAY_SUFFIX)
        .ok_or_else(|| format!("Replay file name must end with {REPLAY_SUFFIX}."))?;
    validate_stem(stem)
}

fn validate_directory_path(dir: &Path) -> Result<(), String> {
    if dir.as_os_str().is_empty() {
        return Err("Replay directory path cannot be empty.".into());
    }
    if dir
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("Replay directory path must not contain parent traversal.".into());
    }
    Ok(())
}

fn ensure_regular_directory(dir: &Path, create: bool) -> Result<bool, String> {
    validate_directory_path(dir)?;
    match fs::symlink_metadata(dir) {
        Ok(meta) if !meta.file_type().is_symlink() && meta.is_dir() => Ok(true),
        Ok(_) => Err("Replay storage refuses symlinks and non-directory paths.".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if !create {
                return Ok(false);
            }
            fs::create_dir_all(dir)
                .map_err(|err| format!("Could not create replay directory: {err}"))?;
            match fs::symlink_metadata(dir) {
                Ok(meta) if !meta.file_type().is_symlink() && meta.is_dir() => Ok(true),
                Ok(_) => Err("Replay storage refuses symlinks and non-directory paths.".into()),
                Err(err) => Err(format!("Could not inspect replay directory: {err}")),
            }
        }
        Err(error) => Err(format!("Could not inspect replay directory: {error}")),
    }
}

fn check_destination_file(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.file_type().is_symlink() && meta.is_file() => Ok(()),
        Ok(_) => Err("Replay storage refuses symlinks and non-regular files.".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Could not inspect replay file: {error}")),
    }
}

struct PendingTempFile {
    path: PathBuf,
    file: Option<File>,
    committed: bool,
}

impl PendingTempFile {
    fn create(destination: &Path) -> Result<Self, String> {
        let name = destination
            .file_name()
            .ok_or("Replay destination has no file name.")?;
        for slot in 0..TEMPORARY_SLOTS {
            let mut temporary = OsString::from(".");
            temporary.push(name);
            temporary.push(format!(".tmp.{slot}"));
            let path = destination.with_file_name(temporary);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file: Some(file),
                        committed: false,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!("Could not create temporary replay file: {error}"));
                }
            }
        }
        Err("Replay storage has no free temporary slot; retry shortly.".into())
    }
}

impl Drop for PendingTempFile {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Atomically save encoded replay bytes as `<dir>/<name_stem>.w2replay`.
pub fn save_replay(dir: &Path, name_stem: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    validate_stem(name_stem)?;
    if bytes.is_empty() {
        return Err("Cannot save an empty replay file.".into());
    }
    if bytes.len() > MAX_REPLAY_FILE_BYTES {
        return Err(format!(
            "Replay file exceeds the {MAX_REPLAY_FILE_BYTES} byte size limit."
        ));
    }
    ensure_regular_directory(dir, true)?;
    let file_name = format!("{name_stem}{REPLAY_SUFFIX}");
    validate_file_name(&file_name)?;
    let destination = dir.join(&file_name);
    check_destination_file(&destination)?;

    let mut pending = PendingTempFile::create(&destination)?;
    {
        let file = pending.file.as_mut().expect("temporary replay file open");
        file.write_all(bytes)
            .map_err(|error| format!("Could not write replay file: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("Could not sync replay file: {error}"))?;
    }
    // Close before rename for Windows compatibility.
    drop(pending.file.take());
    check_destination_file(&destination)?;
    fs::rename(&pending.path, &destination)
        .map_err(|error| format!("Could not commit replay file: {error}"))?;
    pending.committed = true;
    Ok(destination)
}

/// List bounded `.w2replay` files in `dir`, sorted newest-first then descending by name.
pub fn list_replays(dir: &Path) -> Result<Vec<String>, String> {
    if !ensure_regular_directory(dir, false)? {
        return Ok(Vec::new());
    }
    let entries =
        fs::read_dir(dir).map_err(|error| format!("Could not read replay directory: {error}"))?;
    let mut items = Vec::new();
    for entry in entries.take(MAX_SCANNED_ENTRIES) {
        let Ok(entry) = entry else {
            continue;
        };
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            continue;
        };
        if validate_file_name(name).is_err() {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() || !file_type.is_file() {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        items.push((meta.modified().ok(), name.to_owned()));
    }
    items.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| right.1.cmp(&left.1)));
    items.truncate(MAX_LISTED_REPLAYS);
    Ok(items.into_iter().map(|(_, name)| name).collect())
}

/// Read bounded replay bytes from `<dir>/<file_name>`, refusing symlinks and traversal.
pub fn load_replay_bytes(dir: &Path, file_name: &str) -> Result<Vec<u8>, String> {
    validate_file_name(file_name)?;
    if !ensure_regular_directory(dir, false)? {
        return Err("Replay directory does not exist.".into());
    }
    let path = dir.join(file_name);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(format!("Replay file {file_name} was not found."));
        }
        Err(error) => {
            return Err(format!(
                "Could not inspect replay file {file_name}: {error}"
            ));
        }
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("Replay storage refuses symlinks and non-regular files.".into());
    }
    if metadata.len() > MAX_REPLAY_FILE_BYTES as u64 {
        return Err(format!(
            "Replay file exceeds the {MAX_REPLAY_FILE_BYTES} byte size limit."
        ));
    }
    let file = File::open(&path)
        .map_err(|error| format!("Could not open replay file {file_name}: {error}"))?;
    let opened = file
        .metadata()
        .map_err(|error| format!("Could not inspect replay file {file_name}: {error}"))?;
    if !opened.is_file() {
        return Err("Replay storage refuses non-regular files.".into());
    }
    if opened.len() > MAX_REPLAY_FILE_BYTES as u64 {
        return Err(format!(
            "Replay file exceeds the {MAX_REPLAY_FILE_BYTES} byte size limit."
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_REPLAY_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read replay file {file_name}: {error}"))?;
    if bytes.is_empty() {
        return Err("Replay file is empty.".into());
    }
    if bytes.len() > MAX_REPLAY_FILE_BYTES {
        return Err(format!(
            "Replay file exceeds the {MAX_REPLAY_FILE_BYTES} byte size limit."
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_replay::Playback;
    use crate::test_support::TestDirectory;
    use w2_replay::{AcceptedCommand, Action, Control, Header, Limits, ReplayLog, Snapshot};

    fn sample_header(seed: u32) -> Header {
        Header {
            profile: 7,
            seed,
            configuration: [0x11; 32],
            resources: [0x22; 32],
            snapshot_version: 3,
        }
    }

    fn sample_log(header: Header) -> ReplayLog {
        ReplayLog::new(
            header,
            vec![AcceptedCommand {
                tick: 10,
                receipt: 1,
                input_ordinal: Some(1),
                epoch: 0,
                action: Action::Press(Control::Fire),
            }],
            vec![
                Snapshot {
                    tick: 10,
                    payload: vec![1, 2, 3, 4],
                },
                Snapshot {
                    tick: 60,
                    payload: vec![5, 6, 7, 8],
                },
            ],
            Limits::default(),
        )
        .expect("valid sample replay log")
    }

    #[test]
    fn round_trip_encode_save_list_and_load() {
        let root = TestDirectory::new("w2-action-replay-store");
        let replays_dir = root.join("replays");
        assert!(list_replays(&replays_dir).unwrap().is_empty());
        assert!(!replays_dir.exists());

        let header = sample_header(42);
        let log = sample_log(header);
        let encoded = log.encode(Limits::default()).unwrap();

        let saved_path = save_replay(&replays_dir, "clip_01", &encoded).unwrap();
        assert_eq!(saved_path, replays_dir.join("clip_01.w2replay"));
        assert!(saved_path.is_file());

        // Non-.w2replay and hidden temp entries are ignored by list_replays.
        fs::write(replays_dir.join("shared.w2sr"), b"other").unwrap();
        fs::write(replays_dir.join(".clip_01.w2replay.tmp.0"), b"temp").unwrap();
        fs::create_dir(replays_dir.join("nested.w2replay")).unwrap();

        let listed = list_replays(&replays_dir).unwrap();
        assert_eq!(listed, vec!["clip_01.w2replay".to_owned()]);

        let loaded = load_replay_bytes(&replays_dir, "clip_01.w2replay").unwrap();
        assert_eq!(loaded, encoded);

        let decoded = ReplayLog::decode(&loaded, header, Limits::default()).unwrap();
        assert_eq!(decoded, log);

        let checked = Playback::decode_log(&loaded, header).unwrap();
        assert_eq!(checked, log);
    }

    #[test]
    fn rejects_malformed_corrupt_and_incompatible_replays() {
        let root = TestDirectory::new("w2-action-replay-corrupt");
        let replays_dir = root.join("replays");
        let header = sample_header(100);
        let log = sample_log(header);
        let encoded = log.encode(Limits::default()).unwrap();

        // Corrupt magic bytes.
        let mut bad_magic = encoded.clone();
        bad_magic[0] ^= 0xff;
        save_replay(&replays_dir, "bad_magic", &bad_magic).unwrap();
        let loaded = load_replay_bytes(&replays_dir, "bad_magic.w2replay").unwrap();
        let err = Playback::decode_log(&loaded, header).unwrap_err();
        assert!(err.contains("W2REPLAY"), "unexpected error: {err}");

        // Truncated payload.
        let truncated = &encoded[..40];
        let err = Playback::decode_log(truncated, header).unwrap_err();
        assert!(err.contains("truncated"), "unexpected error: {err}");

        // Format version mismatch.
        let mut bad_version = encoded.clone();
        bad_version[8..10].copy_from_slice(&99u16.to_le_bytes());
        let err = Playback::decode_log(&bad_version, header).unwrap_err();
        assert!(err.contains("version"), "unexpected error: {err}");

        // Seed mismatch.
        let err = Playback::decode_log(&encoded, sample_header(999)).unwrap_err();
        assert!(err.contains("seed"), "unexpected error: {err}");

        // Configuration digest mismatch.
        let mut other_config = header;
        other_config.configuration[0] ^= 1;
        let err = Playback::decode_log(&encoded, other_config).unwrap_err();
        assert!(err.contains("configuration"), "unexpected error: {err}");

        // Resource/asset digest mismatch.
        let mut other_resources = header;
        other_resources.resources[0] ^= 1;
        let err = Playback::decode_log(&encoded, other_resources).unwrap_err();
        assert!(err.contains("assets"), "unexpected error: {err}");

        // Snapshot version mismatch.
        let mut other_snapshot = header;
        other_snapshot.snapshot_version += 1;
        let err = Playback::decode_log(&encoded, other_snapshot).unwrap_err();
        assert!(err.contains("snapshot version"), "unexpected error: {err}");

        // Empty file rejected by save and load.
        assert!(save_replay(&replays_dir, "empty", &[]).is_err());
        fs::write(replays_dir.join("empty.w2replay"), b"").unwrap();
        assert!(load_replay_bytes(&replays_dir, "empty.w2replay").is_err());
    }

    #[test]
    fn rejects_oversized_save_and_load() {
        let root = TestDirectory::new("w2-action-replay-oversized");
        let replays_dir = root.join("replays");
        let oversized = vec![0u8; MAX_REPLAY_FILE_BYTES + 1];

        let err = save_replay(&replays_dir, "too_big", &oversized).unwrap_err();
        assert!(err.contains("limit"), "unexpected error: {err}");
        assert!(!replays_dir.join("too_big.w2replay").exists());

        fs::create_dir_all(&replays_dir).unwrap();
        fs::write(replays_dir.join("huge.w2replay"), &oversized).unwrap();
        let err = load_replay_bytes(&replays_dir, "huge.w2replay").unwrap_err();
        assert!(err.contains("limit"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_path_traversal_and_non_w2replay_names() {
        let root = TestDirectory::new("w2-action-replay-traversal");
        let replays_dir = root.join("replays");
        fs::create_dir_all(&replays_dir).unwrap();
        fs::write(root.join("outside.w2replay"), b"W2REPLAY").unwrap();

        for bad_stem in [
            "",
            ".",
            "..",
            "../outside",
            "sub/clip",
            "sub\\clip",
            "clip.w2replay",
            ".hidden",
            "CON",
            "nul",
        ] {
            assert!(
                save_replay(&replays_dir, bad_stem, b"W2REPLAY").is_err(),
                "stem {bad_stem:?} should be rejected"
            );
        }

        for bad_name in [
            "",
            ".w2replay",
            "..w2replay",
            "../outside.w2replay",
            "sub/clip.w2replay",
            "sub\\clip.w2replay",
            "clip.txt",
            "clip.w2sr",
            "clip.W2REPLAY",
            "CON.w2replay",
        ] {
            assert!(
                load_replay_bytes(&replays_dir, bad_name).is_err(),
                "file name {bad_name:?} should be rejected"
            );
        }

        let traversed_dir = replays_dir.join("..");
        assert!(save_replay(&traversed_dir, "clip", b"W2REPLAY").is_err());
        assert!(list_replays(&traversed_dir).is_err());
        assert!(load_replay_bytes(&traversed_dir, "outside.w2replay").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks() {
        use std::os::unix::fs::symlink;

        let root = TestDirectory::new("w2-action-replay-symlink");
        let replays_dir = root.join("replays");
        fs::create_dir_all(&replays_dir).unwrap();

        let target = root.join("target.w2replay");
        fs::write(&target, b"W2REPLAY").unwrap();
        let link = replays_dir.join("linked.w2replay");
        symlink(&target, &link).unwrap();

        assert!(load_replay_bytes(&replays_dir, "linked.w2replay").is_err());
        assert!(save_replay(&replays_dir, "linked", b"W2REPLAY").is_err());
        assert!(list_replays(&replays_dir).unwrap().is_empty());

        let linked_dir = root.join("linked_replays");
        symlink(&replays_dir, &linked_dir).unwrap();
        assert!(save_replay(&linked_dir, "clip", b"W2REPLAY").is_err());
        assert!(list_replays(&linked_dir).is_err());
        assert!(load_replay_bytes(&linked_dir, "clip.w2replay").is_err());
    }
}
