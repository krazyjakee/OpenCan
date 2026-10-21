use super::*;

fn headless_state() -> RenderState {
    pollster::block_on(RenderState::create(&new_instance(), None)).unwrap()
}

#[test]
#[ignore = "requires a real GPU adapter"]
fn compute_expansion_matches_every_rgba_byte_reuses_indices_and_skips_identical_images() {
    let state = headless_state();
    let size = [259_u32, 3_u32];
    let texture = state.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("synthetic indexed verification"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut pipeline = Pipeline::new(&state.device);
    let mut retained = None;
    for bits in [8, 16] {
        let values: Vec<_> = (0..size[0] * size[1])
            .map(|i| (i % if bits == 8 { 256 } else { 513 }) as u16)
            .collect();
        let mut pixels = if bits == 8 {
            crate::IndexedPixels::from_u8(
                size.map(|v| v as usize),
                &values.iter().map(|&v| v as u8).collect::<Vec<_>>(),
            )
            .unwrap()
        } else {
            crate::IndexedPixels::from_u16(size.map(|v| v as usize), &values).unwrap()
        };
        for pass in 0..4 {
            if pass == 3 {
                let mut changed = values.clone();
                changed.reverse();
                pixels = if bits == 8 {
                    crate::IndexedPixels::from_u8(
                        size.map(|v| v as usize),
                        &changed.iter().map(|&v| v as u8).collect::<Vec<_>>(),
                    )
                    .unwrap()
                } else {
                    crate::IndexedPixels::from_u16(size.map(|v| v as usize), &changed).unwrap()
                };
            }
            let colour_pass = pass.min(2);
            let colours = (0..513)
                .map(|i| {
                    Color32::from_rgba_unmultiplied(
                        (i + colour_pass) as u8,
                        (i * 37) as u8,
                        (i * 71) as u8,
                        if i % 5 == 0 { 0 } else { 255 },
                    )
                })
                .collect();
            let image = IndexedImage::new(pixels.clone(), colours).unwrap();
            let work = pipeline.update(
                (&state.device, &state.queue),
                &texture,
                &mut retained,
                &image,
            );
            assert_eq!(
                work[0] == 0,
                matches!(pass, 1 | 2),
                "palette-only updates must reuse indices; dirty planes must upload"
            );
            assert_eq!(work[2], u64::from(size[0] * size[1]));
            assert_eq!(
                pipeline.update(
                    (&state.device, &state.queue),
                    &texture,
                    &mut retained,
                    &image,
                ),
                [0; 3],
                "identical images must submit neither bytes nor compute work"
            );
            assert!(Arc::ptr_eq(&retained.as_ref().unwrap().source, &pixels));
            assert_eq!(pipeline.pending(), 1, "one expansion waits for the batch");
            pipeline.flush(&state.device, &state.queue);
            assert_eq!(pipeline.pending(), 0);
            assert_eq!(
                read_indexed_texture(&state, &texture, size.map(|v| v as usize)),
                image
                    .to_color_image()
                    .pixels
                    .iter()
                    .flat_map(|p| p.to_array())
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn dirty_index_writes_cover_changed_blocks_and_aligned_tail_without_resending_clean_rows() {
    let old = vec![0_u8; 4096 * 3 + 12];
    let mut new = old.clone();
    assert_eq!(changed_blocks(&old, &new).count(), 0);
    new[4097] = 231;
    new[old.len() - 1] = 17;
    let patches = changed_blocks(&old, &new).collect::<Vec<_>>();
    assert_eq!(
        patches
            .iter()
            .map(|(offset, bytes)| (*offset, bytes.len()))
            .collect::<Vec<_>>(),
        [(4096, 4096), (12288, 12)]
    );
    let mut reconstructed = old.clone();
    for (offset, bytes) in patches {
        assert_eq!(offset % 4, 0);
        assert_eq!(bytes.len() % 4, 0);
        reconstructed[offset as usize..offset as usize + bytes.len()].copy_from_slice(bytes);
    }
    assert_eq!(reconstructed, new);
}

#[test]
#[ignore = "requires a real GPU adapter"]
fn shared_warm_indices_are_copy_on_write_and_sparse_terrain_updates_preserve_every_byte() {
    let state = headless_state();
    let mut pipeline = Pipeline::new(&state.device);
    let size = [1024, 16];
    let texture = || {
        state.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("retained indexed regression"),
            size: wgpu::Extent3d {
                width: 1024,
                height: 16,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let a = texture();
    let b = texture();
    let mut left = None;
    let mut right = None;
    let palette = || {
        (0..256)
            .map(|i| {
                Color32::from_rgba_unmultiplied(
                    i as u8,
                    (i * 3) as u8,
                    (i * 7) as u8,
                    if i == 0 { 0 } else { 255 },
                )
            })
            .collect()
    };
    let original = vec![1; size[0] * size[1]];
    let source = IndexedPixels::from_full_u8_palette(size, &original).unwrap();
    let image = IndexedImage::new(source.clone(), palette()).unwrap();
    assert_eq!(
        pipeline.update((&state.device, &state.queue), &a, &mut left, &image,)[0],
        original.len() as u64
    );
    assert_eq!(
        pipeline.update((&state.device, &state.queue), &b, &mut right, &image,)[0],
        0,
        "warm recipients reuse their immutable GPU source"
    );
    // Both recipients' expansions share one compute pass.
    assert_eq!(pipeline.pending(), 2);
    pipeline.flush(&state.device, &state.queue);
    let mut changed = original.clone();
    changed[6151] = 177;
    let next = IndexedImage::new(
        IndexedPixels::from_full_u8_palette(size, &changed).unwrap(),
        palette(),
    )
    .unwrap();
    assert_eq!(
        pipeline.update((&state.device, &state.queue), &a, &mut left, &next,)[0],
        original.len() as u64,
        "shared source must detach before an edit"
    );
    pipeline.flush(&state.device, &state.queue);
    assert_eq!(
        read_indexed_texture(&state, &a, size),
        next.to_color_image()
            .pixels
            .iter()
            .flat_map(|p| p.to_array())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        read_indexed_texture(&state, &b, size),
        image
            .to_color_image()
            .pixels
            .iter()
            .flat_map(|p| p.to_array())
            .collect::<Vec<_>>(),
        "editing the live terrain cannot overwrite a retained replay image"
    );
    changed[12000] = 211;
    let last = IndexedImage::new(
        IndexedPixels::from_full_u8_palette(size, &changed).unwrap(),
        palette(),
    )
    .unwrap();
    assert_eq!(
        pipeline.update((&state.device, &state.queue), &a, &mut left, &last,)[0],
        4096,
        "an unshared destination uploads only its dirty block"
    );
    pipeline.flush(&state.device, &state.queue);
    assert_eq!(
        read_indexed_texture(&state, &a, size),
        last.to_color_image()
            .pixels
            .iter()
            .flat_map(|p| p.to_array())
            .collect::<Vec<_>>()
    );
    // A still-live old CPU source must not resolve to a buffer mutated in place.
    let c = texture();
    let mut retained = None;
    assert_eq!(
        pipeline.update((&state.device, &state.queue), &c, &mut retained, &next,)[0],
        original.len() as u64
    );
    pipeline.flush(&state.device, &state.queue);
    assert_eq!(
        read_indexed_texture(&state, &c, size),
        next.to_color_image()
            .pixels
            .iter()
            .flat_map(|p| p.to_array())
            .collect::<Vec<_>>()
    );
}

fn read_indexed_texture(state: &RenderState, texture: &wgpu::Texture, size: [usize; 2]) -> Vec<u8> {
    let stride = (size[0] * 4).div_ceil(256) * 256;
    let buffer = state.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("indexed texture readback"),
        size: (stride * size[1]) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = state.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride as u32),
                rows_per_image: Some(size[1] as u32),
            },
        },
        wgpu::Extent3d {
            width: size[0] as u32,
            height: size[1] as u32,
            depth_or_array_layers: 1,
        },
    );
    state.queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            sender.send(result).unwrap()
        });
    state
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    receiver.recv().unwrap().unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let bytes = mapped
        .chunks(stride)
        .flat_map(|row| row[..size[0] * 4].iter().copied())
        .collect();
    drop(mapped);
    buffer.unmap();
    bytes
}

#[test]
#[ignore = "requires a real GPU adapter"]
fn ordered_indexed_batch_keeps_later_rgba_patch_and_identical_full_set_restores_exact_bytes() {
    let state = headless_state();
    let texture = state.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ordered indexed/partial regression"),
        size: wgpu::Extent3d {
            width: 2,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let source = IndexedPixels::from_u8([2, 1], &[0, 1]).unwrap();
    let before = IndexedImage::new(source.clone(), vec![Color32::RED, Color32::BLUE]).unwrap();
    let next = IndexedImage::new(source, vec![Color32::GREEN, Color32::YELLOW]).unwrap();
    let mut renderer = state.renderer.write();
    let mut retained = None;
    renderer.indexed_pipeline.as_mut().unwrap().update(
        (&state.device, &state.queue),
        &texture,
        &mut retained,
        &before,
    );
    renderer
        .indexed_pipeline
        .as_mut()
        .unwrap()
        .flush(&state.device, &state.queue);
    let id = TextureId::Managed(913);
    let bind_group = image_bind_group(
        &state.device,
        &renderer.texture_layout,
        &texture,
        TextureOptions::NEAREST,
    );
    renderer.images.insert(
        ImageKey::Supplied(id),
        GpuImage {
            texture,
            bind_group,
            size: [2, 1],
            options: TextureOptions::NEAREST,
            indexed: retained,
        },
    );
    let work = renderer.image_work();
    renderer.update_textures(
        &state.device,
        &state.queue,
        [
            (id, ImageDelta::full(next.clone(), TextureOptions::NEAREST)),
            (
                id,
                ImageDelta::partial(
                    [0, 0],
                    ColorImage::filled([1, 1], Color32::RED),
                    TextureOptions::NEAREST,
                ),
            ),
        ],
    );
    let texture = &renderer
        .images
        .get(&ImageKey::Supplied(id))
        .unwrap()
        .texture;
    assert_eq!(
        read_indexed_texture(&state, texture, [2, 1]),
        [Color32::RED.to_array(), Color32::YELLOW.to_array()].concat(),
        "the later RGBA patch must follow the deferred indexed compute write"
    );
    renderer.update_textures(
        &state.device,
        &state.queue,
        [(id, ImageDelta::full(next.clone(), TextureOptions::NEAREST))],
    );
    let texture = &renderer
        .images
        .get(&ImageKey::Supplied(id))
        .unwrap()
        .texture;
    assert_eq!(
        read_indexed_texture(&state, texture, [2, 1]),
        next.to_color_image()
            .pixels
            .iter()
            .flat_map(|p| p.to_array())
            .collect::<Vec<_>>(),
        "a full indexed replacement must restore a partial override even with identical source/palette"
    );
    assert_eq!(
        renderer.image_work().index_upload_bytes,
        work.index_upload_bytes
    );
    assert_eq!(
        renderer.image_work().texture_allocations,
        work.texture_allocations,
        "ordered restoration retains source indices and destination allocation"
    );
}
