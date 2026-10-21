use super::*;

#[test]
fn culled_document_tiles_match_unfiltered_glyphs_with_overhang_and_decorations() {
    for font in [
        FontId::proportional(14.0),
        crate::font::frontend::bitmap::tests::synthetic_font(true),
    ] {
        let bitmap = crate::font::bitmap_for(&font, false).is_some();
        let mut job = crate::LayoutJob::default();
        job.wrap.max_width = 320.0;
        for row in 0..200 {
            job.append(
                "jWé tab\tend\n",
                0.0,
                crate::TextFormat {
                    font_id: FontId {
                        size: if row % 5 == 0 { 32.0 } else { 14.0 },
                        ..font.clone()
                    },
                    italics: !bitmap && row % 3 == 0,
                    color: Color32::BLACK,
                    background: Color32::YELLOW,
                    underline: Stroke::new(if row % 7 == 0 { 80.0 } else { 1.5 }, Color32::GREEN),
                    strikethrough: Stroke::new(2.0, Color32::RED),
                },
            );
        }
        let mut paragraph = crate::ParagraphLayout::new(0..job.text.len());
        paragraph.left_indent = 10.0;
        paragraph.first_line_indent = -15.0;
        let galley = crate::Fonts.layout_document(job, &[paragraph]).unwrap();
        let middle = galley.cursor_position(galley.text().chars().count() / 2).y;
        assert!(
            galley
                .raster_glyphs(f64::from(middle), f64::from(middle + 100.0))
                .len()
                < galley.glyphs.len() / 4
        );
        for scroll in [0.0, middle, galley.rect.max.y - 100.0] {
            for scale in [0.75, 1.0, 1.5, 3.0] {
                for selection in [
                    None,
                    Some(crate::TextColorOverride {
                        characters: 7..galley.text().chars().count() - 7,
                        color: Color32::WHITE,
                    }),
                ] {
                    let text = TextShape {
                        pos: pos2(0.25, -scroll + 0.5),
                        galley: galley.clone(),
                        fallback_color: Color32::BLACK,
                        foreground_override: selection,
                    };
                    for tile in visible_text_tiles(
                        &text,
                        scale,
                        [0, 0, (400.0 * scale) as u32, (100.0 * scale) as u32],
                    ) {
                        let culled = raster_text_region(&text, scale, tile.padded).unwrap();
                        let reference =
                            raster_glyphs_region(&text, scale, tile.padded, &text.galley.glyphs)
                                .unwrap();
                        assert_eq!(
                            culled, reference,
                            "scale {scale}, scroll {scroll}, font {font:?}"
                        );
                    }
                }
            }
        }
    }
}
