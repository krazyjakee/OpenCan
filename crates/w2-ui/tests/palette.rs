//! Exact synthetic indexed-colour and selected-text acceptance through the native renderer.
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};
use w2_ui as ui;
use w2_ui::{gpu, native::wgpu};

const SIZE: [u32; 2] = [256, 3];

fn palette() -> Vec<[u8; 4]> {
    (0..3)
        .flat_map(|channel| {
            (0..=u8::MAX).map(move |index| {
                let mut rgba = [0, 0, 0, 255];
                rgba[channel] = index;
                rgba
            })
        })
        .collect()
}

#[test]
fn synthetic_indexed_planes_cover_every_channel_without_changing_the_palette() {
    let first = palette();
    assert_eq!(first.len(), 3 * 256);
    for (channel, plane) in first.as_chunks::<256>().0.iter().enumerate() {
        for (index, rgba) in plane.iter().enumerate() {
            assert_eq!(rgba[3], 255);
            assert_eq!(usize::from(rgba[channel]), index);
            for (other, value) in rgba.iter().take(3).enumerate() {
                if other != channel {
                    assert_eq!(*value, 0);
                }
            }
        }
    }
    assert_eq!(palette(), first);
}

// The same bounded future completion pattern as the private normal-world
// exporter. This waits only for this backend's adapter/device futures.
fn complete<T>(future: impl Future<Output = T>, deadline: Instant) -> T {
    struct WakeThread(std::thread::Thread);
    impl Wake for WakeThread {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(WakeThread(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        assert!(
            Instant::now() < deadline,
            "palette backend deadline expired"
        );
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::park_timeout(Duration::from_millis(10));
    }
}

fn upload(state: &gpu::RenderState, output: &mut ui::FullOutput) -> Vec<ui::TextureId> {
    // A backend failure must retain its actual diagnostic, not an unconsumed
    // FullOutput texture-delta panic during unwinding.
    let updates = std::mem::take(&mut output.textures_delta.set);
    let free = std::mem::take(&mut output.textures_delta.free)
        .into_iter()
        .collect();
    output.textures_delta.clear();
    state.renderer.write().update_textures(
        &state.device,
        &state.queue,
        updates
            .into_iter()
            .flat_map(|(id, patches)| patches.into_iter().map(move |patch| (id, patch))),
    );
    free
}

fn render_state() -> gpu::RenderState {
    let deadline = Instant::now() + Duration::from_secs(30);
    let instance = gpu::new_instance();
    let state = complete(gpu::RenderState::create(&instance, None), deadline)
        .expect("an actual normal wgpu adapter is required");
    assert_eq!(state.target_format, wgpu::TextureFormat::Rgba8Unorm);
    state
}

fn free_textures(state: &gpu::RenderState, free: Vec<ui::TextureId>) {
    let mut renderer = state.renderer.write();
    for id in free {
        renderer.free_texture(&id);
    }
}

#[test]
#[ignore = "requires an actual offscreen wgpu adapter"]
fn nearest_indexed_palette_planes_retain_exact_eight_bit_rgba_on_the_normal_backend() {
    render_palette(false);
}

#[test]
#[ignore = "requires an actual offscreen wgpu adapter"]
fn solid_mesh_pixel_quads_retain_exact_eight_bit_rgba_on_the_normal_backend() {
    render_palette(true);
}

fn render_palette(solid: bool) {
    let state = render_state();
    let context = ui::Context::default();
    context.set_pixels_per_point(1.0);
    let expected = palette();
    let expected_bytes: Vec<_> = expected.iter().flatten().copied().collect();
    let image = ui::ColorImage::from_rgba_unmultiplied(
        [SIZE[0] as usize, SIZE[1] as usize],
        &expected_bytes,
    );
    let image_before = image.clone();
    let texture = context.load_texture(
        "synthetic-indexed-rgb-planes",
        image.clone(),
        ui::TextureOptions::NEAREST,
    );
    let rect = ui::Rect::from_min_size(ui::Pos2::ZERO, ui::vec2(SIZE[0] as f32, SIZE[1] as f32));
    let output = context.run_ui(
        ui::RawInput {
            time: Some(0.0),
            screen_rect: Some(rect),
            max_texture_side: Some(state.device.limits().max_texture_dimension_2d as usize),
            ..Default::default()
        },
        |ui| {
            if solid {
                let mut mesh = ui::Mesh::default();
                for (index, colour) in expected.iter().enumerate() {
                    mesh.add_colored_rect(
                        ui::Rect::from_min_size(
                            ui::pos2((index % 256) as f32, (index / 256) as f32),
                            ui::vec2(1.0, 1.0),
                        ),
                        ui::Color32::from_rgba_unmultiplied(
                            colour[0], colour[1], colour[2], colour[3],
                        ),
                    );
                }
                ui.painter().add(ui::Shape::mesh(mesh));
            } else {
                ui.painter().image(
                    texture.id(),
                    rect,
                    ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                    ui::Color32::WHITE,
                );
            }
        },
    );
    let actual = render_pixels(&state, output, SIZE);
    let texture_id = texture.id();
    drop(texture);
    let mut cleanup = context.run_ui(
        ui::RawInput {
            time: Some(1.0),
            screen_rect: Some(rect),
            ..Default::default()
        },
        |_| {},
    );
    let released = upload(&state, &mut cleanup);
    assert!(
        released.contains(&texture_id),
        "the actual texture owner must release its image"
    );
    free_textures(&state, released);
    assert_eq!(actual.len(), expected.len());
    for (cell, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(
            actual,
            expected,
            "exact RGBA at channel plane{} index{}",
            cell / 256,
            cell % 256
        );
    }
    assert_eq!(image, image_before);
    assert_eq!(palette(), expected);
}

// Upload, paint and map back one frame through the normal renderer.
fn render_pixels(
    state: &gpu::RenderState,
    mut output: ui::FullOutput,
    size: [u32; 2],
) -> Vec<[u8; 4]> {
    let free = upload(state, &mut output);
    assert_eq!(output.pixels_per_point, 1.0);
    let jobs = std::mem::take(&mut output.shapes);
    let screen = gpu::ScreenDescriptor {
        size_in_pixels: size,
        pixels_per_point: 1.0,
    };
    let extent = wgpu::Extent3d {
        width: size[0],
        height: size[1],
        depth_or_array_layers: 1,
    };
    let target = state.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("synthetic-exact-target"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: state.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let stride = wgpu::util::align_to(size[0] * 4, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = state.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("synthetic-exact-readback"),
        size: u64::from(stride) * u64::from(size[1]),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = state.device.create_command_encoder(&Default::default());
    let mut renderer = state.renderer.write();
    renderer.update_buffers(&state.device, &state.queue, &jobs, &screen);
    {
        let view = target.create_view(&Default::default());
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("synthetic-exact-paint"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        renderer.render(&mut pass.forget_lifetime());
    }
    drop(renderer);
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        extent,
    );
    let submission = state.queue.submit([encoder.finish()]);
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            send.send(result).unwrap();
        });
    state
        .device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(5)),
        })
        .unwrap();
    receive
        .recv_timeout(Duration::from_secs(1))
        .unwrap()
        .unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let mut actual = Vec::with_capacity(size[0] as usize * size[1] as usize * 4);
    for row in mapped.chunks_exact(stride as usize) {
        actual.extend_from_slice(&row[..size[0] as usize * 4]);
    }
    drop(mapped);
    buffer.unmap();
    buffer.destroy();
    target.destroy();
    free_textures(state, free);
    actual.as_chunks::<4>().0.to_vec()
}

