//! A live Worms 2 battlefield behind the menus: a destructible island in one
//! of the player's level themes, idling worms, rolling waves and falling
//! debris, drawn at the game's own pixel scale (`prototypes/menu/js/diorama.js`).
//!
//! Art is decoded from the data folder on a background thread
//! (`menu_art::sprites`), uploaded once as nearest-sampled textures, and the
//! island is a CPU image re-uploaded only when an explosion bites into it.

mod draw;
mod scene;
#[cfg(test)]
mod tests;

use crate::menu_art::recipes::Rgba;
use crate::menu_art::sprites::{self, GfxArt, Sheet, ThemeArt, ThemeChoice};
use scene::Scene;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use w2_assets::NativeDirectory;
use w2_ui as ui;
use w2_ui::{TextureHandle, TextureOptions, Vec2};

/// The original's animation rate: 50 Hz.
const TICK: f64 = 0.02;
/// Cross-fade half: fade out, swap, fade in.
const FADE: f64 = 0.18;
/// Themes the menu boots into, whichever exist.
const BOOT_THEMES: [&str; 6] = [
    "cheese",
    "pirate",
    "snow",
    "hell",
    "construction",
    "medieval",
];

#[allow(dead_code)] // `strength` is for rumble, which the menu may scale by.
pub enum DioramaEvent {
    /// An explosion went off; `strength` is radius / 30 (a click is about
    /// 0.73, the battle-start blast 1.0), for rumble and sound.
    Boom { strength: f32 },
}

/// An uploaded image and its size in texels.
pub(super) struct Tex {
    pub handle: TextureHandle,
    pub size: (f32, f32),
}

impl Tex {
    fn upload(ctx: &ui::Context, name: &str, image: &Rgba, options: TextureOptions) -> Self {
        let colour =
            ui::ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.pixels);
        Self {
            handle: ctx.load_texture(name, colour, options),
            size: (image.width as f32, image.height as f32),
        }
    }

    fn sheet(ctx: &ui::Context, name: &str, sheet: &Sheet) -> Self {
        Self::upload(ctx, name, &sheet.atlas, TextureOptions::NEAREST)
    }
}

/// Worm and effect sheets, shared across themes.
pub(super) struct GfxTextures {
    pub anims: BTreeMap<&'static str, Tex>,
    pub fx: BTreeMap<&'static str, Tex>,
}

impl GfxTextures {
    fn upload(ctx: &ui::Context, gfx: &GfxArt) -> Self {
        let all = |sheets: &BTreeMap<&'static str, Sheet>| {
            sheets
                .iter()
                .map(|(&name, sheet)| (name, Tex::sheet(ctx, &format!("diorama {name}"), sheet)))
                .collect()
        };
        Self {
            anims: all(&gfx.anims),
            fx: all(&gfx.fx),
        }
    }
}

pub(super) struct ThemeTextures {
    pub sky: Option<Tex>,
    pub back: Option<Tex>,
    pub debris: Option<Tex>,
    pub waves: Option<Tex>,
    pub fill: Option<Tex>,
}

impl ThemeTextures {
    fn upload(ctx: &ui::Context, art: &ThemeArt) -> Self {
        let sheet =
            |name: &str, sheet: &Option<Sheet>| sheet.as_ref().map(|s| Tex::sheet(ctx, name, s));
        let repeat = TextureOptions {
            wrap_mode: ui::TextureWrapMode::Repeat,
            ..TextureOptions::NEAREST
        };
        Self {
            sky: art
                .sky
                .as_ref()
                .map(|i| Tex::upload(ctx, "diorama sky", i, TextureOptions::NEAREST)),
            back: sheet("diorama background", &art.back),
            debris: sheet("diorama debris", &art.debris),
            waves: sheet("diorama waves", &art.waves),
            fill: art
                .fill
                .as_ref()
                .map(|i| Tex::upload(ctx, "diorama water", i, repeat)),
        }
    }
}

/// The theme on show: its art, textures (uploaded at first paint) and scene.
struct Stage {
    art: ThemeArt,
    textures: Option<ThemeTextures>,
    scene: Scene,
    island: Option<Tex>,
}

