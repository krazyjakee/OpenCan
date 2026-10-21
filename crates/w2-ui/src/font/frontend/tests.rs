//! Selected-provider invariants, not original GDI metric acceptance.
use super::*;
use ab_glyph::ScaleFont;

fn request(name: &str) -> FontRequest<'_> {
    FontRequest {
        name,
        bold: false,
        italic: false,
        charset: 0,
        half_points: 16,
    }
}

fn installed(request: FontRequest<'_>) -> Option<FrontendFontResolution> {
    match resolve_frontend_font(request) {
        Ok(resolution) => Some(resolution),
        Err(FontResolutionError::FontUnavailable { .. }) => None,
        Err(error) => panic!("unexpected checked font profile failure: {error}"),
    }
}

#[test]
fn frontend_reference_units_use_typographic_half_points_and_signed_twips() {
    assert!((frontend_half_points_to_pixels(16).unwrap() - 32.0 / 3.0).abs() < 0.00001);
    assert_eq!(frontend_half_points_to_pixels(18).unwrap(), 12.0);
    assert_eq!(frontend_half_points_to_pixels(24).unwrap(), 16.0);
    assert_eq!(frontend_twips_to_pixels(1440), 96.0);
    assert_eq!(frontend_twips_to_pixels(-720), -48.0);
    assert_eq!(
        frontend_half_points_to_pixels(0),
        Err(FontResolutionError::InvalidSize(0))
    );
    assert_eq!(
        frontend_half_points_to_pixels(1025),
        Err(FontResolutionError::InvalidSize(1025))
    );
}

#[test]
fn selected_bitmap_profile_accepts_only_its_observed_size_charset_and_slant() {
    let selected = request("MS Sans Serif");
    assert!(bitmap::supports_request(selected));
    assert!(bitmap::supports_request(FontRequest {
        bold: true,
        ..selected
    }));
    for other in [
        FontRequest {
            half_points: 18,
            ..selected
        },
        FontRequest {
            half_points: 24,
            ..selected
        },
        FontRequest {
            charset: 204,
            ..selected
        },
        FontRequest {
            italic: true,
            ..selected
        },
    ] {
        assert!(!bitmap::supports_request(other));
    }
}

#[test]
fn retained_rtf_font_aliases_preserve_their_charset_without_rewriting_unicode() {
    for (name, charset, provider) in [
        ("Times New Roman", 0, Provider::TimesNewRoman),
        ("Arial", 0, Provider::Arial),
        ("Symbol", 2, Provider::Symbol),
        ("Tahoma", 0, Provider::Tahoma),
        ("Tahoma CE", 238, Provider::Tahoma),
        ("Tahoma Cyr", 204, Provider::Tahoma),
        ("Tahoma Greek", 161, Provider::Tahoma),
        ("Tahoma Tur", 162, Provider::Tahoma),
        ("Tahoma Baltic", 186, Provider::Tahoma),
    ] {
        assert_eq!(
            requested_family(name, charset).unwrap(),
            RequestedFamily::Provider(provider)
        );
    }
    assert!(matches!(
        requested_family("Tahoma Greek", 0),
        Err(FontResolutionError::CharsetMismatch {
            expected: 161,
            actual: 0,
            ..
        })
    ));
    assert!(matches!(
        resolve_frontend_font(FontRequest {
            charset: 255,
            ..request("Tahoma")
        }),
        Err(FontResolutionError::UnsupportedCharset(255))
    ));
    assert!(matches!(
        resolve_frontend_font(request("Unknown Font")),
        Err(FontResolutionError::UnsupportedFamily(_))
    ));
    assert!(matches!(
        resolve_frontend_font(request("../Arial")),
        Err(FontResolutionError::UnsupportedFamily(_))
    ));
    assert_eq!(
        requested_family("Arial\0.ttf", 0),
        Err(FontResolutionError::InvalidName)
    );
    assert!(matches!(
        requested_family("Tahoma", 2),
        Err(FontResolutionError::CharsetMismatch { .. })
    ));
    assert!(matches!(
        requested_family("Symbol", 0),
        Err(FontResolutionError::CharsetMismatch { expected: 2, .. })
    ));
}

