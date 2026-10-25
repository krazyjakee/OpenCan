use super::*;
#[test]
fn repeated_cpu_layout_reuses_the_complete_job_without_changing_geometry() {
    let mut job = LayoutJob::default();
    job.wrap.max_width = 45.0;
    job.append(
        "Wié\nAV",
        0.0,
        TextFormat {
            font_id: FontId::proportional(18.0),
            color: Color32::RED,
            ..TextFormat::default()
        },
    );
    let direct = layout_text(job.clone());
    let first = Fonts.layout_job(job.clone());
    let second = Fonts.layout_job(job);
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(first.rect, direct.rect);
    assert_eq!(first.ink_rect, direct.ink_rect);
    assert_eq!(first.line_height(), direct.line_height());
    for index in 0..=first.text().chars().count() {
        assert_eq!(first.cursor_position(index), direct.cursor_position(index));
        let point = first.cursor_position(index) + vec2(0.25, first.line_height() * 0.5);
        assert_eq!(first.cursor_from_pos(point), direct.cursor_from_pos(point));
    }
    assert_eq!(first.selection_rects(0..6), direct.selection_rects(0..6));
    assert_eq!(first.glyphs.len(), direct.glyphs.len());
    for (cached, direct) in first.glyphs.iter().zip(&direct.glyphs) {
        assert_eq!(
            (
                cached.character,
                cached.char_index,
                cached.section,
                cached.pos,
                cached.top,
                cached.advance,
                &cached.font_id,
                cached.italic
            ),
            (
                direct.character,
                direct.char_index,
                direct.section,
                direct.pos,
                direct.top,
                direct.advance,
                &direct.font_id,
                direct.italic
            )
        );
    }
}
#[test]
fn cpu_layout_identity_includes_every_rich_text_and_wrapping_field() {
    let mut base = LayoutJob::default();
    base.append(
        "Wié\nAV",
        0.0,
        TextFormat {
            font_id: FontId::proportional(18.0),
            color: Color32::RED,
            ..TextFormat::default()
        },
    );
    let original = Fonts.layout_job(base.clone());
    let original_key = layout_cache_key(&base).unwrap();
    let different = |change: fn(&mut LayoutJob)| {
        let mut varied = base.clone();
        change(&mut varied);
        assert_ne!(layout_cache_key(&varied).unwrap(), original_key);
        assert!(!Arc::ptr_eq(&original, &Fonts.layout_job(varied)));
    };
    different(|job| job.text.push('?'));
    different(|job| job.sections[0].leading_space = 2.0);
    different(|job| job.sections[0].byte_range.start = 1);
    different(|job| job.sections[0].byte_range.end -= 1);
    different(|job| job.sections[0].format.font_id.size = 19.0);
    different(|job| job.sections[0].format.font_id.family = FontFamily::Monospace);
    different(|job| {
        job.sections[0].format.font_id.family = FontFamily::Name(Arc::from("named face"))
    });
    different(|job| job.sections[0].format.color = Color32::BLUE);
    different(|job| job.sections[0].format.italics = true);
    different(|job| job.sections[0].format.underline.width = 1.0);
    different(|job| job.sections[0].format.underline.color = Color32::GREEN);
    different(|job| job.sections[0].format.strikethrough.width = 1.0);
    different(|job| job.sections[0].format.strikethrough.color = Color32::GREEN);
    different(|job| job.sections[0].format.background = Color32::BLUE);
    different(|job| job.wrap.max_width = 24.0);
    different(|job| job.wrap.max_rows = 1);
    different(|job| job.wrap.break_anywhere = true);
    different(|job| job.halign = Align::Center);
    different(|job| job.append("", 0.0, TextFormat::default()));
    let mut positive_zero = base.clone();
    positive_zero.sections[0].leading_space = 0.0;
    let mut negative_zero = positive_zero.clone();
    negative_zero.sections[0].leading_space = -0.0;
    assert_ne!(
        layout_cache_key(&positive_zero).unwrap(),
        layout_cache_key(&negative_zero).unwrap()
    );
    assert!(Arc::ptr_eq(&original, &Fonts.layout_job(base)));
}
#[test]
fn cpu_layout_cache_releases_least_recent_entries_and_enforces_its_byte_budget() {
    let job = |text: &str| {
        let mut job = LayoutJob::default();
        job.append(text, 0.0, TextFormat::default());
        job
    };
    let a = Arc::new(layout_text(job("cache A")));
    let b = Arc::new(layout_text(job("cache B")));
    let c = Arc::new(layout_text(job("cache C")));
    let mut cache = LayoutCache::with_limits(2, LAYOUT_CACHE_BYTES);
    cache.insert(layout_cache_key(&a.job).unwrap().into(), a.clone());
    cache.insert(layout_cache_key(&b.job).unwrap().into(), b.clone());
    assert!(Arc::ptr_eq(
        &cache.get(&layout_cache_key(&a.job).unwrap()).unwrap(),
        &a
    ));
    cache.insert(layout_cache_key(&c.job).unwrap().into(), c);
    assert!(cache.get(&layout_cache_key(&b.job).unwrap()).is_none());
    assert_eq!(cache.entries.len(), 2);
    assert!(cache.fixed_bytes().saturating_add(cache.bytes) <= cache.byte_limit);
    let mut cache = LayoutCache::with_limits(2, LAYOUT_CACHE_BYTES);
    let cost = layout_owned_bytes(&a).saturating_add(layout_cache_key(&a.job).unwrap().len());
    cache.byte_limit = cache
        .fixed_bytes()
        .saturating_add(cost)
        .saturating_add(cost / 2);
    cache.insert(layout_cache_key(&a.job).unwrap().into(), a.clone());
    cache.insert(layout_cache_key(&b.job).unwrap().into(), b.clone());
    assert_eq!(cache.entries.len(), 1);
    assert!(cache.get(&layout_cache_key(&a.job).unwrap()).is_none());
    assert!(cache.get(&layout_cache_key(&b.job).unwrap()).is_some());
    assert!(cache.fixed_bytes().saturating_add(cache.bytes) <= cache.byte_limit);
    cache.byte_limit = cache.fixed_bytes();
    cache.entries.clear();
    cache.bytes = 0;
    cache.insert(layout_cache_key(&a.job).unwrap().into(), a);
    assert!(cache.entries.is_empty());
    let oversized = job(&"x".repeat(64 * 1024 + 1));
    assert!(layout_cache_key(&oversized).is_none());
}
#[test]
fn proportional_layout_uses_the_fonts_actual_advance_and_kerning() {
    let font_id = FontId::proportional(24.0);
    let Some(font) = crate::font::font_for(&font_id, false) else {
        return;
    };
    let scaled = font.as_scaled(font_id.size);
    let w = scaled.glyph_id('W');
    let i = scaled.glyph_id('i');
    let galley = Fonts.layout_no_wrap("Wi".to_owned(), font_id.clone(), Color32::WHITE);
    let expected_i = scaled.h_advance(w) + scaled.kern(w, i);
    assert!((galley.cursor_position(1).x - expected_i).abs() < 0.001);
    assert!((galley.cursor_position(2).x - expected_i - scaled.h_advance(i)).abs() < 0.001);
    let wide = Fonts.layout_no_wrap("WWW".to_owned(), font_id.clone(), Color32::WHITE);
    let narrow = Fonts.layout_no_wrap("iii".to_owned(), font_id, Color32::WHITE);
    assert!(wide.size().x > narrow.size().x * 1.5);
    assert_eq!(
        galley.cursor_from_pos(pos2(expected_i + scaled.h_advance(i) * 0.25, 0.0)),
        1
    );
    assert_eq!(
        galley.cursor_from_pos(pos2(expected_i + scaled.h_advance(i) * 0.75, 0.0)),
        2
    );
}
#[test]
fn unicode_wrapping_cursor_and_selection_share_scalar_boundaries() {
    let font_id = FontId::proportional(20.0);
    let single = Fonts.layout_no_wrap("W".to_owned(), font_id.clone(), Color32::WHITE);
    let mut job = LayoutJob::default();
    job.wrap.max_width = single.cursor_position(1).x + 0.1;
    job.wrap.break_anywhere = true;
    job.append(
        "Wé\ni",
        0.0,
        TextFormat {
            font_id,
            color: Color32::RED,
            ..TextFormat::default()
        },
    );
    let galley = Fonts.layout_job(job);
    assert_eq!(galley.text(), "Wé\ni");
    assert_eq!(galley.job.sections[0].byte_range, 0..5);
    assert_eq!(galley.cursor_position(1).y, galley.line_height());
    assert_eq!(galley.cursor_position(3).y, galley.line_height() * 2.0);
    assert_eq!(galley.cursor_from_pos(galley.cursor_position(3)), 3);
    let selected = galley.selection_rects(0..4);
    assert_eq!(selected.len(), 3);
    assert!(
        selected.iter().all(|rect| {
            (rect.height() - galley.line_height()).abs() < 0.001 && rect.width() > 0.0
        }),
        "selection rows {selected:?} for line height {}",
        galley.line_height()
    );
    assert!(galley.selection_rects(2..2).is_empty());
}
#[test]
fn image_quad_preserves_uv_corners_and_triangle_indices() {
    let mut mesh = Mesh::with_texture(TextureId::Managed(7));
    let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(30.0, 40.0));
    let uv = Rect::from_min_max(pos2(0.25, 0.5), pos2(0.75, 1.0));
    mesh.add_rect_with_uv(rect, uv, Color32::WHITE);
    assert_eq!(mesh.calc_bounds(), rect);
    assert_eq!(mesh.vertices[0].uv, uv.min);
    assert_eq!(mesh.vertices[2].uv, uv.max);
    assert_eq!(mesh.indices, vec![0, 1, 2, 0, 2, 3]);
    assert!(mesh.is_valid());
}
#[test]
fn rgba_upload_preserves_transparency() {
    let image = ColorImage::from_rgba_unmultiplied([2, 1], &[255, 100, 50, 0, 5, 10, 20, 128]);
    assert_eq!(image.pixels[0].to_array(), [255, 100, 50, 0]);
    assert_eq!(image.pixels[1].a(), 128);
}
#[test]
fn unmapped_space_lays_out_blank_at_its_typographic_width() {
    let font_id = FontId::proportional(20.0);
    let Some(font) = crate::font::font_for(&font_id, false) else {
        return;
    };
    // DejaVu Sans and Arial have no ideographic space, so it stands in for
    // the thin space Windows' display faces lack (#69).
    if crate::font::glyph_for(&font_id, font, '\u{3000}').0 != 0 {
        return;
    }
    let scaled = font.as_scaled(font_id.size);
    let em = font.units_per_em().unwrap() * scaled.h_scale_factor();
    let galley = Fonts.layout_no_wrap("\u{3000}".to_owned(), font_id, Color32::WHITE);
    assert!((galley.size().x - em).abs() < 0.001);
    assert!(!galley.ink_rect.is_positive());
}
