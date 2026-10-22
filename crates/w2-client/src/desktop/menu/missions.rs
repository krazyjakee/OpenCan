//! The 45 missions: tiers, trail, briefing and passwords.
//!
//! The screen draws over the same mission owner as the original 2141 page
//! (`desktop/missions.rs`): it opens the owner in the shell's Play view,
//! reads its saved progress and team library, changes its selection,
//! prepares through its worker job and starts through its checked factory.

use std::collections::HashMap;
use std::sync::Arc;

use w2_assets::AssetSource;
use w2_formats::mission_descriptor::MissionDescriptor;

use super::*;
use crate::desktop::missions::MissionLaunch;
use crate::missions::{MissionId, MissionMember, MissionTrack};
use focus::Kind;
use theme::{Fill, TextStyle};
use widgets::ButtonStyle;

const TIERS: [&str; 3] = ["Beginner", "Medium", "Expert"];

/// Seconds a mission stays selected before its landscape is prepared.
const PREPARE_DWELL: f64 = 0.35;

/// Width of a cached landscape preview, in pixels.
const PREVIEW_WIDTH: usize = 640;

/// What the Missions screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct MissionsState {
    /// This visit opened the mission owner.
    opened: bool,
    /// The selection moved to the saved resume point after loading.
    synced: bool,
    /// Missions unlocked by password this session (bit n-1).
    unlocked: u64,
    /// Briefing values from each MISSION.DAT, for one game-data folder.
    descriptors: Option<(usize, Vec<Option<[i32; 16]>>)>,
    /// Landscape previews of prepared missions, for one game-data folder.
    previews: HashMap<u8, ui::TextureHandle>,
    preview_source: usize,
    /// Missions whose landscape this visit already asked for (bit n-1).
    asked: u64,
    /// When the current selection was made.
    selected_at: f64,
    last_selected: u8,
    launch: Option<(u8, MissionLaunch)>,
    password: Option<PasswordModal>,
    notice: Option<String>,
    last_load: f64,
}

struct PasswordModal {
    opened: f64,
    text: String,
    shake: Option<f64>,
}

fn node_id(mission: u8) -> Id {
    Id::new(("menu-mission-node", mission))
}

fn bit(mission: u8) -> u64 {
    1_u64 << (mission - 1)
}

/// The tier (0..3) holding a mission.
fn tier_of(mission: u8) -> usize {
    usize::from(mission.clamp(1, 45) - 1) / 15
}

fn track(tier: usize) -> MissionTrack {
    MissionTrack::ALL[tier.min(2)]
}

/// Whether a mission can be started without a password: the first of each
/// track (the client's track choice selects these), anything already won,
/// the mission after a win (its password was shown), the saved resume
/// point, and missions unlocked by password this session.
fn playable(mission: u8, completed: impl Fn(u8) -> bool, resume: u8, unlocked: u64) -> bool {
    MissionTrack::ALL
        .iter()
        .any(|track| track.first().value() == mission)
        || completed(mission)
        || (mission > 1 && completed(mission - 1))
        || resume == mission
        || unlocked & bit(mission) != 0
}

/// Node centres along the serpentine trail, in percent of the trail box:
/// three rows of five, alternate rows running backwards.
fn trail_points() -> [(f32, f32); 15] {
    std::array::from_fn(|i| {
        let row = i / 5;
        let col = if row % 2 == 1 { 4 - i % 5 } else { i % 5 };
        let lift = if col % 2 == 1 { 6.0 } else { -6.0 };
        (10.0 + col as f32 * 20.0, 16.0 + row as f32 * 33.0 + lift)
    })
}

fn worms(count: i32) -> String {
    if count == 1 {
        "1 worm".to_owned()
    } else {
        format!("{count} worms")
    }
}

