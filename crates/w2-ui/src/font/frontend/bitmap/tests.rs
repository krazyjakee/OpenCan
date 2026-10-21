use super::*;

/// Generated cells and widths, unrelated to any original font's outlines.
pub(crate) fn synthetic_fon() -> Vec<u8> {
    synthetic_fon_for(SANS)
}

fn synthetic_fon_for(profile: Profile) -> Vec<u8> {
    let height = profile.height;
    let bits = 148 + (GLYPHS + 1) * 6;
    let mut fnt = vec![0; bits];
    for (at, value) in [
        (0, 0x300_u16),
        (68, profile.points),
        (70, 96),
        (72, 96),
        (74, profile.ascent as u16),
        (76, profile.internal_leading),
        (83, profile.weight),
        (88, height as u16),
        (91, profile.average_width),
        (93, profile.max_width as u16),
    ] {
        fnt[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    fnt[90] = 0x21;
    fnt[95] = FIRST;
    fnt[96] = LAST;
    fnt[97] = 97;
    fnt[113..117].copy_from_slice(&(bits as u32).to_le_bytes());
    fnt[118..122].copy_from_slice(&0x12_u32.to_le_bytes());
    for byte in FIRST..=LAST {
        let width: usize = match byte {
            b'i' | b'.' => 2,
            b'W' => 11,
            b' ' | b',' => 3,
            _ => 5,
        };
        let at = 148 + usize::from(byte - FIRST) * 6;
        fnt[at..at + 2].copy_from_slice(&(width as u16).to_le_bytes());
        let offset = fnt.len();
        fnt[at + 2..at + 6].copy_from_slice(&(offset as u32).to_le_bytes());
        fnt.resize(offset + width.div_ceil(8) * height, 0);
        if byte != b' ' {
            for (x, y) in [(0, 2), (width - 1, 10)] {
                fnt[offset + x / 8 * height + y] |= 0x80 >> (x % 8);
            }
        }
    }
    let face = fnt.len();
    let sentinel = 148 + GLYPHS * 6;
    fnt[sentinel + 2..sentinel + 6].copy_from_slice(&(face as u32).to_le_bytes());
    fnt[99..101].copy_from_slice(&225_u16.to_le_bytes());
    fnt.extend_from_slice(profile.face);
    fnt[105..109].copy_from_slice(&(face as u32).to_le_bytes());
    let length = fnt.len();
    fnt[2..6].copy_from_slice(&(length as u32).to_le_bytes());
    let mut bytes = vec![0; 256];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3c..0x40].copy_from_slice(&64_u32.to_le_bytes());
    bytes[64..66].copy_from_slice(b"NE");
    bytes[64 + 0x24..64 + 0x26].copy_from_slice(&64_u16.to_le_bytes());
    bytes[130..132].copy_from_slice(&0x8008_u16.to_le_bytes());
    bytes[132..134].copy_from_slice(&1_u16.to_le_bytes());
    bytes[138..140].copy_from_slice(&256_u16.to_le_bytes());
    bytes[140..142].copy_from_slice(&(length as u16).to_le_bytes());
    bytes[144..146].copy_from_slice(&0x8050_u16.to_le_bytes());
    bytes.extend(fnt);
    bytes
}

pub(crate) fn synthetic_font(bold: bool) -> FontId {
    test_font(&synthetic_fon(), bold).unwrap()
}

#[test]
fn bounded_ne_fnt_reader_decodes_vertical_strips_and_preserves_regular_and_bold_cells() {
    let bytes = synthetic_fon();
    let before = bytes.clone();
    let regular = for_id(&test_font(&bytes, false).unwrap(), false).unwrap();
    let bold = for_id(&test_font(&bytes, true).unwrap(), false).unwrap();
    assert_eq!(regular.height(), 13.0);
    assert_eq!(regular.ascent(), 11.0);
    for character in ['i', 'W', '.', ',', ' ', 'é', '€'] {
        assert_eq!(bold.advance(character), regular.advance(character) + 1.0);
        let [width, height] = regular.source_size(character);
        for y in 0..height {
            for x in 0..=width {
                assert_eq!(
                    bold.pixel(character, x, y),
                    regular.pixel(character, x, y) || (x > 0 && regular.pixel(character, x - 1, y))
                );
            }
        }
    }
    assert!(
        regular.pixel('W', 10, 10),
        "second byte strip is read in column-major order"
    );
    assert!(!regular.pixel('W', 9, 10));
    assert_eq!(regular.ink_bounds('W'), Some([0, 2, 11, 11]));
    assert_eq!(bold.ink_bounds('W'), Some([0, 2, 12, 11]));
    assert_eq!(regular.ink_bounds(' '), None);
    assert_eq!(bold.ink_bounds(' '), None);
    assert_eq!(regular.advance('\t'), 12.0);
    assert_eq!(bold.advance('\t'), 16.0);
    assert!(!regular.supports('漢'));
    assert!(regular.supports('€'));
    assert_eq!(bytes, before);
}

#[test]
fn malformed_truncated_or_other_bitmap_profiles_are_rejected_without_registration() {
    let bytes = synthetic_fon();
    for length in 0..bytes.len() {
        assert!(
            parse(&bytes[..length], SANS).is_none(),
            "truncated at {length}"
        );
    }
    for (at, replacement) in [
        (0, vec![0, 0]),
        (0x3c, u32::MAX.to_le_bytes().to_vec()),
        (128, 17_u16.to_le_bytes().to_vec()),
        (132, 257_u16.to_le_bytes().to_vec()),
        (138, u16::MAX.to_le_bytes().to_vec()),
        (256, 0x200_u16.to_le_bytes().to_vec()),
        (256 + 2, 1_u32.to_le_bytes().to_vec()),
        (256 + 68, 10_u16.to_le_bytes().to_vec()),
        (256 + 70, 120_u16.to_le_bytes().to_vec()),
        (256 + 80, vec![1]),
        (256 + 83, 700_u16.to_le_bytes().to_vec()),
        (256 + 85, vec![2]),
        (256 + 88, 14_u16.to_le_bytes().to_vec()),
        (256 + 95, vec![0]),
        (256 + 97, vec![255]),
        (256 + 105, u32::MAX.to_le_bytes().to_vec()),
        (256 + 113, 0_u32.to_le_bytes().to_vec()),
        (256 + 148, 12_u16.to_le_bytes().to_vec()),
        (256 + 150, u32::MAX.to_le_bytes().to_vec()),
    ] {
        let mut changed = bytes.clone();
        changed[at..at + replacement.len()].copy_from_slice(&replacement);
        assert!(parse(&changed, SANS).is_none(), "malformed field at {at}");
    }
    assert!(parse(&vec![0; MAX_FILE_BYTES + 1], SANS).is_none());
    let mut duplicate = bytes.clone();
    duplicate[132..134].copy_from_slice(&2_u16.to_le_bytes());
    duplicate[150..162].copy_from_slice(&bytes[138..150]);
    assert!(
        parse(&duplicate, SANS).is_none(),
        "ambiguous matching resource profile"
    );
}

#[test]
fn bitmap_layout_wrap_selection_caret_and_copy_retain_the_same_font_and_source_text() {
    let id = synthetic_font(true);
    let text = "i W.,é€漢";
    let galley = crate::Fonts.layout_no_wrap(text.to_owned(), id.clone(), crate::Color32::BLACK);
    let bitmap = for_id(&id, false).unwrap();
    assert_eq!(galley.size().y, 13.0);
    assert_eq!(galley.job.text, text);
    let mut x = 0.0;
    for (index, glyph) in galley.glyphs.iter().enumerate() {
        assert_eq!(glyph.font_id, id);
        assert_eq!(glyph.pos, crate::pos2(x, 11.0));
        assert_eq!(glyph.advance, bitmap.advance(glyph.character));
        assert_eq!(galley.cursor_position(index), crate::pos2(x, 0.0));
        assert_eq!(galley.cursor_from_pos(crate::pos2(x, 0.0)), index);
        x += glyph.advance;
    }
    let count = text.chars().count();
    assert_eq!(galley.cursor_position(count), crate::pos2(x, 0.0));
    assert_eq!(
        galley.selection_rects(0..count)[0].size(),
        crate::vec2(x, 13.0)
    );
    assert!(
        super::super::frontend_text_diagnostic(&id, text)
            .unwrap()
            .contains("U+6F22")
    );
    assert!(
        for_id(&id, true).is_none(),
        "italic has no verified bitmap profile"
    );
    let two_rows =
        crate::Fonts.layout_no_wrap("Wi\niW".to_owned(), id.clone(), crate::Color32::BLACK);
    assert_eq!(two_rows.size().y, 26.0);
    assert_eq!(two_rows.cursor_position(3).y, 13.0);
    let wrapped = crate::Fonts.layout("W i W".to_owned(), id, crate::Color32::BLACK, 18.0);
    assert!(wrapped.size().y > 13.0);
    assert!(wrapped.size().x <= 18.0);
}

#[test]
fn bitmap_text_edit_copies_original_unicode_even_when_the_face_uses_a_default_glyph() {
    let ctx = crate::Context::default();
    let edit = crate::Id::new("bitmap-copy-identity");
    let font = synthetic_font(true);
    let original = "Wé € 漢";
    let mut text = original.to_owned();
    let frame = |events, text: &mut String| {
        ctx.run_ui(
            crate::RawInput {
                screen_rect: Some(crate::Rect::from_min_size(
                    crate::Pos2::ZERO,
                    crate::vec2(400.0, 100.0),
                )),
                focused: true,
                events,
                ..Default::default()
            },
            |ui| {
                ui.style_mut().override_font_id = Some(font.clone());
                ui.add(crate::TextEdit::singleline(text).id(edit));
            },
        )
    };
    frame(Vec::new(), &mut text);
    ctx.memory_mut(|memory| memory.request_focus(edit));
    let key = |key| crate::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: crate::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        },
    };
    let copied = frame(vec![key(crate::Key::A), key(crate::Key::C)], &mut text);
    assert_eq!(copied.platform_output.copied_text, original);
    assert_eq!(text, original);
}