#[test]
#[ignore = "requires an actual offscreen wgpu adapter and system font"]
fn selected_unicode_rich_text_is_white_on_navy_and_preserves_outside_colors_on_the_normal_backend()
{
    const SOURCE: &str = "RED Wé iii BLACK\nCC 日é BLUE";
    const TEXT_SIZE: [u32; 2] = [256, 240];
    fn position(source: &str, id: ui::Id, byte: usize) -> ui::accesskit::TextPosition {
        let before = &source[..byte];
        let line = before.bytes().filter(|byte| *byte == b'\n').count();
        let character_index = before.rsplit('\n').next().unwrap().chars().count();
        ui::accesskit::TextPosition {
            node: id.with(("text-run", line)).accesskit_id(),
            character_index,
        }
    }
    fn selection(id: ui::Id, anchor: usize, focus: usize) -> ui::Event {
        ui::Event::AccessKitActionRequest(ui::accesskit::ActionRequest {
            action: ui::accesskit::Action::SetTextSelection,
            target_tree: ui::accesskit::TreeId::ROOT,
            target_node: id.accesskit_id(),
            data: Some(ui::accesskit::ActionData::SetTextSelection(
                ui::accesskit::TextSelection {
                    anchor: position(SOURCE, id, anchor),
                    focus: position(SOURCE, id, focus),
                },
            )),
        })
    }
    fn frame(context: &ui::Context, events: Vec<ui::Event>) -> ui::FullOutput {
        let mut source = SOURCE;
        let output = context.run_ui(
            ui::RawInput {
                screen_rect: Some(ui::Rect::from_min_size(
                    ui::Pos2::ZERO,
                    ui::vec2(TEXT_SIZE[0] as f32, TEXT_SIZE[1] as f32),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), ui::CornerRadius::ZERO, ui::Color32::WHITE);
                ui.visuals_mut().selection.bg_fill = ui::Color32::from_rgb(0, 0, 128);
                ui.visuals_mut().selection.stroke = ui::Stroke::new(1.0, ui::Color32::WHITE);
                let mut layouter = |ui: &ui::Ui, source: &dyn ui::TextBuffer, width: f32| {
                    let source = source.as_str();
                    let middle = "RED Wé ".len();
                    let suffix = source.rfind("BLUE").unwrap();
                    let mut job = ui::LayoutJob::default();
                    job.wrap.max_width = width;
                    job.append(
                        &source[..middle],
                        0.0,
                        ui::TextFormat {
                            font_id: ui::FontId::proportional(18.0),
                            color: ui::Color32::RED,
                            ..Default::default()
                        },
                    );
                    job.append(
                        &source[middle..suffix],
                        0.0,
                        ui::TextFormat {
                            font_id: ui::FontId::proportional(24.0),
                            color: ui::Color32::BLACK,
                            background: ui::Color32::YELLOW,
                            underline: ui::Stroke::new(1.5, ui::Color32::GREEN),
                            ..Default::default()
                        },
                    );
                    job.append(
                        &source[suffix..],
                        0.0,
                        ui::TextFormat {
                            font_id: ui::FontId::proportional(16.0),
                            color: ui::Color32::BLUE,
                            ..Default::default()
                        },
                    );
                    ui.fonts_mut(|fonts| fonts.layout_job(job))
                };
                assert!(
                    !ui.add(
                        ui::TextEdit::multiline(&mut source)
                            .id(ui::Id::new("gpu-selection-colors"))
                            .frame(false)
                            .desired_width(132.0)
                            .desired_rows(1)
                            .layouter(&mut layouter)
                    )
                    .changed()
                );
            },
        );
        assert_eq!(source.as_bytes(), SOURCE.as_bytes());
        output
    }
    fn text(output: &ui::FullOutput) -> &ui::TextShape {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                ui::Shape::Text(text) if text.galley.text() == SOURCE => Some(text),
                _ => None,
            })
            .unwrap()
    }
    let state = render_state();
    let context = ui::Context::default();
    context.enable_accesskit();
    context.set_pixels_per_point(1.0);
    let id = ui::Id::new("gpu-selection-colors");
    let baseline = frame(&context, vec![]);
    let original = text(&baseline).galley.clone();
    let baseline = render_pixels(&state, baseline, TEXT_SIZE);
    let start = SOURCE.find('é').unwrap();
    let end = SOURCE.rfind('é').unwrap() + 'é'.len_utf8();
    context.memory_mut(|memory| memory.request_focus(id));
    let selected = frame(&context, vec![selection(id, start, end), ui::Event::Copy]);
    assert_eq!(selected.platform_output.copied_text, SOURCE[start..end]);
    let selected_text = text(&selected);
    assert_eq!(selected_text.galley.job.text, original.job.text);
    let range = selected_text.foreground_override.as_ref().unwrap();
    assert_eq!(range.color, ui::Color32::WHITE);
    let regions: Vec<_> = selected_text
        .galley
        .selection_rects(range.characters.clone())
        .into_iter()
        .map(|rect| rect.translate(selected_text.pos.to_vec2()))
        .collect();
    assert!(
        regions.len() > 2,
        "fixture must cover soft wrapping and a Unicode newline selection"
    );
    let selected = render_pixels(&state, selected, TEXT_SIZE);
    let mut white_glyphs = 0;
    let mut navy_background = 0;
    let mut red_outside = 0;
    let mut blue_outside = 0;
    for (index, (before, after)) in baseline.iter().zip(&selected).enumerate() {
        let point = ui::pos2(
            (index % TEXT_SIZE[0] as usize) as f32 + 0.5,
            (index / TEXT_SIZE[0] as usize) as f32 + 0.5,
        );
        if regions.iter().any(|rect| rect.contains(point)) {
            if before[..3].iter().all(|channel| *channel < 10) && before[3] == 255 {
                assert!(
                    after[..3].iter().all(|channel| *channel > 240),
                    "selected glyph must be white at {point:?}: before={before:?}, after={after:?}"
                );
                white_glyphs += 1;
            }
            if *after == [0, 0, 128, 255] {
                navy_background += 1;
            }
        } else if !regions.iter().any(|rect| rect.expand(2.0).contains(point)) {
            if before[0] > 240 && before[1] < 10 && before[2] < 10 {
                assert_eq!(
                    after, before,
                    "outside red foreground must retain its original rich style"
                );
                red_outside += 1;
            }
            if before[2] > 240 && before[0] < 10 && before[1] < 10 {
                assert_eq!(
                    after, before,
                    "outside blue foreground must retain its original rich style"
                );
                blue_outside += 1;
            }
        }
    }
    assert!(
        white_glyphs > 10,
        "actual font outlines must produce selected white glyph interiors"
    );
    assert!(
        navy_background > 10,
        "selected rich run backgrounds must expose actual navy selection fill"
    );
    assert!(
        red_outside > 10 && blue_outside > 10,
        "outside styled glyphs must actually reach the render target"
    );
    let restored = frame(&context, vec![selection(id, end, end)]);
    assert!(text(&restored).foreground_override.is_none());
    assert_eq!(
        render_pixels(&state, restored, TEXT_SIZE),
        baseline,
        "clearing selection must restore the exact original pixels using the same renderer cache"
    );
}