/// The briefing's stat rows from a mission descriptor.
fn briefing_rows(values: Option<&[i32; 16]>) -> [(&'static str, String); 4] {
    match values {
        Some(v) => [
            ("Turn time", format!("{} s", v[1])),
            ("Round time", format!("{} min", v[0])),
            ("Your team", format!("{} · {} energy", worms(v[6]), v[8])),
            (
                "Computer team",
                format!("{} · {} energy", worms(v[7]), v[9]),
            ),
        ],
        None => [
            ("Turn time", "—".to_owned()),
            ("Round time", "—".to_owned()),
            ("Your team", "—".to_owned()),
            ("Computer team", "—".to_owned()),
        ],
    }
}

/// Nearest-neighbour downscale of tightly packed RGBA to at most `width`
/// pixels across (terrain stays crisp, as the prototype's pixelated canvas).
fn downscale(source: &[u8], size: [usize; 2], width: usize) -> ([usize; 2], Vec<u8>) {
    let [w, h] = size;
    if w <= width || w == 0 || h == 0 {
        return (size, source.to_vec());
    }
    let out_h = (h * width).div_ceil(w).max(1);
    let mut out = Vec::with_capacity(width * out_h * 4);
    for y in 0..out_h {
        let sy = (y * h / out_h).min(h - 1);
        for x in 0..width {
            let sx = (x * w / width).min(w - 1);
            let at = (sy * w + sx) * 4;
            out.extend_from_slice(&source[at..at + 4]);
        }
    }
    ([width, out_h], out)
}

fn read_descriptors(source: &w2_assets::NativeDirectory) -> Vec<Option<[i32; 16]>> {
    (1..=crate::missions::MISSION_COUNT)
        .map(|value| {
            let path = MissionId::new(value).ok()?.path(MissionMember::Descriptor);
            let data = source.read(&path).ok()?;
            MissionDescriptor::parse(&data.bytes)
                .ok()
                .map(|descriptor| *descriptor.values())
        })
        .collect()
}

impl DesktopShell {
    /// Whether the modern Missions screen draws the shell's Play view.
    pub(super) fn menu_missions_owns(&self) -> bool {
        self.menu_missions_open()
    }

    pub(super) fn menu_missions(&mut self, kit: &mut Kit, area: Rect) {
        let rem = kit.rem;
        let now = kit.anim.time;
        let screen = kit.ui.ctx().content_rect();
        self.missions_upkeep(kit, now);

        let loaded = self.menu_missions_loaded();
        let selected = self.menu_mission_selected();
        let progress = self.menu_mission_progress().clone();
        let completed =
            |value: u8| MissionId::new(value).is_ok_and(|mission| progress.completed(mission));
        let resume = progress.resume().value();
        let unlocked = self.menu.missions.unlocked;
        let open = |value: u8| playable(value, completed, resume, unlocked);

        // Tier tabs.
        let mut tier = tier_of(selected);
        if kit.tabs(
            Id::new("menu-missions-tier"),
            pos2(area.center().x, area.top()),
            &TIERS,
            &mut tier,
        ) {
            let first = track(tier).first().value();
            self.missions_select(first, now);
            kit.nav.set_focus(node_id(first));
        }
        let selected = self.menu_mission_selected();
        let tier = tier_of(selected);

        // Trail | briefing.
        let gap = screen.width() * 0.02;
        let top = area.top() + 4.6 * rem;
        let brief_width = if area.width() - 24.0 * rem - gap >= 18.0 * rem {
            24.0 * rem
        } else {
            18.0 * rem
        };
        let trail = Rect::from_min_max(
            pos2(area.left(), top),
            pos2(area.right() - brief_width - gap, area.bottom()),
        );
        let brief = Rect::from_min_max(pos2(trail.right() + gap, top), area.max);

        kit.nav.prefer(node_id(selected));
        let chosen = self.mission_trail(kit, trail, tier, &open, &completed);
        if let Some(value) = chosen {
            if open(value) {
                kit.nav.set_focus(Id::new("menu-mission-play"));
            } else {
                self.menu_mission_password_open(kit, now);
            }
        }
        let selected = self.menu_mission_selected();
        self.mission_briefing(
            kit,
            brief,
            selected,
            open(selected),
            completed(selected),
            loaded,
        );

        if self.menu.missions.password.is_some() {
            self.mission_password_modal(kit, screen);
            self.menu.prompts = Some(vec![(Action::Confirm, "Select"), (Action::Back, "Close")]);
        }

        // Back closes the password first, then leaves Missions and the
        // shell's Play view together.
        if kit.nav.actions.back && self.menu.dialog.is_none() {
            kit.nav.actions.back = false;
            if self.menu.missions.password.take().is_some() {
                kit.cue(Cue::Back);
            } else {
                self.menu_missions_leave();
                let state = &mut self.menu.missions;
                state.opened = false;
                state.synced = false;
                state.launch = None;
                state.asked = 0;
                state.notice = None;
                self.menu.request(Request::Back);
            }
        }
    }

    /// Open the owner once per visit, keep its load, selection and launch
    /// moving, and pick up notices it leaves.
    fn missions_upkeep(&mut self, kit: &mut Kit, now: f64) {
        if !self.menu.missions.opened {
            self.menu.missions.opened = true;
            self.menu.missions.synced = false;
            self.menu.missions.asked = 0;
            // Setup's one-human Go has already opened the owner for its team.
            if !self.menu_missions_open()
                && let Err(error) = self.menu_missions_enter()
            {
                self.menu.missions.notice = Some(error);
            }
        }
        if now - self.menu.missions.last_load > 1.0 {
            self.menu.missions.last_load = now;
            self.menu_missions_retry_load();
        }
        // Game data changed: forget what was read from the old folder.
        let source = self
            .source
            .as_ref()
            .map_or(0, |source| Arc::as_ptr(source) as *const () as usize);
        if self.menu.missions.preview_source != source {
            self.menu.missions.previews.clear();
            self.menu.missions.preview_source = source;
        }
        if self
            .menu
            .missions
            .descriptors
            .as_ref()
            .is_none_or(|(key, _)| *key != source)
            && let Some(data) = self.source.clone()
        {
            self.menu.missions.descriptors = Some((source, read_descriptors(&data)));
        }
        if self.menu_missions_loaded() && !self.menu.missions.synced {
            self.menu.missions.synced = true;
            let resume = self.menu_mission_progress().resume().value();
            self.missions_select(resume, now);
            kit.nav.set_focus(node_id(resume));
        }
        if let Some(notice) = self.menu_mission_notice() {
            self.menu.missions.notice = Some(notice);
        }
        let selected = self.menu_mission_selected();
        if selected != self.menu.missions.last_selected {
            self.menu.missions.last_selected = selected;
            self.menu.missions.selected_at = now;
        }

        // A prepared landscape becomes the selected mission's preview.
        let upload = match self.menu_mission_prepared() {
            Some((mission, Some(image))) if !self.menu.missions.previews.contains_key(&mission) => {
                let (size, rgba) = downscale(
                    &image.rgba,
                    [usize::from(image.width), usize::from(image.height)],
                    PREVIEW_WIDTH,
                );
                (rgba.len() == size[0] * size[1] * 4).then_some((mission, size, rgba))
            }
            _ => None,
        };
        if let Some((mission, size, rgba)) = upload {
            let texture = kit.ui.ctx().load_texture(
                format!("menu-mission-{mission}"),
                ui::ColorImage::from_rgba_unmultiplied(size, &rgba),
                ui::TextureOptions::NEAREST,
            );
            self.menu.missions.previews.insert(mission, texture);
        }

        // Play mission waits for the worker, or for its own preparation.
        match self.menu.missions.launch {
            Some((mission, _)) if mission != selected => self.menu.missions.launch = None,
            Some((mission, MissionLaunch::Wait)) => self.mission_launch(kit, mission),
            Some((mission, MissionLaunch::Preparing))
                if self.menu_mission_preparing() != Some(mission) =>
            {
                self.menu.missions.launch = None;
            }
            _ => {}
        }

        // Prepare the selected mission's landscape once it has been looked at.
        let state = &self.menu.missions;
        if state.launch.is_none()
            && state.password.is_none()
            && now - state.selected_at >= PREPARE_DWELL
            && state.asked & bit(selected) == 0
            && !state.previews.contains_key(&selected)
        {
            match self.menu_mission_prepare() {
                Ok(true) => self.menu.missions.asked |= bit(selected),
                Ok(false) => {}
                Err(error) => {
                    self.menu.missions.asked |= bit(selected);
                    self.menu.missions.notice = Some(error);
                }
            }
        }
        if self.menu_mission_preparing().is_some() || self.menu.missions.launch.is_some() {
            kit.ui
                .ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn missions_select(&mut self, mission: u8, now: f64) {
        if mission != self.menu_mission_selected() {
            self.menu_mission_select(mission);
            self.menu.missions.notice = None;
            self.menu.missions.selected_at = now;
            self.menu.missions.last_selected = self.menu_mission_selected();
        }
    }

    fn mission_launch(&mut self, kit: &mut Kit, mission: u8) {
        match self.menu_mission_launch() {
            Ok(MissionLaunch::Wait) => {
                self.menu.missions.launch = Some((mission, MissionLaunch::Wait));
            }
            Ok(state) => {
                self.menu.missions.launch =
                    (state == MissionLaunch::Preparing).then_some((mission, state));
                kit.cue(Cue::Start);
                self.menu.audio.say(&mut self.audio, audio::Line::Incoming);
            }
            Err(error) => {
                self.menu.missions.launch = None;
                self.menu.missions.notice = Some(error.clone());
                kit.cue(Cue::Denied);
                kit.toast("Can't start yet", &error);
            }
        }
    }

    /// The dotted path and the fifteen medals of one tier. Returns a node
    /// that was activated.
    fn mission_trail(
        &mut self,
        kit: &mut Kit,
        trail: Rect,
        tier: usize,
        open: &impl Fn(u8) -> bool,
        completed: &impl Fn(u8) -> bool,
    ) -> Option<u8> {
        let rem = kit.rem;
        let now = kit.anim.time;
        let painter = kit.painter();
        let first = track(tier).first().value();
        let points: Vec<Pos2> = trail_points()
            .iter()
            .map(|(x, y)| {
                pos2(
                    trail.left() + trail.width() * x / 100.0,
                    trail.top() + trail.height() * y / 100.0,
                )
            })
            .collect();

        // Dotted path: paper, gold where the mission before is won.
        let spacing = 1.0 * rem;
        let mut carry = 0.0;
        for (index, pair) in points.windows(2).enumerate() {
            let done = completed(first + index as u8);
            let colour = if done {
                theme::GOLD
            } else {
                theme::with_alpha(theme::PAPER, 0.7)
            };
            let (a, b) = (pair[0], pair[1]);
            let length = a.distance(b);
            let mut along = carry;
            while along < length {
                painter.circle_filled(a + (b - a) * (along / length), 0.19 * rem, colour);
                along += spacing;
            }
            carry = along - length;
        }

        let stagger_base = (self.menu.now - self.menu.entered.0) as f32;
        let focused = (0..15u8)
            .map(|i| first + i)
            .find(|value| kit.nav.focused() == Some(node_id(*value)));
        let mut order: Vec<u8> = (0..15u8).filter(|i| Some(first + i) != focused).collect();
        if let Some(value) = focused {
            order.push(value - first);
        }
        let blink = 0.5 + 0.5 * ((now as f32) * std::f32::consts::TAU / 1.4).sin();
        let mut chosen = None;
        for index in order {
            let value = first + index;
            let centre = points[usize::from(index)];
            let size = 5.2 * rem;
            let rect = Rect::from_center_size(centre, vec2(size, size));
            let id = node_id(value);
            let state = kit.item(id, rect, Kind::Button, true);
            let locked = !open(value);
            let won = completed(value);
            let mut label = format!("Mission {value}");
            if won {
                label.push_str(", completed");
            } else if locked {
                label.push_str(", password needed");
            }
            kit.describe(id, rect, ui::WidgetType::Button, &label, true);
            // Keys and pads select as focus moves; the mouse only by a click,
            // so hovering across the trail leaves the briefing alone.
            if state.focused
                && kit.device() != Device::Mouse
                && value != self.menu_mission_selected()
            {
                self.missions_select(value, now);
            }
            if state.activated {
                self.missions_select(value, now);
                chosen = Some(value);
            }
            let pop = kit.anim.focus(id, state.focused);
            let rise = if kit.anim.reduce_motion {
                1.0
            } else {
                theme::ease_pop(((stagger_base - 0.04 * f32::from(index)) / 0.5).clamp(0.0, 1.0))
            };
            if rise < 1.0 {
                kit.ui.ctx().request_repaint();
            }
            let scale = (1.0 + 0.18 * pop) * rise.max(0.01);
            let r = Rect::from_center_size(centre, vec2(size, size) * scale);
            let alpha = if locked { 0.65 } else { 1.0 };
            let disc = r.shrink(0.5 * rem * scale);
            let radius = disc.width() / 2.0;
            let circle = theme::rounded_outline(disc, radius);
            theme::soft_shadow(
                &painter,
                &circle,
                vec2(0.0, 0.6 * rem),
                1.0 * rem,
                Color32::from_rgba_unmultiplied(0, 0, 0, (100.0 * alpha) as u8),
            );
            // Next playable mission: a blinking gold ring.
            if !locked && !won {
                theme::soft_shadow(
                    &painter,
                    &circle,
                    Vec2::ZERO,
                    2.0 * rem,
                    theme::with_alpha(theme::GOLD, 0.55 * blink),
                );
                painter.circle_filled(
                    disc.center(),
                    radius + 0.3 * rem,
                    theme::with_alpha(theme::GOLD, 0.6 + 0.4 * blink),
                );
            }
            painter.circle_filled(
                disc.center() + vec2(0.0, 0.3 * rem),
                radius,
                theme::with_alpha(theme::INK_SOFT, alpha),
            );
            painter.circle_filled(
                disc.center(),
                radius,
                theme::with_alpha(theme::PAPER, alpha),
            );
            painter.circle_stroke(
                disc.center(),
                radius,
                ui::Stroke::new(3.0, theme::with_alpha(theme::INK_SOFT, alpha)),
            );
            // The ring marks the briefed mission; a mouse hover only pops.
            let ringed = if kit.device() == Device::Mouse {
                value == self.menu_mission_selected()
            } else {
                state.focused
            };
            if ringed {
                painter.circle_stroke(
                    disc.center(),
                    radius + 0.45 * rem,
                    ui::Stroke::new(3.0, theme::CRIMSON),
                );
            }
            let art = Rect::from_center_size(disc.center(), vec2(r.width(), r.width()) * 0.72);
            kit.image(
                if locked { "s262grey" } else { "s262" },
                art,
                -10.0 * pop,
                theme::with_alpha(Color32::WHITE, alpha),
            );
            // Number badge: crimson, grey when locked, gold once won.
            let text = value.to_string();
            let font = 0.95 * rem * scale;
            let width = (theme::measure(
                painter.ctx(),
                &text,
                font,
                TextStyle::DisplayPlain(theme::WHITE),
            )
            .x + 0.7 * rem)
                .max(1.9 * rem * scale);
            let badge = Rect::from_min_max(
                pos2(
                    r.right() + 0.1 * rem - width,
                    r.bottom() + 0.3 * rem - 1.5 * rem * scale,
                ),
                pos2(r.right() + 0.1 * rem, r.bottom() + 0.3 * rem),
            );
            let (fill, lip, ink) = if won {
                (theme::GOLD, Color32::from_rgb(0xb0, 0x7c, 0x10), theme::INK)
            } else if locked {
                (
                    Color32::from_rgb(0x6b, 0x64, 0x60),
                    Color32::from_rgb(0x3b, 0x36, 0x33),
                    theme::WHITE,
                )
            } else {
                (theme::CRIMSON, theme::CRIMSON_DEEP, theme::WHITE)
            };
            theme::rounded(
                &painter,
                badge.translate(vec2(0.0, 0.15 * rem)),
                badge.height() / 2.0,
                Fill::Solid(lip),
            );
            theme::rounded(&painter, badge, badge.height() / 2.0, Fill::Solid(fill));
            theme::text_in(
                &painter,
                badge,
                vec2(0.5, 0.5),
                &text,
                font,
                TextStyle::DisplayPlain(ink),
            );
        }
        chosen
    }

    fn mission_briefing(
        &mut self,
        kit: &mut Kit,
        column: Rect,
        selected: u8,
        open: bool,
        won: bool,
        loaded: bool,
    ) {
        let rem = kit.rem;
        let now = kit.anim.time;
        let pad = vec2(1.4 * rem, 1.3 * rem);
        let gap = 0.6 * rem;
        let inner_width = column.width() - 2.0 * pad.x;
        let art_height = inner_width * 696.0 / 1920.0;
        let notice = self
            .menu
            .missions
            .notice
            .clone()
            .or_else(|| (!loaded).then(|| "Loading your teams and saved progress…".to_owned()));
        let painter = kit.painter();
        let notice_galley = notice.as_ref().map(|text| {
            painter.layout(
                text.clone(),
                theme::body(0.8 * rem),
                theme::CRIMSON_DEEP,
                inner_width,
            )
        });
        let rows_height = 4.0 * 1.55 * rem;
        let height = 2.0 * pad.y
            + 1.1 * rem
            + gap
            + 2.6 * rem
            + gap
            + art_height
            + gap
            + rows_height
            + gap
            + 3.0 * rem
            + gap
            + 3.4 * rem
            + notice_galley
                .as_ref()
                .map_or(0.0, |galley| galley.size().y + gap);
        // "Have a password?" sits above the panel, clear of the prompt bar.
        let link_row = 2.4 * rem + gap;
        let link = Rect::from_min_size(
            pos2(column.right() - 11.0 * rem, column.top()),
            vec2(11.0 * rem, 2.4 * rem),
        );
        let panel = Rect::from_min_size(
            column.min + vec2(0.0, link_row),
            vec2(column.width(), height.min(column.height() - link_row)),
        );
        kit.paper(panel, 1.2 * rem, 41);
        let inner = panel.shrink2(pad);
        let mut y = inner.top();

        // Tier line and title.
        let mut kicker = track(tier_of(selected)).name().to_owned();
        if won {
            kicker.push_str(" · Completed");
        } else if !open {
            kicker.push_str(" · Password needed");
        }
        kit.kicker(pos2(inner.left(), y), &kicker, theme::CRIMSON_DEEP);
        y += 1.1 * rem + gap;
        let title = format!("Mission {selected}");
        theme::text(
            &painter,
            pos2(inner.left(), y),
            &title,
            2.4 * rem,
            TextStyle::Title,
        );
        y += 2.6 * rem + gap;

        // Landscape: the prepared mission's own terrain, else a frontend card.
        let art = Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, art_height));
        let outline = theme::rounded_outline(art, 0.8 * rem);
        if let Some(texture) = self.menu.missions.previews.get(&selected) {
            // The landscape's sky is clear; night sky behind it.
            theme::fill_outline(
                &painter,
                &outline,
                Fill::Vertical(theme::SKY, Color32::from_rgb(0x2a, 0x3a, 0x6e)),
                1.0,
            );
            theme::fill_outline(
                &painter,
                &outline,
                Fill::Texture {
                    id: texture.id(),
                    cover: art,
                    uv: theme::full_uv(),
                    tint: Color32::WHITE,
                },
                1.0,
            );
        } else {
            let card = if selected % 2 == 1 { "275" } else { "278" };
            let fill = match kit.art.get(card) {
                Some(texture) => Fill::Texture {
                    id: texture.id,
                    cover: theme::cover(art, texture.size),
                    uv: theme::full_uv(),
                    tint: Color32::WHITE,
                },
                None => Fill::Solid(theme::dusk(0.6)),
            };
            theme::fill_outline(&painter, &outline, fill, 1.0);
            if self.menu_mission_preparing() == Some(selected) {
                let band = Rect::from_min_size(
                    pos2(art.left(), art.bottom() - 1.8 * rem),
                    vec2(art.width(), 1.8 * rem),
                );
                painter.rect_filled(band, 0.0, theme::dusk(0.55));
                theme::text_in(
                    &painter,
                    band,
                    vec2(0.5, 0.5),
                    "Surveying the landscape…",
                    0.8 * rem,
                    TextStyle::Plain(theme::WHITE),
                );
                kit.ui.ctx().request_repaint();
            }
        }
        theme::stroke_outline(&painter, &outline, 3.0, theme::INK_SOFT);
        y += art_height + gap;

        // Stats from the mission's own descriptor.
        let values = self
            .menu
            .missions
            .descriptors
            .as_ref()
            .and_then(|(_, list)| list.get(usize::from(selected) - 1))
            .and_then(Option::as_ref);
        for (label, value) in briefing_rows(values) {
            let row = Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 1.25 * rem));
            theme::text_in(
                &painter,
                row,
                vec2(0.0, 0.5),
                label,
                0.9 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
            theme::text_in(
                &painter,
                row,
                vec2(1.0, 0.5),
                &value,
                0.9 * rem,
                TextStyle::Plain(theme::INK),
            );
            y += 1.55 * rem;
        }
        y += gap;

        // Play as: the library's human teams.
        let humans = self.menu_mission_humans();
        let human = self.menu_mission_human();
        let at = human.and_then(|id| humans.iter().position(|(team, _)| *team == id));
        let name = at.map_or_else(
            || {
                if loaded {
                    "No human team".to_owned()
                } else {
                    "…".to_owned()
                }
            },
            |index| humans[index].1.clone(),
        );
        let field = Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 3.0 * rem));
        let step = kit.stepper(
            Id::new("menu-mission-team"),
            field,
            "Play as",
            &name,
            !humans.is_empty(),
        );
        if step != 0 {
            let next = at.map_or(0, |index| index as i32 + step);
            match usize::try_from(next).ok().and_then(|next| humans.get(next)) {
                Some((id, _)) if Some(next as usize) != at => self.menu_mission_set_human(*id),
                _ => kit.cue(Cue::Denied),
            }
        }
        y += 3.0 * rem + gap;

        // Play mission.
        let saving = self.menu_mission_saving();
        let launching = self
            .menu
            .missions
            .launch
            .is_some_and(|(mission, _)| mission == selected);
        let enabled = open && loaded && human.is_some() && !saving && !launching;
        let label = if launching {
            "Preparing…"
        } else {
            "Play mission"
        };
        let play_rect = Rect::from_min_size(pos2(inner.left(), y), vec2(inner_width, 3.4 * rem));
        let play_id = Id::new("menu-mission-play");
        let play = kit.button(play_id, play_rect, label, ButtonStyle::Wide, enabled);
        let clicked_disabled =
            !enabled && play.hovered && kit.ui.input(|input| input.pointer.primary_clicked());
        if play.activated {
            self.mission_launch(kit, selected);
        } else if !launching && ((play.focused && kit.nav.actions.activate) || clicked_disabled) {
            if clicked_disabled {
                kit.cue(Cue::Denied);
            }
            let (title, sub) = if !loaded {
                ("One moment", "Your teams and progress are still loading")
            } else if !open {
                (
                    "Password needed",
                    "Win the mission before it, or enter its password",
                )
            } else if human.is_none() {
                ("No human team", "Create a human team in Teams first")
            } else {
                ("One moment", "Your last mission's progress is being saved")
            };
            kit.toast(title, sub);
        }
        y += 3.4 * rem + gap;

        if kit
            .button(
                Id::new("menu-mission-password"),
                link,
                "Have a password?",
                ButtonStyle::Ghost,
                loaded,
            )
            .activated
        {
            self.menu_mission_password_open(kit, now);
        }
        if let Some(galley) = notice_galley {
            painter.galley(pos2(inner.left(), y), galley, theme::CRIMSON_DEEP);
        }
    }

    fn menu_mission_password_open(&mut self, kit: &mut Kit, now: f64) {
        if self.menu.missions.password.is_none() {
            kit.cue(Cue::Open);
            self.menu.missions.password = Some(PasswordModal {
                opened: now,
                text: String::new(),
                shake: None,
            });
        }
    }

    fn mission_password_modal(&mut self, kit: &mut Kit, screen: Rect) {
        let rem = kit.rem;
        let now = kit.anim.time;
        let Some(modal) = self.menu.missions.password.as_mut() else {
            return;
        };
        let opened = modal.opened;
        let mut text = std::mem::take(&mut modal.text);
        let shake = modal.shake;
        let inner = kit.modal_box(
            screen,
            vec2(34.0 * rem, 13.0 * rem),
            "Mission password",
            None,
            opened,
        );
        let painter = kit.painter();
        theme::text_in(
            &painter,
            Rect::from_min_size(inner.min, vec2(inner.width(), 1.5 * rem)),
            vec2(0.5, 0.5),
            "Each mission you win shows the password for the next one.",
            0.95 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let offset = match shake {
            Some(started) if (0.0..0.4).contains(&(now - started)) => {
                let t = (now - started) as f32;
                kit.ui.ctx().request_repaint();
                (t * 45.0).sin() * 0.6 * rem * (1.0 - t / 0.4)
            }
            _ => 0.0,
        };
        let row_top = inner.top() + 2.6 * rem;
        let go_width = 7.0 * rem;
        let field = Rect::from_min_size(
            pos2(inner.left() + offset, row_top),
            vec2(inner.width() - go_width - 0.8 * rem, 3.2 * rem),
        );
        let go = Rect::from_min_size(
            pos2(inner.right() - go_width, row_top),
            vec2(go_width, 3.2 * rem),
        );
        // Enter in the field submits (the menu turns it into a move first).
        let typed_enter = kit.nav.typing()
            && kit.ui.input(|input| {
                input.raw.events.iter().any(|event| {
                    matches!(
                        event,
                        ui::Event::Key {
                            key: ui::Key::Enter,
                            pressed: true,
                            ..
                        }
                    )
                })
            });
        let field_id = Id::new("menu-mission-password-field");
        let submit = chrome::scoped(kit, |kit| {
            kit.nav.prefer(field_id);
            kit.text_field(field_id, field, &mut text, "Password", 20, false);
            let go = kit.button(
                Id::new("menu-mission-password-go"),
                go,
                "Go",
                ButtonStyle::Primary,
                true,
            );
            go.activated || typed_enter
        });
        if let Some(modal) = self.menu.missions.password.as_mut() {
            modal.text = text.clone();
        }
        if submit {
            self.mission_password_submit(kit, &text, now);
        }
    }

    fn mission_password_submit(&mut self, kit: &mut Kit, text: &str, now: f64) {
        match self.menu_mission_password(text) {
            Ok(Some(mission)) => {
                let value = mission.value();
                self.menu.missions.password = None;
                self.menu.missions.unlocked |= bit(value);
                self.menu.missions.notice = None;
                self.menu.missions.selected_at = now;
                self.menu.missions.last_selected = value;
                kit.nav.set_focus(node_id(value));
                kit.cue(Cue::Confirm);
                kit.toast(&format!("Mission {value} selected"), "");
            }
            result => {
                if let Some(modal) = self.menu.missions.password.as_mut() {
                    modal.shake = Some(now);
                }
                kit.cue(Cue::Denied);
                match result {
                    Err(error) => kit.toast("Password not accepted", &error),
                    _ => kit.toast(
                        "Password not recognised",
                        "Check the spelling and try again",
                    ),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_firsts_and_wins_unlock_missions() {
        let none = |_: u8| false;
        for first in [1, 16, 31] {
            assert!(playable(first, none, 1, 0));
        }
        assert!(!playable(2, none, 1, 0));
        assert!(!playable(17, none, 1, 0));
        // The saved resume point is playable.
        assert!(playable(7, none, 7, 0));
        // A win unlocks itself and the mission after it, not the one after that.
        let won = |value: u8| value == 4;
        assert!(playable(4, won, 1, 0));
        assert!(playable(5, won, 1, 0));
        assert!(!playable(6, won, 1, 0));
        // A password unlocks its mission for the session.
        assert!(playable(40, none, 1, bit(40)));
        assert!(!playable(41, none, 1, bit(40)));
    }

    #[test]
    fn trail_snakes_through_three_rows() {
        let points = trail_points();
        assert_eq!(points[0], (10.0, 10.0));
        assert_eq!(points[4], (90.0, 10.0));
        // The second row runs backwards, starting under the fifth node.
        assert_eq!(points[5].0, 90.0);
        assert_eq!(points[9].0, 10.0);
        assert_eq!(points[10].0, 10.0);
        assert_eq!(points[14].0, 90.0);
        assert_eq!(points[1], (30.0, 22.0));
        assert!(
            points
                .iter()
                .all(|(x, y)| (0.0..=100.0).contains(x) && (0.0..=100.0).contains(y))
        );
    }

    #[test]
    fn tiers_hold_fifteen_missions() {
        assert_eq!(tier_of(1), 0);
        assert_eq!(tier_of(15), 0);
        assert_eq!(tier_of(16), 1);
        assert_eq!(tier_of(30), 1);
        assert_eq!(tier_of(31), 2);
        assert_eq!(tier_of(45), 2);
        assert_eq!(track(1).first().value(), 16);
    }

    #[test]
    fn briefing_reads_descriptor_words() {
        let mut values = [0; 16];
        values[0] = 15;
        values[1] = 60;
        values[6] = 8;
        values[7] = 1;
        values[8] = 100;
        values[9] = 150;
        let rows = briefing_rows(Some(&values));
        assert_eq!(rows[0].1, "60 s");
        assert_eq!(rows[1].1, "15 min");
        assert_eq!(rows[2].1, "8 worms · 100 energy");
        assert_eq!(rows[3].1, "1 worm · 150 energy");
        assert_eq!(briefing_rows(None)[0].1, "—");
    }

    #[test]
    fn previews_shrink_to_the_cached_width() {
        let source: Vec<u8> = (0..1920 * 696)
            .flat_map(|i: u32| (i % 251).to_le_bytes())
            .collect();
        let (size, rgba) = downscale(&source, [1920, 696], 640);
        assert_eq!(size, [640, 232]);
        assert_eq!(rgba.len(), 640 * 232 * 4);
        assert_eq!(&rgba[..4], &source[..4]);
        let (small, same) = downscale(&source[..16], [2, 2], 640);
        assert_eq!(small, [2, 2]);
        assert_eq!(same.len(), 16);
    }
}