#[test]
fn installed_font_em_normalization_preserves_real_narrow_wide_space_and_punctuation_advances() {
    let Some(resolution) = installed(request("MS Sans Serif")) else {
        return;
    };
    if let Some(bitmap) = bitmap::for_id(&resolution.font_id, false) {
        assert_eq!((bitmap.height(), bitmap.ascent()), (13.0, 11.0));
        assert!(bitmap.advance('W') > bitmap.advance('i'));
        assert!(bitmap.advance(' ') > 0.0);
        let galley = crate::Fonts.layout_no_wrap(
            "i W.,".to_owned(),
            resolution.font_id.clone(),
            crate::Color32::WHITE,
        );
        for placement in &galley.glyphs {
            assert_eq!(placement.advance, bitmap.advance(placement.character));
            assert_eq!(placement.pos.y, 11.0);
        }
        return;
    }
    let font = font_for(&resolution.font_id).unwrap();
    // Parent hook must return the SAME FontArc used by the checked resolver.
    assert!(std::ptr::eq(
        crate::font::font_for(&resolution.font_id, false).unwrap(),
        font
    ));
    let scaled = font.as_scaled(resolution.font_id.size);
    let em_pixels = frontend_half_points_to_pixels(16).unwrap();
    assert!((scaled.h_scale_factor() - em_pixels / font.units_per_em().unwrap()).abs() < 0.000001);
    let width = |character| scaled.h_advance(font.glyph_id(character));
    assert!(width('W') > width('i'));
    assert!(width(' ') > 0.0);
    assert!(width('.') > 0.0 && width('.') < width('W'));
    assert!(width(',') > 0.0);
    let galley = crate::Fonts.layout_no_wrap(
        "i W.,".to_owned(),
        resolution.font_id.clone(),
        crate::Color32::WHITE,
    );
    assert_eq!(galley.glyphs.len(), 5);
    for placement in &galley.glyphs {
        assert!((placement.advance - width(placement.character)).abs() < 0.00001);
    }
    assert!(
        resolution.diagnostic.is_some(),
        "the bitmap-family substitution remains explicit"
    );
}

#[test]
fn installed_bold_and_italic_requests_select_genuinely_different_checked_faces_when_available() {
    for family in ["Liberation Sans", "DejaVu Sans", "Arial"] {
        let Some(regular) = installed(request(family)) else {
            continue;
        };
        let Some(bold) = installed(FontRequest {
            bold: true,
            ..request(family)
        }) else {
            continue;
        };
        let Some(italic) = installed(FontRequest {
            italic: true,
            ..request(family)
        }) else {
            continue;
        };
        let Some(bold_italic) = installed(FontRequest {
            bold: true,
            italic: true,
            ..request(family)
        }) else {
            continue;
        };
        if [
            bold.provider_family.as_str(),
            italic.provider_family.as_str(),
            bold_italic.provider_family.as_str(),
        ]
        .iter()
        .any(|provider| *provider != regular.provider_family)
        {
            continue;
        }
        let fonts = [&regular, &bold, &italic, &bold_italic]
            .map(|resolution| font_for(&resolution.font_id).unwrap());
        for first in 0..fonts.len() {
            for second in first + 1..fonts.len() {
                assert!(!std::ptr::eq(fonts[first], fonts[second]));
                assert_ne!(fonts[first].font_data(), fonts[second].font_data());
            }
        }
        assert!(!regular.italics && !bold.italics && italic.italics && bold_italic.italics);
        for (resolution, style) in [
            (&regular, Style(0)),
            (&bold, Style(1)),
            (&italic, Style(2)),
            (&bold_italic, Style(3)),
        ] {
            let (provider, encoded_style, charset) = parse_key(&resolution.font_id).unwrap();
            assert_eq!((encoded_style, charset), (style, 0));
            assert!(checked_profile(
                font_for(&resolution.font_id).unwrap().font_data(),
                provider,
                style
            ));
        }
        return;
    }
    // Hosts without a complete installed style family return explicit errors;
    // this selected-provider test does not download or bundle font fixtures.
}

#[test]
fn symbol_byte_mapping_is_font_local_and_keeps_one_original_character_for_copy() {
    let lookup = |character| match character {
        '\u{f0b7}' => GlyphId(17),
        '\u{2022}' => GlyphId(29),
        '\u{00b7}' => GlyphId(31),
        ' ' => GlyphId(3),
        _ => GlyphId(0),
    };
    assert_eq!(symbol_glyph(true, '\u{00b7}', lookup), GlyphId(17));
    assert_eq!(symbol_glyph(false, '\u{00b7}', lookup), GlyphId(29));
    assert_eq!(
        symbol_glyph(false, 'A', |_| GlyphId(13)),
        GlyphId(0),
        "a non-Symbol substitute cannot silently turn Symbol alpha into Latin A"
    );
    let Some(resolution) = installed(FontRequest {
        charset: 2,
        ..request("Symbol")
    }) else {
        return;
    };
    let original = "\u{00b7}";
    let font = font_for(&resolution.font_id).unwrap();
    let selected = glyph_for(&resolution.font_id, font, '\u{00b7}');
    assert_ne!(selected, GlyphId(0));
    let galley = crate::Fonts.layout_no_wrap(
        original.to_owned(),
        resolution.font_id.clone(),
        crate::Color32::WHITE,
    );
    assert_eq!(galley.job.text, original);
    assert_eq!(galley.glyphs.len(), 1);
    assert_eq!(galley.glyphs[0].character, '\u{00b7}');
    let expected = font.as_scaled(resolution.font_id.size).h_advance(selected);
    assert!((galley.glyphs[0].advance - expected).abs() < 0.00001);
    assert_eq!(
        frontend_text_diagnostic(&resolution.font_id, original),
        None
    );
    if parse_key(&resolution.font_id).unwrap().0 != Provider::Symbol {
        assert!(resolution.diagnostic.as_ref().unwrap().contains("0xB7"));
        assert!(
            frontend_text_diagnostic(&resolution.font_id, "A")
                .unwrap()
                .contains("U+0041")
        );
    }
    let Some(normal) = installed(request("Tahoma")) else {
        return;
    };
    let normal_font = font_for(&normal.font_id).unwrap();
    assert_eq!(
        glyph_for(&normal.font_id, normal_font, '\u{00b7}'),
        normal_font.glyph_id('\u{00b7}')
    );
}