/// One source image stretched over the whole target, optionally over a solid
/// backdrop, through the normal renderer.
fn render_stretched(
    state: &gpu::RenderState,
    source: &[[u8; 4]],
    source_size: [usize; 2],
    options: ui::TextureOptions,
    backdrop: Option<ui::Color32>,
    target: [u32; 2],
) -> Vec<[u8; 4]> {
    render_tiled(state, source, source_size, options, backdrop, target, 1.0)
}

/// As `render_stretched`, with the image repeated `tiles` times across.
fn render_tiled(
    state: &gpu::RenderState,
    source: &[[u8; 4]],
    source_size: [usize; 2],
    options: ui::TextureOptions,
    backdrop: Option<ui::Color32>,
    target: [u32; 2],
    tiles: f32,
) -> Vec<[u8; 4]> {
    let context = ui::Context::default();
    context.set_pixels_per_point(1.0);
    let bytes: Vec<_> = source.iter().flatten().copied().collect();
    let texture = context.load_texture(
        "synthetic-stretched",
        ui::ColorImage::from_rgba_unmultiplied(source_size, &bytes),
        options,
    );
    let rect =
        ui::Rect::from_min_size(ui::Pos2::ZERO, ui::vec2(target[0] as f32, target[1] as f32));
    let output = context.run_ui(
        ui::RawInput {
            time: Some(0.0),
            screen_rect: Some(rect),
            max_texture_side: Some(state.device.limits().max_texture_dimension_2d as usize),
            ..Default::default()
        },
        |ui| {
            if let Some(colour) = backdrop {
                ui.painter().rect_filled(rect, 0.0, colour);
            }
            ui.painter().image(
                texture.id(),
                rect,
                ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(tiles, 1.0)),
                ui::Color32::WHITE,
            );
        },
    );
    render_pixels(state, output, target)
}

