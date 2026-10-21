//! Expand exact byte palette entries before the existing sampler sees texels.
use super::*;
use crate::{IndexedImage, IndexedPixels};
use std::sync::Weak;
use wgpu::util::DeviceExt;

pub(super) struct Pipeline {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    sources: BTreeMap<usize, (Weak<IndexedPixels>, Weak<wgpu::Buffer>)>,
    /// Expansions queued since the last flush. They share one compute pass:
    /// a pass per image made replay-entry fades spend milliseconds encoding.
    pending: Vec<(wgpu::BindGroup, [u32; 2])>,
}
pub(super) struct Pixels {
    source: Arc<IndexedPixels>,
    indices: Arc<wgpu::Buffer>,
    palette: wgpu::Buffer,
    palette_len: usize,
    colours: Vec<Color32>,
    pub(super) rgba_override: bool,
    bindings: wgpu::BindGroup,
}
impl Pipeline {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("indexed palette expansion"),
            entries: &[
                storage(0),
                storage(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("exact byte palette"),
            source: wgpu::ShaderSource::Wgsl(include_str!("indexed.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("indexed palette expansion"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("indexed palette expansion"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("expand"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self {
            layout,
            pipeline,
            sources: BTreeMap::new(),
            pending: Vec::new(),
        }
    }
    fn source_buffer(
        &mut self,
        device: &wgpu::Device,
        source: &Arc<IndexedPixels>,
    ) -> (Arc<wgpu::Buffer>, u64) {
        let key = Arc::as_ptr(source) as usize;
        if let Some((old, buffer)) = self.sources.get(&key)
            && old.upgrade().is_some_and(|old| Arc::ptr_eq(&old, source))
            && let Some(buffer) = buffer.upgrade()
        {
            return (buffer, 0);
        }
        let buffer = Arc::new(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("retained packed indices"),
                contents: source.bytes(),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            }),
        );
        self.remember_source(source, &buffer);
        (buffer, source.bytes().len() as u64)
    }
    fn remember_source(&mut self, source: &Arc<IndexedPixels>, buffer: &Arc<wgpu::Buffer>) {
        // Weak entries retain neither source bytes nor GPU memory. Bound even
        // the metadata, and validate pointer identity after every upgrade.
        self.sources
            .retain(|_, (source, buffer)| source.strong_count() != 0 && buffer.strong_count() != 0);
        if self.sources.len() >= 256 {
            self.sources.clear();
        }
        self.sources.insert(
            Arc::as_ptr(source) as usize,
            (Arc::downgrade(source), Arc::downgrade(buffer)),
        );
    }
    pub(super) fn update(
        &mut self,
        gpu: (&wgpu::Device, &wgpu::Queue),
        texture: &wgpu::Texture,
        retained: &mut Option<Pixels>,
        image: &IndexedImage,
    ) -> [u64; 3] {
        let (device, queue) = gpu;
        if retained.as_ref().is_some_and(|old| {
            !old.rgba_override
                && Arc::ptr_eq(&old.source, image.pixels())
                && old.colours == image.palette()
        }) {
            return [0; 3];
        }
        let mut index_bytes = 0;
        if retained.as_ref().is_none_or(|old| {
            old.source.size() != image.size()
                || old.source.bits() != image.pixels().bits()
                || old.palette_len != image.palette().len()
        }) {
            let (indices, uploaded) = self.source_buffer(device, image.pixels());
            index_bytes = uploaded;
            let palette = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mutable byte palette"),
                size: (image.palette().len() * 4) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let size = image.size();
            let parameters = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("indexed image extent"),
                contents: &words([size[0] as u32, size[1] as u32, image.pixels().bits(), 0]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let view = texture.create_view(&Default::default());
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("indexed palette expansion"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: indices.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: palette.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: parameters.as_entire_binding(),
                    },
                ],
            });
            *retained = Some(Pixels {
                source: image.pixels().clone(),
                indices,
                palette,
                palette_len: image.palette().len(),
                colours: Vec::new(),
                rgba_override: false,
                bindings,
            });
        }
        let pixels = retained.as_mut().expect("installed checked index plane");
        if !Arc::ptr_eq(&pixels.source, image.pixels()) {
            // The destination extent/packing is unchanged. Upload only changed
            // aligned blocks, retaining the index buffer, bindings and texture.
            // Snapshot ownership is immutable; old replay recipients never alias
            // this destination's GPU writes.
            if Arc::strong_count(&pixels.indices) > 1 {
                // Another retained recipient (for example a replay) still
                // borrows this source. Rebuild this destination's bindings by
                // retrying installation with the new immutable source.
                *retained = None;
                return self.update((device, queue), texture, retained, image);
            }
            self.sources.remove(&(Arc::as_ptr(&pixels.source) as usize));
            for (offset, bytes) in changed_blocks(pixels.source.bytes(), image.pixels().bytes()) {
                queue.write_buffer(&pixels.indices, offset, bytes);
                index_bytes += bytes.len() as u64;
            }
            self.remember_source(image.pixels(), &pixels.indices);
            pixels.source = image.pixels().clone();
        }
        let palette = image
            .palette()
            .iter()
            .map(|color| u32::from_le_bytes(color.to_array()));
        queue.write_buffer(&pixels.palette, 0, &words(palette));
        // Two-dimensional dispatch also covers the largest bounded image
        // without exceeding WebGPU's workgroups-per-dimension limit.
        let size = image.size();
        self.pending.push((
            pixels.bindings.clone(),
            [(size[0] as u32).div_ceil(8), (size[1] as u32).div_ceil(8)],
        ));
        pixels.colours = image.palette().to_vec();
        pixels.rgba_override = false;
        [
            index_bytes,
            (image.palette().len() * 4) as u64,
            (image.size()[0] * image.size()[1]) as u64,
        ]
    }
}
impl Pipeline {
    /// Record every queued expansion in one compute pass and submit it. The
    /// palette and index writes above are queue writes, so they land first;
    /// a texture queued twice keeps its last palette, as before.
    pub(super) fn flush(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.pending.is_empty() {
            return;
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("batched indexed palette expansion"),
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("indexed palette expansion"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            for (bindings, [x, y]) in self.pending.drain(..) {
                pass.set_bind_group(0, &bindings, &[]);
                pass.dispatch_workgroups(x, y, 1);
            }
        }
        queue.submit([encoder.finish()]);
    }

    #[cfg(test)]
    pub(super) fn pending(&self) -> usize {
        self.pending.len()
    }
}

// Packed byte/word planes and their tails are four-byte aligned for write_buffer.
// Keep comparison coarse enough to bound API calls even for a full-map edit.
fn changed_blocks<'a>(old: &'a [u8], new: &'a [u8]) -> impl Iterator<Item = (u64, &'a [u8])> {
    debug_assert_eq!(old.len(), new.len());
    let mut cursor = 0;
    std::iter::from_fn(move || {
        while cursor < new.len() {
            let begin = cursor;
            let end = (cursor + 4096).min(new.len());
            cursor = end;
            if old[begin..end] == new[begin..end] {
                continue;
            }
            while cursor < new.len() {
                let end = (cursor + 4096).min(new.len());
                if old[cursor..end] == new[cursor..end] {
                    break;
                }
                cursor = end;
            }
            return Some((begin as u64, &new[begin..cursor]));
        }
        None
    })
}

fn words(words: impl IntoIterator<Item = u32>) -> Vec<u8> {
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[cfg(test)]
mod tests;
