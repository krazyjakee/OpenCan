use super::fixture::{image, put32};
use w2_formats::image::{ImageError, ImageRecord, ImageRecordError, MAX_IMAGE_BYTES, MonoImage};

#[test]
fn legacy_mono_budget_rejects_large_dimensions_from_a_tiny_header() {
    //No oversized allocation is needed to exercise the declared dimensions.
    let bytes = image(b"", 1, u16::MAX, u16::MAX, None, &[]);
    let expected = 15 + 8192 * usize::from(u16::MAX);
    assert!(expected > MAX_IMAGE_BYTES);
    assert_eq!(
        MonoImage::parse(&bytes),
        Err(ImageError::RecordTooLarge(expected))
    );
    assert_eq!(
        ImageRecord::parse(&bytes),
        Err(ImageRecordError::RecordTooLarge(expected))
    );
}

#[test]
fn public_mono_views_cannot_alias_a_second_row_or_accept_partial_storage() {
    let rows = [1, 0x80, 2, 0x40];
    let valid = MonoImage {
        width: 16,
        height: 2,
        row_bytes: 2,
        rows: &rows,
    };
    assert_eq!(valid.bit_at(0, 0), Some(true));
    assert_eq!(valid.bit_at(1, 1), Some(true));
    for invalid in [
        MonoImage {
            row_bytes: 1,
            ..valid.clone()
        },
        MonoImage {
            row_bytes: 0,
            ..valid.clone()
        },
        MonoImage {
            row_bytes: usize::MAX,
            ..valid.clone()
        },
        MonoImage {
            rows: &rows[..3],
            ..valid.clone()
        },
        MonoImage {
            height: 1,
            ..valid.clone()
        },
        MonoImage {
            width: 0,
            ..valid.clone()
        },
    ] {
        for (x, y) in [(0, 0), (8, 0), (0, 1), (u16::MAX, u16::MAX)] {
            assert_eq!(invalid.bit_at(x, y), None);
        }
    }
}

#[test]
fn mono_and_general_readers_keep_exact_bits_and_bound_every_truncated_prefix() {
    for width in [1_u16, 7, 8, 9, 17] {
        let row = usize::from(width).div_ceil(8);
        let rows: Vec<_> = (0..row * 3).map(|i| 0xa5 ^ i as u8).collect();
        let bytes = image(b"", 1, width, 3, None, &rows);
        let mono = MonoImage::parse(&bytes).unwrap();
        let general = ImageRecord::parse(&bytes).unwrap();
        for y in 0..3 {
            for x in 0..width {
                let expected =
                    rows[usize::from(y) * row + usize::from(x) / 8] & (1 << (x & 7)) != 0;
                assert_eq!(mono.bit_at(x, y), Some(expected));
                assert_eq!(general.bit_at(x, y), Some(expected));
            }
        }
        for end in 0..bytes.len() {
            assert!(MonoImage::parse(&bytes[..end]).is_err());
            assert!(ImageRecord::parse(&bytes[..end]).is_err());
        }
        assert_eq!(mono.bit_at(width, 0), None);
        assert_eq!(general.row_at(3), None);
    }
}

#[test]
fn named_paletted_records_are_bounded_and_preserve_an_adjacent_stream_suffix() {
    let first = image(
        b"owned",
        0x8008,
        3,
        1,
        Some(&[[7, 11, 13], [17, 19, 23]]),
        &[0, 1, 2],
    );
    let second = image(b"", 1, 8, 1, None, &[0x80]);
    let mut joined = first.clone();
    joined.extend_from_slice(&second);
    let (record, suffix) = ImageRecord::parse_prefix(&joined).unwrap();
    assert_eq!(suffix.as_ptr(), joined[first.len()..].as_ptr());
    assert_eq!(suffix, second);
    assert_eq!(record.name, b"owned");
    assert_eq!(record.index_at(2, 0), Some(2));
    assert_eq!(
        record.palette.as_ref().unwrap().rgb_at(1),
        Some([17, 19, 23])
    );
    assert_eq!(
        ImageRecord::parse(&joined),
        Err(ImageRecordError::TrailingBytes(second.len()))
    );

    let mut short = first.clone();
    short.pop();
    put32(&mut short, 4, first.len() as u32);
    assert!(matches!(
        ImageRecord::parse_prefix(&short),
        Err(ImageRecordError::Truncated(_))
    ));
    let mut corrupt = first;
    put32(&mut corrupt, 4, u32::MAX);
    assert!(matches!(
        ImageRecord::parse_prefix(&corrupt),
        Err(ImageRecordError::RecordTooLarge(_))
    ));
}

#[test]
fn invalid_depths_names_palette_counts_and_zero_dimensions_fail_closed() {
    for depth in [0, 2, 4, 16, 0x4001, 0xffff] {
        assert!(matches!(
            ImageRecord::parse(&image(b"", depth, 1, 1, None, &[1])),
            Err(ImageRecordError::UnsupportedDepthField(_))
        ));
    }
    for (width, height) in [(0, 1), (1, 0), (0, 0)] {
        assert_eq!(
            ImageRecord::parse(&image(b"", 1, width, height, None, &[])),
            Err(ImageRecordError::ZeroDimension)
        );
    }
    let too_long = [b'x'; 128];
    assert_eq!(
        ImageRecord::parse(&image(&too_long, 1, 1, 1, None, &[1])),
        Err(ImageRecordError::UnterminatedOrExcessiveName)
    );
    let bytes = image(b"", 0x8008, 1, 1, Some(&[[0, 0, 0]; 256]), &[1]);
    assert_eq!(
        ImageRecord::parse(&bytes),
        Err(ImageRecordError::ExcessivePaletteCount(256))
    );
}
