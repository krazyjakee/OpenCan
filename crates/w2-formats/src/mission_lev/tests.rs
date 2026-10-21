use super::*;
use flate2::{Compress, Compression, FlushCompress};

fn mask() -> Vec<u8> {
    let mut bytes = vec![1, 1];
    for word in [23u32, 29, 31, 37, 41] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend([0, 0, 0, 1, 0, 0]);
    bytes.extend(1920u16.to_le_bytes());
    bytes.extend(696u16.to_le_bytes());
    bytes.extend((0..167_040).map(|i| (i % 251) as u8));
    bytes
}

fn gzip(payload: &[u8], crc: u32) -> Vec<u8> {
    let mut encoder = Compress::new(Compression::default(), false);
    let mut compressed = vec![0; payload.len() * 2 + 128];
    assert_eq!(
        encoder
            .compress(payload, &mut compressed, FlushCompress::Finish)
            .unwrap(),
        Status::StreamEnd
    );
    compressed.truncate(encoder.total_out() as usize);
    let mut bytes = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 11];
    bytes.extend(compressed);
    bytes.extend(crc.to_le_bytes());
    bytes.extend((payload.len() as u32).to_le_bytes());
    bytes
}

#[test]
fn strict_default_checks_standard_crc_and_complete_payload() {
    let payload = mask();
    let bytes = gzip(&payload, crc32(0, &payload));
    let mission = MissionLev::parse(&bytes).unwrap();
    assert_eq!(mission.integrity(), Integrity::StandardCrc);
    assert_eq!(mission.payload(), payload);
    assert_eq!(mission.record().modes, [1, 1]);
    assert_eq!(CrcPolicy::default(), CrcPolicy::Strict);
    assert_eq!(crc32(0, b"123456789"), 0xcbf4_3926);
}

#[test]
fn original_crc_truncates_aligned_direct_transfer_and_counts_final_buffer() {
    let payload = mask();
    let aligned = payload.len() / 4096 * 4096;
    assert_eq!(aligned, 163_840);
    let expected = crc32(crc32(0, &payload[..32_768]), &payload[163_840..]);
    assert_eq!(legacy_archive_crc(&payload), expected);
    assert_ne!(expected, crc32(0, &payload));
    assert_eq!(legacy_archive_crc(b"small"), crc32(0, b"small"));
}

#[test]
fn compatibility_requires_explicit_policy_exact_identity_and_recovered_crc() {
    let payload = mask();
    let bytes = gzip(&payload, legacy_archive_crc(&payload));
    let known = [Sha256::digest(&bytes).into()];
    assert!(matches!(
        MissionLev::parse(&bytes),
        Err(MissionLevError::CrcMismatch { .. })
    ));
    assert!(matches!(
        MissionLev::parse_with_policy(&bytes, CrcPolicy::KnownOriginalMissions),
        Err(MissionLevError::CrcMismatch { .. })
    ));
    let mission = decode(&bytes, CrcPolicy::KnownOriginalMissions, &known).unwrap();
    assert!(matches!(
        mission.integrity(),
        Integrity::KnownOriginalWriterCrc { .. }
    ));
    assert!(decode(&bytes, CrcPolicy::Strict, &known).is_err());
    let mut changed = payload;
    changed[70_000] ^= 1;
    // The original bug does not checksum this range. An exact file digest still
    // rejects its modification even when the legacy checksum remains unchanged.
    let changed = gzip(&changed, legacy_archive_crc(&changed));
    assert!(matches!(
        decode(&changed, CrcPolicy::KnownOriginalMissions, &known),
        Err(MissionLevError::CrcMismatch { .. })
    ));
    let wrong = gzip(mission.payload(), 7);
    assert!(
        decode(
            &wrong,
            CrcPolicy::KnownOriginalMissions,
            &[Sha256::digest(&wrong).into()]
        )
        .is_err()
    );
}

#[test]
fn rejects_truncation_trailing_members_and_unsupported_gzip_flags() {
    let payload = mask();
    let bytes = gzip(&payload, crc32(0, &payload));
    for end in [0, 2, 9, 17, 18, bytes.len() - 9, bytes.len() - 1] {
        assert!(MissionLev::parse(&bytes[..end]).is_err());
    }
    let mut extra = bytes.clone();
    extra.extend(&bytes);
    assert!(MissionLev::parse(&extra).is_err());
    let mut extra = bytes.clone();
    extra.insert(extra.len() - 8, 0);
    assert_eq!(
        MissionLev::parse(&extra),
        Err(MissionLevError::IncompleteOrTrailingDeflate)
    );
    let mut flags = bytes;
    flags[3] = 8;
    assert_eq!(
        MissionLev::parse(&flags),
        Err(MissionLevError::UnsupportedHeader)
    );
}

#[test]
fn rejects_isize_mismatch_expansion_budgets_and_non_terrain_payload() {
    let payload = mask();
    let original = gzip(&payload, crc32(0, &payload));
    for size in [0u32, 5, payload.len() as u32 + 1, u32::MAX] {
        let mut bytes = original.clone();
        let footer = bytes.len() - 4;
        bytes[footer..].copy_from_slice(&size.to_le_bytes());
        assert!(MissionLev::parse(&bytes).is_err());
    }
    assert_eq!(
        MissionLev::parse(&vec![0; MAX_COMPRESSED_LEV_BYTES + 1]),
        Err(MissionLevError::Size)
    );
    let bytes = gzip(b"GAME unrelated data", crc32(0, b"GAME unrelated data"));
    assert!(matches!(
        MissionLev::parse(&bytes),
        Err(MissionLevError::Payload(_))
    ));
}
