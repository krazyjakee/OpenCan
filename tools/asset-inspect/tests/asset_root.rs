//! Synthetic developer CLI integration, with no original assets or executables.

use std::fs;
use std::process::{Command, Output};

mod support;
use support::{Fixture, image, sprite};

impl Fixture {
    fn run(&self, path: &str, flags: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
            .arg("--asset-root")
            .arg(&self.0)
            .arg(path)
            .args(flags)
            .output()
            .unwrap()
    }
}

fn archive() -> Vec<u8> {
    archive_for("mask.img", &image())
}

fn archive_for(name: &str, payload: &[u8]) -> Vec<u8> {
    let mut bytes = b"DIR\x1a\0\0\0\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(payload);
    let base = bytes.len();
    let table = 4 + w2_formats::archive::BUCKETS * 4;
    bytes.resize(base + table, 0);
    bytes[base..base + 4].copy_from_slice(&10_u32.to_le_bytes());
    let head = base + 4 + w2_formats::archive::name_bucket(name) * 4;
    bytes[head..head + 4].copy_from_slice(&(table as u32).to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&12_u32.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(name.as_bytes());
    bytes.push(0);
    while !(bytes.len() - base).is_multiple_of(4) {
        bytes.push(0);
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes[8..12].copy_from_slice(&(base as u32).to_le_bytes());
    bytes
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn reads_case_variant_path_from_data_only_root_and_retains_original_filename() {
    let fixture = Fixture::new();
    fixture.put("Data/Img/Sample.img", &image());
    let output = fixture.run("data\\IMG\\SAMPLE.IMG", &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("Resolved asset: Data/Img/Sample.img"));
    assert!(stdout(&output).contains("IMG structure: 8 × 2"));
    assert!(!fixture.0.join("worms2.exe").exists());
    assert_eq!(
        fs::read(fixture.0.join("Data/Img/Sample.img")).unwrap(),
        image()
    );
}

#[test]
fn preserves_direct_file_mode() {
    let fixture = Fixture::new();
    fixture.put("Sample.img", &image());
    let output = Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
        .arg(fixture.0.join("Sample.img"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("IMG structure: 8 × 2"));
    assert!(!stdout(&output).contains("Asset root:"));
}

#[test]
fn keeps_archive_summary_entry_selection_and_image_checks_with_asset_root() {
    let fixture = Fixture::new();
    fixture.put("Data/Gfx/Sprites.dir", &archive());
    let output = fixture.run("data/gfx/sprites.DIR", &["--summary", "--check-images"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("DIR index: 1 entries"));
    assert!(stdout(&output).contains("Checked IMG records: 1"));
    assert!(!stdout(&output).contains("mask.img\toffset="));
    let output = fixture.run(
        "DATA/GFX/SPRITES.DIR",
        &["--entry", "MASK.IMG", "--summary", "--check-images"],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("Selected entry: mask.img"));
    assert!(stdout(&output).contains("IMG structure: 8 × 2"));
    assert!(stdout(&output).contains("Checked IMG records: 1"));
}

#[test]
fn reports_missing_paths_traversal_and_malformed_format_without_writes() {
    let fixture = Fixture::new();
    let mut malformed = image();
    malformed[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    fixture.put("Data/Bad.img", &malformed);
    let missing = fixture.run("data/missing.img", &[]);
    assert!(!missing.status.success());
    assert!(stderr(&missing).contains("Missing asset"));
    assert!(stderr(&missing).contains("data/missing.img"));
    let traversal = fixture.run("../outside.img", &[]);
    assert!(!traversal.status.success());
    assert!(stderr(&traversal).contains("Invalid asset path"));
    let invalid = fixture.run("DATA/BAD.IMG", &[]);
    assert!(!invalid.status.success());
    assert!(stderr(&invalid).contains("invalid or unsupported IMG record"));
    assert_eq!(fs::read(fixture.0.join("Data/Bad.img")).unwrap(), malformed);
    assert!(!fixture.0.join("cache").exists());
}

#[cfg(unix)]
#[test]
fn reports_ambiguous_case_directory_components() {
    let fixture = Fixture::new();
    fixture.put("Data/one.img", &image());
    fixture.put("data/two.img", &image());
    if fs::read_dir(&fixture.0).unwrap().count() != 2 {
        return; // This fixture needs a case-sensitive filesystem.
    }
    let output = fixture.run("Data/one.img", &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("Ambiguous asset names"));
    assert!(stderr(&output).contains("\"Data\""));
    assert!(stderr(&output).contains("\"data\""));
}

#[test]
fn rejects_missing_asset_root_value_and_relative_filename() {
    let fixture = Fixture::new();
    for arguments in [
        vec!["--asset-root".to_owned()],
        vec![
            "--asset-root".to_owned(),
            fixture.0.to_string_lossy().into_owned(),
        ],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
            .args(arguments)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
    }
}

fn landscape() -> Vec<u8> {
    let mut bytes = b"LND\x1a\0\0\0\0".to_vec();
    for word in [1920_u32, 696, 0x1234, 0, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for _ in 0..4 {
        bytes.extend_from_slice(&image());
    }
    for name in [
        b"Data/LEVEL/GULF/LEVEL.DIR".as_slice(),
        b"Synthetic".as_slice(),
    ] {
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name);
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

#[test]
fn reports_signed_sprite_origins_and_terrain_sources_without_changing_files() {
    let fixture = Fixture::new();
    let spr = sprite(b"Synthetic");
    let lnd = landscape();
    fixture.put("Data/synthetic.spr", &spr);
    fixture.put("Data/land.dat", &lnd);
    let archive = archive_for("synthetic.spr", &spr);
    fixture.put("Data/synthetic.dir", &archive);
    let selected = fixture.run(
        "Data/synthetic.dir",
        &["--entry", "synthetic.spr", "--frames"],
    );
    assert!(selected.status.success(), "{}", stderr(&selected));
    assert!(stdout(&selected).contains("origin=(-3,-2)"));
    let output = fixture.run("Data/synthetic.spr", &["--frames"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("SPR metadata:"));
    assert!(stdout(&output).contains("origin=(-3,-2)"));
    assert!(stdout(&output).contains("extent=4x1"));
    let output = fixture.run("Data/land.dat", &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("visual IMG ordinal 0, mono collision ordinal 1"));
    assert!(stdout(&output).contains("Data/LEVEL/GULF/LEVEL.DIR"));
    assert_eq!(fs::read(fixture.0.join("Data/synthetic.spr")).unwrap(), spr);
    assert_eq!(fs::read(fixture.0.join("Data/land.dat")).unwrap(), lnd);
    assert_eq!(
        fs::read(fixture.0.join("Data/synthetic.dir")).unwrap(),
        archive
    );
    assert_eq!(fs::read_dir(fixture.0.join("Data")).unwrap().count(), 3);
}

#[test]
fn exposes_lazy_theme_status_and_selected_archive_entry_diagnostics() {
    let fixture = Fixture::new();
    let bytes = archive();
    fixture.put("Data/LEVEL/GULF/LEVEL.DIR", &bytes);
    let output = Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
        .arg("--asset-root")
        .arg(&fixture.0)
        .arg("--themes")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("Theme Level/GULF: archive Ready, sidecar Missing"));
    assert!(!stdout(&output).contains("mask.img"));
    let conflict = Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
        .arg("--asset-root")
        .arg(&fixture.0)
        .args(["--themes", "--theme", "level:GULF"])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    let output = Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
        .arg("--asset-root")
        .arg(&fixture.0)
        .args(["--theme", "level:gulf"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("mask.img"));
    assert!(stdout(&output).contains("metadata=Image"));
    assert!(stdout(&output).contains("missing roles:"));
    assert_eq!(
        fs::read(fixture.0.join("Data/LEVEL/GULF/LEVEL.DIR")).unwrap(),
        bytes
    );
    assert_eq!(
        fs::read_dir(fixture.0.join("Data/LEVEL/GULF"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn rejects_malformed_sprite_and_irrelevant_or_incomplete_diagnostic_flags() {
    let fixture = Fixture::new();
    let mut malformed = sprite(b"Synthetic");
    malformed[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    fixture.put("Data/bad.spr", &malformed);
    fixture.put("Data/good.img", &image());
    fixture.put("Data/good.dir", &archive());
    let output = fixture.run("Data/bad.spr", &["--frames"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("invalid or unsupported SPR"));
    for (path, flags) in [
        ("Data/good.img", vec!["--frames"]),
        ("Data/good.dir", vec!["--frames"]),
        ("Data/good.dir", vec!["--entry", "mask.img", "--frames"]),
        ("Data/good.img", vec!["--theme", "level:GULF"]),
    ] {
        assert!(!fixture.run(path, &flags).status.success());
    }
    for flags in [
        vec!["--frames"],
        vec!["--themes"],
        vec!["--theme"],
        vec!["--theme", "unknown:GULF"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_w2-asset-inspect"))
            .args(flags)
            .output()
            .unwrap();
        assert!(!output.status.success());
    }
    assert_eq!(fs::read(fixture.0.join("Data/bad.spr")).unwrap(), malformed);
    assert_eq!(fs::read_dir(fixture.0.join("Data")).unwrap().count(), 3);
}
