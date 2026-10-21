use super::*;

fn request(mode: Mode, seed: u32) -> Request {
    Request {
        mode,
        math_profile: MathProfile::Significand53,
        shape_seed: seed,
        decoration_seed: 14235,
        object_amount: 100,
        roughness: [39, 96],
        border_scalar: 0,
    }
}
fn plain(width: u16, height: u16, index: u8) -> IndexedImage {
    IndexedImage::new(
        width,
        height,
        alloc::vec![index;usize::from(width)*usize::from(height)],
    )
    .unwrap()
}
fn theme() -> Theme {
    let mut palette = [[0; 3]; 256];
    palette[1] = [10, 20, 30];
    Theme {
        palette,
        text: plain(256, 256, 1),
        soil: plain(8, 8, 1),
        grass: plain(129, 1, 1),
        bridges: [plain(64, 8, 1), plain(64, 8, 1), plain(64, 8, 1)],
        objects: alloc::vec![],
    }
}

#[test]
fn preview_and_thumbnail_keep_world_kind_and_have_no_decoration_or_placements() {
    for seed in [0, 1, 2, 3, u32::MAX, 0x8000_0000] {
        for mode in [Mode::Preview, Mode::Thumbnail] {
            let output = generate(
                request(mode, seed),
                Inputs {
                    theme: None,
                    drawing: None,
                },
                || Ok(()),
            )
            .unwrap();
            let dims = if mode == Mode::Thumbnail {
                [160, 58]
            } else {
                [1920, 696]
            };
            assert_eq!([output.masks[0].width, output.masks[0].height], dims);
            assert_eq!(output.scalar, seed & 1);
            assert!(output.color.is_none());
            assert!(output.palette.is_empty());
            assert!(output.placements.is_empty());
            assert!(output.source_drawing.is_none());
            assert_eq!(output.trace.after_geometry, output.trace.after_objects);
            assert_eq!(output.trace.after_geometry, output.trace.after_placements);
            assert_eq!(output.masks[0], output.masks[1]);
        }
    }
}

#[test]
fn decoration_intent_cannot_change_preview_shape() {
    let a = request(Mode::Preview, 12345);
    let mut b = a;
    b.decoration_seed = 7;
    b.object_amount = 0;
    let first = generate(
        a,
        Inputs {
            theme: None,
            drawing: None,
        },
        || Ok(()),
    )
    .unwrap();
    let second = generate(
        b,
        Inputs {
            theme: None,
            drawing: None,
        },
        || Ok(()),
    )
    .unwrap();
    assert_eq!(first, second);
}

