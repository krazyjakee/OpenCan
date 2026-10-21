//! Owned streams opened through the native directory index.
//! Portable metadata checks detect observable changes, not atomic containment.

use super::{Fingerprint, NativeDirectory, io_error};
use crate::{AssetError, AssetInfo};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

/// Streaming has its own hard bound, independent of full-buffer read limits.
pub const MAX_STREAM_BYTES: u64 = 256 * 1024 * 1024;

/// Read-only owned file with retained casing, length and indexed fingerprint.
/// No native path/handle getter is exposed. After opening, checks apply to the
/// owned handle; the stream never follows a replacement pathname to another file.
pub struct AssetStream {
    file: File,
    info: AssetInfo,
    fingerprint: Fingerprint,
    position: u64,
    changed: bool,
}

impl AssetStream {
    pub fn info(&self) -> &AssetInfo {
        &self.info
    }

    fn contextual(&self, error: io::Error) -> io::Error {
        let kind = error.kind();
        io::Error::new(kind, io_error(&self.info.path, error))
    }

    fn changed_error(&self) -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidData,
            AssetError::SourceChanged {
                path: self.info.path.clone(),
            },
        )
    }

    fn check_file(&mut self) -> io::Result<()> {
        if self.changed {
            return Err(self.changed_error());
        }
        let metadata = self
            .file
            .metadata()
            .map_err(|error| self.contextual(error))?;
        if !metadata.is_file() || Fingerprint::of(&metadata) != self.fingerprint {
            self.changed = true;
            return Err(self.changed_error());
        }
        Ok(())
    }
}

impl NativeDirectory {
    pub fn open_stream(&self, path: &str, maximum: u64) -> Result<AssetStream, AssetError> {
        // Reject unsupported caller budgets before path resolution/opening.
        if maximum == 0 || maximum > MAX_STREAM_BYTES {
            return Err(AssetError::InvalidLimits("stream bytes"));
        }
        let info = self.info(path)?;
        if info.bytes > maximum {
            return Err(AssetError::FileTooLarge {
                path: info.path.clone(),
                bytes: info.bytes,
                maximum: usize::try_from(maximum).unwrap_or(usize::MAX),
            });
        }
        let expected = &self.entries[&info.path.to_lowercase()].fingerprint;
        let (file, _) = self.open_indexed_file(info)?;
        self.checked_path(&info.path)?;
        let final_metadata = file
            .metadata()
            .map_err(|error| io_error(&info.path, error))?;
        if !final_metadata.is_file() || Fingerprint::of(&final_metadata) != *expected {
            return Err(AssetError::SourceChanged {
                path: info.path.clone(),
            });
        }
        Ok(AssetStream {
            file,
            info: info.clone(),
            fingerprint: expected.clone(),
            position: 0,
            changed: false,
        })
    }
}

impl Read for AssetStream {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        self.check_file()?;
        let remaining = self
            .info
            .bytes
            .checked_sub(self.position)
            .ok_or_else(|| self.changed_error())?;
        let count = usize::try_from(remaining.min(output.len() as u64)).unwrap_or(output.len());
        // Zero-length reads and indexed EOF still check for observed changes.
        if count == 0 {
            return Ok(0);
        }
        let read = self
            .file
            .read(&mut output[..count])
            .map_err(|error| self.contextual(error))?;
        self.position += read as u64;
        self.check_file()?;
        if read == 0 {
            // An unexpected early EOF cannot become valid audio completion.
            self.changed = true;
            return Err(self.changed_error());
        }
        Ok(read)
    }
}