struct Loaded {
    generation: u64,
    key: String,
    /// Present when this load also read `Gfx.dir`.
    gfx: Option<Arc<GfxArt>>,
    theme: Result<ThemeArt, String>,
}

/// The logical view the scene was last painted into.
#[derive(Clone, Copy, PartialEq)]
struct View {
    rect: ui::Rect,
    scale: f32,
}

pub struct Diorama {
    source: Option<Arc<NativeDirectory>>,
    themes: Vec<ThemeChoice>,
    /// Selected theme; the stage catches up after loading.
    wanted: Option<String>,
    generation: u64,
    loader: Option<Receiver<Loaded>>,
    /// A finished load waiting for the fade-out.
    pending: Option<Loaded>,
    gfx: Option<Arc<GfxArt>>,
    gfx_textures: Option<GfxTextures>,
    stage: Option<Stage>,
    /// Stage opacity, and whether it is fading out.
    opacity: f64,
    fading_out: bool,
    live: bool,
    look: (f64, f64),
    look_target: (f64, f64),
    /// Simulation clock (seconds), and the last paint's time.
    clock: Option<f64>,
    last_paint: Option<f64>,
    view: Option<View>,
    events: Vec<DioramaEvent>,
    error: Option<String>,
    rng: scene::Mulberry,
}

impl Default for Diorama {
    fn default() -> Self {
        Self::new()
    }
}

impl Diorama {
    pub fn new() -> Self {
        Self {
            source: None,
            themes: Vec::new(),
            wanted: None,
            generation: 0,
            loader: None,
            pending: None,
            gfx: None,
            gfx_textures: None,
            stage: None,
            opacity: 0.0,
            fading_out: false,
            live: true,
            look: (0.0, 0.0),
            look_target: (0.0, 0.0),
            clock: None,
            last_paint: None,
            view: None,
            events: Vec::new(),
            error: None,
            rng: scene::Mulberry::new(random_seed()),
        }
    }

    /// (Re)start loading for this data source on a background thread; `None`
    /// clears. Calling again with the same source does nothing.
    pub fn set_source(&mut self, source: Option<Arc<NativeDirectory>>) {
        let same = match (&self.source, &source) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let keep = self.wanted.take();
        self.source = source;
        self.generation += 1;
        self.loader = None;
        self.pending = None;
        self.gfx = None;
        self.gfx_textures = None;
        self.stage = None;
        self.opacity = 0.0;
        self.fading_out = false;
        self.error = None;
        self.themes = self
            .source
            .as_deref()
            .map(sprites::list_themes)
            .unwrap_or_default();
        let has = |key: &str| self.themes.iter().any(|t| t.key == key);
        let boot: Vec<&str> = BOOT_THEMES.iter().copied().filter(|&k| has(k)).collect();
        let pick = (self.rng.next() * boot.len() as f64) as usize;
        self.wanted = keep
            .filter(|key| has(key))
            .or_else(|| boot.get(pick).map(|&k| k.to_owned()))
            .or_else(|| self.themes.first().map(|t| t.key.clone()));
        if self.wanted.is_none() && self.source.is_some() {
            self.error = Some("no Data/LEVEL themes in the data folder".to_owned());
        }
        self.start_load();
    }

    #[allow(dead_code)] // Public interface for the menu screens.
    pub fn themes(&self) -> &[ThemeChoice] {
        &self.themes
    }

    #[allow(dead_code)] // Public interface for the menu screens.
    /// The selected theme key (the stage may still be loading it).
    pub fn theme(&self) -> Option<&str> {
        self.wanted.as_deref()
    }

    #[allow(dead_code)] // Public interface for the menu screens.
    /// Switch theme: fade out, load in the background, fade back in.
    pub fn set_theme(&mut self, key: &str) {
        if self.wanted.as_deref() == Some(key) || !self.themes.iter().any(|t| t.key == key) {
            return;
        }
        self.wanted = Some(key.to_owned());
        self.generation += 1;
        self.pending = None;
        self.fading_out = true;
        self.start_load();
    }

    /// When false, pause the simulation and draw only the plain gradient.
    pub fn set_live(&mut self, live: bool) {
        self.live = live;
    }

