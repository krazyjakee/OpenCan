use super::*;
use std::cell::Cell;
use w2_formats::archive::{BUCKETS, name_bucket};
use w2_formats::sprite::SpriteEnvelope;

struct MemorySource {
    data: AssetData,
    reads: Cell<usize>,
}

impl MemorySource {
    fn new(path: &str, bytes: Vec<u8>) -> Self {
        Self {
            data: AssetData {
                info: AssetInfo {
                    path: path.into(),
                    bytes: bytes.len() as u64,
                },
                bytes,
            },
            reads: Cell::new(0),
        }
    }
}

impl AssetSource for MemorySource {
    fn read(&self, path: &str) -> Result<AssetData, AssetError> {
        assert_eq!(path, self.data.info.path);
        self.reads.set(self.reads.get() + 1);
        Ok(self.data.clone())
    }
}

fn catalogue(source: &MemorySource) -> ThemeCatalog {
    ThemeCatalog::from_files([&source.data.info]).unwrap()
}

fn archive(resources: &[(&str, &[u8])]) -> Vec<u8> {
    let mut bytes = b"DIR\x1a\0\0\0\0\0\0\0\0".to_vec();
    let mut offsets = Vec::new();
    for (_, payload) in resources {
        offsets.push(bytes.len());
        bytes.extend_from_slice(payload);
    }
    let base = bytes.len();
    bytes.resize(base + 4 + BUCKETS * 4, 0);
    bytes[base..base + 4].copy_from_slice(&10_u32.to_le_bytes());
    for (index, (name, payload)) in resources.iter().enumerate() {
        let cell = base + 4 + name_bucket(name) * 4;
        let previous = u32::from_le_bytes(bytes[cell..cell + 4].try_into().unwrap());
        let node = (bytes.len() - base) as u32;
        bytes[cell..cell + 4].copy_from_slice(&node.to_le_bytes());
        bytes.extend_from_slice(&previous.to_le_bytes());
        bytes.extend_from_slice(&(offsets[index] as u32).to_le_bytes());
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        while !(bytes.len() - base).is_multiple_of(4) {
            bytes.push(0xa5);
        }
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes[8..12].copy_from_slice(&(base as u32).to_le_bytes());
    bytes
}

fn image() -> Vec<u8> {
    let mut bytes = b"IMG\x1a\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&0x8008_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&[3, 5, 7]);
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&[0, 1]);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

fn sprite() -> Vec<u8> {
    let mut bytes = b"SPR\x1a\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&0xc008_u16.to_le_bytes());
    bytes.extend_from_slice(&80_u16.to_le_bytes());
    bytes.extend_from_slice(&[0x42; 240]);
    bytes.extend_from_slice(&0_u16.to_le_bytes()); // No auxiliary records.
    bytes.extend_from_slice(&[0; 12]); // Aggregate, zero frames; no pixel claim.
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

fn plain_sprite() -> Vec<u8> {
    let mut bytes = b"SPR\x1a\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&0x8008_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&[3, 5, 7]);
    bytes.extend_from_slice(&[0; 12]); // Aggregate, zero frames.
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

#[test]
fn indexes_all_variants_without_reads_and_retains_supplied_paths_and_extras() {
    let source = MemorySource::new("data\\Level\\gulf\\Level.dir", archive(&[]));
    let extra = AssetInfo {
        path: "Data/Water/Custom/notes.txt".into(),
        bytes: 12,
    };
    let catalog = ThemeCatalog::from_files([&source.data.info, &extra]).unwrap();
    assert_eq!(source.reads.get(), 0);
    assert_eq!(catalog.variants().len(), 21);
    assert_eq!(
        catalog
            .variants()
            .iter()
            .filter(|variant| variant.kind == ThemeKind::Level)
            .count(),
        16
    );
    let gulf = catalog.variant(ThemeKind::Level, "GULF").unwrap();
    assert_eq!(gulf.archive.found.as_ref(), Some(&source.data.info));
    assert_eq!(gulf.archive.status(), ThemeFileStatus::Ready);
    assert_eq!(gulf.sidecar.status(), ThemeFileStatus::Missing);
    assert_eq!(catalog.extras(), [extra]);
}

#[test]
fn rejects_case_aliases_and_untrusted_paths() {
    let first = AssetInfo {
        path: "Data/LEVEL/GULF/LEVEL.DIR".into(),
        bytes: 1,
    };
    let alias = AssetInfo {
        path: "data/level/gulf/level.dir".into(),
        bytes: 1,
    };
    assert!(matches!(
        ThemeCatalog::from_files([&first, &alias]),
        Err(ThemeCatalogError::Asset(AssetError::CaseCollision { .. }))
    ));
    let traversal = AssetInfo {
        path: "Data/LEVEL/../outside".into(),
        bytes: 1,
    };
    assert!(matches!(
        ThemeCatalog::from_files([&traversal]),
        Err(ThemeCatalogError::Asset(AssetError::InvalidPath { .. }))
    ));
}

#[test]
fn accounts_for_checked_metadata_opaque_entries_and_unsupported_classes() {
    let img = image();
    let spr = sprite();
    let plain = plain_sprite();
    let invalid = b"IMG\x1a\x08\0\0\0";
    let source = MemorySource::new(
        "Data/LEVEL/GULF/LEVEL.DIR",
        archive(&[
            ("soil.img", &img),
            ("back.spr", &plain),
            ("debris.spr", &spr),
            ("broken.img", invalid),
            ("index.txt", b"uninterpreted index"),
            ("object.inf", b"uninterpreted object"),
            ("unknown.bin", b"opaque"),
        ]),
    );
    let loaded = catalogue(&source)
        .load_archive(&source, ThemeKind::Level, "gulf")
        .unwrap();
    assert_eq!(source.reads.get(), 1);
    assert_eq!(loaded.entries().len(), 7);
    let soil = loaded
        .entries()
        .iter()
        .position(|entry| entry.role == ThemeRole::Soil)
        .unwrap();
    assert_eq!(loaded.entry_bytes(soil), Some(img.as_slice()));
    assert!(matches!(
        loaded.entries()[soil].metadata,
        ThemeMetadata::Image {
            width: 2,
            height: 1,
            palette_entries: Some(1),
            ..
        }
    ));
    let back = loaded
        .entries()
        .iter()
        .find(|entry| entry.role == ThemeRole::Background)
        .unwrap();
    assert!(matches!(
        back.metadata,
        ThemeMetadata::PlainSprite { marker: 0x8008, .. }
    ));
    assert_eq!(back.diagnostics, [None, None]);
    let broken = loaded
        .entries()
        .iter()
        .find(|entry| entry.name == "broken.img")
        .unwrap();
    assert!(matches!(
        broken.diagnostics[0],
        Some(ThemeEntryDiagnostic::InvalidImage(_))
    ));
    assert!(
        loaded
            .entries()
            .iter()
            .any(|entry| entry.diagnostics[0] == Some(ThemeEntryDiagnostic::OpaqueObjectInfo))
    );
    assert!(
        loaded
            .entries()
            .iter()
            .any(|entry| entry.diagnostics[0] == Some(ThemeEntryDiagnostic::OpaqueIndexText))
    );
    assert!(
        loaded
            .entries()
            .iter()
            .any(|entry| entry.diagnostics[0] == Some(ThemeEntryDiagnostic::OpaquePayload))
    );
    assert_eq!(
        loaded.missing_required_roles(),
        [ThemeRole::GrassSample, ThemeRole::Gradient]
    );
    assert!(loaded.entry_bytes(7).is_none());
    assert_eq!(source.reads.get(), 1); // Borrowing entry bytes never reloads.
}

#[test]
fn uses_plain_water_metadata_and_case_folded_roles_without_slash_aliases() {
    assert_eq!(role_for(ThemeKind::Level, "SOIL.IMG"), ThemeRole::Soil);
    assert_eq!(
        role_for(ThemeKind::Level, "BACK.SPR"),
        ThemeRole::Background
    );
    assert_eq!(
        role_for(ThemeKind::Water, "LAYER\\LAYER.SPR"),
        ThemeRole::WaterLayer
    );
    assert_eq!(
        role_for(ThemeKind::Water, "layer/layer.spr"),
        ThemeRole::Unassigned
    );
    let spr = plain_sprite();
    let source = MemorySource::new(
        "Data/Water/Green/Water.dir",
        archive(&[("layer\\layer.spr", &spr)]),
    );
    let loaded = catalogue(&source)
        .load_archive(&source, ThemeKind::Water, "green")
        .unwrap();
    assert!(matches!(
        loaded.entries()[0].metadata,
        ThemeMetadata::PlainSprite { .. }
    ));
    assert_eq!(loaded.entries()[0].diagnostics, [None, None]);
    assert_eq!(
        loaded.missing_required_roles(),
        [ThemeRole::WaterFillSample]
    );
}

#[test]
fn rejects_wrong_factory_profiles_without_treating_clear_class_as_plain() {
    let packed = sprite();
    let plain = plain_sprite();
    let source = MemorySource::new(
        "Data/LEVEL/GULF/LEVEL.DIR",
        archive(&[("back.spr", &packed), ("debris.spr", &plain)]),
    );
    let loaded = catalogue(&source)
        .load_archive(&source, ThemeKind::Level, "GULF")
        .unwrap();
    let back = loaded
        .entries()
        .iter()
        .find(|entry| entry.role == ThemeRole::Background)
        .unwrap();
    assert!(matches!(
        back.diagnostics[0],
        Some(ThemeEntryDiagnostic::UnsupportedOrInvalidPlainSprite(_))
    ));
    assert_eq!(
        back.diagnostics[1],
        Some(ThemeEntryDiagnostic::UnsupportedResourceClass(0x200000))
    );
    let debris = loaded
        .entries()
        .iter()
        .find(|entry| entry.role == ThemeRole::Debris)
        .unwrap();
    assert!(matches!(
        debris.diagnostics[0],
        Some(ThemeEntryDiagnostic::UnsupportedOrInvalidSprite(_))
    ));
    assert_eq!(debris.diagnostics[1], None);
}

#[test]
fn rejects_missing_and_oversized_sources_before_reading() {
    let source = MemorySource::new("Data/LEVEL/GULF/LEVEL.DIR", archive(&[]));
    let oversized = AssetInfo {
        path: source.data.info.path.clone(),
        bytes: MAX_THEME_ARCHIVE_BYTES as u64 + 1,
    };
    let catalog = ThemeCatalog::from_files([&oversized]).unwrap();
    assert_eq!(
        catalog
            .variant(ThemeKind::Level, "GULF")
            .unwrap()
            .archive
            .status(),
        ThemeFileStatus::Oversized
    );
    assert!(matches!(
        catalog.load_archive(&source, ThemeKind::Level, "GULF"),
        Err(ThemeCatalogError::Asset(AssetError::FileTooLarge { .. }))
    ));
    assert!(matches!(
        catalog.load_archive(&source, ThemeKind::Level, "ART"),
        Err(ThemeCatalogError::Asset(AssetError::Missing { .. }))
    ));
    assert_eq!(source.reads.get(), 0);
}

#[test]
fn rejects_changed_source_sizes_and_invalid_archives() {
    let source = MemorySource::new("Data/LEVEL/GULF/LEVEL.DIR", archive(&[]));
    let claimed = AssetInfo {
        path: source.data.info.path.clone(),
        bytes: source.data.info.bytes - 1,
    };
    let catalog = ThemeCatalog::from_files([&claimed]).unwrap();
    assert!(matches!(
        catalog.load_archive(&source, ThemeKind::Level, "GULF"),
        Err(ThemeCatalogError::Asset(AssetError::SourceChanged { .. }))
    ));
    let source = MemorySource::new("Data/LEVEL/GULF/LEVEL.DIR", b"invalid".to_vec());
    assert!(matches!(
        catalogue(&source).load_archive(&source, ThemeKind::Level, "GULF"),
        Err(ThemeCatalogError::Archive(_))
    ));
}

#[test]
fn source_bound_theme_profiles_reach_catalogue_consumers() {
    let ordinary = |marker: u16, count: u16| {
        let mut bytes = b"SPR\x1a\0\0\0\0Theme\0".to_vec();
        bytes.extend_from_slice(&marker.to_le_bytes());
        bytes.extend_from_slice(&count.to_le_bytes());
        bytes.resize(bytes.len() + usize::from(count) * 3, 0);
        if marker & 0x4000 != 0 {
            bytes.extend_from_slice(&0u16.to_le_bytes());
        }
        bytes.extend_from_slice(&0u32.to_le_bytes());
        for word in [1u16, 4, 1, 1] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(&0u32.to_le_bytes());
        for word in [0i16, 0, 4, 1] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(&[1, 2, 3, 4]);
        let len = bytes.len() as u32;
        bytes[4..8].copy_from_slice(&len.to_le_bytes());
        bytes
    };
    for (path, kind, name, entry, marker, count) in [
        (
            "Data/Water/Green/Water.dir",
            ThemeKind::Water,
            "Green",
            "bubble1.spr",
            0xc008,
            32,
        ),
        (
            "Data/LEVEL/GULF/LEVEL.DIR",
            ThemeKind::Level,
            "GULF",
            "debris.spr",
            0x8008,
            80,
        ),
    ] {
        let bytes = ordinary(marker, count);
        assert!(SpriteEnvelope::parse(&bytes).is_err());
        let source = MemorySource::new(path, archive(&[(entry, &bytes)]));
        let loaded = catalogue(&source)
            .load_archive(&source, kind, name)
            .unwrap();
        assert_eq!(loaded.entries()[0].diagnostics, [None, None]);
        assert!(
            matches!(loaded.entries()[0].metadata,ThemeMetadata::Sprite { marker:m,palette_entries:p,.. } if (m,p)==(marker,count))
        );
        assert_eq!(loaded.entry_bytes(0), Some(bytes.as_slice()));
    }
}