impl Seek for AssetStream {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.check_file()?;
        let target = match from {
            SeekFrom::Start(value) => i128::from(value),
            SeekFrom::Current(offset) => i128::from(self.position) + i128::from(offset),
            SeekFrom::End(offset) => i128::from(self.info.bytes) + i128::from(offset),
        };
        if target < 0 || target > i128::from(self.info.bytes) {
            return Err(self.contextual(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Stream seek must stay within indexed file length",
            )));
        }
        let actual = self
            .file
            .seek(SeekFrom::Start(target as u64))
            .map_err(|error| self.contextual(error))?;
        self.check_file()?;
        if actual != target as u64 {
            self.changed = true;
            return Err(self.changed_error());
        }
        self.position = actual;
        Ok(actual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AssetSource, native::DirectoryLimits};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "w2-stream-synthetic-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn put(&self, path: &str, bytes: &[u8]) {
            let full = self.0.join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, bytes).unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn small_bulk_budget_does_not_prevent_bounded_owned_streaming() {
        let fixture = Fixture::new();
        let bytes = b"synthetic streamed bytes";
        fixture.put("Data/Music/Tone.ogg", bytes);
        let directory = NativeDirectory::with_limits(
            &fixture.0,
            DirectoryLimits {
                max_file_bytes: 4,
                ..DirectoryLimits::default()
            },
        )
        .unwrap();
        assert!(matches!(
            directory.read("data/music/tone.ogg"),
            Err(AssetError::FileTooLarge { maximum: 4, .. })
        ));
        let mut stream = directory.open_stream("DATA\\MUSIC\\TONE.OGG", 64).unwrap();
        assert_eq!(stream.info().path, "Data/Music/Tone.ogg");
        assert_eq!(stream.info().bytes, bytes.len() as u64);
        let mut prefix = [0; 9];
        stream.read_exact(&mut prefix).unwrap();
        assert_eq!(&prefix, b"synthetic");
        assert_eq!(
            stream.seek(SeekFrom::End(-5)).unwrap(),
            bytes.len() as u64 - 5
        );
        let mut tail = [0; 5];
        stream.read_exact(&mut tail).unwrap();
        assert_eq!(&tail, b"bytes");
        assert_eq!(stream.read(&mut [0; 4]).unwrap(), 0);
        assert_eq!(stream.seek(SeekFrom::Start(0)).unwrap(), 0);
        let mut streamed = Vec::new();
        stream.read_to_end(&mut streamed).unwrap(); // Only 24 procedural bytes.
        assert_eq!(streamed, bytes);
        assert_eq!(
            fs::read(fixture.0.join("Data/Music/Tone.ogg")).unwrap(),
            bytes
        );
        assert_eq!(
            fs::read_dir(fixture.0.join("Data/Music")).unwrap().count(),
            1
        );
    }

    #[test]
    fn seek_bounds_preserve_position_and_context_for_rejected_offsets() {
        let fixture = Fixture::new();
        fixture.put("Tone.wav", b"abcdef");
        let directory = NativeDirectory::open(&fixture.0).unwrap();
        let mut stream = directory.open_stream("tone.wav", 6).unwrap();
        assert_eq!(stream.seek(SeekFrom::Start(2)).unwrap(), 2);
        for from in [
            SeekFrom::Start(7),
            SeekFrom::Start(u64::MAX),
            SeekFrom::Current(i64::MIN),
            SeekFrom::Current(i64::MAX),
            SeekFrom::End(1),
            SeekFrom::End(-7),
        ] {
            let error = stream.seek(from).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
            assert!(error.to_string().contains("Tone.wav"));
            assert_eq!(stream.stream_position().unwrap(), 2);
        }
        let mut one = [0];
        stream.read_exact(&mut one).unwrap();
        assert_eq!(one, [b'c']);
        assert_eq!(stream.seek(SeekFrom::End(0)).unwrap(), 6);
        assert_eq!(stream.read(&mut one).unwrap(), 0);
    }

    #[test]
    fn invalid_limits_oversize_missing_directory_and_traversal_are_rejected() {
        let fixture = Fixture::new();
        fixture.put("Data/Tone.wav", b"123456");
        let directory = NativeDirectory::open(&fixture.0).unwrap();
        for maximum in [0, MAX_STREAM_BYTES + 1, u64::MAX] {
            assert!(matches!(
                directory.open_stream("Data/Tone.wav", maximum),
                Err(AssetError::InvalidLimits("stream bytes"))
            ));
        }
        assert!(matches!(
            directory.open_stream("data/tone.wav", 5),
            Err(AssetError::FileTooLarge {
                bytes: 6,
                maximum: 5,
                ..
            })
        ));
        assert!(matches!(
            directory.open_stream("missing.wav", 64),
            Err(AssetError::Missing { .. })
        ));
        assert!(matches!(
            directory.open_stream("Data", 64),
            Err(AssetError::NotAFile { .. })
        ));
        for path in [
            "../Tone.wav",
            "Data/../Tone.wav",
            "/Data/Tone.wav",
            "C:\\Tone.wav",
        ] {
            assert!(matches!(
                directory.open_stream(path, 64),
                Err(AssetError::InvalidPath { .. })
            ));
        }
        assert_eq!(
            fs::read(fixture.0.join("Data/Tone.wav")).unwrap(),
            b"123456"
        );
    }

    #[test]
    fn mutation_before_open_rejects_the_indexed_fingerprint() {
        let fixture = Fixture::new();
        fixture.put("Tone.wav", b"original");
        let directory = NativeDirectory::open(&fixture.0).unwrap();
        fixture.put("Tone.wav", b"changed-length");
        assert!(matches!(
            directory.open_stream("tone.wav", 64),
            Err(AssetError::SourceChanged { .. })
        ));
        assert_eq!(
            fs::read(fixture.0.join("Tone.wav")).unwrap(),
            b"changed-length"
        );
    }

    #[test]
    fn mutation_after_open_rejects_reads_and_seeks_with_retained_filename() {
        let fixture = Fixture::new();
        fixture.put("Tone.wav", b"original");
        let directory = NativeDirectory::open(&fixture.0).unwrap();
        let mut stream = directory.open_stream("tone.wav", 64).unwrap();
        let mut prefix = [0; 2];
        stream.read_exact(&mut prefix).unwrap();
        assert_eq!(&prefix, b"or");
        fixture.put("Tone.wav", b"changed-length");
        let mut destination = [0xa5; 2];
        let error = stream.read(&mut destination).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("Tone.wav"));
        assert_eq!(destination, [0xa5; 2]);
        assert!(stream.seek(SeekFrom::Start(0)).is_err());
        assert_eq!(stream.info().bytes, 8);
        assert_eq!(
            fs::read(fixture.0.join("Tone.wav")).unwrap(),
            b"changed-length"
        );
    }

    #[test]
    fn owned_stream_is_send_and_survives_index_drop() {
        fn assert_send<T: Send>() {}
        assert_send::<AssetStream>();
        let fixture = Fixture::new();
        fixture.put("Tone.wav", b"owned");
        let directory = NativeDirectory::open(&fixture.0).unwrap();
        let mut stream = directory.open_stream("tone.wav", 64).unwrap();
        drop(directory);
        let mut bytes = [0; 5];
        stream.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"owned");
        assert_eq!(fs::read(fixture.0.join("Tone.wav")).unwrap(), b"owned");
    }

    #[cfg(unix)]
    #[test]
    fn replaced_path_or_symlink_cannot_be_opened_through_the_stale_index() {
        use std::os::unix::fs::symlink;
        let fixture = Fixture::new();
        fixture.put("Tone.wav", b"original");
        fixture.put("Other.wav", b"replacement");
        let directory = NativeDirectory::open(&fixture.0).unwrap();
        fs::remove_file(fixture.0.join("Tone.wav")).unwrap();
        symlink("Other.wav", fixture.0.join("Tone.wav")).unwrap();
        assert!(matches!(
            directory.open_stream("tone.wav", 64),
            Err(AssetError::Symlink { .. } | AssetError::SourceChanged { .. })
        ));
        assert_eq!(
            fs::read_link(fixture.0.join("Tone.wav")).unwrap(),
            PathBuf::from("Other.wav")
        );
        assert_eq!(
            fs::read(fixture.0.join("Other.wav")).unwrap(),
            b"replacement"
        );
        assert!(matches!(
            NativeDirectory::open(&fixture.0),
            Err(AssetError::Symlink { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn replaced_path_after_open_never_redirects_reads_to_the_replacement() {
        let fixture = Fixture::new();
        fixture.put("Tone.wav", b"original");
        fixture.put("Other.wav", b"REPLACED");
        let directory = NativeDirectory::open(&fixture.0).unwrap();
        let mut stream = directory.open_stream("tone.wav", 64).unwrap();
        fs::rename(fixture.0.join("Other.wav"), fixture.0.join("Tone.wav")).unwrap();
        // Unlink metadata changes may be observable, depending on filesystem
        // timestamp resolution. The owned handle never follows replacement names.
        let mut bytes = [0; 8];
        match stream.read(&mut bytes) {
            Ok(read) => {
                assert_eq!(read, 8);
                assert_eq!(&bytes, b"original");
            }
            Err(error) => {
                assert_eq!(error.kind(), io::ErrorKind::InvalidData);
                assert!(error.to_string().contains("Tone.wav"));
            }
        }
        assert_ne!(&bytes, b"REPLACED");
        assert_eq!(stream.info().path, "Tone.wav");
        assert_eq!(fs::read(fixture.0.join("Tone.wav")).unwrap(), b"REPLACED");
    }
}