    /// Parallax target, -1..1 on each axis (pointer position over the view).
    pub fn set_look(&mut self, target: Vec2) {
        self.look_target = (
            f64::from(target.x.clamp(-1.0, 1.0)),
            f64::from(target.y.clamp(-1.0, 1.0)),
        );
    }

    /// Drop a bomb of `radius` logical pixels at a screen position. True if
    /// it removed any land.
    pub fn boom_at(&mut self, screen_pos: ui::Pos2, radius: f32) -> bool {
        let (Some(view), Some(stage)) = (self.view, self.stage.as_mut()) else {
            return false;
        };
        if !stage.scene.is_built() {
            return false;
        }
        let (ox, oy) = draw::island_offset(self.look);
        let scale = f64::from(view.scale);
        let x = f64::from(screen_pos.x - view.rect.min.x) / scale - ox;
        let y = f64::from(screen_pos.y - view.rect.min.y) / scale - oy;
        let hit = stage.scene.boom(x, y, f64::from(radius));
        self.events.push(DioramaEvent::Boom {
            strength: (radius / 30.0).clamp(0.0, 2.0),
        });
        hit
    }

    #[allow(dead_code)] // Public interface for the menu screens.
    /// The battle-start blast: radius 30 at a random 30–70% across, 45% down.
    pub fn boom_random(&mut self) {
        let Some(view) = self.view else {
            return;
        };
        let x = view.rect.min.x + view.rect.width() * (0.3 + self.rng.next() as f32 * 0.4);
        let y = view.rect.min.y + view.rect.height() * 0.45;
        self.boom_at(ui::pos2(x, y), 30.0);
    }

    pub fn take_events(&mut self) -> Vec<DioramaEvent> {
        std::mem::take(&mut self.events)
    }

    #[allow(dead_code)] // Public interface for the menu screens.
    /// The stage has art, textures and a built island.
    pub fn ready(&self) -> bool {
        self.gfx_textures.is_some()
            && self
                .stage
                .as_ref()
                .is_some_and(|s| s.textures.is_some() && s.island.is_some())
    }

