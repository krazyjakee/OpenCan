use super::*;

#[test]
fn selected_startup_single_byte_table_folds_twelve_bytes_with_non_ascii_hex_candidates() {
    let bytes = b"00000000000\xe9";
    assert_eq!(
        parse_text_terrain_code(bytes),
        Err(TextCodeError::LocaleDependentHex)
    );
    assert_eq!(
        parse_c_locale_terrain_code(bytes),
        Ok(CanonicalTerrainCode {
            shape_seed: 0x3336_661c,
            roughness: [50, 50],
        })
    );
    assert_eq!(
        parse_c_locale_terrain_code(b"DEADBEEF6564"),
        parse_text_terrain_code(b"DEADBEEF6564")
    );
    assert_eq!(
        parse_c_locale_terrain_code(b"A\0B"),
        Err(TextCodeError::EmbeddedNul)
    );
}

#[test]
fn numeric_profile_preserves_full_words_sign_and_existing_whitespace() {
    for (text, value) in [
        ("0", 0),
        ("00000000000", 0),
        ("4294967295", u32::MAX),
        ("-2147483648", 0x80000000),
        ("-1", u32::MAX),
        (" -0 ", 0),
        ("\t000123\r\n", 123),
        ("\u{2003}42\u{2003}", 42),
    ] {
        assert_eq!(parse_numeric_terrain_code(text), Ok(value), "{text:?}");
    }
}

#[test]
fn unsupported_text_is_not_a_hash_hex_or_code_page_guess() {
    for text in [
        "", " ", "Worms", "worms2", "0x123", "+1", "1 2", "!", "é", "１２", "A\0B",
    ] {
        assert_eq!(
            parse_numeric_terrain_code(text),
            Err(TerrainCodeError::UnsupportedText),
            "{text:?}"
        );
    }
}

#[test]
fn numeric_overflow_retains_checked_range_errors() {
    for text in ["4294967296", "-2147483649", "99999999999", "-"] {
        assert_eq!(
            parse_numeric_terrain_code(text),
            Err(TerrainCodeError::DecimalRange),
            "{text:?}"
        );
    }
    assert_eq!(
        parse_numeric_terrain_code("000000000000"),
        Err(TerrainCodeError::UnsupportedText)
    );
}

#[test]
fn original_twelve_hex_bytes_decode_shape_and_unsigned_roughness_remainder() {
    for (text, shape_seed, roughness) in [
        (b"000000000000", 0, [0, 0]),
        (b"FFFFFFFF6463", u32::MAX, [100, 99]),
        (b"deadbeef6564", 0xdeadbeef, [1, 100]),
        (b"12345678FFFF", 0x12345678, [55, 55]),
        (b"123456789012", 0x12345678, [44, 18]),
    ] {
        assert_eq!(
            parse_canonical_terrain_code(text),
            Ok(CanonicalTerrainCode {
                shape_seed,
                roughness
            })
        );
    }
}

#[test]
fn canonical_display_and_numeric_compatibility_are_explicitly_different_profiles() {
    let code = CanonicalTerrainCode {
        shape_seed: 0xdeadbeef,
        roughness: [39, 96],
    };
    assert_eq!(format_canonical_terrain_code(code), *b"DEADBEEF2760");
    assert_eq!(
        parse_canonical_terrain_code(&format_canonical_terrain_code(code)),
        Ok(code)
    );
    assert_eq!(
        parse_numeric_terrain_code("123456789012"),
        Err(TerrainCodeError::UnsupportedText)
    );
    assert!(parse_canonical_terrain_code(b"DEADBEEF276").is_err());
    assert!(parse_canonical_terrain_code(b"DEADBEEF27600").is_err());
    assert_eq!(
        parse_canonical_terrain_code(b"DEADBEEG2760"),
        Err(CanonicalCodeError::HexDigit)
    );
}

