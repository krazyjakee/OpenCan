//! The terrain editor and browser on the modern kit, for Setup's terrain
//! (from Play) or the Library's (from the Workshop). Everything goes through
//! the original editor's retained state (`terrain_editor::menu_access`): its
//! document, history and brush, landscape codes, chooser cards, named library
//! and Use landscape.

use super::controls::{self, Entry, Scroll};
use super::*;
use crate::desktop::terrain_editor::menu_access::{MenuTerrain, terrain_point};
use crate::terrain_editor::Brush;
use focus::Kind;
use theme::{Fill, TextStyle};
use w2_terrain::{HEIGHT, TerrainKind, WIDTH};
use widgets::ButtonStyle;

mod browser;

/// Brush size the editor opens with (1–100).
const DEFAULT_SIZE: i32 = 30;
/// Keyboard and controller cursor step, in terrain pixels.
const CURSOR_STEP: i32 = 12;

/// What the Terrain screen remembers between frames.
pub(in crate::desktop) struct TerrainScreen {
    browser: Option<browser::Browser>,
    /// The left button erases instead of painting.
    erase: bool,
    square: bool,
    size: i32,
    /// The last terrain pixel of the mouse stroke in progress.
    stroke: Option<[i32; 2]>,
    /// Keyboard/controller painting: the canvas owns the directions.
    cursor: Option<[i32; 2]>,
    code: String,
    /// The editor's code last copied into the field.
    code_seen: String,
    drop: Option<(Picker, Scroll)>,
    /// The bitmap file dialog is open.
    picking: bool,
    /// A save of this name is running; toast when it lands.
    saving: Option<String>,
    /// The mission landscapes, kept between visits.
    missions: browser::Missions,
}

