//! Temporary directories and procedural asset bytes shared by the CLI tests.
#![allow(dead_code)] // Each integration test binary uses a different subset.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

/// A uniquely named temporary directory removed when the fixture drops.
pub struct Fixture(pub PathBuf);

impl Fixture {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "w2-inspect-fixture-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub fn put(&self, name: &str, bytes: &[u8]) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn entries(&self) -> Vec<PathBuf> {
        let mut entries: Vec<_> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into())
            .collect();
        entries.sort();
        entries
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A 1x2 eight-bit image with two opaque pixel bytes.
pub fn image() -> Vec<u8> {
    let mut bytes = b"IMG\x1a".to_vec();
    bytes.extend_from_slice(&17_u32.to_le_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&8_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&[0xaa, 0x55]);
    bytes
}

/// A one-frame sprite with signed origins, named by the NUL-terminated `name`.
pub fn sprite(name: &[u8]) -> Vec<u8> {
    let mut bytes = b"SPR\x1a\0\0\0\0".to_vec();
    bytes.extend_from_slice(name);
    bytes.push(0);
    bytes.extend_from_slice(&0xc008_u16.to_le_bytes());
    bytes.extend_from_slice(&80_u16.to_le_bytes());
    bytes.extend_from_slice(&[0x42; 240]);
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // Auxiliary count.
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    for field in [0_u16, 4, 1, 1] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    for field in [-3_i16, -2, 1, -1] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    bytes.extend_from_slice(&[0, 1, 2, 3, 0x80, 0]);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}
