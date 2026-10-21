use super::*;

fn job(text: &str, width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: FontId::monospace(14.0),
            ..TextFormat::default()
        },
    );
    job
}

fn layout(text: &str, width: f32) -> Arc<Galley> {
    Fonts
        .layout_document(job(text, width), &[ParagraphLayout::new(0..text.len())])
        .unwrap()
}

fn row_height(size: f32) -> f32 {
    crate::font::line_height(&FontId::proportional(size), false)
}

#[track_caller]
fn close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
}

#[test]
fn narrow_documents_wrap_whole_words_and_wide_documents_keep_the_same_source_and_advances() {
    let text = "alpha beta gamma";
    let unwrapped = shape_text(job(text, f32::INFINITY));
    let width = unwrapped.cursor_position(6).x
        + (unwrapped.cursor_position(10).x - unwrapped.cursor_position(6).x) * 0.5;
    let narrow = layout(text, width);
    assert_eq!(
        narrow
            .rows
            .iter()
            .map(|row| row.characters.clone())
            .collect::<Vec<_>>(),
        [0..6, 6..11, 11..16]
    );
    let wide = layout(text, unwrapped.size().x + 10.0);
    assert_eq!(wide.rows.len(), 1);
    assert_eq!(narrow.job.text.as_bytes(), text.as_bytes());
    assert_eq!(wide.job.text.as_bytes(), text.as_bytes());
    for ((source, narrow), wide) in unwrapped
        .glyphs
        .iter()
        .zip(&narrow.glyphs)
        .zip(&wide.glyphs)
    {
        assert_eq!(source.char_index, narrow.char_index);
        assert_eq!(source.advance, narrow.advance);
        assert_eq!(source.advance, wide.advance);
        close(source.pos.x, wide.pos.x);
    }
    assert_eq!(
        narrow.cursor_from_pos(pos2(narrow.rows[1].left, narrow.rows[1].top + 1.0)),
        6
    );
    assert_eq!(narrow.selection_rects(0..text.chars().count()).len(), 3);
}

#[test]
fn long_words_overflow_as_words_unless_break_anywhere_is_requested() {
    let text = "supercalifragilistic";
    let width = shape_text(job("super", f32::INFINITY)).size().x;
    let whole = layout(text, width);
    assert_eq!(whole.rows.len(), 1);
    assert!(whole.rows[0].width > width);
    let mut input = job(text, width);
    input.wrap.break_anywhere = true;
    let broken = Fonts
        .layout_document(input, &[ParagraphLayout::new(0..text.len())])
        .unwrap();
    assert!(broken.rows.len() > 1);
    assert!(broken.rows.iter().all(|row| row.width <= width + 0.001));
    assert_eq!(
        broken
            .glyphs
            .iter()
            .map(|glyph| glyph.character)
            .collect::<String>(),
        text
    );
    for row in &broken.rows {
        close(broken.cursor_position(row.characters.start).x, 0.0);
    }
}

#[test]
fn every_line_centers_or_right_aligns_inside_its_paragraph_margins() {
    let text = "a\nlonger";
    let mut first = ParagraphLayout::new(0..2);
    first.alignment = Align::Center;
    first.left_indent = 10.0;
    first.right_indent = 20.0;
    let mut second = ParagraphLayout::new(2..text.len());
    second.alignment = Align::Max;
    second.left_indent = 10.0;
    second.right_indent = 20.0;
    let galley = Fonts
        .layout_document(job(text, 200.0), &[first, second])
        .unwrap();
    close(galley.rows[0].left + galley.rows[0].width * 0.5, 95.0);
    close(galley.rows[1].left + galley.rows[1].width, 180.0);
    for row in &galley.rows {
        close(galley.cursor_position(row.characters.start).x, row.left);
        assert_eq!(
            galley.cursor_from_pos(pos2(row.left, row.top + row.height * 0.5)),
            row.characters.start
        );
    }
}

