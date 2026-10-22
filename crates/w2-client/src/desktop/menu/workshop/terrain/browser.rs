//! The terrain browser: a huge modal of whole-map previews in Random (the
//! original chooser's current terrain and its variations), Classic (the five
//! original starting landscapes) and Missions (the 45 mission landscapes).

use super::*;
use crate::desktop::terrain_editor::menu_access::{MissionTerrain, mission_terrains};
use std::sync::{Arc, mpsc};

const TABS: [&str; 3] = ["Random", "Classic", "Missions"];

/// The open browser.
/// A tile being prepared: (tab, tile) and the landscape it replaces.
type Waiting = (usize, usize, Option<Arc<[u8]>>);
/// A preview texture and its size, per tile; `None` until drawn.
type Previews = Vec<Option<(ui::TextureHandle, Vec2)>>;

pub(super) struct Browser {
    tab: usize,
    opened: f64,
    /// Opened from Play's preview: a choice is used for Setup at once, and
    /// Back returns to Play.
    from_play: bool,
    /// The tile being prepared (tab, tile) and the landscape it replaces.
    waiting: Option<Waiting>,
    /// The chosen terrain is being adopted for Setup.
    applying: Option<(usize, usize)>,
    /// The chooser cards were asked for this visit.
    asked: bool,
    /// Classic previews, for one set of original choices.
    classic: Option<([u8; 32], Previews)>,
}

impl Browser {
    pub fn new(opened: f64, from_play: bool) -> Self {
        Self {
            tab: 0,
            opened,
            from_play,
            waiting: None,
            applying: None,
            asked: false,
            classic: None,
        }
    }
}

/// The mission landscapes, read once per data folder on their own thread.
#[derive(Default)]
pub(super) struct Missions {
    started: bool,
    source: Option<usize>,
    receiver: Option<mpsc::Receiver<Result<MissionTerrain, String>>>,
    entries: Vec<(MissionTerrain, Option<(ui::TextureHandle, Vec2)>)>,
    /// The first mission that could not be read.
    error: Option<String>,
    scroll: Scroll,
}

enum Art {
    Texture(ui::TextureId, Vec2),
    Picture(&'static str),
    Blank,
}

struct Tile {
    art: Art,
    label: String,
    sub: String,
    current: bool,
    enabled: bool,
}

enum Outcome {
    Keep,
    Close,
    /// Back from Play's browser: leave the editor.
    Leave,
}

impl DesktopShell {
    pub(super) fn terrain_screen_browser(&mut self, kit: &mut Kit, view: &MenuTerrain) {
        let Some(mut browser) = self.menu.workshop.terrain.browser.take() else {
            return;
        };
        self.menu.prompts = Some(vec![
            (Action::TabNext, "Group"),
            (Action::Confirm, "Choose"),
            (Action::Back, "Close"),
        ]);
        match self.terrain_screen_browser_draw(kit, &mut browser, view) {
            Outcome::Keep => self.menu.workshop.terrain.browser = Some(browser),
            Outcome::Close => {}
            Outcome::Leave => self.back(),
        }
    }

