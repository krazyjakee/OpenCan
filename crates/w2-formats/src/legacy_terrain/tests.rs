use super::*;

fn prefix(flag: u8) -> Vec<u8> {
    let mut bytes = vec![1, 2];
    for word in [7u32, 11, 13, 17, 19] {
        bytes.extend(word.to_le_bytes());
    }
    for name in [b"synthetic".as_slice(), b"seed", b"sample"] {
        bytes.push(name.len() as u8);
        bytes.extend(name);
    }
    bytes.push(flag);
    for name in [b"theme".as_slice(), b"water"] {
        bytes.push(name.len() as u8);
        bytes.extend(name);
    }
    bytes
}

fn compact() -> Vec<u8> {
    let mut bytes = prefix(0);
    let mut runs = vec![3, 1, 2, 3];
    let mut remaining = THUMBNAIL_BYTES - 3;
    while remaining != 0 {
        let count = remaining.min(127);
        runs.extend([0x80 | count as u8, 0x5a]);
        remaining -= count;
    }
    bytes.extend((runs.len() as u32 + 8).to_le_bytes());
    bytes.extend((runs.len() as u32).to_le_bytes());
    bytes.extend((THUMBNAIL_BYTES as u32).to_le_bytes());
    bytes.extend(runs);
    bytes
}

#[test]
fn compact_record_retains_words_names_and_decodes_exact_bounded_thumbnail() {
    let bytes = compact();
    let record = LegacyTerrainRecord::parse(&bytes).unwrap();
    assert_eq!(record.raw_bytes().as_ptr(), bytes.as_ptr());
    assert_eq!(record.modes, [1, 2]);
    assert_eq!(record.generator_words, [7, 11, 13, 17, 19]);
    assert_eq!(record.names[3], b"theme");
    let TerrainGraphic::SeededThumbnail(thumbnail) = record.graphic else {
        panic!()
    };
    let decoded = thumbnail.decode();
    assert_eq!(&decoded[..3], &[1, 2, 3]);
    assert!(decoded[3..].iter().all(|b| *b == 0x5a));
}

#[test]
fn embedded_mask_is_borrowed_and_suffix_cannot_enter_exact_record() {
    let mut bytes = prefix(1);
    bytes.extend(MASK_WIDTH.to_le_bytes());
    bytes.extend(MASK_HEIGHT.to_le_bytes());
    let offset = bytes.len();
    bytes.extend(vec![0x6a; MASK_BYTES]);
    let boundary = bytes.len();
    bytes.extend(b"suffix");
    let (record, suffix) = LegacyTerrainRecord::parse_prefix(&bytes).unwrap();
    assert_eq!(record.raw_bytes().len(), boundary);
    assert_eq!(suffix, b"suffix");
    let TerrainGraphic::EmbeddedMask { packed, .. } = record.graphic else {
        panic!()
    };
    assert_eq!(packed.as_ptr(), bytes[offset..].as_ptr());
    assert_eq!(packed.len(), MASK_BYTES);
    assert_eq!(
        LegacyTerrainRecord::parse(&bytes),
        Err(TerrainImportError::TrailingBytes)
    );
}

#[test]
fn rejects_every_compact_truncation_and_invalid_run_progress() {
    let bytes = compact();
    for end in 0..bytes.len() {
        assert!(LegacyTerrainRecord::parse(&bytes[..end]).is_err(), "{end}");
    }
    let runs = prefix(0).len() + 12;
    for tag in [0, 0x80, 0x7f] {
        let mut bad = bytes.clone();
        bad[runs] = tag;
        assert!(LegacyTerrainRecord::parse(&bad).is_err());
    }
    let mut overrun = bytes.clone();
    *overrun.get_mut(bytes.len() - 2).unwrap() = 0xff;
    assert!(LegacyTerrainRecord::parse(&overrun).is_err());
}

#[test]
fn rejects_extended_strings_modes_lengths_and_mask_dimensions() {
    let fixture = compact();
    for (offset, value) in [(0, 3), (22, 255)] {
        let mut bytes = fixture.clone();
        bytes[offset] = value;
        assert!(LegacyTerrainRecord::parse(&bytes).is_err());
    }
    let mut bytes = prefix(0);
    bytes.extend(u32::MAX.to_le_bytes());
    assert_eq!(
        LegacyTerrainRecord::parse(&bytes),
        Err(TerrainImportError::Size)
    );
    let mut bytes = prefix(1);
    bytes.extend(0u16.to_le_bytes());
    bytes.extend(MASK_HEIGHT.to_le_bytes());
    assert!(matches!(
        LegacyTerrainRecord::parse(&bytes),
        Err(TerrainImportError::UnsupportedDimensions { .. })
    ));
    let mut bytes = prefix(2);
    bytes.extend([0; 4]);
    assert_eq!(
        LegacyTerrainRecord::parse(&bytes),
        Err(TerrainImportError::UnsupportedMaskFlag(2))
    );
}

#[test]
fn start_library_requires_header_length_and_exactly_five_independent_records() {
    let mut bytes = vec![0x54, 1, 0, 0, 0, 0];
    for _ in 0..5 {
        bytes.extend(compact());
    }
    let size = bytes.len() as u32;
    bytes[2..6].copy_from_slice(&size.to_le_bytes());
    let library = StartTerrainLibrary::parse(&bytes).unwrap();
    assert_eq!(library.records.len(), 5);
    for end in 0..bytes.len() {
        assert!(StartTerrainLibrary::parse(&bytes[..end]).is_err());
    }
    bytes.push(0);
    let size = bytes.len() as u32;
    bytes[2..6].copy_from_slice(&size.to_le_bytes());
    assert_eq!(
        StartTerrainLibrary::parse(&bytes),
        Err(TerrainImportError::TrailingBytes)
    );
    bytes[0] = 0;
    assert_eq!(
        StartTerrainLibrary::parse(&bytes),
        Err(TerrainImportError::StartHeader)
    );
}

#[test]
fn independent_dat_signatures_are_rejected_by_terrain_record() {
    for bytes in [
        b"GAME".as_slice(),
        b"LND\x1a",
        b"IMG\x1a",
        b"round_time=001",
    ] {
        assert!(LegacyTerrainRecord::parse(bytes).is_err());
        assert!(StartTerrainLibrary::parse(bytes).is_err());
    }
}