#[test]
fn hanging_bullet_tabs_and_continuations_preserve_utf8_bytes_and_scalar_indices() {
    let text = "•\téclair second third";
    let mut paragraph = ParagraphLayout::new(0..text.len());
    paragraph.left_indent = 24.0;
    paragraph.first_line_indent = -24.0;
    paragraph.tab_stops = vec![24.0];
    paragraph.default_tab_width = 48.0;
    let galley = Fonts
        .layout_document(job(text, 120.0), &[paragraph])
        .unwrap();
    assert_eq!(galley.text().as_bytes(), text.as_bytes());
    assert_eq!(
        galley
            .glyphs
            .iter()
            .map(|glyph| glyph.character)
            .collect::<String>(),
        text
    );
    close(galley.glyphs[0].pos.x, 0.0);
    close(galley.glyphs[2].pos.x, 24.0);
    assert_eq!(
        galley.glyphs[2].char_index, 2,
        "scalar index is independent of multibyte bullet"
    );
    assert!(galley.rows.len() > 1);
    for row in &galley.rows[1..] {
        close(row.left, 24.0);
    }
    let tabs = layout("a\tb\tc\td", 400.0);
    close(tabs.glyphs[2].pos.x, 48.0);
    close(tabs.glyphs[4].pos.x, 96.0);
    close(tabs.glyphs[6].pos.x, 144.0);
}

#[test]
fn first_line_indent_changes_available_width_and_new_line_kerning_is_reset() {
    let text = "AV AV AV";
    let mut input = job(text, 100.0);
    input.sections[0].format.font_id = FontId::proportional(18.0);
    let shaped = shape_text(input.clone());
    input.wrap.max_width = shaped.cursor_position(3).x + 1.0;
    let mut paragraph = ParagraphLayout::new(0..text.len());
    paragraph.left_indent = 8.0;
    paragraph.first_line_indent = -8.0;
    let galley = Fonts.layout_document(input, &[paragraph]).unwrap();
    assert_eq!(galley.rows[0].characters, 0..3);
    assert_eq!(galley.rows[1].characters.start, 3);
    close(galley.glyphs[3].pos.x, 8.0);
    close(
        galley.glyphs[4].pos.x - galley.glyphs[3].pos.x,
        shaped.glyphs[1].pos.x - shaped.glyphs[0].pos.x,
    );
}

#[test]
fn paragraph_spacing_mixed_font_rows_hit_testing_and_selection_share_actual_heights() {
    let text = "small\nBIG\nsmall";
    let mut input = LayoutJob::default();
    input.wrap.max_width = 300.0;
    for (part, size) in [("small\n", 8.0), ("BIG\n", 32.0), ("small", 8.0)] {
        input.append(
            part,
            0.0,
            TextFormat {
                font_id: FontId::proportional(size),
                ..TextFormat::default()
            },
        );
    }
    let mut paragraphs = [
        ParagraphLayout::new(0..6),
        ParagraphLayout::new(6..10),
        ParagraphLayout::new(10..text.len()),
    ];
    for (paragraph, (before, after)) in
        paragraphs
            .iter_mut()
            .zip([(3.0, 5.0), (7.0, 11.0), (13.0, 17.0)])
    {
        paragraph.space_before = before;
        paragraph.space_after = after;
    }
    let galley = Fonts.layout_document(input, &paragraphs).unwrap();
    assert_eq!(galley.rows.len(), 3);
    let small = row_height(8.0);
    let large = row_height(32.0);
    let second_top = 3.0 + small + 5.0 + 7.0;
    let third_top = second_top + large + 11.0 + 13.0;
    for (row, (top, height)) in
        galley
            .rows
            .iter()
            .zip([(3.0, small), (second_top, large), (third_top, small)])
    {
        close(row.top, top);
        close(row.height, height);
        assert_eq!(
            galley.cursor_from_pos(pos2(row.left, top + height * 0.75)),
            row.characters.start
        );
        for glyph in &galley.glyphs[row.glyphs.clone()] {
            close(glyph.line_height, height);
        }
    }
    close(galley.size().y, third_top + small + 17.0);
    let selections = galley.selection_rects(0..text.chars().count());
    assert_eq!(selections.len(), 3);
    for (rect, row) in selections.iter().zip(&galley.rows) {
        close(rect.top(), row.top);
        close(rect.height(), row.height);
    }
}