#[test]
fn cancellation_after_subdivision_starts_returns_no_partial_output_and_retry_is_identical() {
    let request = request(Mode::Preview, 0);
    let mut calls = 0;
    let stopped = generate(
        request,
        Inputs {
            theme: None,
            drawing: None,
        },
        || {
            calls += 1;
            if calls == 40 {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(stopped, Err(Error::Cancelled));
    assert_eq!(calls, 40);
    let retry = generate(
        request,
        Inputs {
            theme: None,
            drawing: None,
        },
        || Ok(()),
    )
    .unwrap();
    let direct = generate(
        request,
        Inputs {
            theme: None,
            drawing: None,
        },
        || Ok(()),
    )
    .unwrap();
    assert_eq!(retry, direct);
}

#[test]
fn grafitti_keeps_drawing_and_border_separate_from_shape_and_resets_decoration_seed() {
    let theme = theme();
    let mut drawing = MonoImage::new(1920, 696, alloc::vec![0;240*696]).unwrap();
    for y in 350..650 {
        for x in 240..1680 {
            drawing.set(x, y, true);
        }
    }
    let original = drawing.clone();
    let mut request = request(Mode::Grafitti, 123);
    request.object_amount = 0;
    request.border_scalar = 1;
    let first = generate(
        request,
        Inputs {
            theme: Some(&theme),
            drawing: Some(&drawing),
        },
        || Ok(()),
    )
    .unwrap();
    request.shape_seed = 999;
    request.roughness = [0, 100];
    let second = generate(
        request,
        Inputs {
            theme: Some(&theme),
            drawing: Some(&drawing),
        },
        || Ok(()),
    )
    .unwrap();
    assert_eq!(first, second);
    assert_eq!(drawing, original);
    assert_eq!(first.scalar, 1);
    assert_eq!(first.source_drawing.as_ref(), Some(&original));
    assert_eq!(
        first.trace.prelude,
        w2_content::generation_random::generation_prelude(u32::MAX, 0, 0)
    );
    assert_eq!(first.trace.after_objects, request.decoration_seed);
    assert!(first.placements.len() >= 18 && first.placements.len() <= 32);
    assert_eq!(first.color.as_ref().unwrap().width, 1920);
}

#[test]
fn malformed_theme_drawing_and_settings_reject_before_generation() {
    let mut request = request(Mode::Generate, 0);
    request.object_amount = 101;
    assert_eq!(
        generate(
            request,
            Inputs {
                theme: None,
                drawing: None
            },
            || Ok(())
        ),
        Err(Error::UnsupportedSettings)
    );
    request.object_amount = 0;
    assert_eq!(
        generate(
            request,
            Inputs {
                theme: None,
                drawing: None
            },
            || Ok(())
        ),
        Err(Error::InvalidTheme)
    );
    let mut theme = theme();
    theme.text.pixels.pop();
    assert_eq!(
        generate(
            request,
            Inputs {
                theme: Some(&theme),
                drawing: None
            },
            || Ok(())
        ),
        Err(Error::InvalidImage)
    );
    request.mode = Mode::Grafitti;
    assert_eq!(
        generate(
            request,
            Inputs {
                theme: Some(&theme),
                drawing: None
            },
            || Ok(())
        ),
        Err(Error::InvalidDrawing)
    );
}

#[test]
fn object_first_mask_flag_changes_only_its_supported_output_and_keeps_source_inputs() {
    let mut theme = theme();
    theme.objects.push(Object {
        weight: 1,
        operation: 1,
        second_mask: false,
        first_mask: true,
        reserve_cells: false,
        direction: 3,
        image: plain(8, 16, 1),
    });
    let mut drawing = MonoImage::new(1920, 696, alloc::vec![0;240*696]).unwrap();
    for y in 352..648 {
        for x in 240..1680 {
            drawing.set(x, y, true);
        }
    }
    let original = drawing.clone();
    let request = request(Mode::Grafitti, 0);
    let output = generate(
        request,
        Inputs {
            theme: Some(&theme),
            drawing: Some(&drawing),
        },
        || Ok(()),
    )
    .unwrap();
    let count = |mask: &MonoImage| mask.rows.iter().map(|byte| byte.count_ones()).sum::<u32>();
    assert!(count(&output.masks[0]) > count(&output.masks[1]));
    assert_eq!(drawing, original);
    assert_eq!(theme.objects[0].image, plain(8, 16, 1));
    assert_eq!(output.source_drawing.as_ref(), Some(&original));
    assert_ne!(output.trace.after_objects, request.decoration_seed);
    assert!(output.reservations.rows.iter().all(|byte| *byte == 0));
}

#[test]
fn open_cavern_and_roughness_are_explicit_and_reproducible_across_owned_runs() {
    for profile in [MathProfile::Significand53, MathProfile::Significand64] {
        for seed in [0, 1, 15, 16, 65535, 65536, u32::MAX] {
            let mut r = request(Mode::Preview, seed);
            r.math_profile = profile;
            let first = generate(
                r,
                Inputs {
                    theme: None,
                    drawing: None,
                },
                || Ok(()),
            )
            .unwrap();
            let second = generate(
                r,
                Inputs {
                    theme: None,
                    drawing: None,
                },
                || Ok(()),
            )
            .unwrap();
            assert_eq!(first, second);
            assert!(first.trace.control_points.len() <= MAX_CONTROL_POINTS);
        }
    }
    assert_eq!(Request::shape_code(12, TerrainKind::Open), 12);
    assert_eq!(Request::shape_code(12, TerrainKind::Cavern), 13);
    assert_eq!(Request::shape_code(13, TerrainKind::Open), 12);
}

#[test]
fn empty_and_solid_grafitti_use_bounded_fallback_bridges_with_separate_masks() {
    let theme = theme();
    let mut r = request(Mode::Grafitti, 0);
    r.object_amount = 0;
    for byte in [0, 255] {
        let drawing = MonoImage::new(1920, 696, alloc::vec![byte;240*696]).unwrap();
        let original = drawing.clone();
        let output = generate(
            r,
            Inputs {
                theme: Some(&theme),
                drawing: Some(&drawing),
            },
            || Ok(()),
        )
        .unwrap();
        assert_eq!(output.placements.len(), 18);
        assert_eq!(drawing, original);
        assert_eq!(output.source_drawing.as_ref(), Some(&original));
        let count = |mask: &MonoImage| mask.rows.iter().map(|byte| byte.count_ones()).sum::<u32>();
        assert_eq!(
            count(&output.masks[0]) - count(&output.masks[1]),
            18 * 64 * 8
        );
        for (index, a) in output.placements.iter().enumerate() {
            for b in &output.placements[..index] {
                let dx = i64::from(a[0]) - i64::from(b[0]);
                let dy = i64::from(a[1]) - i64::from(b[1]);
                assert!(dx * dx + dy * dy >= 130 * 130);
            }
        }
        if byte == 0 {
            assert_eq!(count(&output.masks[1]), 0);
        } else {
            assert!(count(&output.masks[1]) < (WIDTH * HEIGHT) as u32);
        }
    }
}

#[test]
fn generated_editor_source_is_geometry_before_texture_objects_or_placement_clearing() {
    let theme = theme();
    let complete = request(Mode::Generate, 0);
    let output = generate(
        complete,
        Inputs {
            theme: Some(&theme),
            drawing: None,
        },
        || Ok(()),
    )
    .unwrap();
    let mut preview = complete;
    preview.mode = Mode::Preview;
    let shape = generate(
        preview,
        Inputs {
            theme: None,
            drawing: None,
        },
        || Ok(()),
    )
    .unwrap();
    assert_eq!(output.source_drawing.as_ref(), Some(&shape.masks[0]));
    assert_eq!(output.trace.after_geometry, shape.trace.after_geometry);
}