    fn terrain_screen_browser_draw(
        &mut self,
        kit: &mut Kit,
        browser: &mut Browser,
        view: &MenuTerrain,
    ) -> Outcome {
        let rem = kit.rem;
        let ctx = kit.ui.ctx().clone();
        let id = Id::new("menu-terrain-browser");

        // A chosen terrain finished preparing: use it, or say why not.
        if let Some((tab, tile, before)) = &browser.waiting
            && !view.busy
        {
            let landed = view.complete
                && self.menu_terrain_landscape().is_some_and(|now| {
                    before
                        .as_ref()
                        .is_none_or(|before| !Arc::ptr_eq(before, &now))
                });
            let chosen = (*tab, *tile);
            browser.waiting = None;
            if !landed {
                kit.cue(Cue::Denied);
                kit.toast("Can't use this terrain", &view.message);
            } else if browser.from_play {
                self.menu_terrain_use(&ctx);
                browser.applying = Some(chosen);
                return Outcome::Keep;
            } else {
                kit.cue(Cue::Pop);
                return Outcome::Close;
            }
        }
        // Adoption ends by returning to Play; still here and idle, it failed.
        if browser.applying.is_some() && !view.busy {
            browser.applying = None;
            kit.cue(Cue::Denied);
            kit.toast("Can't use this terrain", &view.message);
        }
        if std::mem::take(&mut kit.nav.actions.back) {
            kit.cue(Cue::Back);
            return if browser.from_play {
                Outcome::Leave
            } else {
                Outcome::Close
            };
        }

        let screen = ctx.content_rect();
        let inner = kit.modal_box(
            screen,
            vec2(screen.width(), screen.height()),
            "Choose terrain",
            None,
            browser.opened,
        );
        let grid = Rect::from_min_max(
            pos2(inner.left(), inner.top() + 4.4 * rem),
            pos2(inner.right(), inner.bottom() - 2.2 * rem),
        );
        let status = Rect::from_min_max(pos2(inner.left(), grid.bottom() + 0.6 * rem), inner.max);
        chrome::scoped(kit, |kit| {
            let mut tab = browser.tab;
            if kit.tabs(
                id.with("tabs"),
                pos2(inner.center().x, inner.top()),
                &TABS,
                &mut tab,
            ) {
                browser.tab = tab;
            }
            let tiles = match browser.tab {
                0 => self.terrain_screen_random(&ctx, browser, view),
                1 => self.terrain_screen_classic(&ctx, browser, view),
                _ => self.terrain_screen_missions(&ctx, view),
            };
            let note = if browser.tab == 2 && !view.busy {
                self.terrain_screen_missions_note()
            } else {
                None
            };
            if let Some(note) = note {
                status_line(kit, status, &note);
            } else if view.busy || (browser.tab < 2 && tiles.len() == 1) {
                status_line(kit, status, &view.message);
            }
            let preparing = browser
                .waiting
                .as_ref()
                .map(|(tab, tile, _)| (*tab, *tile))
                .or(browser.applying)
                .filter(|(tab, _)| *tab == browser.tab)
                .map(|(_, tile)| tile);
            let chosen = if browser.tab == 2 {
                let mut scroll = self.menu.workshop.terrain.missions.scroll;
                let chosen = scrolling_grid(kit, id.with(2), grid, &tiles, preparing, &mut scroll);
                self.menu.workshop.terrain.missions.scroll = scroll;
                chosen
            } else {
                terrain_grid(kit, id.with(browser.tab), grid, &tiles, preparing)
            };
            match chosen {
                Some(tile) => self.terrain_screen_choose(kit, browser, view, tile),
                None => Outcome::Keep,
            }
        })
    }

    /// Draw your own, then the chooser's five cards (the first is current).
    fn terrain_screen_random(
        &mut self,
        ctx: &ui::Context,
        browser: &mut Browser,
        view: &MenuTerrain,
    ) -> Vec<Tile> {
        let mut tiles = vec![Tile {
            art: Art::Picture("238"),
            label: "Draw your own".to_owned(),
            sub: "Opens the terrain editor".to_owned(),
            current: false,
            enabled: true,
        }];
        match self.menu_terrain_family(ctx) {
            Some(cards) => {
                tiles.extend(cards.into_iter().enumerate().map(|(index, card)| {
                    Tile {
                        art: card
                            .texture
                            .map_or(Art::Blank, |(id, size)| Art::Texture(id, size)),
                        label: card.label.unwrap_or_else(|| {
                            if index == 0 {
                                "Current terrain".to_owned()
                            } else {
                                format!("Variation {index}")
                            }
                        }),
                        sub: if card.drawn {
                            format!("{} · drawn", kind_label(card.kind))
                        } else {
                            format!("{} · {}", kind_label(card.kind), card.code)
                        },
                        current: index == 0,
                        enabled: !view.busy,
                    }
                }));
            }
            None if !view.busy && !browser.asked => {
                browser.asked = true;
                self.menu_terrain_load_family();
            }
            None => {}
        }
        tiles
    }