    /// The last load failure, if the stage could not be shown.
    #[allow(dead_code)]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn start_load(&mut self) {
        self.loader = None;
        let (Some(source), Some(key)) = (self.source.clone(), self.wanted.clone()) else {
            return;
        };
        let Some(choice) = self.themes.iter().find(|t| t.key == key).cloned() else {
            return;
        };
        let generation = self.generation;
        let gfx = self.gfx.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("menu-diorama".to_owned())
            .spawn(move || {
                let (gfx, theme) = match gfx {
                    Some(_) => (None, Ok(())),
                    None => match GfxArt::load(source.as_ref()) {
                        Ok(gfx) => (Some(Arc::new(gfx)), Ok(())),
                        Err(error) => (None, Err(error)),
                    },
                };
                let theme = theme.and_then(|()| {
                    ThemeArt::load(source.as_ref(), &choice.folder, &choice.water_folder)
                });
                let _ = sender.send(Loaded {
                    generation,
                    key: choice.key,
                    gfx,
                    theme,
                });
            });
        match spawned {
            Ok(_) => self.loader = Some(receiver),
            Err(error) => self.error = Some(format!("could not start the diorama loader: {error}")),
        }
    }

    fn poll_loader(&mut self) {
        let Some(receiver) = &self.loader else {
            return;
        };
        match receiver.try_recv() {
            Ok(loaded) => {
                self.loader = None;
                if loaded.generation == self.generation {
                    self.pending = Some(loaded);
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.loader = None,
        }
    }

    /// Swap in a finished load once the old stage has faded out.
    fn install_pending(&mut self) {
        if self.stage.is_some() && self.opacity > 0.0 {
            return;
        }
        let Some(loaded) = self.pending.take() else {
            return;
        };
        if let Some(gfx) = loaded.gfx {
            self.gfx = Some(gfx);
            self.gfx_textures = None;
        }
        match loaded.theme {
            Ok(art) => {
                let seed = (self.rng.next() * 1e9) as u32;
                let scene = Scene::new(&art, seed);
                self.stage = Some(Stage {
                    art,
                    textures: None,
                    scene,
                    island: None,
                });
                self.error = None;
                self.clock = None;
            }
            Err(error) => {
                // Keep showing the previous theme, if any.
                self.error = Some(format!("{}: {error}", loaded.key));
                if self.stage.is_some() {
                    self.wanted = self.stage.as_ref().map(|s| s.art.key.clone());
                }
            }
        }
        self.fading_out = false;
    }

    pub fn paint(&mut self, ctx: &ui::Context, painter: &ui::Painter, rect: ui::Rect) {
        let painter = painter.with_clip_rect(rect);
        let now = ctx.input(|i| i.time);
        let dt = self
            .last_paint
            .map_or(0.0, |last| (now - last).clamp(0.0, 0.1));
        self.last_paint = Some(now);
        self.poll_loader();
        let target = if self.fading_out || self.stage.is_none() {
            0.0
        } else {
            1.0
        };
        let delta = dt / FADE;
        self.opacity = if target > self.opacity {
            (self.opacity + delta).min(target)
        } else {
            (self.opacity - delta).max(target)
        };
        self.install_pending();
        if self.loader.is_some() || self.pending.is_some() || (self.opacity - target).abs() > 0.0 {
            ctx.request_repaint();
        }
        let scale = (rect.height() / 480.0).round().max(1.0);
        self.view = Some(View { rect, scale });
        if !self.live || rect.width() < 1.0 || rect.height() < 1.0 {
            self.clock = Some(now);
            draw::fallback(&painter, rect, 1.0);
            return;
        }
        let (Some(gfx), Some(stage)) = (self.gfx.as_ref(), self.stage.as_mut()) else {
            draw::fallback(&painter, rect, 1.0);
            return;
        };
        let gfx_textures = self
            .gfx_textures
            .get_or_insert_with(|| GfxTextures::upload(ctx, gfx));
        let theme_textures = stage
            .textures
            .get_or_insert_with(|| ThemeTextures::upload(ctx, &stage.art));
        // Logical canvas: whole-pixel steps of roughly the original's 480 lines.
        let w = (rect.width() / scale).ceil() as usize;
        let h = (rect.height() / scale).ceil() as usize;
        if stage.scene.w != w || stage.scene.h != h {
            stage.scene.resize(w, h, &stage.art);
            stage.island = None;
        }
        // Fixed 50 Hz steps, at most 5 per frame; resync when far behind.
        let clock = self.clock.get_or_insert(now);
        let mut steps = (((now - *clock) / TICK).floor().max(0.0) as u32).min(5);
        *clock += f64::from(steps) * TICK;
        if now - *clock > 0.2 {
            *clock = now;
        }
        while steps > 0 {
            stage.scene.step(gfx);
            steps -= 1;
        }
        let ease = 1.0 - 0.94_f64.powf(dt * 60.0);
        self.look.0 += (self.look_target.0 - self.look.0) * ease;
        self.look.1 += (self.look_target.1 - self.look.1) * ease;
        if stage.scene.land_dirty || stage.island.is_none() {
            let land = &stage.scene.land;
            let image =
                ui::ColorImage::from_rgba_unmultiplied([land.width, land.height], &land.pixels);
            match &mut stage.island {
                Some(island) => island.handle.set(image, TextureOptions::NEAREST),
                None => {
                    stage.island = Some(Tex {
                        handle: ctx.load_texture("diorama island", image, TextureOptions::NEAREST),
                        size: (land.width as f32, land.height as f32),
                    })
                }
            }
            stage.scene.land_dirty = false;
        }
        let Some(island) = &stage.island else {
            return;
        };
        let mut batch = draw::Batch::new(rect.min, scale);
        draw::draw(
            &mut batch,
            &draw::Frame {
                scene: &stage.scene,
                gfx,
                gfx_tex: gfx_textures,
                theme: &stage.art,
                theme_tex: theme_textures,
                island,
                look: self.look,
            },
        );
        batch.finish(&painter);
        draw::fallback(&painter, rect, 1.0 - self.opacity as f32);
        ctx.request_repaint();
    }
}

fn random_seed() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    hasher.finish() as u32
}