#[test]
fn full_job_and_paragraph_geometry_both_participate_in_the_existing_layout_cache() {
    let input = job("source unchanged", 200.0);
    let paragraph = ParagraphLayout::new(0..input.text.len());
    let first = Fonts
        .layout_document(input.clone(), std::slice::from_ref(&paragraph))
        .unwrap();
    let repeated = Fonts
        .layout_document(input.clone(), std::slice::from_ref(&paragraph))
        .unwrap();
    assert!(Arc::ptr_eq(&first, &repeated));
    let mut centered = paragraph.clone();
    centered.alignment = Align::Center;
    let centered = Fonts.layout_document(input.clone(), &[centered]).unwrap();
    assert!(!Arc::ptr_eq(&first, &centered));
    assert_ne!(first.layout_identity, centered.layout_identity);
    assert_eq!(first.job.text, centered.job.text);
    let mut tabs = paragraph;
    tabs.default_tab_width = 60.0;
    let tabs = Fonts.layout_document(input.clone(), &[tabs]).unwrap();
    assert_ne!(first.layout_identity, tabs.layout_identity);
    let generic = Fonts.layout_job(input);
    assert_ne!(first.layout_identity, generic.layout_identity);
}

#[test]
fn rejects_unbounded_invalid_utf8_ranges_gaps_overlaps_metrics_tabs_and_resource_limits() {
    let input = job("éx", 200.0);
    let paragraph = ParagraphLayout::new(0..input.text.len());
    for width in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        let mut input = input.clone();
        input.wrap.max_width = width;
        assert_eq!(
            Fonts
                .layout_document(input, std::slice::from_ref(&paragraph))
                .unwrap_err(),
            DocumentLayoutError::InvalidWidth
        );
    }
    for ranges in [
        vec![0..1, 1..3],
        std::iter::once(0..2).collect(),
        std::iter::once(1..3).collect(),
        vec![0..2, 1..3],
    ] {
        let paragraphs = ranges
            .into_iter()
            .map(ParagraphLayout::new)
            .collect::<Vec<_>>();
        assert!(matches!(
            Fonts.layout_document(input.clone(), &paragraphs),
            Err(DocumentLayoutError::InvalidParagraphRange { .. })
        ));
    }
    for stops in [
        vec![0.0],
        vec![-1.0],
        vec![f32::NAN],
        vec![f32::INFINITY],
        vec![2.0, 2.0],
        vec![3.0, 2.0],
        vec![1.0; 65],
    ] {
        let mut paragraph = paragraph.clone();
        paragraph.tab_stops = stops;
        assert!(matches!(
            Fonts.layout_document(input.clone(), &[paragraph]),
            Err(DocumentLayoutError::InvalidTabStops { .. })
        ));
    }
    for default_width in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let mut paragraph = paragraph.clone();
        paragraph.default_tab_width = default_width;
        assert!(matches!(
            Fonts.layout_document(input.clone(), &[paragraph]),
            Err(DocumentLayoutError::InvalidParagraphMetrics { .. })
        ));
    }
    let mut invalid = paragraph.clone();
    invalid.first_line_indent = f32::NAN;
    assert!(matches!(
        Fonts.layout_document(input.clone(), &[invalid]),
        Err(DocumentLayoutError::InvalidParagraphMetrics { .. })
    ));
    let mut invalid_section = input.clone();
    invalid_section.sections[0].byte_range.end = 1;
    assert_eq!(
        Fonts
            .layout_document(invalid_section, std::slice::from_ref(&paragraph))
            .unwrap_err(),
        DocumentLayoutError::InvalidSection { section: 0 }
    );
    let mut invalid = paragraph;
    invalid.left_indent = 201.0;
    assert!(matches!(
        Fonts.layout_document(input, &[invalid]),
        Err(DocumentLayoutError::InvalidParagraphMetrics { .. })
    ));
    let too_long = job(&"x".repeat(MAX_TEXT_BYTES + 1), 200.0);
    assert_eq!(
        Fonts.layout_document(too_long, &[]).unwrap_err(),
        DocumentLayoutError::TextLimit
    );
    assert_eq!(
        Fonts
            .layout_document(
                job("", 200.0),
                &vec![ParagraphLayout::new(0..0); MAX_PARAGRAPHS + 1]
            )
            .unwrap_err(),
        DocumentLayoutError::ParagraphLimit
    );
}