    /// The five original starting landscapes, or a tile to load them.
    fn terrain_screen_classic(
        &mut self,
        ctx: &ui::Context,
        browser: &mut Browser,
        view: &MenuTerrain,
    ) -> Vec<Tile> {
        let Some((identity, choices)) = self.menu_terrain_classic() else {
            return vec![Tile {
                art: Art::Picture("239"),
                label: "Load the classic terrains".to_owned(),
                sub: "Also resets the random choices".to_owned(),
                current: false,
                enabled: !view.busy,
            }];
        };
        if browser
            .classic
            .as_ref()
            .is_none_or(|(seen, _)| *seen != identity)
        {
            let max_side = ctx.input(|input| input.max_texture_side);
            let textures = choices
                .iter()
                .enumerate()
                .map(|(index, choice)| {
                    let image = choice.preview.image.as_ref()?;
                    let size = [usize::from(image.width), usize::from(image.height)];
                    if size.contains(&0)
                        || size.iter().any(|side| *side > max_side)
                        || image.rgba.len() != size[0] * size[1] * 4
                    {
                        return None;
                    }
                    let texture = ctx.load_texture(
                        format!("menu-terrain-classic-{index}"),
                        ui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
                        ui::TextureOptions::NEAREST,
                    );
                    Some((texture, vec2(size[0] as f32, size[1] as f32)))
                })
                .collect();
            browser.classic = Some((identity, textures));
        }
        let textures = browser
            .classic
            .as_ref()
            .map(|(_, textures)| textures.as_slice())
            .unwrap_or_default();
        choices
            .iter()
            .enumerate()
            .map(|(index, choice)| {
                let card = Self::menu_terrain_classic_card(choice);
                Tile {
                    art: match textures.get(index) {
                        Some(Some((texture, size))) => Art::Texture(texture.id(), *size),
                        _ => Art::Blank,
                    },
                    label: card
                        .label
                        .unwrap_or_else(|| format!("Classic terrain {}", index + 1)),
                    sub: format!("{} · {}", kind_label(card.kind), card.code),
                    current: false,
                    enabled: !view.busy,
                }
            })
            .collect()
    }

    /// The mission landscapes read so far; reading starts on first view.
    fn terrain_screen_missions(&mut self, ctx: &ui::Context, view: &MenuTerrain) -> Vec<Tile> {
        let source = self.source.clone();
        let key = source.as_ref().map(|source| Arc::as_ptr(source) as usize);
        let missions = &mut self.menu.workshop.terrain.missions;
        if !missions.started || missions.source != key {
            *missions = Missions {
                started: true,
                source: key,
                receiver: source.map(mission_terrains),
                ..Missions::default()
            };
        }
        if let Some(receiver) = &missions.receiver {
            loop {
                match receiver.try_recv() {
                    Ok(Ok(mut terrain)) => {
                        let texture = terrain.preview.take().map(|(size, rgba)| {
                            let texture = ctx.load_texture(
                                format!("menu-terrain-mission-{}", terrain.mission),
                                ui::ColorImage::from_rgba_unmultiplied(size, &rgba),
                                ui::TextureOptions::NEAREST,
                            );
                            (texture, vec2(size[0] as f32, size[1] as f32))
                        });
                        missions.entries.push((terrain, texture));
                    }
                    Ok(Err(error)) => {
                        missions.error.get_or_insert(error);
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint_after(std::time::Duration::from_millis(50));
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        missions.receiver = None;
                        break;
                    }
                }
            }
        }
        missions
            .entries
            .iter()
            .map(|(terrain, texture)| {
                let kind = if terrain.request.generation.shape_seed & 1 == 1 {
                    TerrainKind::Cavern
                } else {
                    TerrainKind::Open
                };
                Tile {
                    art: texture.as_ref().map_or(Art::Blank, |(texture, size)| {
                        Art::Texture(texture.id(), *size)
                    }),
                    label: format!("Mission {}", terrain.mission),
                    sub: if terrain.request.drawing.is_some() {
                        format!("{} · drawn", kind_label(kind))
                    } else {
                        kind_label(kind).to_owned()
                    },
                    current: false,
                    enabled: !view.busy,
                }
            })
            .collect()
    }

    /// Why the Missions grid is empty or still filling.
    fn terrain_screen_missions_note(&self) -> Option<String> {
        let missions = &self.menu.workshop.terrain.missions;
        if missions.source.is_none() {
            Some("Choose original data in Settings to see the mission landscapes.".to_owned())
        } else if missions.receiver.is_some() {
            Some(format!(
                "Reading mission landscapes… {} of {}",
                missions.entries.len(),
                crate::missions::MISSION_COUNT
            ))
        } else if missions.entries.is_empty() {
            missions.error.clone()
        } else {
            None
        }
    }

