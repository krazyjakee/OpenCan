//! Texture registry and the deltas each pass submits to the renderer.
use super::*;

#[derive(Clone, Debug)]
pub struct TextureMeta {
    pub size: [usize; 2],
    pub options: TextureOptions,
    pub name: String,
}
#[derive(Default)]
pub struct TextureManager {
    next: u64,
    images: BTreeMap<TextureId, ImageData>,
    meta: BTreeMap<TextureId, TextureMeta>,
    delta: TexturesDelta,
}
impl TextureManager {
    pub(crate) fn set(
        &mut self,
        id: TextureId,
        image: ImageData,
        options: TextureOptions,
        pos: Option<[usize; 2]>,
    ) {
        // Camera sampler repair submits the retained first texel. Preserve
        // the indexed recipient for that metadata-only one-texel operation.
        let (image, pos) = if pos == Some([0, 0]) && image.size() == [1, 1] {
            match self.images.get(&id) {
                Some(ImageData::Indexed(retained))
                    if image.to_color_image().pixels[0] == retained.first_pixel() =>
                {
                    (ImageData::Indexed(retained.clone()), None)
                }
                _ => (image, pos),
            }
        } else {
            (image, pos)
        };
        let size = image.size();
        let t = self;
        if let Some([x, y]) = pos {
            if let Some(target) = t.images.get_mut(&id) {
                // Partial writes are rare explicit RGBA edits. Indexed owners
                // replace their immutable index plane as one checked image.
                // An RGBA target is patched in place, without copying it.
                let bounds = target.size();
                if x.checked_add(size[0])
                    .is_some_and(|right| right <= bounds[0])
                    && y.checked_add(size[1])
                        .is_some_and(|bottom| bottom <= bounds[1])
                {
                    let source = image.to_color_image();
                    if let ImageData::Indexed(_) = target {
                        *target = target.to_color_image().into();
                    }
                    let ImageData::Color(expanded) = target else {
                        unreachable!("the target was just expanded to RGBA");
                    };
                    let expanded = Arc::make_mut(expanded);
                    for row in 0..size[1] {
                        let dst = (y + row) * expanded.size[0] + x;
                        expanded.pixels[dst..dst + size[0]]
                            .copy_from_slice(&source.pixels[row * size[0]..(row + 1) * size[0]]);
                    }
                }
            }
        } else {
            t.images.insert(id, image.clone());
        }
        t.meta
            .entry(id)
            .and_modify(|m| {
                m.options = options;
                if pos.is_none() {
                    m.size = size;
                }
            })
            .or_insert(TextureMeta {
                size,
                options,
                name: String::new(),
            });
        let patch = ImageDelta {
            image,
            options,
            pos,
        };
        t.delta.set.entry(id).or_default().push(patch);
    }
    pub(crate) fn free(&mut self, id: TextureId) {
        self.images.remove(&id);
        self.meta.remove(&id);
        self.delta.free.push(id);
    }
    pub fn take_delta(&mut self) -> TexturesDelta {
        std::mem::take(&mut self.delta)
    }
    pub fn meta(&self, id: TextureId) -> Option<&TextureMeta> {
        self.meta.get(&id)
    }
    pub fn allocated(&self) -> impl Iterator<Item = (&TextureId, &TextureMeta)> {
        self.meta.iter()
    }
}
pub struct SharedLock<T>(RwLock<T>);
impl<T: Default> Default for SharedLock<T> {
    fn default() -> Self {
        Self(RwLock::new(T::default()))
    }
}
impl<T> SharedLock<T> {
    pub fn new(value: T) -> Self {
        Self(RwLock::new(value))
    }
    pub fn read(&self) -> RwLockReadGuard<'_, T> {
        self.0.read().unwrap_or_else(|e| e.into_inner())
    }
    pub fn write(&self) -> RwLockWriteGuard<'_, T> {
        self.0.write().unwrap_or_else(|e| e.into_inner())
    }
}

impl Context {
    pub fn tex_manager(&self) -> Arc<SharedLock<TextureManager>> {
        self.0.textures.clone()
    }
    pub fn load_texture(
        &self,
        name: impl Into<String>,
        image: impl Into<ImageData>,
        options: TextureOptions,
    ) -> TextureHandle {
        let image = image.into();
        let id = {
            let mut t = self.0.textures.write();
            t.next += 1;
            let id = TextureId::Managed(t.next);
            t.meta.insert(
                id,
                TextureMeta {
                    size: image.size(),
                    options,
                    name: name.into(),
                },
            );
            id
        };
        self.set_texture(id, image, options, None);
        TextureHandle::new(self.clone(), id)
    }
    pub fn texture(&self, id: TextureId) -> Option<ColorImage> {
        self.0
            .textures
            .read()
            .images
            .get(&id)
            .map(ImageData::to_color_image)
    }
    pub fn set_texture(
        &self,
        id: TextureId,
        image: ImageData,
        options: TextureOptions,
        pos: Option<[usize; 2]>,
    ) {
        self.0.textures.write().set(id, image, options, pos);
    }
    pub fn free_texture(&self, id: TextureId) {
        self.0.textures.write().free(id);
    }
}
