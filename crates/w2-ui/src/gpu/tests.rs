use super::*;
mod row_culling;

/// Full rasters use precisely the same renderer as tiles.
fn raster_text(text: &TextShape, pixels_per_point: f32) -> Option<(ColorImage, Rect)> {
    let full = text_pixel_bounds(text, pixels_per_point)?;
    raster_text_region(text, pixels_per_point, full)
}

fn assert_bitmap_pixels_and_tiles(font: FontId) {
    let bitmap = crate::font::bitmap_for(&font, false).unwrap();
    let text = TextShape {
        pos: Pos2::ZERO,
        galley: crate::Fonts.layout_no_wrap("Wi .,é".to_owned(), font, Color32::BLACK),
        fallback_color: Color32::BLACK,
        foreground_override: None,
    };
    for scale in [1.0, 1.5, 3.0] {
        let (image, bounds) = raster_text(&text, scale).unwrap();
        let full = text_pixel_bounds(&text, scale).unwrap();
        for y in 0..image.height() {
            for x in 0..image.width() {
                let point = [
                    full.min[0] as f32 + x as f32 + 0.5,
                    full.min[1] as f32 + y as f32 + 0.5,
                ];
                let expected = text.galley.glyphs.iter().any(|glyph| {
                    let source = [
                        ((point[0] - glyph.pos.x * scale) / (bitmap.scale() * scale)).floor(),
                        ((point[1] - (glyph.pos.y - bitmap.ascent()) * scale)
                            / (bitmap.scale() * scale))
                            .floor(),
                    ];
                    source[0] >= 0.0
                        && source[1] >= 0.0
                        && bitmap.pixel(glyph.character, source[0] as usize, source[1] as usize)
                });
                assert_eq!(
                    image.pixels[y * image.width() + x].a() != 0,
                    expected,
                    "source-pixel identity at scale {scale} ({x},{y}) bounds {bounds:?}"
                );
            }
        }
        let midpoint = (full.min[0] + full.max[0]) / 2;
        for region in [
            TextPixels {
                max: [midpoint, full.max[1]],
                ..full
            },
            TextPixels {
                min: [midpoint, full.min[1]],
                ..full
            },
        ] {
            let (tile, _) = raster_text_region(&text, scale, region).unwrap();
            for y in 0..tile.height() {
                for x in 0..tile.width() {
                    let full_x = x + (region.min[0] - full.min[0]) as usize;
                    assert_eq!(
                        tile.pixels[y * tile.width() + x],
                        image.pixels[y * image.width() + full_x]
                    );
                }
            }
        }
        let mut selected = text.clone();
        selected.foreground_override = Some(crate::TextColorOverride {
            characters: 0..text.galley.text().chars().count(),
            color: Color32::RED,
        });
        let (red, _) = raster_text(&selected, scale).unwrap();
        for (plain, selected) in image.pixels.iter().zip(&red.pixels) {
            assert_eq!(plain.a(), selected.a());
            if plain.a() != 0 {
                assert_eq!(*selected, Color32::RED);
            }
        }
    }
}

#[test]
fn bitmap_text_draws_at_whole_device_pixels_and_outline_text_keeps_its_origin() {
    let shape = |font: FontId| TextShape {
        pos: pos2(52.5, 28.5),
        galley: crate::Fonts.layout_no_wrap("Wi".to_owned(), font, Color32::BLACK),
        fallback_color: Color32::BLACK,
        foreground_override: None,
    };
    let bitmap = shape(crate::font::frontend::bitmap::tests::synthetic_font(true));
    assert_eq!(drawn_text_origin(&bitmap, 1.0), pos2(52.0, 28.0));
    // At three device pixels per point, 52.5 is already whole (157.5 -> 157).
    assert_eq!(
        drawn_text_origin(&bitmap, 3.0),
        pos2(157.0 / 3.0, 85.0 / 3.0)
    );
    let outline = shape(FontId::proportional(12.0));
    assert_eq!(drawn_text_origin(&outline, 1.0), pos2(52.5, 28.5));
}

#[test]
fn checked_bitmap_font_raster_caret_cells_and_visible_tiles_share_source_pixels_at_each_density() {
    for bold in [false, true] {
        assert_bitmap_pixels_and_tiles(crate::font::frontend::bitmap::tests::synthetic_font(bold));
    }
}

