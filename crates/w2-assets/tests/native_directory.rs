use std::fs;
use w2_assets::{AssetError, AssetSource, DirectoryLimits, NativeDirectory};

mod support;
use support::Fixture;

#[test]
fn reads_data_only_tree_without_executables_and_retains_original_names() {
    let fixture = Fixture::new();
    fixture.put("Data/Gfx/Gfx.dir", b"synthetic archive bytes");
    fixture.put("music/Track.ogg", b"synthetic audio bytes");
    let source = NativeDirectory::open(fixture.path()).unwrap();
    let abstraction: &dyn AssetSource = &source;
    let data = abstraction.read("data\\GFX\\GFX.DIR").unwrap();
    assert_eq!(data.info.path, "Data/Gfx/Gfx.dir");
    assert_eq!(data.info.bytes, 23);
    assert_eq!(data.bytes, b"synthetic archive bytes");
    assert_eq!(
        fs::read(fixture.path().join("Data/Gfx/Gfx.dir")).unwrap(),
        data.bytes
    );
    assert_eq!(
        source
            .files()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
        ["Data/Gfx/Gfx.dir", "music/Track.ogg"]
    );
    assert!(!fixture.path().join("worms2.exe").exists());
}

#[test]
fn accented_legacy_paths_reach_bulk_and_owned_stream_readers_without_spelling_loss() {
    use std::io::Read;
    let fixture = Fixture::new();
    fixture.put("Data/Wav/Speech/Français/Été.wav", b"synthetic legacy cue");
    let source = NativeDirectory::open(fixture.path()).unwrap();
    let data = source.read("DATA\\WAV\\SPEECH\\FRANÇAIS\\été.WAV").unwrap();
    assert_eq!(data.info.path, "Data/Wav/Speech/Français/Été.wav");
    assert_eq!(data.bytes, b"synthetic legacy cue");
    let mut stream = source
        .open_stream("data/wav/speech/français/ÉTÉ.wav", 100)
        .unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, data.bytes);
    assert_eq!(stream.info(), &data.info);
    for invalid in [
        "Data/Wav/Speech/Français/../Été.wav",
        "Data/COM¹.wav",
        "Data/漢.wav",
    ] {
        assert!(matches!(
            source.read(invalid),
            Err(AssetError::InvalidPath { .. })
        ));
    }
    assert_eq!(
        fs::read(fixture.path().join(&data.info.path)).unwrap(),
        data.bytes
    );
}

#[cfg(target_os = "linux")]
#[test]
fn accented_case_aliases_are_rejected_before_any_directory_is_admitted() {
    let fixture = Fixture::new();
    fixture.put("Français/é.wav", b"first");
    fixture.put("Français/É.wav", b"second");
    assert!(matches!(
        NativeDirectory::open(fixture.path()),
        Err(AssetError::CaseCollision { .. })
    ));
}

#[test]
fn reports_missing_files_and_directory_requests_actionably() {
    let fixture = Fixture::new();
    fixture.put("Data/file.bin", b"test");
    let source = NativeDirectory::open(fixture.path()).unwrap();
    let error = source.read("DATA/missing.bin").unwrap_err();
    assert_eq!(
        error,
        AssetError::Missing {
            path: "DATA/missing.bin".to_owned()
        }
    );
    assert!(error.to_string().contains("selected data folder"));
    assert!(matches!(
        source.read("data"),
        Err(AssetError::NotAFile { .. })
    ));
    assert!(matches!(
        NativeDirectory::open(fixture.path().join("Data/file.bin")),
        Err(AssetError::NotADirectory { .. })
    ));
}

#[test]
fn rejects_paths_that_could_read_outside_the_selected_data_root() {
    let fixture = Fixture::new();
    fixture.put("file.bin", b"test");
    let source = NativeDirectory::open(fixture.path()).unwrap();
    for path in [
        "../file.bin",
        "/file.bin",
        "C:\\file.bin",
        "Data\\..\\file.bin",
        "file.bin:extra",
    ] {
        assert!(matches!(
            source.read(path),
            Err(AssetError::InvalidPath { .. })
        ));
    }
}

#[test]
fn bounds_metadata_entry_depth_and_path_budgets() {
    let fixture = Fixture::new();
    fixture.put("one.bin", b"a");
    fixture.put("two.bin", b"b");
    let limits = DirectoryLimits {
        max_entries: 1,
        ..DirectoryLimits::default()
    };
    assert!(matches!(
        NativeDirectory::with_limits(fixture.path(), limits),
        Err(AssetError::IndexLimit {
            limit: "entry count",
            ..
        })
    ));
    let limits = DirectoryLimits {
        max_path_bytes: 1,
        ..DirectoryLimits::default()
    };
    assert!(matches!(
        NativeDirectory::with_limits(fixture.path(), limits),
        Err(AssetError::IndexLimit {
            limit: "path bytes",
            ..
        })
    ));
    let nested = Fixture::new();
    nested.put("Data/Gfx/file.bin", b"test");
    let limits = DirectoryLimits {
        max_depth: 1,
        ..DirectoryLimits::default()
    };
    assert!(matches!(
        NativeDirectory::with_limits(nested.path(), limits),
        Err(AssetError::IndexLimit {
            limit: "directory depth",
            ..
        })
    ));
}

