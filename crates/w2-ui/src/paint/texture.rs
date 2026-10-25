//! CPU images, texture handles and per-frame texture deltas.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct ColorImage {
    pub size: [usize; 2],
    pub source_size: Vec2,
    pub pixels: Vec<Color32>,
}
impl ColorImage {
    pub fn new(size: [usize; 2], pixels: Vec<Color32>) -> Self {
        assert_eq!(size[0].checked_mul(size[1]), Some(pixels.len()));
        Self {
            size,
            source_size: vec2(size[0] as f32, size[1] as f32),
            pixels,
        }
    }
    pub fn filled(size: [usize; 2], color: Color32) -> Self {
        Self::new(
            size,
            vec![color; size[0].checked_mul(size[1]).expect("image dimensions")],
        )
    }
    pub fn from_rgba_unmultiplied(size: [usize; 2], rgba: &[u8]) -> Self {
        assert_eq!(
            size[0].checked_mul(size[1]).and_then(|n| n.checked_mul(4)),
            Some(rgba.len())
        );
        Self::new(
            size,
            rgba.as_chunks::<4>()
                .0
                .iter()
                .map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
                .collect(),
        )
    }
    pub fn width(&self) -> usize {
        self.size[0]
    }
    pub fn height(&self) -> usize {
        self.size[1]
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum ImageData {
    Color(Arc<ColorImage>),
    Indexed(Arc<crate::IndexedImage>),
}
impl ImageData {
    pub fn size(&self) -> [usize; 2] {
        match self {
            Self::Color(image) => image.size,
            Self::Indexed(image) => image.size(),
        }
    }
}
impl From<ColorImage> for ImageData {
    fn from(image: ColorImage) -> Self {
        Self::Color(Arc::new(image))
    }
}
impl From<Arc<ColorImage>> for ImageData {
    fn from(image: Arc<ColorImage>) -> Self {
        Self::Color(image)
    }
}
impl From<crate::IndexedImage> for ImageData {
    fn from(image: crate::IndexedImage) -> Self {
        Self::Indexed(Arc::new(image))
    }
}
impl ImageData {
    pub fn to_color_image(&self) -> ColorImage {
        match self {
            Self::Color(image) => (**image).clone(),
            Self::Indexed(image) => image.to_color_image(),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum TextureId {
    Managed(u64),
    User(u64),
}
impl Default for TextureId {
    fn default() -> Self {
        Self::Managed(0)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextureFilter {
    Nearest,
    Linear,
    /// Pixel art: nearest inside each source texel, with a one-output-pixel
    /// premultiplied blend across texel seams. Identical to nearest at whole
    /// magnifications; fractional ones keep every texel the same width.
    /// Edges always clamp; the wrap mode is not consulted.
    Sharp,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TextureWrapMode {
    #[default]
    ClampToEdge,
    Repeat,
    MirroredRepeat,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TextureOptions {
    pub magnification: TextureFilter,
    pub minification: TextureFilter,
    pub wrap_mode: TextureWrapMode,
}
impl TextureOptions {
    pub const NEAREST: Self = Self {
        magnification: TextureFilter::Nearest,
        minification: TextureFilter::Nearest,
        wrap_mode: TextureWrapMode::ClampToEdge,
    };
    pub const LINEAR: Self = Self {
        magnification: TextureFilter::Linear,
        minification: TextureFilter::Linear,
        wrap_mode: TextureWrapMode::ClampToEdge,
    };
    pub const SHARP: Self = Self {
        magnification: TextureFilter::Sharp,
        minification: TextureFilter::Sharp,
        wrap_mode: TextureWrapMode::ClampToEdge,
    };
    pub(crate) fn is_sharp(self) -> bool {
        self.magnification == TextureFilter::Sharp
    }
}
impl Default for TextureOptions {
    fn default() -> Self {
        Self::LINEAR
    }
}
#[derive(Clone)]
pub struct TextureHandle {
    pub(crate) registry: Arc<crate::SharedLock<crate::TextureManager>>,
    pub(crate) id: TextureId,
    pub(crate) lifetime: Arc<()>,
}
impl std::fmt::Debug for TextureHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextureHandle")
            .field("id", &self.id)
            .finish()
    }
}
impl TextureHandle {
    pub fn new(ctx: Context, id: TextureId) -> Self {
        Self {
            registry: ctx.tex_manager(),
            id,
            lifetime: Arc::new(()),
        }
    }
    pub fn id(&self) -> TextureId {
        self.id
    }
    pub fn size(&self) -> [usize; 2] {
        self.registry
            .read()
            .meta(self.id)
            .map_or([0, 0], |meta| meta.size)
    }
    pub fn size_vec2(&self) -> Vec2 {
        let s = self.size();
        vec2(s[0] as f32, s[1] as f32)
    }
    pub fn set(&mut self, image: impl Into<ImageData>, options: TextureOptions) {
        self.registry
            .write()
            .set(self.id, image.into(), options, None);
    }
    pub fn set_partial(
        &mut self,
        pos: [usize; 2],
        image: impl Into<ImageData>,
        options: TextureOptions,
    ) {
        self.registry
            .write()
            .set(self.id, image.into(), options, Some(pos));
    }
}
impl Drop for TextureHandle {
    fn drop(&mut self) {
        if Arc::strong_count(&self.lifetime) == 1 {
            self.registry.write().free(self.id);
        }
    }
}
#[derive(Clone, Debug)]
pub struct ImageDelta {
    pub image: ImageData,
    pub options: TextureOptions,
    pub pos: Option<[usize; 2]>,
}
impl ImageDelta {
    pub fn full(image: impl Into<ImageData>, options: TextureOptions) -> Self {
        Self {
            image: image.into(),
            options,
            pos: None,
        }
    }
    pub fn partial(pos: [usize; 2], image: impl Into<ImageData>, options: TextureOptions) -> Self {
        Self {
            image: image.into(),
            options,
            pos: Some(pos),
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct TexturesDelta {
    pub set: BTreeMap<TextureId, Vec<ImageDelta>>,
    pub free: Vec<TextureId>,
}
impl TexturesDelta {
    pub fn clear(&mut self) {
        self.set.clear();
        self.free.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.set.is_empty() && self.free.is_empty()
    }
    pub fn append(&mut self, mut newer: Self) {
        for (id, mut patches) in newer.set {
            self.set.entry(id).or_default().append(&mut patches);
        }
        self.free.append(&mut newer.free);
    }
}
