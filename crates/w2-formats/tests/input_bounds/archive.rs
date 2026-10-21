use super::fixture::{archive, image, put32};
use w2_formats::archive::{ArchiveError, BUCKETS, Directory, MAX_NAME_BYTES, name_bucket};

#[test]
fn nested_local_image_stays_borrowed_inside_its_indexed_payload() {
    let picture = image(b"", 1, 9, 1, None, &[0x81, 1]);
    let source = archive(&[(r"data\mask.img", &picture), ("note", b"synthetic")]);
    let snapshot = source.bytes.clone();
    let directory = Directory::parse(&source.bytes).unwrap();
    let entry = directory.get(r"DATA\MASK.IMG").unwrap();
    let parsed = w2_formats::image::ImageRecord::parse(entry.data).unwrap();
    assert_eq!(parsed.bit_at(0, 0), Some(true));
    assert_eq!(parsed.bit_at(8, 0), Some(true));
    assert_eq!(entry.data.as_ptr(), source.bytes[entry.offset..].as_ptr());
    assert_eq!(parsed.rows.as_ptr(), entry.data[15..].as_ptr());
    assert_eq!(directory.entries().len(), 2);
    assert_eq!(source.bytes, snapshot);
}

#[test]
fn every_archive_prefix_and_extreme_offset_is_rejected_without_following_external_bytes() {
    let source = archive(&[("one", b"ab"), ("two", b"cd")]);
    assert!(source.bytes.len() < 8192);
    for end in 0..source.bytes.len() {
        assert!(
            Directory::parse(&source.bytes[..end]).is_err(),
            "prefix {end}"
        );
    }
    for offset in [0, 1, 11, u32::MAX] {
        let mut bytes = source.bytes.clone();
        put32(&mut bytes, 8, offset);
        assert!(matches!(
            Directory::parse(&bytes),
            Err(ArchiveError::InvalidIndexOffset(_))
        ));
    }
    for relative in [1, 4, 4096, 4101, u32::MAX] {
        let mut bytes = source.bytes.clone();
        put32(
            &mut bytes,
            source.index + 4 + name_bucket("one") * 4,
            relative,
        );
        assert!(Directory::parse(&bytes).is_err(), "node {relative}");
    }
    for (offset, size) in [(0, 0), (11, 1), (12, u32::MAX), (u32::MAX, 1)] {
        let mut bytes = source.bytes.clone();
        put32(&mut bytes, source.nodes[0] + 4, offset);
        put32(&mut bytes, source.nodes[0] + 8, size);
        assert!(Directory::parse(&bytes).is_err(), "payload {offset}/{size}");
    }
}

#[test]
fn links_cannot_cycle_share_nodes_or_overlap_payloads() {
    let source = archive(&[("one", b"ab"), ("two", b"cd")]);
    let mut bytes = source.bytes.clone();
    put32(
        &mut bytes,
        source.nodes[0],
        (source.nodes[0] - source.index) as u32,
    );
    assert!(matches!(
        Directory::parse(&bytes),
        Err(ArchiveError::RepeatedNode(_))
    ));

    let mut bytes = source.bytes.clone();
    let bucket = (name_bucket("one") + 1) % BUCKETS;
    put32(
        &mut bytes,
        source.index + 4 + bucket * 4,
        (source.nodes[0] - source.index) as u32,
    );
    assert!(Directory::parse(&bytes).is_err());

    let mut bytes = source.bytes.clone();
    put32(&mut bytes, source.nodes[1] + 4, 13);
    assert!(matches!(
        Directory::parse(&bytes),
        Err(ArchiveError::PayloadOverlap(13))
    ));
}

#[test]
fn stored_name_grammar_rejects_traversal_absolute_drives_and_excessive_names() {
    for name in [
        "",
        ".",
        "..",
        "../mask",
        "a/../mask",
        r"a\..\mask",
        "a/./mask",
        "/mask",
        r"\mask",
        r"\\server\mask",
        r"c:\mask",
        "a//mask",
        "a?b",
        "a*b",
        "UPPER",
        "non-ascii-\u{00e9}",
    ] {
        let source = archive(&[(name, b"x")]);
        assert!(
            matches!(
                Directory::parse(&source.bytes),
                Err(ArchiveError::InvalidName(_))
            ),
            "{name:?}"
        );
    }
    let longest = "x".repeat(MAX_NAME_BYTES);
    assert!(Directory::parse(&archive(&[(&longest, b"x")]).bytes).is_ok());
    let excessive = "x".repeat(MAX_NAME_BYTES + 1);
    assert!(matches!(
        Directory::parse(&archive(&[(&excessive, b"x")]).bytes),
        Err(ArchiveError::InvalidName(_))
    ));
    assert!(matches!(
        Directory::parse(&archive(&[("same", b"a"), ("same", b"b")]).bytes),
        Err(ArchiveError::DuplicateName)
    ));
}

#[test]
fn nested_length_must_match_the_owned_span_even_when_a_following_record_would_complete_it() {
    let mut truncated = b"IMG\x1a".to_vec();
    truncated.extend_from_slice(&100_u32.to_le_bytes());
    let following = image(b"", 1, 8, 1, None, &[1]);
    let source = archive(&[("broken.img", &truncated), ("following.img", &following)]);
    assert!(matches!(
        Directory::parse(&source.bytes),
        Err(ArchiveError::NestedLengthMismatch {
            offset: 12,
            declared: 100,
            actual: 8
        })
    ));
    let short = archive(&[("broken.img", b"IMG\x1a")]);
    assert!(matches!(
        Directory::parse(&short.bytes),
        Err(ArchiveError::Truncated(_))
    ));
}