fn synthetic_profile(family: &str, weight: u16, bold: bool, italic: bool) -> Vec<u8> {
    let family: Vec<_> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut name = vec![0; 18];
    name[2..4].copy_from_slice(&1_u16.to_be_bytes());
    name[4..6].copy_from_slice(&18_u16.to_be_bytes());
    name[6..8].copy_from_slice(&3_u16.to_be_bytes());
    name[8..10].copy_from_slice(&1_u16.to_be_bytes());
    name[12..14].copy_from_slice(&1_u16.to_be_bytes());
    name[14..16].copy_from_slice(&(family.len() as u16).to_be_bytes());
    name.extend(family);
    let mut os2 = vec![0; 64];
    os2[4..6].copy_from_slice(&weight.to_be_bytes());
    os2[62..64].copy_from_slice(&(u16::from(italic) | (u16::from(bold) << 5)).to_be_bytes());
    let mut head = vec![0; 46];
    head[44..46].copy_from_slice(&(u16::from(bold) | (u16::from(italic) << 1)).to_be_bytes());
    let mut bytes = vec![0; 12 + 3 * 16];
    bytes[..4].copy_from_slice(b"\0\x01\0\0");
    bytes[4..6].copy_from_slice(&3_u16.to_be_bytes());
    for (index, (tag, table)) in [(b"name", name), (b"OS/2", os2), (b"head", head)]
        .into_iter()
        .enumerate()
    {
        let record = 12 + index * 16;
        bytes[record..record + 4].copy_from_slice(tag);
        let offset = bytes.len() as u32;
        bytes[record + 8..record + 12].copy_from_slice(&offset.to_be_bytes());
        bytes[record + 12..record + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
        bytes.extend(table);
    }
    bytes
}

#[test]
fn checked_provider_rejects_wrong_family_regular_face_in_bold_path_and_truncated_metadata() {
    let regular = synthetic_profile("Arial", 400, false, false);
    assert!(checked_profile(&regular, Provider::Arial, Style(0)));
    assert!(!checked_profile(&regular, Provider::Arial, Style(1)));
    assert!(!checked_profile(&regular, Provider::Tahoma, Style(0)));
    assert!(!checked_profile(
        &synthetic_profile("Arial", 200, false, false),
        Provider::Arial,
        Style(0)
    ));
    assert!(checked_profile(
        &synthetic_profile("Arial", 700, true, true),
        Provider::Arial,
        Style(3)
    ));
    for length in 0..regular.len() {
        assert!(!checked_profile(
            &regular[..length],
            Provider::Arial,
            Style(0)
        ));
    }
    let invalid = FontId {
        size: 12.0,
        family: FontFamily::Name("w2-frontend/0/99/0".into()),
    };
    assert!(font_for(&invalid).is_none());
    assert!(frontend_text_diagnostic(&invalid, "text").is_some());
}

#[test]
fn checked_frontend_faces_place_glyphs_by_advance_without_gdi_absent_pair_kerning() {
    // Results heading: CreatePointFont(240, "Arial") bold at 96 DPI (#171).
    let Some(resolution) = installed(FontRequest {
        bold: true,
        half_points: 48,
        ..request("Arial")
    }) else {
        return;
    };
    let font = font_for(&resolution.font_id).unwrap();
    let scaled = font.as_scaled(resolution.font_id.size);
    let text = "Game Over.";
    let galley = crate::Fonts.layout_no_wrap(
        text.to_owned(),
        resolution.font_id.clone(),
        crate::Color32::WHITE,
    );
    assert_eq!(galley.glyphs.len(), text.chars().count());
    let mut x = 0.0;
    for placement in &galley.glyphs {
        let glyph = glyph_for(&resolution.font_id, font, placement.character);
        assert!(
            (placement.pos.x - x).abs() < 0.0001,
            "{}",
            placement.character
        );
        assert!((placement.advance - scaled.h_advance(glyph)).abs() < 0.00001);
        x += placement.advance;
    }
    assert!((galley.cursor_position(text.chars().count()).x - x).abs() < 0.0001);
}