impl Default for TerrainScreen {
    fn default() -> Self {
        Self {
            browser: None,
            erase: false,
            square: false,
            size: DEFAULT_SIZE,
            stroke: None,
            cursor: None,
            code: String::new(),
            code_seen: String::new(),
            drop: None,
            picking: false,
            saving: None,
            missions: browser::Missions::default(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Picker {
    Theme,
    Water,
    Saved,
}

enum Act {
    Open(Picker),
    Kind(TerrainKind),
    LoadCode,
    New,
    Browse,
    Import,
    Save,
    Cancel,
    Use,
}

/// Brush size 1–100 → the editor's brush radius, 1–80 terrain pixels (the
/// original's largest 160-pixel brush).
fn brush_radius(size: i32) -> u16 {
    ((size.clamp(1, 100) * 80 + 50) / 100).max(1) as u16
}

/// The size after one step: multiples of five, never below one.
fn step_size(size: i32, step: i32) -> i32 {
    let next = if step > 0 {
        (size / 5 + 1) * 5
    } else {
        (size - 1) / 5 * 5
    };
    next.clamp(1, 100)
}

/// The largest 1920×696 rectangle centred in `area`.
fn fit_canvas(area: Rect) -> Rect {
    let scale = (area.width() / WIDTH as f32)
        .min(area.height() / HEIGHT as f32)
        .max(0.0);
    Rect::from_center_size(
        area.center(),
        vec2(WIDTH as f32 * scale, HEIGHT as f32 * scale),
    )
}

/// `Data/LEVEL/CHEESE` → `Cheese`.
fn resource_label(path: &str) -> String {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .trim_start_matches('-')
        .replace('_', " ");
    let mut chars = name.chars();
    chars
        .next()
        .map(|first| {
            first
                .to_uppercase()
                .chain(chars.flat_map(char::to_lowercase))
                .collect()
        })
        .unwrap_or_default()
}

fn kind_label(kind: TerrainKind) -> &'static str {
    if kind == TerrainKind::Cavern {
        "Cavern"
    } else {
        "Open"
    }
}

/// Lays rects out left to right along a row.
struct Row {
    x: f32,
    rect: Rect,
    gap: f32,
}

impl Row {
    fn new(rect: Rect, gap: f32) -> Self {
        Self {
            x: rect.left(),
            rect,
            gap,
        }
    }

    fn next(&mut self, width: f32) -> Rect {
        let rect = Rect::from_min_size(
            pos2(self.x, self.rect.top()),
            vec2(width, self.rect.height()),
        );
        self.x += width + self.gap;
        rect
    }

    /// The rest of the row, less `reserve` at its end.
    fn rest(&mut self, reserve: f32) -> Rect {
        self.next((self.rect.right() - reserve - self.x).max(0.0))
    }
}

/// A text field while the editor is live; under a layer, only its text (the
/// field would still take clicks through the layer).
fn field(kit: &mut Kit, id: Id, rect: Rect, text: &mut String, hint: &str, live: bool) {
    if live {
        kit.text_field(id, rect, text, hint, 32, false);
        return;
    }
    let rem = kit.rem;
    let painter = kit.painter();
    theme::rounded(
        &painter,
        rect,
        0.6 * rem,
        Fill::Solid(Color32::from_rgba_unmultiplied(255, 250, 240, 200)),
    );
    theme::text_in(
        &painter,
        rect.shrink2(vec2(0.7 * rem, 0.0)),
        vec2(0.0, 0.5),
        if text.is_empty() { hint } else { text },
        (rect.height() * 0.5).min(1.2 * rem),
        TextStyle::Plain(theme::INK),
    );
}

/// A wrapped status message, clipped to `rect`.
fn status_line(kit: &Kit, rect: Rect, text: &str) {
    let painter = kit.painter();
    let galley = painter.layout(
        text.to_owned(),
        theme::body(0.75 * kit.rem),
        theme::INK_SOFT,
        rect.width(),
    );
    painter
        .with_clip_rect(rect)
        .galley(rect.min, galley, theme::INK_SOFT);
}

impl DesktopShell {
    /// Whether the menu draws the terrain editor: Setup's from modern Play,
    /// the Library's from the Workshop.
    pub(in crate::desktop::menu) fn menu_terrain_owns(&self) -> bool {
        match self.shell.view() {
            View::Editor(EditorKind::Terrain) => self.menu_play_owns(),
            View::LibraryFeature(EditorKind::Terrain) => self.menu.workshop.away,
            _ => false,
        }
    }

    /// Show the open editor over the screen that opened it; `browse` starts
    /// on the browser (Play's preview).
    pub(in crate::desktop::menu) fn menu_terrain_enter(&mut self, now: f64, browse: bool) {
        let missions = std::mem::take(&mut self.menu.workshop.terrain.missions);
        self.menu.workshop.terrain = TerrainScreen {
            browser: browse.then(|| browser::Browser::new(now, true)),
            missions,
            ..TerrainScreen::default()
        };
        self.menu.request(Request::Go(Screen::Terrain));
    }

    pub(in crate::desktop::menu) fn menu_terrain(&mut self, kit: &mut Kit, area: Rect) {
        let ctx = kit.ui.ctx().clone();
        self.menu_terrain_maintain(&ctx);
        if !self.menu_terrain_owns() {
            return;
        }
        let rem = kit.rem;
        let id = Id::new("menu-terrain");
        let view = self.menu_terrain_state();
        self.terrain_screen_bitmap(kit);
        self.terrain_screen_saved(kit, &view);
        let screen = &mut self.menu.workshop.terrain;
        if view.code != screen.code_seen && !kit.nav.typing() {
            screen.code = view.code.clone();
            screen.code_seen = view.code.clone();
        }

        // Layout: controls on top, the canvas, tools, status and the footer.
        let inner = kit.panel(area, None, 47);
        let gap = 0.6 * rem;
        let caption_h = 1.1 * rem;
        let top = Rect::from_min_size(
            pos2(inner.left(), inner.top() + caption_h),
            vec2(inner.width(), 2.4 * rem),
        );
        let footer = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 2.6 * rem), inner.max);
        let status = Rect::from_min_max(
            pos2(inner.left(), footer.top() - 1.9 * rem),
            pos2(inner.right(), footer.top() - 0.4 * rem),
        );
        let tools = Rect::from_min_max(
            pos2(inner.left(), status.top() - 2.7 * rem),
            pos2(inner.right(), status.top() - 0.3 * rem),
        );
        let canvas = fit_canvas(Rect::from_min_max(
            pos2(inner.left(), top.bottom() + 0.8 * rem),
            pos2(inner.right(), tools.top() - 0.8 * rem),
        ));

        let screen = &mut self.menu.workshop.terrain;
        let layered = screen.browser.is_some() || screen.drop.is_some() || view.replace.is_some();
        // The right button erases on the canvas; its release is not Back.
        let stroking = screen.stroke.is_some();
        if !layered
            && kit.ui.input(|input| {
                input.pointer.secondary_clicked()
                    && (stroking
                        || input
                            .pointer
                            .interact_pos()
                            .is_some_and(|pos| canvas.contains(pos)))
            })
        {
            kit.nav.actions.back = false;
        }
        if layered || kit.device() == Device::Mouse {
            screen.cursor = None;
        }
        let drawing = screen.cursor.is_some();
        let live = !layered && !drawing;
        if !layered && std::mem::take(&mut kit.nav.actions.back) {
            kit.cue(Cue::Back);
            if drawing {
                self.menu.workshop.terrain.cursor = None;
            } else {
                // Cancel: the original Back drops unapplied edits.
                self.back();
                return;
            }
        }
        let busy = view.busy;
        let mut action = None;
        if live && kit.nav.live() && std::mem::take(&mut kit.nav.actions.menu) {
            action = Some(Act::Use);
        }

        // Theme, Water, Type, Code and Load code.
        let mut row = Row::new(top, gap);
        let theme_rect = row.next(10.5 * rem);
        let water_rect = row.next(9.0 * rem);
        let kind_rect = row.next(10.0 * rem);
        let code_rect = row.rest(8.5 * rem + gap);
        let load_rect = row.next(8.5 * rem);
        for (rect, caption) in [
            (theme_rect, "Theme"),
            (water_rect, "Water"),
            (kind_rect, "Type"),
            (code_rect, "Code"),
        ] {
            controls::caption(kit, pos2(rect.left(), rect.top() - caption_h), caption);
        }
        let theme_label = resource_label(&view.theme);
        let water_label = resource_label(&view.water);
        if controls::select_box(
            kit,
            id.with("theme"),
            theme_rect,
            "Theme",
            &theme_label,
            !busy,
        )
        .activated
        {
            action = Some(Act::Open(Picker::Theme));
        }
        if controls::select_box(
            kit,
            id.with("water"),
            water_rect,
            "Water",
            &water_label,
            !busy,
        )
        .activated
        {
            action = Some(Act::Open(Picker::Water));
        }
        let mut kind = usize::from(view.kind == TerrainKind::Cavern);
        if kit.segmented(
            id.with("kind"),
            kind_rect.shrink2(vec2(0.0, 0.1 * rem)),
            &["Open", "Cavern"],
            &mut kind,
        ) {
            action = Some(Act::Kind(if kind == 1 {
                TerrainKind::Cavern
            } else {
                TerrainKind::Open
            }));
        }
        field(
            kit,
            id.with("code"),
            code_rect,
            &mut self.menu.workshop.terrain.code,
            "Landscape code",
            live,
        );
        if kit
            .button(
                id.with("load"),
                load_rect,
                "Load code",
                ButtonStyle::Ghost,
                !busy,
            )
            .activated
        {
            action = Some(Act::LoadCode);
        }

        self.terrain_screen_canvas(kit, id.with("canvas"), canvas, &view, layered);

        // Tool, brush, size, New terrain, Browse and Import bitmap.
        let mut row = Row::new(tools, gap);
        let screen = &mut self.menu.workshop.terrain;
        let mut tool = usize::from(screen.erase);
        if kit.segmented(
            id.with("tool"),
            row.next(9.5 * rem),
            &["Paint", "Erase"],
            &mut tool,
        ) {
            screen.erase = tool == 1;
        }
        let mut shape = usize::from(screen.square);
        if kit.segmented(
            id.with("shape"),
            row.next(10.0 * rem),
            &["Circle", "Square"],
            &mut shape,
        ) {
            screen.square = shape == 1;
        }
        let size = screen.size;
        let step = kit.stepper(
            id.with("size"),
            row.next(13.0 * rem),
            "Size",
            &size.to_string(),
            true,
        );
        if step != 0 {
            self.menu.workshop.terrain.size = step_size(size, step);
        }
        for (key, width, label, act) in [
            ("new", 8.5, "New terrain", Act::New),
            ("browse", 7.5, "Browse…", Act::Browse),
            ("import", 10.0, "Import bitmap…", Act::Import),
        ] {
            if kit
                .button(
                    id.with(key),
                    row.next(width * rem),
                    label,
                    ButtonStyle::Ghost,
                    !busy,
                )
                .activated
            {
                action = Some(act);
            }
        }

        status_line(kit, status, &view.message);

        // Saved terrain, Name, Save … Cancel, Use terrain.
        let mut row = Row::new(footer, gap);
        let saved_rect = row.next(11.0 * rem);
        let saved_label = view
            .selected
            .clone()
            .unwrap_or_else(|| "Saved terrain…".to_owned());
        let has_saved = view.saved.as_ref().is_some_and(|saved| !saved.is_empty());
        if controls::select_box(
            kit,
            id.with("saved"),
            saved_rect,
            "Saved terrain",
            &saved_label,
            has_saved && !busy,
        )
        .activated
        {
            action = Some(Act::Open(Picker::Saved));
        }
        let name_caption = row.next(2.8 * rem);
        theme::text_in(
            &kit.painter(),
            name_caption,
            vec2(1.0, 0.5),
            "Name",
            0.85 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let name_rect = row.next(11.0 * rem);
        field(
            kit,
            id.with("name"),
            name_rect,
            self.menu_terrain_name(),
            "Terrain name",
            live,
        );
        let can_save = view.ready && view.saved.is_some() && !busy;
        if kit
            .button(
                id.with("save"),
                row.next(6.0 * rem),
                "Save",
                ButtonStyle::Ghost,
                can_save,
            )
            .activated
        {
            action = Some(Act::Save);
        }
        let use_rect =
            Rect::from_min_max(pos2(footer.right() - 9.5 * rem, footer.top()), footer.max);
        let cancel_rect = Rect::from_min_size(
            pos2(use_rect.left() - gap - 7.0 * rem, footer.top()),
            vec2(7.0 * rem, footer.height()),
        );
        if kit
            .button(
                id.with("cancel"),
                cancel_rect,
                "Cancel",
                ButtonStyle::Ghost,
                true,
            )
            .activated
        {
            action = Some(Act::Cancel);
        }
        if kit
            .button(
                id.with("use"),
                use_rect,
                "Use terrain",
                ButtonStyle::Primary,
                view.ready && !busy,
            )
            .activated
        {
            action = Some(Act::Use);
        }

        if let Some(action) = action
            && self.terrain_screen_act(kit, action)
        {
            return;
        }
        self.terrain_screen_picker(kit, id, [theme_rect, water_rect, saved_rect], &view);
        if let Some(name) = &view.replace {
            match controls::confirm(
                kit,
                id.with("replace"),
                "Replace saved terrain",
                &format!("Replace saved terrain “{name}”?"),
                &[
                    ("Replace", ButtonStyle::Danger),
                    ("Keep", ButtonStyle::Ghost),
                ],
                1,
            ) {
                Some(0) => self.menu_terrain_replace(true),
                Some(_) => {
                    self.menu_terrain_replace(false);
                    self.menu.workshop.terrain.saving = None;
                }
                None => {}
            }
        }
        self.menu.prompts = Some(if drawing {
            vec![
                (Action::Confirm, "Paint"),
                (Action::Alt, "Erase"),
                (Action::Back, "Done"),
            ]
        } else if layered {
            vec![(Action::Confirm, "Select"), (Action::Back, "Close")]
        } else {
            vec![
                (Action::Confirm, "Select"),
                (Action::Menu, "Use terrain"),
                (Action::Back, "Cancel"),
            ]
        });
        // The browser draws last, over everything (it sets its own prompts).
        self.terrain_screen_browser(kit, &view);
    }

    /// Carry out a control's action. True when the editor was left.
    fn terrain_screen_act(&mut self, kit: &mut Kit, action: Act) -> bool {
        let ctx = kit.ui.ctx().clone();
        let screen = &mut self.menu.workshop.terrain;
        let failed = match action {
            Act::Open(drop) => {
                kit.cue(Cue::Open);
                screen.drop = Some((drop, Scroll::default()));
                None
            }
            Act::Kind(kind) => self
                .menu_terrain_kind(kind)
                .err()
                .map(|error| ("Can't change the type", error)),
            Act::LoadCode => {
                let code = screen.code.trim().to_owned();
                self.menu_terrain_load_code(&code)
                    .err()
                    .map(|error| ("Can't load this code", error))
            }
            Act::New => self
                .menu_terrain_load_code("")
                .err()
                .map(|error| ("Can't make terrain", error)),
            Act::Browse => {
                kit.cue(Cue::Open);
                screen.browser = Some(browser::Browser::new(kit.anim.time, false));
                None
            }
            Act::Import => {
                ctx.send_viewport_cmd(ui::ViewportCommand::PickFile(ui::FilePickRequest {
                    title: "Import bitmap".to_owned(),
                    filter_name: "Monochrome bitmap".to_owned(),
                    extensions: vec!["bmp".to_owned(), "BMP".to_owned()],
                    directory: None,
                }));
                screen.picking = true;
                None
            }
            Act::Save => {
                let name = self.menu_terrain_name().trim().to_owned();
                match self.menu_terrain_save(&ctx) {
                    Ok(()) => {
                        self.menu.workshop.terrain.saving = Some(name);
                        None
                    }
                    Err(error) => Some(("Can't save", error)),
                }
            }
            Act::Cancel => {
                kit.cue(Cue::Back);
                self.back();
                return true;
            }
            Act::Use => {
                kit.cue(Cue::Confirm);
                self.menu_terrain_use(&ctx);
                None
            }
        };
        if let Some((title, error)) = failed {
            kit.cue(Cue::Denied);
            kit.toast(title, &error);
        }
        false
    }

    /// The canvas: the drawing or complete landscape, painted with the left
    /// button (right erases), or with a cursor from keyboard and controller.
    fn terrain_screen_canvas(
        &mut self,
        kit: &mut Kit,
        id: Id,
        rect: Rect,
        view: &MenuTerrain,
        layered: bool,
    ) {
        let rem = kit.rem;
        let screen = &self.menu.workshop.terrain;
        let radius = brush_radius(screen.size);
        let square = screen.square;
        let erase = screen.erase;
        let cursor = screen.cursor;
        let can_paint = view.ready && !view.busy && !layered;
        // While painting by cursor, the canvas is the only item: the
        // directions move the cursor instead of focus.
        let state = if cursor.is_some() {
            chrome::scoped(kit, |kit| kit.item(id, rect, Kind::Button, true))
        } else {
            kit.item(id, rect, Kind::Button, can_paint)
        };
        kit.describe(
            id,
            rect,
            ui::WidgetType::Image,
            "Terrain canvas. Left button paints, right button erases. Select to paint with the keyboard or controller.",
            view.ready,
        );
        if let Some(mut at) = cursor {
            if let Some(dir) = kit.nav.actions.dir.take() {
                let (dx, dy) = match dir {
                    focus::Dir::Up => (0, -CURSOR_STEP),
                    focus::Dir::Down => (0, CURSOR_STEP),
                    focus::Dir::Left => (-CURSOR_STEP, 0),
                    focus::Dir::Right => (CURSOR_STEP, 0),
                };
                at = [
                    (at[0] + dx).clamp(0, WIDTH as i32 - 1),
                    (at[1] + dy).clamp(0, HEIGHT as i32 - 1),
                ];
                self.menu.workshop.terrain.cursor = Some(at);
            }
            let alt = std::mem::take(&mut kit.nav.actions.alt);
            if can_paint && (state.activated || alt) {
                let brush = if alt || erase {
                    Brush::Erase
                } else {
                    Brush::Paint
                };
                self.menu_terrain_paint(at, at, radius, brush, square);
                self.menu_terrain_end_stroke();
                kit.cue(Cue::Adjust);
            }
        } else if state.activated && state.click_at.is_none() && can_paint {
            kit.cue(Cue::Open);
            self.menu.workshop.terrain.cursor = Some([WIDTH as i32 / 2, HEIGHT as i32 / 2]);
        }

        // Mouse strokes: one Undo step from press to release. Widgets only
        // capture the left button, so the right is followed from its press.
        let paint = kit
            .ui
            .interact(rect, id.with("paint"), ui::Sense::click_and_drag());
        let (pointer, right_down, right_pressed) = kit.ui.input(|input| {
            (
                input.pointer.interact_pos(),
                input.pointer.button_down(ui::PointerButton::Secondary),
                input.pointer.button_pressed(ui::PointerButton::Secondary),
            )
        });
        let stroking = self.menu.workshop.terrain.stroke.is_some();
        let right = right_down
            && (stroking || (right_pressed && pointer.is_some_and(|pos| rect.contains(pos))));
        let pressed = can_paint && (paint.is_pointer_button_down_on() || right);
        match pointer.filter(|_| pressed) {
            Some(pos) => {
                let point = terrain_point(rect, pos);
                let from = self.menu.workshop.terrain.stroke.unwrap_or(point);
                self.menu.workshop.terrain.stroke = Some(point);
                let brush = if right || erase {
                    Brush::Erase
                } else {
                    Brush::Paint
                };
                kit.nav.set_focus(id);
                self.menu_terrain_paint(from, point, radius, brush, square);
            }
            None => {
                if self.menu.workshop.terrain.stroke.take().is_some() {
                    self.menu_terrain_end_stroke();
                }
            }
        }

        let ctx = kit.ui.ctx().clone();
        let painter = kit.painter();
        let outline = theme::rounded_outline(rect, 0.4 * rem);
        theme::fill_outline(&painter, &outline, Fill::Solid(theme::SKY), 1.0);
        match self.menu_terrain_canvas(&ctx) {
            Some((texture, size)) => {
                painter.image(
                    texture,
                    theme::contain(rect, size),
                    theme::full_uv(),
                    Color32::WHITE,
                );
            }
            None if !view.busy => {
                theme::text_in(
                    &painter,
                    rect,
                    vec2(0.5, 0.5),
                    "Choose New terrain, Load code or Browse to begin.",
                    1.0 * rem,
                    TextStyle::Plain(theme::with_alpha(theme::WHITE, 0.75)),
                );
            }
            None => {}
        }
        if view.busy {
            theme::fill_outline(&painter, &outline, Fill::Solid(theme::dusk(0.45)), 1.0);
            let dots = ".".repeat(1 + (kit.anim.time * 3.0) as usize % 3);
            theme::text_in(
                &painter,
                rect,
                vec2(0.5, 0.5),
                &format!("Preparing terrain{dots}"),
                1.1 * rem,
                TextStyle::DisplayPlain(theme::WHITE),
            );
            ctx.request_repaint();
        }
        theme::stroke_outline(
            &painter,
            &outline,
            if state.focused { 3.0 } else { 2.0 },
            if state.focused {
                theme::CRIMSON
            } else {
                theme::INK_SOFT
            },
        );
        // The brush at the cursor, or under the mouse.
        let scale = rect.width() / WIDTH as f32;
        let at = match self.menu.workshop.terrain.cursor {
            Some(at) => Some(pos2(
                rect.left() + (at[0] as f32 + 0.5) * scale,
                rect.top() + (at[1] as f32 + 0.5) * scale,
            )),
            None => kit
                .ui
                .input(|input| input.pointer.hover_pos())
                .filter(|pos| can_paint && rect.contains(*pos)),
        };
        if let Some(at) = at {
            let r = f32::from(radius) * scale;
            let stroke = ui::Stroke::new(1.5, theme::WHITE);
            if square {
                theme::stroke_outline(
                    &painter,
                    &theme::rounded_outline(
                        Rect::from_center_size(at, vec2(2.0 * r, 2.0 * r)),
                        0.0,
                    ),
                    1.5,
                    theme::WHITE,
                );
            } else {
                painter.circle_stroke(at, r, stroke);
            }
        }
    }

    /// The open Theme, Water or Saved terrain list.
    fn terrain_screen_picker(
        &mut self,
        kit: &mut Kit,
        id: Id,
        anchors: [Rect; 3],
        view: &MenuTerrain,
    ) {
        let Some((drop, mut scroll)) = self.menu.workshop.terrain.drop.take() else {
            return;
        };
        let (anchor, values, current) = match drop {
            Picker::Theme => (
                anchors[0],
                self.menu_terrain_themes(),
                Some(view.theme.as_str()),
            ),
            Picker::Water => (
                anchors[1],
                self.menu_terrain_waters(),
                Some(view.water.as_str()),
            ),
            Picker::Saved => (
                anchors[2],
                view.saved.clone().unwrap_or_default(),
                view.selected.as_deref(),
            ),
        };
        let entries: Vec<Entry> = values
            .iter()
            .map(|value| Entry {
                label: if drop == Picker::Saved {
                    value.clone()
                } else {
                    resource_label(value)
                },
                enabled: true,
                selected: current.is_some_and(|current| current.eq_ignore_ascii_case(value)),
            })
            .collect();
        let list = id.with(("drop", drop as u8));
        match controls::dropdown(kit, list, anchor, &entries, &mut scroll, "") {
            None => self.menu.workshop.terrain.drop = Some((drop, scroll)),
            Some(None) => kit.cue(Cue::Back),
            Some(Some(index)) => {
                kit.cue(Cue::Confirm);
                let value = values[index].clone();
                let result = match drop {
                    Picker::Theme => self.menu_terrain_resources(Some(value), None),
                    Picker::Water => self.menu_terrain_resources(None, Some(value)),
                    Picker::Saved => {
                        self.menu_terrain_load_saved(value);
                        Ok(())
                    }
                };
                if let Err(error) = result {
                    kit.cue(Cue::Denied);
                    kit.toast("Not now", &error);
                }
            }
        }
    }

    /// The Import bitmap file dialog's answer.
    fn terrain_screen_bitmap(&mut self, kit: &mut Kit) {
        if !self.menu.workshop.terrain.picking {
            return;
        }
        match kit.ui.input(|input| input.file_dialog.clone()) {
            None => kit
                .ui
                .ctx()
                .request_repaint_after(std::time::Duration::from_millis(100)),
            Some(ui::FileDialogResult::Chosen(path)) => {
                self.menu.workshop.terrain.picking = false;
                if let Err(error) = self.menu_terrain_import_bitmap(&path) {
                    kit.cue(Cue::Denied);
                    kit.toast("Can't import this bitmap", &error);
                }
            }
            Some(_) => self.menu.workshop.terrain.picking = false,
        }
    }

    /// A finished save: celebrate, or say why it did not happen.
    fn terrain_screen_saved(&mut self, kit: &mut Kit, view: &MenuTerrain) {
        if view.busy || view.naming || view.replace.is_some() {
            return;
        }
        let Some(name) = self.menu.workshop.terrain.saving.take() else {
            return;
        };
        let saved = view
            .saved
            .as_ref()
            .is_some_and(|saved| saved.iter().any(|entry| entry.eq_ignore_ascii_case(&name)));
        if saved && !view.unsaved {
            kit.cue(Cue::Pop);
            kit.toast("Terrain saved", &name);
        } else {
            kit.cue(Cue::Denied);
            kit.toast("Can't save", &view.message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brush_sizes_map_onto_the_editor_radius() {
        assert_eq!(brush_radius(1), 1);
        assert_eq!(brush_radius(100), 80);
        assert_eq!(brush_radius(0), 1);
        assert_eq!(brush_radius(500), 80);
        assert_eq!(step_size(1, 1), 5);
        assert_eq!(step_size(30, -1), 25);
        assert_eq!(step_size(5, -1), 1);
        assert_eq!(step_size(100, 1), 100);
    }

    #[test]
    fn canvas_corners_are_the_terrain_corners() {
        let canvas = fit_canvas(Rect::from_min_size(pos2(10.0, 20.0), vec2(1000.0, 1000.0)));
        assert!((canvas.width() / canvas.height() - WIDTH as f32 / HEIGHT as f32).abs() < 1e-3);
        assert!((canvas.width() - 1000.0).abs() < 0.01);
        assert_eq!(terrain_point(canvas, canvas.min), [0, 0]);
        assert_eq!(
            terrain_point(canvas, canvas.max),
            [WIDTH as i32 - 1, HEIGHT as i32 - 1]
        );
        let middle = canvas.center() + vec2(0.1, 0.1);
        assert_eq!(
            terrain_point(canvas, middle),
            [WIDTH as i32 / 2, HEIGHT as i32 / 2]
        );
    }
}
