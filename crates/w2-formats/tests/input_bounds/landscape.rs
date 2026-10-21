use super::fixture::{landscape, length, put32};
use w2_formats::image::ImageRecordError;
use w2_formats::landscape::{LandscapeError, LandscapeRecord, MAX_LANDSCAPE_BYTES};

#[test]
fn four_embedded_records_and_raw_names_borrow_only_the_declared_landscape() {
    let source = landscape();
    let snapshot = source.bytes.clone();
    let mut joined = source.bytes.clone();
    joined.extend_from_slice(b"unrelated outer suffix");
    let (record, suffix) = LandscapeRecord::parse_prefix(&joined).unwrap();
    assert_eq!(record.bytes, snapshot);
    assert_eq!(record.bytes.as_ptr(), joined.as_ptr());
    assert_eq!(suffix, b"unrelated outer suffix");
    assert_eq!(suffix.as_ptr(), joined[source.bytes.len()..].as_ptr());
    assert_eq!(record.opaque_scalar, 0x8000_0001);
    assert_eq!((record.first_count, record.second_count), (1, 0));
    assert_eq!(record.first_records, &[0xa5; 8]);
    assert_eq!(record.images[0].index_at(1, 0), Some(1));
    for index in 1..4 {
        assert_eq!(record.images[index].bit_at(8, 0), Some(true));
    }
    assert_eq!(
        record.names,
        [
            b"Data/Level/Synthetic".as_slice(),
            b"Data/Water/Synthetic".as_slice()
        ]
    );
    assert_eq!(
        LandscapeRecord::parse(&joined),
        Err(LandscapeError::TrailingBytes(suffix.len()))
    );
    assert_eq!(source.bytes, snapshot);
}

#[test]
fn truncated_and_reframed_prefixes_never_read_past_a_container_boundary() {
    let source = landscape();
    assert!(source.bytes.len() < 1024);
    for end in 0..source.bytes.len() {
        assert!(
            LandscapeRecord::parse(&source.bytes[..end]).is_err(),
            "prefix {end}"
        );
        if end >= 28 {
            let mut reframed = source.bytes[..end].to_vec();
            length(&mut reframed);
            assert!(
                LandscapeRecord::parse(&reframed).is_err(),
                "reframed prefix {end}"
            );
        }
    }
    for index in 0..4 {
        let mut bytes = source.bytes.clone();
        bytes[source.images[index]] = b'X';
        assert!(
            matches!(LandscapeRecord::parse(&bytes), Err(LandscapeError::Image {index:actual,offset,error:ImageRecordError::WrongSignature})
            if actual == index && offset == source.images[index])
        );
    }
    let mut bytes = source.bytes.clone();
    put32(&mut bytes, source.images[0] + 4, u32::MAX);
    assert!(matches!(
        LandscapeRecord::parse(&bytes),
        Err(LandscapeError::Image {
            index: 0,
            error: ImageRecordError::RecordTooLarge(_),
            ..
        })
    ));
}

#[test]
fn count_limits_apply_before_array_bytes_or_adjacent_images_can_be_consumed() {
    let source = landscape();
    for array in 0..2 {
        for count in [33, u32::MAX] {
            let mut bytes = source.bytes.clone();
            put32(&mut bytes, source.counts[array], count);
            assert_eq!(
                LandscapeRecord::parse(&bytes),
                Err(LandscapeError::ExcessiveRecordCount { array, count })
            );
        }
    }
    //The maximum is genuinely accepted, with exactly32 owned8-byte records;
    //it is not inferred from a huge allocation or bypassed by the test.
    let mut maximum = source.bytes.clone();
    maximum.splice(source.counts[1]..source.counts[1], [0x5a; 31 * 8]);
    put32(&mut maximum, source.counts[0], 32);
    length(&mut maximum);
    let parsed = LandscapeRecord::parse(&maximum).unwrap();
    assert_eq!(parsed.first_count, 32);
    assert_eq!(parsed.first_records.len(), 256);
    assert_eq!(&parsed.first_records[..8], &[0xa5; 8]);
    assert_eq!(&parsed.first_records[8..], &[0x5a; 31 * 8]);
    assert_eq!(parsed.second_count, 0);
}

#[test]
fn declared_limits_dimensions_and_name_lengths_do_not_escape_the_outer_record() {
    let source = landscape();
    for declared in [0, 8, 27] {
        let mut bytes = source.bytes.clone();
        put32(&mut bytes, 4, declared);
        assert_eq!(
            LandscapeRecord::parse_prefix(&bytes),
            Err(LandscapeError::InvalidDeclaredLength(declared as usize))
        );
    }
    let mut bytes = source.bytes.clone();
    put32(&mut bytes, 4, (MAX_LANDSCAPE_BYTES + 1) as u32);
    assert_eq!(
        LandscapeRecord::parse_prefix(&bytes),
        Err(LandscapeError::RecordTooLarge(MAX_LANDSCAPE_BYTES + 1))
    );
    for (width, height) in [(0, 696), (1920, 0), (u32::MAX, 696), (1920, u32::MAX)] {
        let mut bytes = source.bytes.clone();
        put32(&mut bytes, 8, width);
        put32(&mut bytes, 12, height);
        assert_eq!(
            LandscapeRecord::parse(&bytes),
            Err(LandscapeError::UnsupportedDimensions { width, height })
        );
    }
    for name in source.names {
        let mut bytes = source.bytes.clone();
        bytes[name] = 255;
        assert!(matches!(
            LandscapeRecord::parse(&bytes),
            Err(LandscapeError::Truncated(_))
        ));
    }
    let mut bytes = source.bytes.clone();
    bytes.extend_from_slice(&[0; 4]);
    length(&mut bytes);
    assert!(matches!(
        LandscapeRecord::parse(&bytes),
        Err(LandscapeError::LengthMismatch { .. })
    ));
}
