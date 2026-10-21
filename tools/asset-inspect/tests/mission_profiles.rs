//! End-to-end import-profile routing with procedural fixtures only.
use std::fs;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(std::path::PathBuf);
impl Fixture {
    fn new(bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!(
            "w2-mission-import-{}-{}.dat",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&path, bytes).unwrap();
        Self(path)
    }
    fn inspect(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
            .arg(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn descriptor() -> Vec<u8> {
    w2_formats::mission_descriptor::FIELD_NAMES
        .iter()
        .map(|key| format!("{key}=007\r\n"))
        .collect::<String>()
        .into_bytes()
}

#[test]
fn imports_descriptor_in_normal_inspector_without_mutating_input() {
    let bytes = descriptor();
    let fixture = Fixture::new(&bytes);
    let output = fixture.inspect(&["--profile", "mission-dat"]);
    assert!(output.status.success(), "{:?}", output);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("16 checked fields"));
    assert!(text.contains("round_time=7"));
    assert_eq!(fs::read(&fixture.0).unwrap(), bytes);
}

#[test]
fn crc_exception_is_scoped_to_explicit_mission_profile_and_never_falls_back() {
    let fixture = Fixture::new(&descriptor());
    for args in [
        vec!["--allow-known-mission-crc"],
        vec!["--profile", "mission-dat", "--allow-known-mission-crc"],
        vec!["--profile", "mission-lev", "--allow-known-mission-crc"],
        vec!["--profile", "start"],
        vec!["--profile", "mono-bmp"],
    ] {
        assert!(!fixture.inspect(&args).status.success(), "{args:?}");
    }
}

#[test]
fn incompatible_repeated_and_incomplete_profile_arguments_are_rejected() {
    let fixture = Fixture::new(&descriptor());
    for args in [
        vec!["--profile"],
        vec!["--profile", "unknown"],
        vec!["--profile", "mission-dat", "--summary"],
        vec!["--profile", "mission-dat", "--frames"],
        vec!["--profile", "mission-dat", "--profile", "start"],
    ] {
        assert!(!fixture.inspect(&args).status.success(), "{args:?}");
    }
}