#[test]
#[ignore = "requires a user-supplied MS Sans Serif FON file in W2_FRONTEND_BITMAP_FONT"]
fn external_bitmap_font_raster_uses_the_same_glyphs_metrics_and_selection_at_each_density() {
    use std::io::Read;
    let path = std::env::var_os("W2_FRONTEND_BITMAP_FONT").expect("explicit external FON path");
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .unwrap()
        .take(256 * 1024 + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    assert!(bytes.len() <= 256 * 1024);
    for bold in [false, true] {
        assert_bitmap_pixels_and_tiles(
            crate::font::frontend::bitmap::test_font(&bytes, bold).unwrap(),
        );
    }
}

#[test]
fn selection_foreground_keeps_scalar_layout_rich_outside_colors_and_exact_raster_cache_keys() {
    const SOURCE: &str = "RED Wé iii BLACK\nCC 日é BLUE";
    let font = FontId::proportional(24.0);
    if crate::font::font_for(&font, false).is_none() {
        return;
    }
    let mut job = crate::LayoutJob::default();
    job.wrap.max_width = 132.0;
    let middle = "RED Wé ".len();
    let suffix = SOURCE.rfind("BLUE").unwrap();
    job.append(
        &SOURCE[..middle],
        0.0,
        crate::TextFormat {
            font_id: FontId::proportional(18.0),
            color: Color32::RED,
            ..Default::default()
        },
    );
    job.append(
        &SOURCE[middle..suffix],
        0.0,
        crate::TextFormat {
            font_id: font,
            color: Color32::BLACK,
            background: Color32::YELLOW,
            underline: Stroke::new(1.5, Color32::GREEN),
            strikethrough: Stroke::new(1.0, Color32::GREEN),
            ..Default::default()
        },
    );
    job.append(
        &SOURCE[suffix..],
        0.0,
        crate::TextFormat {
            font_id: FontId::proportional(16.0),
            color: Color32::BLUE,
            ..Default::default()
        },
    );
    let galley = crate::Fonts.layout_job(job);
    let identity = galley.layout_identity.clone();
    let start = SOURCE[..SOURCE.find('é').unwrap()].chars().count();
    let end = SOURCE[..SOURCE.rfind('é').unwrap() + 'é'.len_utf8()]
        .chars()
        .count();
    let characters = start..end;
    let text = TextShape {
        pos: pos2(8.25, 8.5),
        galley: galley.clone(),
        fallback_color: Color32::BLACK,
        foreground_override: None,
    };
    let selected = TextShape {
        foreground_override: Some(crate::TextColorOverride {
            characters: characters.clone(),
            color: Color32::WHITE,
        }),
        ..text.clone()
    };
    assert!(Arc::ptr_eq(&selected.galley, &text.galley));
    assert!(galley.selection_rects(characters.clone()).len() > 2);
    let space = galley
        .glyphs
        .iter()
        .find(|glyph| {
            glyph.character == ' '
                && glyph.section == Some(1)
                && characters.contains(&glyph.char_index)
        })
        .unwrap();
    for scale in [1.0, 1.5, 2.0] {
        let (normal, bounds) = raster_text(&text, scale).unwrap();
        let (image, selected_bounds) = raster_text(&selected, scale).unwrap();
        assert_eq!(bounds, selected_bounds);
        assert_eq!(normal.size, image.size);
        assert!(
            image
                .pixels
                .iter()
                .any(|pixel| pixel.a() > 0 && *pixel == Color32::WHITE)
        );
        assert!(
            image
                .pixels
                .iter()
                .any(|pixel| pixel.a() > 0 && pixel.r() > pixel.b() && pixel.g() == 0)
        );
        assert!(
            image
                .pixels
                .iter()
                .any(|pixel| pixel.a() > 0 && pixel.b() > pixel.r() && pixel.g() == 0)
        );
        let sample = |source: &ColorImage, x: f32, y: f32| {
            let x = ((x - bounds.left()) * scale).floor() as usize;
            let y = ((y - bounds.top()) * scale).floor() as usize;
            source.pixels[y * source.width() + x]
        };
        let x = space.pos.x + space.advance * 0.5;
        let background = sample(&image, x, space.top + 0.5);
        assert_eq!(sample(&normal, x, space.top + 0.5), Color32::YELLOW);
        assert_eq!(
            background.a(),
            0,
            "selected run background must expose the navy widget fill at density {scale}"
        );
        let mut composed = Color32::from_rgb(0, 0, 128);
        blend_text_pixel(&mut composed, background, 1.0);
        assert_eq!(composed, Color32::from_rgb(0, 0, 128));
        assert_eq!(
            sample(&image, x, space.pos.y + 1.25),
            Color32::WHITE,
            "selected underline keeps its measured width and uses selection foreground"
        );
        assert_eq!(
            sample(&image, x, space.pos.y - space.font_id.size * 0.3 + 0.25),
            Color32::WHITE,
            "selected strikethrough uses selection foreground"
        );
        let full = text_pixel_bounds(&selected, scale).unwrap();
        let tiles = visible_text_tiles(&selected, scale, [0, 0, 400, 500]);
        for tile in tiles {
            let (tile_image, _) = raster_text_region(&selected, scale, tile.padded).unwrap();
            for y in tile.padded.min[1]..tile.padded.max[1] {
                for x in tile.padded.min[0]..tile.padded.max[0] {
                    let destination =
                        (y - full.min[1]) as usize * image.width() + (x - full.min[0]) as usize;
                    let pixel = tile_image.pixels[(y - tile.padded.min[1]) as usize
                        * tile_image.width()
                        + (x - tile.padded.min[0]) as usize];
                    assert_eq!(
                        pixel, image.pixels[destination],
                        "selected tile matches shared full raster"
                    );
                }
            }
            assert_ne!(
                text_tile_cache_key(&selected, scale, tile),
                text_tile_cache_key(&text, scale, tile)
            );
        }
        let key = text_layout_cache_key(&selected, scale);
        assert_ne!(key, text_layout_cache_key(&text, scale));
        let recolored = TextShape {
            foreground_override: Some(crate::TextColorOverride {
                characters: characters.clone(),
                color: Color32::RED,
            }),
            ..selected.clone()
        };
        let shortened = TextShape {
            foreground_override: Some(crate::TextColorOverride {
                characters: start + 1..end,
                color: Color32::WHITE,
            }),
            ..selected.clone()
        };
        assert_ne!(key, text_layout_cache_key(&recolored, scale));
        assert_ne!(key, text_layout_cache_key(&shortened, scale));
        let translated = TextShape {
            pos: selected.pos + vec2(0.25, -1.5),
            ..selected.clone()
        };
        assert_eq!(key, text_layout_cache_key(&translated, scale));
        // Also cover a Galley without the optional compact layout identity.
        let mut uncached = selected.clone();
        Arc::make_mut(&mut uncached.galley).layout_identity = None;
        let original = TextShape {
            foreground_override: None,
            ..uncached.clone()
        };
        assert_ne!(
            text_layout_cache_key(&uncached, scale),
            text_layout_cache_key(&original, scale)
        );
    }
    assert_eq!(galley.job.text.as_bytes(), SOURCE.as_bytes());
    assert_eq!(galley.layout_identity, identity);
    assert_eq!(
        selected.galley.cursor_rect(end),
        text.galley.cursor_rect(end)
    );
    assert_eq!(
        selected.galley.selection_rects(characters.clone()),
        text.galley.selection_rects(characters)
    );
}

#[test]
fn visible_text_tiles_reassemble_full_raster_with_sampling_borders_at_each_density() {
    let font_id = FontId::proportional(18.0);
    if crate::font::font_for(&font_id, false).is_none() {
        return;
    }
    let line = "jWé Wi ".repeat(10);
    let source = std::iter::repeat_n(line, 25).collect::<Vec<_>>().join("\n");
    let mut job = crate::LayoutJob::default();
    let split = source
        .char_indices()
        .nth(source.chars().count() / 2)
        .unwrap()
        .0;
    job.append(
        &source[..split],
        0.0,
        crate::TextFormat {
            font_id: font_id.clone(),
            color: Color32::RED,
            background: Color32::from_rgba_unmultiplied(15, 40, 80, 90),
            underline: Stroke::new(1.25, Color32::BLUE),
            ..Default::default()
        },
    );
    job.append(
        &source[split..],
        0.0,
        crate::TextFormat {
            font_id,
            color: Color32::BLUE,
            italics: true,
            background: Color32::from_rgba_unmultiplied(80, 20, 10, 100),
            strikethrough: Stroke::new(0.75, Color32::RED),
            ..Default::default()
        },
    );
    let galley = crate::Fonts.layout_job(job);
    assert!(
        galley.ink_rect.left() < galley.rect.left(),
        "fixture has a negative first-glyph bearing"
    );
    let text = TextShape {
        pos: pos2(8.25, 8.5),
        galley,
        fallback_color: Color32::WHITE,
        foreground_override: None,
    };
    for scale in [1.0, 1.5, 2.0] {
        let (full_image, _) = raster_text(&text, scale).unwrap();
        let full = text_pixel_bounds(&text, scale).unwrap();
        let clip = [
            0,
            0,
            ((full.max[0] as f32 + text.pos.x * scale).ceil() + 2.0) as u32,
            ((full.max[1] as f32 + text.pos.y * scale).ceil() + 2.0) as u32,
        ];
        let tiles = visible_text_tiles(&text, scale, clip);
        assert!(tiles.len() > 1);
        let mut assembled = vec![Color32::TRANSPARENT; full_image.pixels.len()];
        let mut visits = vec![0u8; full_image.pixels.len()];
        for tile in tiles {
            let (image, _) = raster_text_region(&text, scale, tile.padded).unwrap();
            assert!(image.width() <= TEXT_TILE_SIDE as usize + 2);
            assert!(image.height() <= TEXT_TILE_SIDE as usize + 2);
            let uv = tile.uv();
            assert!(
                (uv.left() * image.width() as f32 - (tile.core.min[0] - tile.padded.min[0]) as f32)
                    .abs()
                    < 0.001
            );
            assert!(
                (uv.right() * image.width() as f32
                    - (tile.core.max[0] - tile.padded.min[0]) as f32)
                    .abs()
                    < 0.001
            );
            // The linear-sampling border must be the same neighbouring
            // pixels as the full image, including semitransparent strokes.
            for y in tile.padded.min[1]..tile.padded.max[1] {
                for x in tile.padded.min[0]..tile.padded.max[0] {
                    let destination = (y - full.min[1]) as usize * full_image.width()
                        + (x - full.min[0]) as usize;
                    let pixel = image.pixels[(y - tile.padded.min[1]) as usize * image.width()
                        + (x - tile.padded.min[0]) as usize];
                    assert_eq!(
                        pixel, full_image.pixels[destination],
                        "tile pixel ({x}, {y}) at density {scale}"
                    );
                    if x >= tile.core.min[0]
                        && x < tile.core.max[0]
                        && y >= tile.core.min[1]
                        && y < tile.core.max[1]
                    {
                        assembled[destination] = pixel;
                        visits[destination] += 1;
                    }
                }
            }
        }
        assert!(
            assembled == full_image.pixels,
            "tile cores reconstruct every full-raster pixel at density {scale}"
        );
        assert!(
            visits.iter().all(|count| *count == 1),
            "tile cores must not double-blend or leave seams"
        );
    }
}

#[test]
fn tall_immutable_document_rasterizes_only_visible_last_row_tiles() {
    let font_id = FontId::proportional(18.0);
    if crate::font::font_for(&font_id, false).is_none() {
        return;
    }
    let source = std::iter::repeat_n("jWé end", 300)
        .collect::<Vec<_>>()
        .join("\n");
    let last_index = source.chars().count() - "jWé end".chars().count();
    let mut job = crate::LayoutJob::default();
    job.wrap.max_width = 320.0;
    job.append(
        &source,
        0.0,
        crate::TextFormat {
            font_id,
            color: Color32::WHITE,
            ..Default::default()
        },
    );
    let paragraph = crate::ParagraphLayout::new(0..source.len());
    let galley = crate::Fonts.layout_document(job, &[paragraph]).unwrap();
    let identity = galley.layout_identity.clone();
    let cursor = galley.cursor_position(last_index);
    assert!(cursor.y > 4096.0);
    let source_hit = galley.cursor_from_pos(cursor);
    let text = TextShape {
        pos: pos2(8.25, 20.0 - cursor.y),
        galley: galley.clone(),
        fallback_color: Color32::WHITE,
        foreground_override: None,
    };
    for scale in [1.0, 1.5, 2.0] {
        assert!(
            raster_text(&text, scale).is_none(),
            "fixture exceeds the old whole-image bound"
        );
        let clip = [0, 0, (320.0 * scale) as u32, (100.0 * scale) as u32];
        let tiles = visible_text_tiles(&text, scale, clip);
        assert!(!tiles.is_empty() && tiles.len() <= 4);
        let mut visible_ink = false;
        for tile in &tiles {
            let (image, _) = raster_text_region(&text, scale, tile.padded).unwrap();
            assert!(image.pixels.len() * 4 <= (TEXT_TILE_SIDE as usize + 2).pow(2) * 4);
            for (index, _pixel) in image
                .pixels
                .iter()
                .enumerate()
                .filter(|(_, pixel)| pixel.a() > 0)
            {
                let screen_x =
                    tile.padded.min[0] as f32 + (index % image.width()) as f32 + text.pos.x * scale;
                let screen_y =
                    tile.padded.min[1] as f32 + (index / image.width()) as f32 + text.pos.y * scale;
                visible_ink |= screen_x >= 0.0
                    && screen_x < clip[2] as f32
                    && screen_y >= 20.0 * scale
                    && screen_y < (20.0 + text.galley.line_height()) * scale;
            }
            let key = text_tile_cache_key(&text, scale, *tile);
            let translated = TextShape {
                pos: text.pos + vec2(0.25, -1.5),
                ..text.clone()
            };
            assert_eq!(key, text_tile_cache_key(&translated, scale, *tile));
            assert_ne!(key, text_tile_cache_key(&text, scale + 0.25, *tile));
            let recolored = TextShape {
                fallback_color: Color32::RED,
                ..text.clone()
            };
            assert_ne!(key, text_tile_cache_key(&recolored, scale, *tile));
            let shifted = TextTile {
                core: TextPixels {
                    min: [tile.core.min[0] + 1, tile.core.min[1]],
                    ..tile.core
                },
                ..*tile
            };
            assert_ne!(key, text_tile_cache_key(&text, scale, shifted));
        }
        assert!(
            visible_ink,
            "the visible final row survives full-document raster limits at density {scale}"
        );
    }
    assert_eq!(galley.job.text, source);
    assert_eq!(galley.layout_identity, identity);
    assert_eq!(galley.cursor_position(last_index), cursor);
    assert_eq!(galley.cursor_from_pos(cursor), source_hit);
    assert_eq!(source_hit, last_index);
    assert!(Arc::ptr_eq(&galley, &text.galley));
}

#[test]
fn paragraph_geometry_and_raster_scale_have_distinct_exact_texture_keys() {
    let mut job = crate::LayoutJob::default();
    job.wrap.max_width = 200.0;
    job.append("same source", 0.0, crate::TextFormat::default());
    let paragraph = crate::ParagraphLayout::new(0..job.text.len());
    let left = crate::Fonts
        .layout_document(job.clone(), std::slice::from_ref(&paragraph))
        .unwrap();
    let mut paragraph = paragraph;
    paragraph.alignment = crate::Align::Center;
    let center = crate::Fonts.layout_document(job, &[paragraph]).unwrap();
    let left = TextShape {
        pos: Pos2::ZERO,
        galley: left,
        fallback_color: Color32::WHITE,
        foreground_override: None,
    };
    let center = TextShape {
        pos: Pos2::ZERO,
        galley: center,
        fallback_color: Color32::WHITE,
        foreground_override: None,
    };
    assert_eq!(left.galley.job.text, center.galley.job.text);
    assert_ne!(
        text_layout_cache_key(&left, 1.0),
        text_layout_cache_key(&center, 1.0)
    );
    assert_ne!(
        text_layout_cache_key(&left, 1.0),
        text_layout_cache_key(&left, 2.0)
    );
    assert_eq!(
        text_layout_cache_key(&left, 1.0),
        text_layout_cache_key(&left.clone(), 1.0)
    );
}

#[test]
fn small_text_background_does_not_fill_paragraph_spacing_at_larger_sibling_font_height() {
    if crate::font::font_for(&FontId::proportional(8.0), false).is_none() {
        return;
    }
    let mut job = crate::LayoutJob::default();
    job.wrap.max_width = 200.0;
    job.append(
        "i\n",
        0.0,
        crate::TextFormat {
            font_id: FontId::proportional(8.0),
            background: Color32::RED,
            ..Default::default()
        },
    );
    job.append(
        "W",
        0.0,
        crate::TextFormat {
            font_id: FontId::proportional(32.0),
            background: Color32::BLUE,
            ..Default::default()
        },
    );
    let mut first = crate::ParagraphLayout::new(0..2);
    first.space_after = 8.0;
    let galley = crate::Fonts
        .layout_document(job, &[first, crate::ParagraphLayout::new(2..3)])
        .unwrap();
    let x = galley.glyphs[0].pos.x + galley.glyphs[0].advance * 0.5;
    let text = TextShape {
        pos: Pos2::ZERO,
        galley,
        fallback_color: Color32::WHITE,
        foreground_override: None,
    };
    for scale in [1.0, 2.0] {
        let (image, bounds) = raster_text(&text, scale).unwrap();
        let column = ((x - bounds.left()) * scale).floor() as usize;
        let row = ((14.0 - bounds.top()) * scale).floor() as usize;
        assert_eq!(
            image.pixels[row * image.width() + column].a(),
            0,
            "paragraph gap at scale {scale}"
        );
    }
}

#[test]
fn rasterization_uses_shared_glyph_positions_and_rich_colors_at_each_scale() {
    let font_id = FontId::proportional(20.0);
    if crate::font::font_for(&font_id, false).is_none() {
        return;
    }
    let mut job = crate::LayoutJob::default();
    job.append(
        "W",
        0.0,
        crate::TextFormat {
            font_id: font_id.clone(),
            color: Color32::RED,
            ..crate::TextFormat::default()
        },
    );
    job.append(
        "i",
        0.0,
        crate::TextFormat {
            font_id,
            color: Color32::BLUE,
            underline: Stroke::new(1.0, Color32::BLUE),
            ..crate::TextFormat::default()
        },
    );
    let mut galley = crate::Fonts.layout_job(job);
    // The renderer consumes positions supplied by layout, including the
    // gap represented here; it must never independently reflow the text.
    let layout = Arc::make_mut(&mut galley);
    layout.glyphs[1].pos.x += 30.0;
    layout.rect.max.x += 30.0;
    layout.ink_rect.max.x += 30.0;
    let second_x = layout.glyphs[1].pos.x;
    let text = TextShape {
        pos: Pos2::ZERO,
        galley,
        fallback_color: Color32::WHITE,
        foreground_override: None,
    };
    for scale in [1.0, 2.0] {
        let (image, rect) = raster_text(&text, scale).unwrap();
        let mut red = 0;
        let mut blue = 0;
        for (index, pixel) in image.pixels.iter().enumerate() {
            if pixel.a() == 0 {
                continue;
            }
            if pixel.r() > pixel.b() {
                red += 1;
            }
            if pixel.b() > pixel.r() {
                blue += 1;
                let x = rect.left() + (index % image.width()) as f32 / scale;
                assert!(x >= second_x - 1.0);
            }
        }
        assert!(red > 0 && blue > 0);
        assert_eq!(image.source_size, rect.size());
    }
}
#[test]
fn clipping_rounds_outward_and_stays_inside_physical_target() {
    let screen = ScreenDescriptor {
        size_in_pixels: [200, 100],
        pixels_per_point: 2.0,
    };
    assert_eq!(
        scissor(
            Rect::from_min_max(pos2(-5.0, 2.25), pos2(300.0, 20.1)),
            &screen
        ),
        Some([0, 4, 200, 37])
    );
    assert_eq!(
        scissor(
            Rect::from_min_size(pos2(200.0, 0.0), vec2(20.0, 20.0)),
            &screen
        ),
        None
    );
}
#[test]
fn indexed_mesh_keeps_vertex_color_uv_and_source_draw_order() {
    let mut geometry = Geometry::default();
    let mut mesh = Mesh::default();
    mesh.add_rect_with_uv(
        Rect::from_min_size(pos2(2.0, 3.0), vec2(4.0, 5.0)),
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::RED,
    );
    append_mesh(
        &mesh,
        ImageKey::Supplied(TextureId::Managed(1)),
        [0, 0, 20, 20],
        &mut geometry,
    );
    append_rect(
        Rect::from_min_size(Pos2::ZERO, vec2(1.0, 1.0)),
        Color32::BLUE,
        [0, 0, 20, 20],
        &mut geometry,
    );
    assert_eq!(geometry.vertices.len(), 12);
    assert_eq!(geometry.vertices[2].uv, pos2(1.0, 1.0));
    assert_eq!(geometry.vertices[0].color, Color32::RED);
    assert_eq!(
        geometry.draws[0].image,
        ImageKey::Supplied(TextureId::Managed(1))
    );
    assert_eq!(geometry.draws[1].image, ImageKey::White);
    let mut encoded = Vec::new();
    encode_vertices(
        &geometry.vertices,
        &ScreenDescriptor {
            size_in_pixels: [20, 20],
            pixels_per_point: 1.0,
        },
        &mut encoded,
    );
    assert_eq!(encoded.len(), 12 * 20);
    assert_eq!(&encoded[16..20], &Color32::RED.to_array());
}