#[test]
fn generic_widgets_share_word_reflow_keep_final_newline_and_keep_no_wrap_alignment() {
    let input = job("alpha beta gamma\n", 70.0);
    let galley = Fonts.layout_job(input);
    assert!(galley.rows.len() > 2);
    assert_eq!(galley.rows.last().unwrap().characters, 17..17);
    let mut input = job("a\nlonger", f32::INFINITY);
    input.halign = Align::Center;
    let galley = Fonts.layout_job(input);
    close(
        galley.rows[0].left + galley.rows[0].width * 0.5,
        galley.rows[1].width * 0.5,
    );
}

#[test]
fn fs40_blank_line_and_group_restoration_keep_the_final_empty_paragraph_terminal_style() {
    // The RTF consumer resolves fs40 (half-points) to20 UI points. Its group
    // restoration after the final LF is represented by a zero-length section.
    let mut input = LayoutJob::default();
    input.wrap.max_width = 200.0;
    input.append(
        "label\n",
        0.0,
        TextFormat {
            font_id: FontId::proportional(8.0),
            ..Default::default()
        },
    );
    input.append(
        "\n",
        0.0,
        TextFormat {
            font_id: FontId::proportional(20.0),
            ..Default::default()
        },
    );
    input.append(
        "",
        0.0,
        TextFormat {
            font_id: FontId::proportional(8.0),
            ..Default::default()
        },
    );
    let paragraphs = [
        ParagraphLayout::new(0..6),
        ParagraphLayout::new(6..7),
        ParagraphLayout::new(7..7),
    ];
    let galley = Fonts.layout_document(input.clone(), &paragraphs).unwrap();
    assert_eq!(galley.text().as_bytes(), b"label\n\n");
    assert_eq!(galley.rows.len(), 3);
    assert_eq!(galley.rows[1].characters, 6..6);
    assert!(galley.rows[1].newline);
    assert_eq!(galley.rows[2].characters, 7..7);
    let small = row_height(8.0);
    let fs40 = row_height(20.0);
    eprintln!(
        "rows (top, height): {:?}; expected small {small}, fs40 {fs40}",
        galley
            .rows
            .iter()
            .map(|row| (row.top, row.height))
            .collect::<Vec<_>>()
    );
    for (row, (top, height)) in
        galley
            .rows
            .iter()
            .zip([(0.0, small), (small, fs40), (small + fs40, small)])
    {
        close(row.top, top);
        close(row.height, height);
    }
    close(galley.size().y, small * 2.0 + fs40);
    close(galley.cursor_position(7).y, small + fs40);
    assert_eq!(
        galley.cursor_from_pos(pos2(0.0, small + fs40 + small * 0.5)),
        7
    );
    let selected = galley.selection_rects(0..7);
    assert_eq!(selected.len(), 2);
    close(selected[1].height(), fs40);

    // A changed terminal style is separately keyed even with identical text,
    // and affects only the final empty row, not the preceding LF's blank row.
    input.sections.last_mut().unwrap().format.font_id.size = 20.0;
    let changed = Fonts.layout_document(input, &paragraphs).unwrap();
    assert_ne!(galley.layout_identity, changed.layout_identity);
    close(changed.rows[1].height, fs40);
    close(changed.rows[2].height, fs40);
    close(changed.size().y, small + fs40 * 2.0);

    // Empty input has no preceding glyph or LF to supply a fallback style.
    let mut empty = job("", 200.0);
    empty.sections[0].format.font_id.size = 20.0;
    let empty = Fonts
        .layout_document(empty, &[ParagraphLayout::new(0..0)])
        .unwrap();
    assert_eq!(empty.text(), "");
    assert_eq!(empty.rows.len(), 1);
    close(empty.rows[0].height, fs40);
}
