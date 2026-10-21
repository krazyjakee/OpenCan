use super::fixture::sprite;
use w2_formats::palette::CompactIndexRemap;
use w2_formats::sprite::{CompressionError, MAX_DECODED_BYTES, SpriteEnvelope};
use w2_formats::sprite_decode::{SpriteDecodeError, SpriteDecoder, decode_mapped_team17_prefix};
use w2_formats::sprite_layout::SpriteLayout;

#[test]
fn valid_packed_group_in_a_truncated_envelope_never_uses_the_next_record_terminator() {
    let first = sprite(&[[0, 0, 1]], &[1]);
    let following = sprite(&[[0, 0, 0]], &[0x80, 0]);
    let mut joined = first.clone();
    joined.extend_from_slice(&following);
    let (envelope, suffix) = SpriteEnvelope::parse_prefix(&joined).unwrap();
    let layout = SpriteLayout::parse(&envelope).unwrap();
    let slots = [7; 80];
    let mut decoder = SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
    assert_eq!(
        decoder.group(0),
        Err(SpriteDecodeError::Compression(
            CompressionError::MissingTerminator
        ))
    );
    assert_eq!(suffix, following);
    assert_eq!(suffix.as_ptr(), joined[first.len()..].as_ptr());
    for end in 0..first.len() {
        assert!(SpriteEnvelope::parse(&first[..end]).is_err());
    }
}

#[test]
fn bad_group_decoding_is_repeatable_without_poisoning_an_already_cached_group() {
    //First is valid. Second references nonexistent history. Third has stored
    //index81 outside the80-entry profile, even with a larger caller remap.
    let bytes = sprite(
        &[[0, 0, 1], [3, 0, 3], [7, 0, 1]],
        &[1, 0x80, 0, 0x88, 0, 0x80, 0, 81, 0x80, 0],
    );
    let snapshot = bytes.clone();
    let envelope = SpriteEnvelope::parse(&bytes).unwrap();
    let layout = SpriteLayout::parse(&envelope).unwrap();
    let slots = [231; 127];
    let mut decoder = SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
    let cached = decoder.group(0).unwrap().bytes.as_ptr();
    for _ in 0..2 {
        assert!(matches!(
            decoder.group(1),
            Err(SpriteDecodeError::Compression(
                CompressionError::InvalidBackReference { .. }
            ))
        ));
        assert!(matches!(
            decoder.group(2),
            Err(SpriteDecodeError::StoredIndexOutsideProfile {
                index: 81,
                maximum: 80,
                ..
            })
        ));
        let valid = decoder.group(0).unwrap();
        assert_eq!(valid.bytes, &[231]);
        assert_eq!(valid.bytes.as_ptr(), cached);
        assert_eq!(valid.consumed_bytes, 3);
    }
    assert_eq!(bytes, snapshot);
}

#[test]
fn declared_group_sizes_offsets_and_cache_words_are_checked_before_pixel_allocation() {
    let slots = [1; 80];
    let map = CompactIndexRemap::new(&slots).unwrap();
    for groups in [
        [[0, 0, MAX_DECODED_BYTES as u32], [0, 0, 1]],
        [[0, 0, u32::MAX], [0, 0, 0]],
    ] {
        let bytes = sprite(&groups, &[0x80, 0]);
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        assert!(matches!(
            SpriteDecoder::new(&layout, map),
            Err(SpriteDecodeError::TotalDecodedLimitExceeded(_))
        ));
    }
    for offset in [2, u32::MAX] {
        let bytes = sprite(&[[offset, 0, 0]], &[0x80, 0]);
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        assert!(matches!(
            SpriteDecoder::new(&layout, map),
            Err(SpriteDecodeError::InvalidSourceOffset { group: 0, .. })
        ));
    }
    for cache in [1, 0x8000_0000, u32::MAX] {
        let bytes = sprite(&[[0, cache, 0]], &[0x80, 0]);
        let envelope = SpriteEnvelope::parse(&bytes).unwrap();
        let layout = SpriteLayout::parse(&envelope).unwrap();
        assert!(
            matches!(SpriteDecoder::new(&layout,map),Err(SpriteDecodeError::UnsupportedCacheWord {group:0,word}) if word==cache)
        );
    }
    assert!(
        matches!(decode_mapped_team17_prefix(&[0x80,0],usize::MAX,map),
        Err(SpriteDecodeError::Compression(CompressionError::DecodedLimitExceeded(value))) if value==usize::MAX)
    );
}

#[test]
fn forged_auxiliary_and_frame_counts_cannot_borrow_a_table_from_missing_bytes() {
    let source = sprite(&[], &[0x80, 0]);
    let tail = SpriteEnvelope::parse(&source).unwrap().opaque_tail_offset;
    for count in [1_u16, u16::MAX] {
        let mut auxiliary = source.clone();
        auxiliary[tail..tail + 2].copy_from_slice(&count.to_le_bytes());
        let envelope = SpriteEnvelope::parse(&auxiliary).unwrap();
        assert!(matches!(
            SpriteLayout::parse(&envelope),
            Err(w2_formats::sprite_layout::SpriteLayoutError::Truncated(_))
        ));
        let mut frames = source.clone();
        let at = tail + 2 + 10;
        frames[at..at + 2].copy_from_slice(&count.to_le_bytes());
        let envelope = SpriteEnvelope::parse(&frames).unwrap();
        assert!(matches!(
            SpriteLayout::parse(&envelope),
            Err(w2_formats::sprite_layout::SpriteLayoutError::Truncated(_))
        ));
    }
}

#[test]
fn overlapping_history_maps_once_and_each_malformed_command_retains_its_error_contract() {
    let map = CompactIndexRemap::new(&[17]).unwrap();
    let bytes = [1, 0xa8, 0, 0x80, 0, 0xee];
    let (decoded, suffix) = decode_mapped_team17_prefix(&bytes, 8, map).unwrap();
    assert_eq!(decoded, [17; 8]);
    assert_eq!(suffix, &[0xee]);
    assert_eq!(suffix.as_ptr(), bytes[5..].as_ptr());
    for (input, expected) in [
        (&[0x80][..], 0),
        (&[0x80, 1][..], 18),
        (&[0x88, 0, 0x80, 0][..], 3),
        (&[1, 0x80, 0][..], 2),
        (&[1, 2, 0x80, 0][..], 1),
    ] {
        assert!(matches!(
            decode_mapped_team17_prefix(input, expected, map),
            Err(SpriteDecodeError::Compression(_))
        ));
    }
    let bytes = sprite(&[], &[]);
    let envelope = SpriteEnvelope::parse(&bytes).unwrap();
    let layout = SpriteLayout::parse(&envelope).unwrap();
    let slots = [1; 80];
    let mut decoder = SpriteDecoder::new(&layout, CompactIndexRemap::new(&slots).unwrap()).unwrap();
    for index in [0, usize::MAX] {
        assert_eq!(
            decoder.group(index),
            Err(SpriteDecodeError::GroupOutOfRange { index, groups: 0 })
        );
    }
}