    fn terrain_screen_choose(
        &mut self,
        kit: &mut Kit,
        browser: &mut Browser,
        view: &MenuTerrain,
        tile: usize,
    ) -> Outcome {
        let ctx = kit.ui.ctx().clone();
        let classic = self.menu_terrain_classic().is_some();
        let before = self.menu_terrain_landscape();
        let result = match (browser.tab, tile) {
            // Draw your own: the editor itself.
            (0, 0) => {
                kit.cue(Cue::Confirm);
                return Outcome::Close;
            }
            // The current terrain, already complete: nothing to prepare.
            (0, 1) if view.complete => {
                kit.cue(Cue::Confirm);
                if !browser.from_play {
                    return Outcome::Close;
                }
                self.menu_terrain_use(&ctx);
                browser.applying = Some((0, 1));
                return Outcome::Keep;
            }
            (0, tile) => self.menu_terrain_choose(tile - 1),
            (1, tile) if classic => self.menu_terrain_choose_classic(tile),
            (1, _) => {
                kit.cue(Cue::Confirm);
                self.menu_terrain_load_classic();
                return Outcome::Keep;
            }
            (2, tile) => {
                let entries = std::mem::take(&mut self.menu.workshop.terrain.missions.entries);
                let result = match entries.get(tile) {
                    Some((terrain, _)) => self.menu_terrain_choose_mission(terrain),
                    None => Ok(()),
                };
                self.menu.workshop.terrain.missions.entries = entries;
                result
            }
            _ => return Outcome::Keep,
        };
        match result {
            Ok(()) => {
                kit.cue(Cue::Confirm);
                browser.waiting = Some((browser.tab, tile, before));
            }
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("Can't use this terrain", &error);
            }
        }
        Outcome::Keep
    }
}

/// Many tiles, five to a row across `grid`, scrolling. Returns the chosen one.
fn scrolling_grid(
    kit: &mut Kit,
    id: Id,
    grid: Rect,
    tiles: &[Tile],
    preparing: Option<usize>,
    scroll: &mut Scroll,
) -> Option<usize> {
    let rem = kit.rem;
    let gap = 0.8 * rem;
    let columns = 5;
    let view = Rect::from_min_max(grid.min, pos2(grid.right() - 0.9 * rem, grid.bottom()));
    let width = (view.width() - gap * (columns - 1) as f32) / columns as f32;
    let height = width * HEIGHT as f32 / WIDTH as f32 + 3.0 * rem;
    let rows = tiles.len().div_ceil(columns);
    let content = (rows as f32 * (height + gap) - gap).max(0.0);
    let offset = scroll.begin(kit, view);
    let chosen = controls::clipped(kit, view, |kit| {
        let mut chosen = None;
        for (index, tile) in tiles.iter().enumerate() {
            let (row, column) = (index / columns, index % columns);
            let rect = Rect::from_min_size(
                view.min
                    + vec2(
                        column as f32 * (width + gap),
                        row as f32 * (height + gap) - offset,
                    ),
                vec2(width, height),
            );
            let item = id.with(index);
            if terrain_tile(kit, item, rect, tile, preparing == Some(index)) {
                chosen = Some(index);
            }
            // Keyboard and controller focus scrolls its tile into view.
            if kit.nav.focused() == Some(item) && kit.device() != Device::Mouse {
                scroll.reveal(kit, view, rect);
            }
        }
        chosen
    });
    scroll.end(kit, view, content);
    chosen
}

/// Tiles three to a row, as large as `grid` allows. Returns the chosen one.
fn terrain_grid(
    kit: &mut Kit,
    id: Id,
    grid: Rect,
    tiles: &[Tile],
    preparing: Option<usize>,
) -> Option<usize> {
    if tiles.is_empty() {
        return None;
    }
    let rem = kit.rem;
    let gap = 1.0 * rem;
    let label_h = 3.0 * rem;
    let columns = 3;
    let rows = tiles.len().div_ceil(columns);
    let art_ratio = HEIGHT as f32 / WIDTH as f32;
    let by_width = (grid.width() - gap * (columns - 1) as f32) / columns as f32;
    let by_height =
        ((grid.height() - gap * (rows - 1) as f32) / rows as f32 - label_h).max(0.0) / art_ratio;
    let width = by_width.min(by_height).max(4.0 * rem);
    let height = width * art_ratio + label_h;
    let block = vec2(
        width * columns as f32 + gap * (columns - 1) as f32,
        height * rows as f32 + gap * (rows - 1) as f32,
    );
    let origin = pos2(
        grid.center().x - block.x / 2.0,
        grid.top() + ((grid.height() - block.y) / 2.0).max(0.0),
    );
    if let Some(current) = tiles.iter().position(|tile| tile.current) {
        kit.nav.prefer(id.with(current));
    }
    let mut chosen = None;
    for (index, tile) in tiles.iter().enumerate() {
        let (row, column) = (index / columns, index % columns);
        let rect = Rect::from_min_size(
            origin + vec2(column as f32 * (width + gap), row as f32 * (height + gap)),
            vec2(width, height),
        );
        if terrain_tile(kit, id.with(index), rect, tile, preparing == Some(index)) {
            chosen = Some(index);
        }
    }
    chosen
}