#[test]
fn bounds_reads_before_allocation_and_handles_empty_files() {
    let fixture = Fixture::new();
    fixture.put("large.bin", b"abcdef");
    fixture.put("empty.bin", b"");
    let limits = DirectoryLimits {
        max_file_bytes: 5,
        ..DirectoryLimits::default()
    };
    let source = NativeDirectory::with_limits(fixture.path(), limits).unwrap();
    assert!(matches!(
        source.read("large.bin"),
        Err(AssetError::FileTooLarge {
            bytes: 6,
            maximum: 5,
            ..
        })
    ));
    assert!(source.read("empty.bin").unwrap().bytes.is_empty());
    let limits = DirectoryLimits {
        max_file_bytes: usize::MAX,
        ..DirectoryLimits::default()
    };
    assert!(matches!(
        NativeDirectory::with_limits(fixture.path(), limits),
        Err(AssetError::InvalidLimits("file bytes"))
    ));
}

#[test]
fn refuses_observable_file_changes_after_indexing() {
    let fixture = Fixture::new();
    fixture.put("Data/file.bin", b"before");
    let source = NativeDirectory::open(fixture.path()).unwrap();
    fixture.put("Data/file.bin", b"after-with-different-length");
    assert!(matches!(
        source.read("Data/file.bin"),
        Err(AssetError::SourceChanged { .. })
    ));
}

#[cfg(unix)]
#[test]
fn refuses_observable_directory_changes_without_depending_on_clock_resolution() {
    let fixture = Fixture::new();
    fixture.put("Data/file.bin", b"stable");
    // Rapid edits may share the filesystem's cached timestamp. Index a known
    // old mtime so creating another entry makes metadata observably distinct.
    fs::File::open(fixture.path().join("Data"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    let source = NativeDirectory::open(fixture.path()).unwrap();
    fixture.put("Data/new.bin", b"new");
    assert!(matches!(
        source.read("Data/file.bin"),
        Err(AssetError::SourceChanged { .. })
    ));
}

#[cfg(unix)]
#[test]
fn rejects_case_collisions_in_files_and_directory_components() {
    let fixture = Fixture::new();
    fixture.put("Data/one.bin", b"one");
    fixture.put("data/two.bin", b"two");
    if fs::read_dir(fixture.path()).unwrap().count() == 2 {
        let error = NativeDirectory::open(fixture.path()).unwrap_err();
        assert!(
            matches!(error, AssetError::CaseCollision { first, second } if first == "Data" && second == "data")
        );
    }
    let fixture = Fixture::new();
    fixture.put("One.bin", b"one");
    fixture.put("one.bin", b"two");
    if fs::read_dir(fixture.path()).unwrap().count() == 2 {
        assert!(matches!(
            NativeDirectory::open(fixture.path()),
            Err(AssetError::CaseCollision { .. })
        ));
    }
}

#[cfg(unix)]
#[test]
fn rejects_file_directory_and_root_symlinks_even_when_targets_are_inside() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    fixture.put("file.bin", b"inside");
    symlink(
        fixture.path().join("file.bin"),
        fixture.path().join("alias.bin"),
    )
    .unwrap();
    assert!(matches!(
        NativeDirectory::open(fixture.path()),
        Err(AssetError::Symlink { .. })
    ));
    fs::remove_file(fixture.path().join("alias.bin")).unwrap();
    fs::create_dir(fixture.path().join("Data")).unwrap();
    symlink(fixture.path().join("Data"), fixture.path().join("alias")).unwrap();
    assert!(matches!(
        NativeDirectory::open(fixture.path()),
        Err(AssetError::Symlink { .. })
    ));
    let wrapper = Fixture::new();
    symlink(fixture.path(), wrapper.path().join("root")).unwrap();
    assert!(matches!(
        NativeDirectory::open(wrapper.path().join("root")),
        Err(AssetError::Symlink { .. })
    ));
}

#[cfg(unix)]
#[test]
fn rejects_post_index_symlink_escape_and_literal_windows_separators() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let outside = Fixture::new();
    fixture.put("file.bin", b"inside");
    outside.put("secret.bin", b"outside");
    let source = NativeDirectory::open(fixture.path()).unwrap();
    fs::remove_file(fixture.path().join("file.bin")).unwrap();
    symlink(
        outside.path().join("secret.bin"),
        fixture.path().join("file.bin"),
    )
    .unwrap();
    assert!(matches!(
        source.read("file.bin"),
        Err(AssetError::SourceChanged { .. }) | Err(AssetError::Symlink { .. })
    ));
    let fixture = Fixture::new();
    fixture.put("literal\\separator.bin", b"test");
    assert!(matches!(
        NativeDirectory::open(fixture.path()),
        Err(AssetError::UnsupportedEntry { .. })
    ));
}