#[test]
fn original_text_preserves_case_punctuation_spaces_and_numeric_byte_identity() {
    // Hand-expanded signed-byte rotate/add vectors, not a second hash algorithm.
    for (bytes, shape_seed) in [
        (&b"A"[..], 0x40),
        (&b"a"[..], 0x60),
        (&b"AB"[..], 0x452),
        (&b"Ab"[..], 0x472),
        (&b"123"[..], 0x3452),
        (&b" !"[..], 0x220),
        (&b"! "[..], 0x230),
        (&b" "[..], 0x20),
        (&b"\tA"[..], 0xd0),
        (&b"A\n"[..], 0x41a),
    ] {
        assert_eq!(
            parse_text_terrain_code(bytes),
            Ok(CanonicalTerrainCode {
                shape_seed,
                roughness: [50, 50]
            }),
            "{bytes:?}"
        );
    }
    assert_ne!(
        parse_text_terrain_code(b"123").unwrap().shape_seed,
        parse_numeric_terrain_code("123").unwrap()
    );
}

#[test]
fn original_dialog_maximum_length_preserves_all_thirty_two_source_bytes() {
    assert_eq!(
        parse_text_terrain_code(&[b'A'; 32]),
        Ok(CanonicalTerrainCode {
            shape_seed: 0x4555_5554,
            roughness: [50, 50],
        })
    );
}

#[test]
fn signed_non_ascii_bytes_and_overflow_are_not_unicode_or_unsigned_folds() {
    for (bytes, shape_seed) in [
        (&[0x80][..], 0xffff_ff80),
        (&[0xff][..], 0xffff_fffe),
        (&[b'A', 0x80][..], 0x390),
        (&[0x80, b'A'][..], 0xffff_f850),
        (&b"FFFFFFF"[..], 0x4aaa_aaa6),
        (&b"FFFFFFFF"[..], 0xaaaa_aaaa),
        (&b"FFFFFFFFF"[..], 0xaaaa_aaf0),
    ] {
        assert_eq!(
            parse_text_terrain_code(bytes).unwrap().shape_seed,
            shape_seed,
            "{bytes:?}"
        );
    }
    assert_eq!(
        parse_text_terrain_code(&[0x80; 12]),
        Err(TextCodeError::LocaleDependentHex)
    );
    //An ASCII non-hex byte proves canonical rejection even with other high bytes.
    let mut unambiguous = [0x80; 12];
    unambiguous[0] = b'!';
    assert_eq!(
        parse_text_terrain_code(&unambiguous).unwrap().roughness,
        [50, 50]
    );
    assert_eq!(
        parse_text_terrain_code(b"A\0B"),
        Err(TextCodeError::EmbeddedNul)
    );
}

#[test]
fn twelve_hex_bypass_fallback_even_for_odd_shape_and_roughness_one_hundred() {
    assert_eq!(
        parse_text_terrain_code(b"000000016464"),
        Ok(CanonicalTerrainCode {
            shape_seed: 1,
            roughness: [100, 100]
        })
    );
    assert_eq!(
        parse_text_terrain_code(b"deadbeef6564"),
        Ok(CanonicalTerrainCode {
            shape_seed: 0xdead_beef,
            roughness: [1, 100]
        })
    );
    assert_eq!(
        parse_text_terrain_code(b"00000000000G").unwrap().roughness,
        [50, 50]
    );
}

#[test]
fn empty_code_requires_explicit_shared_frontend_stream_and_exactly_three_draws() {
    let mut stream = crate::FrontendRandom::new(1);
    assert_eq!(
        parse_text_terrain_code(b""),
        Err(TextCodeError::EmptyNeedsFrontendRandom)
    );
    assert_eq!(stream.state(), 1);
    assert_eq!(
        parse_text_terrain_code_with_random(b"", &mut stream),
        Ok(CanonicalTerrainCode {
            shape_seed: 40,
            roughness: [67, 34]
        })
    );
    assert_eq!(stream.state(), 415_139_642);
    let before = stream;
    parse_text_terrain_code_with_random(b"A", &mut stream).unwrap();
    assert_eq!(stream, before);
    assert!(parse_text_terrain_code_with_random(b"A\0", &mut stream).is_err());
    assert_eq!(stream, before);
}