/// One whole-map preview with its name. True when activated.
fn terrain_tile(kit: &mut Kit, id: Id, rect: Rect, tile: &Tile, preparing: bool) -> bool {
    let rem = kit.rem;
    let state = kit.item(id, rect, Kind::Button, tile.enabled);
    kit.describe(
        id,
        rect,
        ui::WidgetType::Button,
        &format!("{}. {}", tile.label, tile.sub),
        tile.enabled,
    );
    let pop = kit.anim.focus(id, state.focused);
    let r = theme::scaled(rect, 1.0 + 0.03 * pop);
    let painter = kit.painter();
    theme::rounded(
        &painter,
        r,
        0.7 * rem,
        Fill::Solid(theme::ink(0.08 + 0.06 * pop.clamp(0.0, 1.0))),
    );
    let art_width = r.width() - 0.8 * rem;
    let art = Rect::from_min_size(
        r.min + vec2(0.4 * rem, 0.4 * rem),
        vec2(art_width, art_width * HEIGHT as f32 / WIDTH as f32),
    );
    theme::rounded(&painter, art, 0.4 * rem, Fill::Solid(theme::SKY));
    match tile.art {
        Art::Texture(texture, size) => {
            painter.image(
                texture,
                theme::contain(art, size),
                theme::full_uv(),
                Color32::WHITE,
            );
        }
        Art::Picture(name) => {
            kit.image(name, art.shrink(0.5 * rem), 0.0, Color32::WHITE);
        }
        Art::Blank => {}
    }
    if preparing {
        theme::rounded(&painter, art, 0.4 * rem, Fill::Solid(theme::dusk(0.55)));
        theme::text_in(
            &painter,
            art,
            vec2(0.5, 0.5),
            "Preparing…",
            1.0 * rem,
            TextStyle::DisplayPlain(theme::WHITE),
        );
        painter.ctx().request_repaint();
    }
    if tile.current {
        let badge = Rect::from_min_size(
            art.min + vec2(0.4 * rem, 0.4 * rem),
            vec2(5.0 * rem, 1.4 * rem),
        );
        theme::rounded(&painter, badge, 0.7 * rem, Fill::Solid(theme::CRIMSON));
        theme::text_in(
            &painter,
            badge,
            vec2(0.5, 0.5),
            "Current",
            0.75 * rem,
            TextStyle::DisplayPlain(theme::WHITE),
        );
    }
    let colour = if tile.enabled {
        theme::INK
    } else {
        theme::ink(0.45)
    };
    let label = Rect::from_min_max(
        pos2(art.left(), art.bottom() + 0.3 * rem),
        pos2(art.right(), art.bottom() + 1.6 * rem),
    );
    let size = theme::fit_size(
        painter.ctx(),
        &tile.label,
        1.0 * rem,
        label.width(),
        TextStyle::DisplayPlain(colour),
    );
    theme::text_in(
        &painter,
        label,
        vec2(0.0, 0.5),
        &tile.label,
        size,
        TextStyle::DisplayPlain(colour),
    );
    theme::text_in(
        &painter,
        label.translate(vec2(0.0, 1.2 * rem)),
        vec2(0.0, 0.5),
        &tile.sub,
        0.75 * rem,
        TextStyle::Plain(theme::INK_SOFT),
    );
    let outline = theme::rounded_outline(r, 0.7 * rem);
    if tile.current {
        theme::stroke_outline(&painter, &outline, 3.0, theme::CRIMSON);
    }
    if state.focused {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(r.expand(3.0), 0.8 * rem),
            2.5,
            theme::GOLD,
        );
    }
    state.activated
}
