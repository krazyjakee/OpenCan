use std::fs;
use w2_assets::{AssetError, AssetSource, NativeDirectory};

mod support;
use support::Fixture;

/// A data root holding one cached asset snapshot.
fn snapshot() -> Fixture {
    let files = Fixture::new();
    files.put("Data/asset.bin", b"initial snapshot");
    files
}

#[test]
fn validate_without_reading_rejects_changed_cached_files_and_parent_replacement() {
    let files = snapshot();
    let source = NativeDirectory::open(&files.0).unwrap();
    let cached = source.read("Data/asset.bin").unwrap();
    source.validate("DATA\\ASSET.BIN").unwrap();
    assert_eq!(cached.bytes, b"initial snapshot");
    fs::write(files.0.join("Data/asset.bin"), b"a different byte extent").unwrap();
    assert!(matches!(
        source.validate("Data/asset.bin"),
        Err(AssetError::SourceChanged { .. })
    ));
    let source = NativeDirectory::open(&files.0).unwrap();
    fs::rename(files.0.join("Data"), files.0.join("Previous")).unwrap();
    fs::create_dir(files.0.join("Data")).unwrap();
    fs::write(files.0.join("Data/asset.bin"), b"a different byte extent").unwrap();
    assert!(matches!(
        source.validate("Data/asset.bin"),
        Err(AssetError::SourceChanged { .. })
    ));
}

#[test]
fn adding_a_previously_missing_optional_sidecar_invalidates_its_parent() {
    let files = snapshot();
    let source = NativeDirectory::open(&files.0).unwrap();
    assert!(matches!(
        source.validate("Data/optional.txt"),
        Err(AssetError::Missing { .. })
    ));
    fs::write(files.0.join("Data/optional.txt"), b"new value").unwrap();
    assert!(matches!(
        source.validate("Data/optional.txt"),
        Err(AssetError::SourceChanged { .. })
    ));
}

#[cfg(unix)]
#[test]
fn a_symlink_cannot_satisfy_a_retained_cached_asset() {
    let files = snapshot();
    let source = NativeDirectory::open(&files.0).unwrap();
    fs::remove_file(files.0.join("Data/asset.bin")).unwrap();
    std::os::unix::fs::symlink("../outside", files.0.join("Data/asset.bin")).unwrap();
    assert!(source.validate("Data/asset.bin").is_err());
}