#[test]
#[ignore = "requires a user-supplied MS Sans Serif FON file in W2_FRONTEND_BITMAP_FONT"]
fn selected_external_bitmap_font_matches_all_retained_setup_advances_and_baseline_metrics() {
    let path = std::env::var_os("W2_FRONTEND_BITMAP_FONT").expect("explicit external FON path");
    let bytes = read_font(std::path::Path::new(&path)).expect("bounded external font file");
    let id = test_font(&bytes, true).expect("selected exact 8pt/96-DPI bitmap profile");
    let bitmap = for_id(&id, false).unwrap();
    assert_eq!((bitmap.height(), bitmap.ascent()), (13.0, 11.0));
    for (text, increments) in [
        (
            "Game controls",
            &[9, 7, 9, 7, 4, 7, 7, 7, 4, 4, 7, 3, 6][..],
        ),
        ("Player roster", &[8, 3, 7, 6, 7, 4, 4, 4, 7, 6, 4, 7, 4]),
        ("Option scheme", &[9, 7, 4, 3, 7, 7, 4, 6, 7, 7, 7, 9, 7]),
        ("Weapon scheme", &[12, 7, 7, 7, 7, 7, 4, 6, 7, 7, 7, 9, 7]),
    ] {
        let galley =
            crate::Fonts.layout_no_wrap(text.to_owned(), id.clone(), crate::Color32::BLACK);
        let advances: Vec<_> = galley.glyphs.iter().map(|glyph| glyph.advance).collect();
        assert_eq!(
            advances,
            increments.iter().map(|n| *n as f32).collect::<Vec<_>>()
        );
        assert_eq!(
            galley.size(),
            crate::vec2(increments.iter().sum::<i32>() as f32, 13.0)
        );
        assert!(galley.glyphs.iter().all(|glyph| glyph.pos.y == 11.0));
    }
    eprintln!(
        "EXTERNAL_BITMAP_SETUP_ADVANCES_PASS bytes={} height=13 ascent=11 descent=2 bold_advance=1",
        bytes.len()
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_discovery_checks_the_users_font_directories_before_the_system_ones() {
    let paths = linux_paths(Some("/home/player".into()), None, "sserife.fon");
    assert_eq!(
        paths[..3],
        [
            PathBuf::from("/home/player/.local/share/fonts/sserife.fon"),
            PathBuf::from("/home/player/.fonts/sserife.fon"),
            PathBuf::from("/usr/local/share/fonts/sserife.fon"),
        ]
    );
    let custom = linux_paths(
        Some("/home/player".into()),
        Some("/data".into()),
        "sserife.fon",
    );
    assert_eq!(custom[0], PathBuf::from("/data/fonts/sserife.fon"));
    // Relative values are ignored, never resolved against the working directory.
    let relative = linux_paths(Some("home".into()), Some("data".into()), "sserife.fon");
    assert_eq!(
        relative[0],
        PathBuf::from("/usr/local/share/fonts/sserife.fon")
    );
    assert_eq!(relative.len(), 4);
}

#[test]
fn system_raster_profile_reads_its_own_16_pixel_weight_700_face_and_not_the_dialog_face() {
    let system = synthetic_fon_for(SYSTEM);
    // Each profile accepts only its own face header and name.
    assert!(parse(&system, SANS).is_none());
    assert!(parse(&synthetic_fon(), SYSTEM).is_none());
    let face = parse(&system, SYSTEM).unwrap();
    assert_eq!((face.height, face.ascent), (16, 13));
    let id = test_system_font(&system).unwrap();
    assert_eq!(id.size, 16.0);
    let selection = for_id(&id, false).unwrap();
    // Natively bold: advances are the stored widths, with no emboldening.
    assert_eq!(selection.advance('W'), 11.0);
    assert_eq!(selection.advance('i'), 2.0);
    assert_eq!((selection.height(), selection.ascent()), (16.0, 13.0));
    assert_eq!(selection.source_size('a'), [5, 16]);
    assert!(selection.pixel('a', 4, 10) && !selection.pixel('a', 4, 15));
    // Discovery looks for the System file in the same directories.
    #[cfg(target_os = "linux")]
    assert_eq!(
        linux_paths(Some("/home/player".into()), None, SYSTEM.file)[0],
        PathBuf::from("/home/player/.local/share/fonts/vgasys.fon")
    );
}
