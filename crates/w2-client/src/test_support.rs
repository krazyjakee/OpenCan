//! Temporary directories and synthetic files shared by client integration tests.

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug)]
pub(crate) struct TestDirectory(PathBuf);

impl TestDirectory {
    pub(crate) fn new(prefix: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        assert!(
            prefix
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        );
        loop {
            let path = std::env::temp_dir().join(format!(
                "{prefix}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("Cannot create test directory {}: {error}", path.display()),
            }
        }
    }

    /// A fresh directory holding each `(relative path, bytes)` file.
    pub(crate) fn with_files<P: AsRef<Path>, B: AsRef<[u8]>>(
        prefix: &str,
        files: &[(P, B)],
    ) -> Self {
        let directory = Self::new(prefix);
        write_files(&directory, files);
        directory
    }
}

/// Writes each `(relative path, bytes)` file below `root`, creating parents.
pub(crate) fn write_files<P: AsRef<Path>, B: AsRef<[u8]>>(root: &Path, files: &[(P, B)]) {
    for (path, bytes) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

/// The named member of a synthetic `(path, bytes)` file list.
pub(crate) fn file_mut<'a>(files: &'a mut [(&str, Vec<u8>)], path: &str) -> &'a mut Vec<u8> {
    &mut files
        .iter_mut()
        .find(|(name, _)| *name == path)
        .unwrap_or_else(|| panic!("fixture has no {path}"))
        .1
}

impl Deref for TestDirectory {
    type Target = PathBuf;

    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl AsRef<Path> for TestDirectory {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl From<&TestDirectory> for PathBuf {
    fn from(directory: &TestDirectory) -> Self {
        directory.0.clone()
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        // A fixture may already have removed its root while testing failure.
        // Cleanup must also work while unwinding from a failed assertion.
        let _ = fs::remove_dir_all(&self.0);
    }
}