#[test]
#[ignore = "requires an actual offscreen wgpu adapter"]
fn sharp_sampling_is_exactly_nearest_at_whole_magnifications() {
    let state = render_state();
    let source: Vec<[u8; 4]> = (0..12u8)
        .map(|index| match index {
            5 => [0, 0, 0, 0],
            6 => [200, 40, 90, 128],
            _ => [index * 20, 255 - index * 20, index * 7, 255],
        })
        .collect();
    for factor in [1, 2, 3, 5] {
        let target = [4 * factor, 3 * factor];
        let nearest = render_stretched(
            &state,
            &source,
            [4, 3],
            ui::TextureOptions::NEAREST,
            Some(ui::Color32::from_rgb(10, 20, 30)),
            target,
        );
        let sharp = render_stretched(
            &state,
            &source,
            [4, 3],
            ui::TextureOptions::SHARP,
            Some(ui::Color32::from_rgb(10, 20, 30)),
            target,
        );
        assert_eq!(sharp, nearest, "{factor}x");
    }
}

#[test]
#[ignore = "requires an actual offscreen wgpu adapter"]
fn sharp_sampling_keeps_fractional_texels_equal_width_without_transparent_fringes() {
    let state = render_state();
    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    // 2.5x: nearest alternates 3- and 2-pixel texels; sharp gives each texel
    // two exact pixels and shares one blended pixel at every other seam.
    let source = [RED, GREEN, RED, GREEN, RED, GREEN, RED, GREEN];
    let row = render_stretched(
        &state,
        &source,
        [8, 1],
        ui::TextureOptions::SHARP,
        None,
        [20, 1],
    );
    for (texel, colour) in source.iter().enumerate() {
        let exact = row.iter().enumerate().filter(|(x, pixel)| {
            (*x as f32 + 0.5) / 2.5 >= texel as f32
                && (*x as f32 + 0.5) / 2.5 < texel as f32 + 1.0
                && *pixel == colour
        });
        assert_eq!(exact.count(), 2, "texel {texel}: {row:?}");
    }
    for blended in row
        .iter()
        .filter(|pixel| **pixel != RED && **pixel != GREEN)
    {
        assert!(
            blended[0].abs_diff(blended[1]) <= 2 && blended[3] == 255,
            "{row:?}"
        );
    }
    // Transparent texels are conventionally black. A straight-alpha blend
    // would darken the seam; premultiplied sampling leaves the white intact.
    const WHITE: [u8; 4] = [255; 4];
    let source = [WHITE, [0, 0, 0, 0], WHITE, [0, 0, 0, 0]];
    let row = render_stretched(
        &state,
        &source,
        [4, 1],
        ui::TextureOptions::SHARP,
        Some(ui::Color32::WHITE),
        [10, 1],
    );
    assert!(row.iter().all(|pixel| *pixel == WHITE), "{row:?}");
}

#[test]
#[ignore = "requires an actual offscreen wgpu adapter"]
fn sharp_sampling_honours_repeat_wrapping() {
    let state = render_state();
    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    let repeat = ui::TextureOptions {
        wrap_mode: ui::TextureWrapMode::Repeat,
        ..ui::TextureOptions::SHARP
    };
    // Two texels tiled twice at 3x: clamping would smear the last green.
    let row = render_tiled(&state, &[RED, GREEN], [2, 1], repeat, None, [12, 1], 2.0);
    let expected: Vec<_> = [RED, GREEN, RED, GREEN]
        .iter()
        .flat_map(|colour| [*colour; 3])
        .collect();
    assert_eq!(row, expected);
}
