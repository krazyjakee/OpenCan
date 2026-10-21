//! One bounded, retained RGBA atlas of already decoded scene frames.
//! Packing and edge extrusion run only at preparation, without asset access.

use crate::preview::PreviewImage;
use crate::sprite_preview::{SpritePreview, SpritePreviewInfo};

pub(crate) const MAX_ATLAS_FRAMES: usize = 18;
const MAX_ATLAS_SIDE: usize = 8192;
const MAX_ATLAS_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AtlasFrame {
    /// Interior pixels; the one-pixel extruded gutter lies outside this rect.
    pub left: usize,
    pub top: usize,
    pub info: SpritePreviewInfo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtlasError {
    FrameCount,
    InvalidFrame,
    TooLarge,
    Allocation,
}

impl AtlasError {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::FrameCount => "Scene atlas needs between one and eighteen decoded frames.",
            Self::InvalidFrame => "Scene atlas frame dimensions or RGBA bytes are invalid.",
            Self::TooLarge => "Scene atlas exceeds its bounded padded texture capacity.",
            Self::Allocation => "Could not reserve the retained scene atlas.",
        }
    }
}

#[derive(Debug)]
pub(crate) struct SceneAtlas {
    image: PreviewImage,
    frames: Vec<AtlasFrame>,
}

impl SceneAtlas {
    pub(crate) fn prepare(source: &[SpritePreview]) -> Result<Self, AtlasError> {
        if source.is_empty() || source.len() > MAX_ATLAS_FRAMES {
            return Err(AtlasError::FrameCount);
        }
        let mut refs = [&source[0]; MAX_ATLAS_FRAMES];
        for (slot, frame) in refs.iter_mut().zip(source) {
            *slot = frame;
        }
        Self::prepare_refs(&refs[..source.len()])
    }

    /// Pack borrowed walking and airborne groups without cloning their pixels.
    pub(crate) fn prepare_refs(source: &[&SpritePreview]) -> Result<Self, AtlasError> {
        if source.is_empty() || source.len() > MAX_ATLAS_FRAMES {
            return Err(AtlasError::FrameCount);
        }
        let mut widest = 0;
        for frame in source {
            let width = usize::from(frame.image.width);
            let height = usize::from(frame.image.height);
            if width == 0 || height == 0
                || frame.info.width != frame.image.width
                || frame.info.height != frame.image.height
                || width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(frame.image.rgba.len())
                // Supplied indexed frames use binary alpha, like the CPU oracle.
                || frame.image.rgba.as_chunks::<4>().0.iter().any(|pixel| !matches!(pixel[3], 0 | 255))
            {
                return Err(AtlasError::InvalidFrame);
            }
            if width + 2 > MAX_ATLAS_SIDE || height + 2 > MAX_ATLAS_SIDE {
                return Err(AtlasError::TooLarge);
            }
            widest = widest.max(width + 2);
        }
        // Try bounded shelf widths and retain the smallest actual occupied area.
        // Source order gives stable frame slots; padding/unused pixels count too.
        let mut best: Option<Layout> = None;
        let mut shelf_width = widest;
        loop {
            if let Some(layout) = pack(source, shelf_width)
                && best
                    .as_ref()
                    .is_none_or(|(width, height, _)| layout.0 * layout.1 < width * height)
            {
                best = Some(layout);
            }
            if shelf_width == MAX_ATLAS_SIDE {
                break;
            }
            shelf_width = if shelf_width.is_power_of_two() {
                (shelf_width * 2).min(MAX_ATLAS_SIDE)
            } else {
                shelf_width.next_power_of_two().min(MAX_ATLAS_SIDE)
            };
        }
        let (width, height, slots) = best.ok_or(AtlasError::TooLarge)?;
        let bytes = width * height * 4;
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(bytes)
            .map_err(|_| AtlasError::Allocation)?;
        rgba.resize(bytes, 0);
        let mut frames = Vec::new();
        frames
            .try_reserve_exact(source.len())
            .map_err(|_| AtlasError::Allocation)?;
        for (index, frame) in source.iter().enumerate() {
            let [left, top] = slots[index];
            let fw = usize::from(frame.image.width);
            let fh = usize::from(frame.image.height);
            for y in 0..fh + 2 {
                let sy = y.saturating_sub(1).min(fh - 1);
                for x in 0..fw + 2 {
                    let sx = x.saturating_sub(1).min(fw - 1);
                    let from = (sy * fw + sx) * 4;
                    let to = ((top + y) * width + left + x) * 4;
                    rgba[to..to + 4].copy_from_slice(&frame.image.rgba[from..from + 4]);
                }
            }
            frames.push(AtlasFrame {
                left: left + 1,
                top: top + 1,
                info: frame.info,
            });
        }
        Ok(Self {
            image: PreviewImage {
                width: width as u16,
                height: height as u16,
                rgba,
                label: String::new(),
            },
            frames,
        })
    }

    pub(crate) fn image(&self) -> &PreviewImage {
        &self.image
    }
    pub(crate) fn frame(&self, index: usize) -> Option<&AtlasFrame> {
        self.frames.get(index)
    }
    pub(crate) fn frame_count(&self) -> usize {
        self.frames.len()
    }
}

type Layout = (usize, usize, [[usize; 2]; MAX_ATLAS_FRAMES]);

fn pack(source: &[&SpritePreview], shelf_width: usize) -> Option<Layout> {
    let mut slots = [[0; 2]; MAX_ATLAS_FRAMES];
    let (mut x, mut y, mut row_height, mut width): (usize, usize, usize, usize) = (0, 0, 0, 0);
    for (index, frame) in source.iter().enumerate() {
        let fw = usize::from(frame.image.width) + 2;
        let fh = usize::from(frame.image.height) + 2;
        if x + fw > shelf_width {
            x = 0;
            y += row_height;
            row_height = 0;
        }
        if y + fh > MAX_ATLAS_SIDE {
            return None;
        }
        slots[index] = [x, y];
        x += fw;
        width = width.max(x);
        row_height = row_height.max(fh);
    }
    let height = y + row_height;
    (width * height * 4 <= MAX_ATLAS_BYTES).then_some((width, height, slots))
}
