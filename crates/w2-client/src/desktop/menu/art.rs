//! The menu's derived frontend art as GPU textures.
//!
//! Recipes run once per data source on a background thread
//! (`menu_art::frontend::derive`); the results are uploaded on the UI thread.
//! Weapon icons and the bitmap title font come from `Gfx.dir` the same way.

use std::collections::BTreeMap;
use std::sync::{Arc, mpsc};

use w2_assets::{AssetSource, NativeDirectory};
use w2_ui as ui;
use w2_ui::{Rect, Vec2, pos2, vec2};

use crate::menu_art::frontend::{FrontendArt, derive};
use crate::menu_art::recipes::Rgba;

use super::bitmap_text::{Face, FaceSource};

/// Weapon icon stems in `data\icons\hi`, by the names the menu uses.
pub const WEAPON_ICONS: [(&str, &str); 14] = [
    ("bazooka", "bazooka"),
    ("grenade", "grenade"),
    ("sheep", "sheep"),
    ("banana", "banana"),
    ("holy", "hgrenade"),
    ("supersheep", "sprsheep"),
    ("homing", "hmissile"),
    ("cluster", "cluster"),
    ("shotgun", "shotgun"),
    ("dynamite", "dynamite"),
    ("mine", "mine"),
    ("airstrike", "airstrke"),
    ("rope", "rope"),
    ("teleport", "teleport"),
];

struct Loaded {
    frontend: Result<FrontendArt, String>,
    icons: BTreeMap<String, Rgba>,
    title_font: Option<FaceSource>,
}

#[derive(Clone)]
pub struct Texture {
    pub id: ui::TextureId,
    pub size: Vec2,
    _handle: Arc<ui::TextureHandle>,
}

#[derive(Default)]
pub struct MenuArt {
    source: Option<Arc<NativeDirectory>>,
    receiver: Option<mpsc::Receiver<Loaded>>,
    textures: BTreeMap<String, Texture>,
    title_font: Option<Arc<Face>>,
    pub message: Option<String>,
    loaded: bool,
}

impl MenuArt {
    /// Start deriving for a new data source; drop the previous art.
    pub fn set_source(&mut self, source: Option<Arc<NativeDirectory>>) {
        let same = match (&self.source, &source) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.source = source.clone();
        self.textures.clear();
        self.title_font = None;
        self.loaded = false;
        self.message = None;
        self.receiver = source.map(|source| {
            let (sender, receiver) = mpsc::channel();
            let _ = std::thread::Builder::new()
                .name("menu-art".into())
                .spawn(move || {
                    let _ = sender.send(load(source.as_ref()));
                });
            receiver
        });
    }

    /// Upload finished results. Call every frame.
    pub fn poll(&mut self, ctx: &ui::Context) {
        let Some(receiver) = &self.receiver else {
            return;
        };
        match receiver.try_recv() {
            Ok(loaded) => {
                self.receiver = None;
                self.loaded = true;
                match loaded.frontend {
                    Ok(art) => {
                        for (name, image) in art.images {
                            self.upload(ctx, &name, &image);
                        }
                    }
                    Err(error) => self.message = Some(error),
                }
                for (name, image) in loaded.icons {
                    self.upload(ctx, &format!("weapon-{name}"), &image);
                }
                self.title_font = loaded.title_font.map(|font| Arc::new(font.upload(ctx)));
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.receiver = None;
                self.loaded = true;
            }
        }
    }

    fn upload(&mut self, ctx: &ui::Context, name: &str, image: &Rgba) {
        let handle = ctx.load_texture(
            format!("menu-{name}"),
            ui::ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.pixels),
            ui::TextureOptions::LINEAR,
        );
        self.textures.insert(
            name.to_owned(),
            Texture {
                id: handle.id(),
                size: vec2(image.width as f32, image.height as f32),
                _handle: Arc::new(handle),
            },
        );
    }

    pub fn get(&self, name: &str) -> Option<&Texture> {
        self.textures.get(name)
    }

    /// The game's Medium font, once loaded (see `bitmap_text`).
    pub fn title_font(&self) -> Option<&Arc<Face>> {
        self.title_font.as_ref()
    }

    /// A nation's original flag cell: nations below 30 are cells of 394, the
    /// rest of 395. The menu draws vector flags (`flags`) and keeps these for
    /// nations without one.
    pub fn flag(&self, nation: usize) -> Option<(ui::TextureId, Rect)> {
        let (sheet, cell, cells) = if nation < 30 {
            (self.get("394")?, nation, 30.0)
        } else {
            (self.get("395")?, nation - 30, 22.0)
        };
        let width = 1.0 / cells;
        let _ = sheet.size;
        Some((
            sheet.id,
            Rect::from_min_max(
                pos2(cell as f32 * width, 0.0),
                pos2((cell as f32 + 1.0) * width, 1.0),
            ),
        ))
    }
}

fn load(source: &NativeDirectory) -> Loaded {
    let frontend = source
        .read("frontend.exe")
        .map_err(|error| error.to_string())
        .and_then(|data| derive(&data.bytes));
    let mut icons = BTreeMap::new();
    let mut title_font = None;
    if let Ok(gfx) = source.read("Data/Gfx/Gfx.dir")
        && let Ok(directory) = w2_formats::archive::Directory::parse(&gfx.bytes)
    {
        for (name, stem) in WEAPON_ICONS {
            if let Some(entry) = directory.get(&format!(r"data\icons\hi\{stem}.img"))
                && let Some(image) = decode_icon(entry.data)
            {
                icons.insert(name.to_owned(), image);
            }
        }
        title_font = FaceSource::decode(&directory);
    }
    Loaded {
        frontend,
        icons,
        title_font,
    }
}

/// An 8-bit IMG with its own palette; index 0 is transparent.
fn decode_icon(bytes: &[u8]) -> Option<Rgba> {
    use w2_formats::image::{ImageDepth, ImageRecord};
    let image = ImageRecord::parse(bytes).ok()?;
    let (width, height) = (usize::from(image.width), usize::from(image.height));
    let ImageDepth::Indexed8 = image.depth else {
        return None;
    };
    let triplets = image.palette.as_ref()?.rgb_triplets;
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..image.height {
        let row = image.row_at(y)?;
        for &index in row.get(..width)? {
            if index == 0 {
                pixels.extend_from_slice(&[0; 4]);
            } else {
                let at = usize::from(index - 1) * 3;
                let rgb = triplets.get(at..at + 3)?;
                pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
    }
    Rgba::new(width, height, pixels)
}
