//! Safe textured drawing for the normal native client and private frame export.
//! Shapes retain their source order, clip rectangles and original RGBA texels.
use crate::{
    ClippedShape, Color32, ColorImage, CornerRadius, FontId, ImageData, ImageDelta, Mesh, Pos2,
    Rect, Shape, SharedLock, Stroke, StrokeKind, TextShape, TextureFilter, TextureId,
    TextureOptions, TextureWrapMode, Vertex, pos2, vec2,
};
use ab_glyph::{Font, point};
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    sync::Arc,
};

mod geometry;
mod indexed;
mod text_raster;
use geometry::*;
use text_raster::*;

const VERTEX_STRIDE: u64 = 20;
const TEXT_CACHE_BYTES: usize = 32 * 1024 * 1024;
const TEXT_CACHE_ENTRIES: usize = 256;
const MAX_TEXT_IMAGE_BYTES: usize = 8 * 1024 * 1024;

pub fn new_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env())
}
#[derive(Clone, Copy, Debug)]
pub struct ScreenDescriptor {
    pub size_in_pixels: [u32; 2],
    pub pixels_per_point: f32,
}

#[derive(Clone)]
pub struct RenderState {
    pub adapter: Arc<wgpu::Adapter>,
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
    pub renderer: Arc<SharedLock<Renderer>>,
    pub target_format: wgpu::TextureFormat,
}
impl RenderState {
    pub async fn create(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, String> {
        let adapter = match instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                compatible_surface: surface,
                ..Default::default()
            })
            .await
        {
            Ok(adapter) => adapter,
            Err(_) => instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    force_fallback_adapter: true,
                    compatible_surface: surface,
                    ..Default::default()
                })
                .await
                .map_err(|error| format!("No graphics adapter is available: {error}"))?,
        };
        let target_format = if let Some(surface) = surface {
            let capabilities = surface.get_capabilities(&adapter);
            capabilities
                .formats
                .iter()
                .copied()
                .find(|format| !format.is_srgb())
                .or_else(|| capabilities.formats.first().copied())
                .ok_or_else(|| "The window exposes no supported graphics format.".to_owned())?
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Worms 2 native graphics"),
                required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
                required_features: wgpu::Features::empty(),
                ..Default::default()
            })
            .await
            .map_err(|error| format!("Unable to open the graphics device: {error}"))?;
        let renderer = Renderer::new(&device, &queue, target_format)?;
        Ok(Self {
            adapter: Arc::new(adapter),
            device: Arc::new(device),
            queue: Arc::new(queue),
            renderer: Arc::new(SharedLock::new(renderer)),
            target_format,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum ImageKey {
    White,
    Supplied(TextureId),
    Text(u64),
}
struct GpuImage {
    indexed: Option<indexed::Pixels>,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    size: [u32; 2],
    options: TextureOptions,
}
struct CachedText {
    image: ImageKey,
    last_used: u64,
    bytes: usize,
    rect: Rect,
}
#[derive(Clone, Debug)]
struct Draw {
    image: ImageKey,
    vertices: Range<u32>,
    clip: [u32; 4],
}
#[derive(Default)]
struct Geometry {
    vertices: Vec<Vertex>,
    draws: Vec<Draw>,
}

/// Cumulative submitted image work, excluding swapchain wait and GPU execution time.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImageWork {
    pub rgba_upload_bytes: u64,
    pub index_upload_bytes: u64,
    pub palette_upload_bytes: u64,
    pub indexed_expansions: u64,
    pub expanded_pixels: u64,
    pub texture_allocations: u64,
}

pub struct Renderer {
    image_work: ImageWork,
    indexed_pipeline: Option<indexed::Pipeline>,
    pipeline: wgpu::RenderPipeline,
    /// Same layout and blending; `TextureFilter::Sharp` images only.
    sharp_pipeline: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    images: BTreeMap<ImageKey, GpuImage>,
    vertex_buffer: Option<wgpu::Buffer>,
    vertex_capacity: u64,
    /// Reused per-frame draw list, geometry scratch, and upload buffers.
    geometry: Geometry,
    vertex_bytes: Vec<u8>,
    scratch_points: Vec<Pos2>,
    upload_bytes: Vec<u8>,
    text_cache: HashMap<TextTileKey, CachedText>,
    text_bytes: usize,
    frame: u64,
    next_text: u64,
    pixels_per_point: f32,
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        crate::font::font_for(&FontId::default(), false).ok_or_else(|| {
            "A readable system TrueType font is required for the native interface.".to_owned()
        })?;
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("native image bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("native drawing layout"),
            bind_group_layouts: &[Some(&texture_layout)],
            immediate_size: 0,
        });
        let shader_source = include_str!("shader.wgsl").replace(
            "TARGET_SRGB",
            if target_format.is_srgb() {
                "true"
            } else {
                "false"
            },
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("native textured drawing"),
            source: wgpu::ShaderSource::Wgsl(shader_source.into()),
        });
        let attributes = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 8,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Unorm8x4,
                offset: 16,
                shader_location: 2,
            },
        ];
        let pipeline = |label, fragment| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: VERTEX_STRIDE,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &attributes,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let mut renderer = Self {
            image_work: ImageWork::default(),
            // Compile once with the ordinary renderer, before frontend input.
            // The first match recipient must not pay lazy shader creation.
            indexed_pipeline: Some(indexed::Pipeline::new(device)),
            pipeline: pipeline("native straight-alpha drawing", "fragment_main"),
            sharp_pipeline: pipeline("native sharp pixel-art drawing", "fragment_sharp"),
            texture_layout,
            images: BTreeMap::new(),
            vertex_buffer: None,
            vertex_capacity: 0,
            geometry: Geometry::default(),
            vertex_bytes: Vec::new(),
            scratch_points: Vec::new(),
            upload_bytes: Vec::new(),
            text_cache: HashMap::new(),
            text_bytes: 0,
            frame: 0,
            next_text: 0,
            pixels_per_point: 1.0,
        };
        let white = ColorImage::filled([1, 1], Color32::WHITE);
        renderer.upload_image(
            device,
            queue,
            ImageKey::White,
            &white,
            TextureOptions::NEAREST,
        );
        Ok(renderer)
    }

    fn upload_image(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: ImageKey,
        image: &ColorImage,
        options: TextureOptions,
    ) {
        let size = [image.size[0] as u32, image.size[1] as u32];
        if size.contains(&0)
            || size
                .iter()
                .any(|side| *side > device.limits().max_texture_dimension_2d)
        {
            return;
        }
        if let Some(target) = self.images.get_mut(&key)
            && target.size == size
            && target.indexed.is_none()
        {
            write_image(
                queue,
                &target.texture,
                [0, 0],
                image,
                &mut self.upload_bytes,
            );
            self.image_work.rgba_upload_bytes = self
                .image_work
                .rgba_upload_bytes
                .saturating_add((image.pixels.len() * 4) as u64);
            if target.options != options {
                target.bind_group =
                    image_bind_group(device, &self.texture_layout, &target.texture, options);
                target.options = options;
            }
            return;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("native image"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        write_image(queue, &texture, [0, 0], image, &mut self.upload_bytes);
        self.image_work.rgba_upload_bytes = self
            .image_work
            .rgba_upload_bytes
            .saturating_add((image.pixels.len() * 4) as u64);
        self.image_work.texture_allocations = self.image_work.texture_allocations.saturating_add(1);
        let bind_group = image_bind_group(device, &self.texture_layout, &texture, options);
        self.images.insert(
            key,
            GpuImage {
                indexed: None,
                texture,
                bind_group,
                size,
                options,
            },
        );
    }

    /// Batch indexed deltas while retaining ordered partial-RGBA barriers.
    /// Palette writes stay separate from immutable packed source indices.
    pub fn update_textures(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        deltas: impl IntoIterator<Item = (TextureId, ImageDelta)>,
    ) {
        for (id, delta) in deltas {
            self.update_texture_encoded(device, queue, id, &delta);
        }
        self.flush_indexed(device, queue);
    }

    /// Submit every queued indexed expansion in one compute pass.
    fn flush_indexed(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if let Some(pipeline) = &mut self.indexed_pipeline {
            pipeline.flush(device, queue);
        }
    }

    fn update_texture_encoded(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: TextureId,
        delta: &ImageDelta,
    ) {
        let image = match &delta.image {
            ImageData::Color(image) => image,
            ImageData::Indexed(image) => {
                if delta.pos.is_none() {
                    self.update_indexed(device, queue, id, image, delta.options);
                }
                return;
            }
        };
        let key = ImageKey::Supplied(id);
        if let Some(pos) = delta.pos {
            if self
                .images
                .get(&key)
                .is_some_and(|target| target.indexed.is_some())
            {
                // A partial RGBA patch follows this texture's indexed delta.
                // Preserve that order across the deferred compute submission.
                self.flush_indexed(device, queue);
            }
            let Some(target) = self.images.get_mut(&key) else {
                return;
            };
            if pos[0]
                .checked_add(image.size[0])
                .is_none_or(|right| right > target.size[0] as usize)
                || pos[1]
                    .checked_add(image.size[1])
                    .is_none_or(|bottom| bottom > target.size[1] as usize)
            {
                return;
            }
            if let Some(indexed) = &mut target.indexed {
                // The next full indexed set must restore every texel.
                indexed.rgba_override = true;
            }
            self.image_work.rgba_upload_bytes = self
                .image_work
                .rgba_upload_bytes
                .saturating_add((image.pixels.len() * 4) as u64);
            write_image(
                queue,
                &target.texture,
                [pos[0] as u32, pos[1] as u32],
                image,
                &mut self.upload_bytes,
            );
            if target.options != delta.options {
                target.bind_group =
                    image_bind_group(device, &self.texture_layout, &target.texture, delta.options);
                target.options = delta.options;
            }
        } else {
            self.upload_image(device, queue, key, image, delta.options);
        }
    }

    fn update_indexed(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: TextureId,
        image: &crate::IndexedImage,
        options: TextureOptions,
    ) {
        let size = image.size().map(|value| value as u32);
        if size
            .iter()
            .any(|&side| side > device.limits().max_texture_dimension_2d)
        {
            return;
        }
        let key = ImageKey::Supplied(id);
        if self
            .images
            .get(&key)
            .is_none_or(|old| old.size != size || old.indexed.is_none())
        {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("expanded indexed image"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let bind_group = image_bind_group(device, &self.texture_layout, &texture, options);
            self.image_work.texture_allocations =
                self.image_work.texture_allocations.saturating_add(1);
            self.images.insert(
                key,
                GpuImage {
                    texture,
                    bind_group,
                    size,
                    options,
                    indexed: None,
                },
            );
        }
        let pipeline = self
            .indexed_pipeline
            .get_or_insert_with(|| indexed::Pipeline::new(device));
        let target = self
            .images
            .get_mut(&key)
            .expect("installed bounded texture");
        let work = pipeline.update((device, queue), &target.texture, &mut target.indexed, image);
        self.image_work.index_upload_bytes =
            self.image_work.index_upload_bytes.saturating_add(work[0]);
        self.image_work.palette_upload_bytes =
            self.image_work.palette_upload_bytes.saturating_add(work[1]);
        self.image_work.indexed_expansions = self
            .image_work
            .indexed_expansions
            .saturating_add(u64::from(work[2] != 0));
        self.image_work.expanded_pixels = self.image_work.expanded_pixels.saturating_add(work[2]);
        if target.options != options {
            target.bind_group =
                image_bind_group(device, &self.texture_layout, &target.texture, options);
            target.options = options;
        }
    }

    pub fn image_work(&self) -> ImageWork {
        self.image_work
    }

    pub fn free_texture(&mut self, id: &TextureId) {
        self.images.remove(&ImageKey::Supplied(*id));
    }

    pub fn update_buffers(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        jobs: &[ClippedShape],
        screen: &ScreenDescriptor,
    ) {
        self.frame = self.frame.wrapping_add(1);
        self.geometry.vertices.clear();
        self.geometry.draws.clear();
        if screen.size_in_pixels.contains(&0)
            || !screen.pixels_per_point.is_finite()
            || screen.pixels_per_point <= 0.0
        {
            return;
        }
        let mut geometry = std::mem::take(&mut self.geometry);
        let mut points = std::mem::take(&mut self.scratch_points);
        self.pixels_per_point = screen.pixels_per_point;
        for clipped in jobs {
            if let Some(clip) = scissor(clipped.clip_rect, screen) {
                self.append_shape(
                    device,
                    queue,
                    &clipped.shape,
                    clip,
                    &mut geometry,
                    &mut points,
                );
            }
        }
        self.scratch_points = points;
        let mut bytes = std::mem::take(&mut self.vertex_bytes);
        encode_vertices(&geometry.vertices, screen, &mut bytes);
        if !bytes.is_empty() {
            let required = bytes.len() as u64;
            if required > self.vertex_capacity {
                self.vertex_capacity = required.next_power_of_two();
                self.vertex_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("native draw vertices"),
                    size: self.vertex_capacity,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            if let Some(buffer) = &self.vertex_buffer {
                queue.write_buffer(buffer, 0, &bytes);
            }
        }
        self.vertex_bytes = bytes;
        self.geometry = geometry;
        self.prune_text_cache();
    }

    pub fn render(&self, pass: &mut wgpu::RenderPass<'static>) {
        let Some(buffer) = &self.vertex_buffer else {
            return;
        };
        if self.geometry.draws.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, buffer.slice(..));
        let mut sharp = None;
        for draw in &self.geometry.draws {
            if let Some(image) = self.images.get(&draw.image) {
                let wants_sharp = image.options.is_sharp();
                if sharp != Some(wants_sharp) {
                    pass.set_pipeline(if wants_sharp {
                        &self.sharp_pipeline
                    } else {
                        &self.pipeline
                    });
                    sharp = Some(wants_sharp);
                }
                pass.set_scissor_rect(draw.clip[0], draw.clip[1], draw.clip[2], draw.clip[3]);
                pass.set_bind_group(0, &image.bind_group, &[]);
                pass.draw(draw.vertices.clone(), 0..1);
            }
        }
    }

    fn append_shape(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shape: &Shape,
        clip: [u32; 4],
        geometry: &mut Geometry,
        points: &mut Vec<Pos2>,
    ) {
        match shape {
            Shape::Noop => {}
            Shape::Vec(children) => {
                for child in children {
                    self.append_shape(device, queue, child, clip, geometry, points);
                }
            }
            Shape::Mesh(mesh) => append_mesh(
                mesh,
                if mesh.texture_id == TextureId::default() {
                    ImageKey::White
                } else {
                    ImageKey::Supplied(mesh.texture_id)
                },
                clip,
                geometry,
            ),
            Shape::Rect(rect) => {
                if rect.corner_radius == CornerRadius::ZERO {
                    append_rect(rect.rect, rect.fill, clip, geometry);
                } else {
                    fill_rounded_rect(rect.rect, rect.corner_radius, points);
                    append_polygon(points, rect.fill, clip, geometry);
                }
                if rect.stroke.width > 0.0 && rect.stroke.color.a() > 0 {
                    let offset = match rect.stroke_kind {
                        StrokeKind::Inside => -rect.stroke.width * 0.5,
                        StrokeKind::Middle => 0.0,
                        StrokeKind::Outside => rect.stroke.width * 0.5,
                    };
                    let edge = rect.rect.expand(offset);
                    fill_rounded_rect(edge, rect.corner_radius, points);
                    append_polyline(points, true, rect.stroke, clip, geometry);
                }
            }
            Shape::Circle(circle) => {
                let count = ((circle.radius.abs() * 0.75).ceil() as usize).clamp(16, 96);
                points.clear();
                points.reserve(count);
                for index in 0..count {
                    let a = index as f32 * std::f32::consts::TAU / count as f32;
                    points.push(circle.center + vec2(a.cos(), a.sin()) * circle.radius);
                }
                append_polygon(points, circle.fill, clip, geometry);
                append_polyline(points, true, circle.stroke, clip, geometry);
            }
            Shape::LineSegment { points, stroke } => {
                append_polyline(points, false, *stroke, clip, geometry)
            }
            Shape::Path(path) => {
                if path.closed {
                    append_polygon(&path.points, path.fill, clip, geometry);
                }
                append_polyline(&path.points, path.closed, path.stroke, clip, geometry);
            }
            Shape::Text(text) => {
                let origin = drawn_text_origin(text, self.pixels_per_point);
                for tile in visible_text_tiles(text, self.pixels_per_point, clip) {
                    if let Some((image, _)) = self.text_image(device, queue, text, tile) {
                        // Sampling borders overlap; drawn cores never overlap.
                        append_rect_with_uv(
                            tile.core
                                .rect(self.pixels_per_point)
                                .translate(origin.to_vec2()),
                            tile.uv(),
                            Color32::WHITE,
                            image,
                            clip,
                            geometry,
                        );
                    }
                }
            }
        }
    }

    fn text_image(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        text: &TextShape,
        tile: TextTile,
    ) -> Option<(ImageKey, Rect)> {
        let key = text_tile_cache_key(text, self.pixels_per_point, tile);
        if let Some(cached) = self.text_cache.get_mut(&key) {
            cached.last_used = self.frame;
            return Some((cached.image, cached.rect));
        }
        let (image, rect) = raster_text_region(text, self.pixels_per_point, tile.padded)?;
        let bytes = image
            .pixels
            .len()
            .checked_mul(4)?
            .checked_add(key.owned_bytes())?;
        while self.text_bytes.saturating_add(bytes) > TEXT_CACHE_BYTES
            || self.text_cache.len() >= TEXT_CACHE_ENTRIES
        {
            let oldest = self
                .text_cache
                .iter()
                .filter(|(_, entry)| entry.last_used != self.frame)
                .min_by_key(|(_, entry)| (entry.last_used, entry.image))
                .map(|(key, _)| key.clone());
            let oldest = oldest?;
            self.remove_text(&oldest);
        }
        let image_key = ImageKey::Text(self.next_text);
        self.next_text = self.next_text.wrapping_add(1);
        self.upload_image(device, queue, image_key, &image, TextureOptions::LINEAR);
        self.text_bytes += bytes;
        self.text_cache.insert(
            key,
            CachedText {
                image: image_key,
                last_used: self.frame,
                bytes,
                rect,
            },
        );
        Some((image_key, rect))
    }
    fn remove_text(&mut self, key: &TextTileKey) {
        if let Some(entry) = self.text_cache.remove(key) {
            self.images.remove(&entry.image);
            self.text_bytes = self.text_bytes.saturating_sub(entry.bytes);
        }
    }
    fn prune_text_cache(&mut self) {
        let expired: Vec<_> = self
            .text_cache
            .iter()
            .filter(|(_, entry)| self.frame.wrapping_sub(entry.last_used) > 600)
            .map(|(key, _)| key.clone())
            .collect();
        for key in expired {
            self.remove_text(&key);
        }
    }
}

fn image_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    texture: &wgpu::Texture,
    options: TextureOptions,
) -> wgpu::BindGroup {
    let filter = |filter| match filter {
        // Sharp fetches whole texels through a nearest sampler (for wrapping).
        TextureFilter::Nearest | TextureFilter::Sharp => wgpu::FilterMode::Nearest,
        TextureFilter::Linear => wgpu::FilterMode::Linear,
    };
    let address = match options.wrap_mode {
        TextureWrapMode::ClampToEdge => wgpu::AddressMode::ClampToEdge,
        TextureWrapMode::Repeat => wgpu::AddressMode::Repeat,
        TextureWrapMode::MirroredRepeat => wgpu::AddressMode::MirrorRepeat,
    };
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("native image sampler"),
        address_mode_u: address,
        address_mode_v: address,
        mag_filter: filter(options.magnification),
        min_filter: filter(options.minification),
        ..Default::default()
    });
    let view = texture.create_view(&Default::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("native image"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    })
}

fn write_image(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    origin: [u32; 2],
    image: &ColorImage,
    bytes: &mut Vec<u8>,
) {
    if image.size.contains(&0) {
        return;
    }
    bytes.clear();
    bytes.reserve(image.pixels.len() * 4);
    for pixel in &image.pixels {
        bytes.extend_from_slice(&pixel.to_array());
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: origin[0],
                y: origin[1],
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(image.size[0] as u32 * 4),
            rows_per_image: Some(image.size[1] as u32),
        },
        wgpu::Extent3d {
            width: image.size[0] as u32,
            height: image.size[1] as u32,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests;
