use super::*;
use crate::schemes::WEAPON_SCHEME_BYTES;
use crate::test_fixtures::{set_wep_word as set, wep};

fn fixture() -> Vec<u8> {
    let mut bytes = wep(0xa5);
    for row in 0..38 {
        for word in 0..35 {
            set(
                &mut bytes,
                row,
                word,
                0x80000000 | (row * 1000 + word) as u32,
            );
        }
    }
    bytes
}
fn patch(projection: &WeaponProjection, offset: usize) -> WeaponPatch<'_> {
    projection
        .patches()
        .find(|patch| patch.game_offset() == offset)
        .unwrap()
}

#[test]
fn independent_boundary_stores_and_constants_use_exact_source_words_and_low_bits() {
    let mut bytes = fixture();
    set(&mut bytes, 0, 1, 0x89abcdef);
    set(&mut bytes, 1, 11, 0xffff1234);
    set(&mut bytes, 33, 16, 0x80123456);
    set(&mut bytes, 32, 19, 0x01234567);
    let projection = WeaponProjection::from_scheme(WeaponSchemeWords::parse(&bytes).unwrap());
    for (offset, row, word, expected) in [
        (0xaa4, 0, 1, &[0xef][..]),
        (0xab6, 1, 11, &[0x34, 0x12][..]),
        (0xac6, 33, 16, &[0x56, 0x34][..]),
        (0xc32, 32, 19, &[0x67][..]),
    ] {
        let write = patch(&projection, offset);
        assert_eq!((write.source_row(), write.source_word()), (row, Some(word)));
        assert_eq!(write.bytes(), expected);
    }
    for (offset, row, value) in [(0xab1, 1, 0), (0xacd, 35, 0), (0xb75, 16, 5)] {
        let write = patch(&projection, offset);
        assert_eq!(write.source_row(), row);
        assert_eq!(write.source_word(), None);
        assert_eq!(write.packing(), WeaponPacking::Constant(value));
        assert_eq!(write.bytes(), &[value]);
    }
}

#[test]
fn exact_full_word_ten_sentinel_is_distinct_from_low_byte_aliases_and_negative_bits() {
    for (raw, expected) in [
        (10_u32, 0xff),
        (266, 10),
        (0x8000000a, 10),
        (u32::MAX, 0xff),
        (0xffffff00, 0),
    ] {
        let mut bytes = fixture();
        set(&mut bytes, 0, 2, raw);
        let original = bytes.clone();
        let projection = WeaponProjection::from_scheme(WeaponSchemeWords::parse(&bytes).unwrap());
        let write = patch(&projection, 0xaa8);
        assert_eq!(write.source_word(), Some(2));
        assert_eq!(write.packing(), WeaponPacking::ExactTenToFf);
        assert_eq!(write.bytes(), &[expected]);
        assert_eq!(bytes, original);
    }
}

#[test]
fn an_unset_override_fuse_word_is_no_override_on_every_store() {
    let rows = [2, 3, 4, 5, 6, 15, 17, 30, 32, 36];
    let stored = |raw| {
        let mut bytes = fixture();
        for row in rows {
            set(&mut bytes, row, 19, raw);
        }
        let projection = WeaponProjection::from_scheme(WeaponSchemeWords::parse(&bytes).unwrap());
        projection
            .patches()
            .filter(|patch| patch.source_word() == Some(19))
            .map(|patch| {
                assert_eq!(patch.packing(), WeaponPacking::UnsetFuseToZero);
                patch.bytes()[0]
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(stored(UNSET_WEAPON_WORD), [0; 10]);
    // Only the exact word: its low byte alone is still a stored fuse.
    assert_eq!(stored(0xe0), [0xe0; 10]);
    assert_eq!(stored(0xe0e0_e0e1), [0xe1; 10]);
    assert_eq!(stored(20), [20; 10]);
}

#[test]
fn all_thirty_eight_rows_follow_explicit_permutation_and_unlisted_game_bytes_survive() {
    let bytes = fixture();
    let projection = WeaponProjection::from_scheme(WeaponSchemeWords::parse(&bytes).unwrap());
    let rows: Vec<_> = projection
        .patches()
        .filter(|patch| patch.source_word() == Some(1))
        .map(|patch| patch.source_row())
        .collect();
    assert_eq!(
        rows,
        [
            0, 1, 33, 35, 2, 3, 4, 6, 8, 9, 10, 11, 12, 13, 14, 25, 15, 16, 30, 36, 18, 19, 20, 21,
            34, 23, 22, 24, 27, 28, 29, 26, 37, 5, 7, 17, 31, 32
        ]
    );
    assert_eq!(projection.patches().len(), 363);
    assert_eq!(projection.game_spans().len(), 363);
    let mut game = [0xee; 0xcd4];
    let mut covered = [false; 0xcd4];
    for (offset, bytes) in projection.game_spans() {
        for written in &mut covered[offset..offset + bytes.len()] {
            assert!(!*written, "unexpected overlapping store");
            *written = true;
        }
        game[offset..offset + bytes.len()].copy_from_slice(bytes);
    }
    assert_eq!(covered.iter().filter(|written| **written).count(), 381);
    for gap in [
        0xaa3, 0xaad, 0xac3, 0xac5, 0xb09, 0xb91, 0xbeb, 0xbf5, 0xbf7, 0xc11, 0xc1b, 0xc1d, 0xc33,
    ] {
        assert!(!covered[gap]);
        assert_eq!(game[gap], 0xee);
    }
    for (index, written) in covered.iter().enumerate() {
        if !written {
            assert_eq!(game[index], 0xee);
        }
    }
    assert_eq!(projection.patches().next().unwrap().game_offset(), 0xaa4);
    assert_eq!(
        projection.patches().next_back().unwrap().game_offset(),
        0xc32
    );
}

#[test]
fn output_owns_data_after_source_drop_and_only_complete_checked_profiles_enter() {
    let projection = {
        let mut bytes = fixture();
        let original = bytes.clone();
        let projection = WeaponProjection::from_scheme(WeaponSchemeWords::parse(&bytes).unwrap());
        assert_eq!(bytes, original);
        bytes.fill(0);
        projection
    };
    assert_eq!(patch(&projection, 0xaa4).bytes(), &[1]);
    assert_eq!(patch(&projection, 0xc32).bytes(), &[(32019_u32 as u8)]);
    let bytes = fixture();
    for end in [0, 16, 23, 24, WEAPON_SCHEME_BYTES - 1] {
        assert!(WeaponSchemeWords::parse(&bytes[..end]).is_err());
    }
    let mut extended = bytes.clone();
    extended.push(0);
    assert!(WeaponSchemeWords::parse(&extended).is_err());
    let mut bad = bytes;
    bad[16] = b'X';
    assert!(WeaponSchemeWords::parse(&bad).is_err());
}
