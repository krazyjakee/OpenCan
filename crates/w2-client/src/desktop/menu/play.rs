//! Local setup: teams, terrain, rules and Start battle (takes over Setup).
//!
//! Everything here reads and changes the original Setup's retained state
//! through `frontend_ui::setup::modern` and `terrain_editor::modern_setup`:
//! the team pool and selectors, worm counts, victory target, option and
//! weapon schemes, the Setup landscape, and the original Go button.

use super::*;
use crate::desktop::frontend_ui::setup::modern::{
    ENERGY_WORD, ROUND_WORD, SetupStart, SetupTeam, TURN_WORD, option_range,
};
use crate::desktop::terrain_editor::modern_setup::{SetupTerrain, SetupTerrainChange};
use crate::scheme_library::SchemeKind;
use focus::Kind;
use theme::{Fill, TextStyle};
use w2_terrain::TerrainKind;
use widgets::ButtonStyle;

/// What the Play screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct PlayState {
    modal: Option<PlayModal>,
    /// When the modal opened (its pop-in), and the focus to restore after.
    opened: f64,
    modal_return: Option<Id>,
    picker_scroll: f32,
    /// A terrain change asked for while another was still preparing.
    queued: Option<SetupTerrainChange>,
    /// The status line and when it last changed.
    status: Option<(String, f64)>,
    /// The terrain theme last mirrored onto the battlefield behind the menu.
    mirrored_theme: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlayModal {
    AddTeam,
    Ready,
}

/// Weapon short labels and their menu icons, in the loadout strip's order.
const LOADOUT: [(&str, &str); 14] = [
    ("Bazooka", "bazooka"),
    ("Homing Missile", "homing"),
    ("Grenade", "grenade"),
    ("Cluster Bomb", "cluster"),
    ("Shotgun", "shotgun"),
    ("Dynamite", "dynamite"),
    ("Sheep", "sheep"),
    ("Ninja Rope", "rope"),
    ("Banana Bomb", "banana"),
    ("Holy Grenade", "holy"),
    ("Super Sheep", "supersheep"),
    ("Mine", "mine"),
    ("Air Strike", "airstrike"),
    ("Teleport", "teleport"),
];

const ADD_TEAM: &str = "menu-play-add-team";
const START: &str = "menu-play-start";
const NEW_TERRAIN: &str = "menu-play-new-terrain";

fn team_id(index: usize) -> Id {
    Id::new(("menu-play-team", index))
}

/// `Data/LEVEL/CHEESE` → `CHEESE`.
fn folder(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// `CHEESE` → `Cheese`, `-ART` → `Art`.
fn title_case(name: &str) -> String {
    let name = name.trim_start_matches('-');
    let mut out = String::with_capacity(name.len());
    let mut start = true;
    for c in name.chars() {
        if c == '_' || c == ' ' || c == '-' {
            out.push(' ');
            start = true;
        } else if start {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out
}

/// The theme after `current` among `themes`, stepping by `step` (wrapping).
fn step_theme(themes: &[String], current: Option<&str>, step: i32) -> Option<String> {
    if themes.is_empty() {
        return None;
    }
    let count = themes.len() as i32;
    let at = current.and_then(|current| {
        themes
            .iter()
            .position(|theme| theme.eq_ignore_ascii_case(current))
    });
    let next = match at {
        Some(at) => (at as i32 + step).rem_euclid(count),
        None if step < 0 => count - 1,
        None => 0,
    };
    themes.get(next as usize).cloned()
}

/// The scheme Setup's editor view edits, when it is Options or Weapons.
pub(super) fn play_scheme_editor(view: View) -> Option<SchemeKind> {
    match view {
        View::Editor(EditorKind::Options) => Some(SchemeKind::Options),
        View::Editor(EditorKind::Weapons) => Some(SchemeKind::Weapons),
        _ => None,
    }
}

/// Paint a dashed rounded outline.
fn dashed(painter: &ui::Painter, rect: Rect, radius: f32, dash: f32, width: f32, colour: Color32) {
    let mut outline = theme::rounded_outline(rect, radius);
    if let Some(first) = outline.first().copied() {
        outline.push(first);
    }
    let mut on = true;
    let mut left = dash;
    for pair in outline.windows(2) {
        let (mut a, b) = (pair[0], pair[1]);
        let mut length = a.distance(b);
        while length > 0.0 {
            let step = left.min(length);
            let next = a + (b - a).normalized() * step;
            if on {
                painter.line_segment([a, next], ui::Stroke::new(width, colour));
            }
            a = next;
            length -= step;
            left -= step;
            if left <= 0.0 {
                on = !on;
                left = if on { dash } else { dash * 0.7 };
            }
        }
    }
}

impl DesktopShell {
    pub(super) fn menu_play(&mut self, kit: &mut Kit, area: Rect) {
        // Options and Weapons edit Setup's schemes in the Workshop's modal.
        if let Some(kind) = play_scheme_editor(self.shell.view()) {
            let screen = kit.ui.ctx().content_rect();
            self.workshop_scheme_modal(kit, screen, kind);
            return;
        }
        let banks_ready = self.maintain_modern_setup();
        if self.shell.view() != View::Setup {
            return;
        }
        let rem = kit.rem;
        let screen = kit.ui.ctx().content_rect();
        let live = kit.nav.live();
        let gap = screen.width() * 0.016;
        let height = (area.height() - 5.5 * rem).max(12.0 * rem);
        let total = area.width() - 2.0 * gap;
        let teams_w = (total * 0.9 / 3.4).max(15.0 * rem);
        let rules_w = (total / 3.4).max(19.0 * rem);
        let terrain_w = (total - teams_w - rules_w).max(0.0);
        let teams_rect = Rect::from_min_size(area.min, vec2(teams_w, height));
        let terrain_rect = Rect::from_min_size(
            pos2(teams_rect.right() + gap, area.top()),
            vec2(terrain_w, height),
        );
        let rules_rect = Rect::from_min_size(
            pos2(terrain_rect.right() + gap, area.top()),
            vec2(rules_w, height),
        );

        self.play_mirror_theme();
        self.play_dispatch_terrain(kit);
        let focused_team = self.play_teams(kit, teams_rect);
        self.play_terrain(kit, terrain_rect);
        self.play_rules(kit, rules_rect);
        let start = self.modern_start_state(banks_ready);
        let pressed = self.play_start_button(kit, screen, &start);
        self.play_status(kit, area, screen);

        let mut start_now = pressed;
        if live && self.menu.play.modal.is_none() {
            if kit.nav.actions.alt {
                match focused_team {
                    Some(index) => self.play_remove_team(kit, index),
                    None => self.play_terrain_change(kit, SetupTerrainChange::New),
                }
            }
            if kit.nav.actions.menu {
                kit.nav.set_focus(Id::new(START));
                start_now = true;
            }
            if kit.nav.actions.back && self.menu.dialog.is_none() {
                // The original Setup's Back: cancel a terrain request first.
                kit.nav.actions.back = false;
                kit.cue(Cue::Back);
                self.modern_setup_back();
                return;
            }
        }
        if start_now {
            match start {
                SetupStart::Battle => self.play_open(kit, PlayModal::Ready),
                SetupStart::Missions => {
                    kit.cue(Cue::Start);
                    self.menu.audio.say(&mut self.audio, audio::Line::YesSir);
                    if let Err(error) = self.modern_start() {
                        kit.cue(Cue::Denied);
                        kit.toast("Can't open Missions", &error);
                    }
                }
                SetupStart::Blocked(reason) => {
                    kit.cue(Cue::Denied);
                    kit.toast("Not ready yet", &reason);
                }
            }
        }

        self.menu.prompts = Some(if self.menu.play.modal.is_some() {
            vec![(Action::Confirm, "Select"), (Action::Back, "Close")]
        } else {
            vec![
                (Action::Confirm, "Select"),
                (
                    Action::Alt,
                    if focused_team.is_some() {
                        "Remove team"
                    } else {
                        "New terrain"
                    },
                ),
                (Action::Menu, "Start battle"),
                (Action::Back, "Back"),
            ]
        });
        match self.menu.play.modal {
            Some(PlayModal::AddTeam) => self.play_add_team_modal(kit, screen),
            Some(PlayModal::Ready) => self.play_ready_modal(kit, screen),
            None => {}
        }
    }

    /// Whether the modern Play screen draws Setup (and its scheme editors).
    pub(super) fn menu_play_owns(&self) -> bool {
        self.modern_setup_usable()
    }

    // ---- Teams ------------------------------------------------------------

    /// Returns the pool index of the focused team row.
    fn play_teams(&mut self, kit: &mut Kit, rect: Rect) -> Option<usize> {
        let rem = kit.rem;
        let inner = kit.panel(rect, Some("Teams"), 41);
        let painter = kit.painter();
        let roster = self.modern_setup_roster();
        let title_w = theme::measure(painter.ctx(), "Teams", 1.7 * rem, TextStyle::Title).x;
        theme::text(
            &painter,
            pos2(
                inner.left() + title_w + 0.6 * rem,
                inner.top() - 2.6 * rem + 0.75 * rem,
            ),
            &format!("{} / 6", roster.len()),
            0.85 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let gap = 0.55 * rem;
        let add_h = 3.2 * rem;
        let count = roster.len().max(1) as f32;
        let row_h = ((inner.height() - add_h - 0.7 * rem - gap * (count - 1.0)) / count)
            .clamp(2.6 * rem, 4.3 * rem);
        let busy = self.worker.busy();
        let mut y = inner.top();
        let mut focused = None;
        let mut edit = None;
        let mut remove = None;
        for (slot, (team, worms)) in roster.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(inner.left() + 0.3 * rem, y),
                vec2(inner.width() - 0.6 * rem, row_h),
            );
            y += row_h + gap;
            let id = team_id(team.index);
            let state = kit.item(id, r, Kind::Button, !busy);
            let skill = if team.cpu == 0 {
                "Human".to_owned()
            } else {
                format!("CPU · {}", team.cpu)
            };
            kit.describe(
                id,
                r,
                ui::WidgetType::Button,
                &format!(
                    "{}, {skill}, {worms} worms. Select to edit, X to remove.",
                    team.name
                ),
                !busy,
            );
            if state.focused {
                focused = Some(team.index);
            }
            if state.activated {
                edit = Some(team.index);
            }
            let pop = kit.anim.focus(id, state.focused);
            let shown = theme::scaled(r, 1.0 + 0.03 * pop);
            self.play_team_row(kit, shown, slot, team, *worms, state.focused);
            // A remove badge on the row's corner (X does the same from the row).
            let badge_id = id.with("remove");
            let badge = Rect::from_center_size(
                pos2(shown.right() - 0.15 * rem, shown.top() + 0.15 * rem),
                vec2(1.5 * rem, 1.5 * rem),
            );
            let badge_state = kit.item(badge_id, badge, Kind::Button, !busy);
            kit.describe(
                badge_id,
                badge,
                ui::WidgetType::Button,
                &format!("Remove {}", team.name),
                !busy,
            );
            let hot = badge_state.focused || badge_state.hovered;
            let grow = kit.anim.focus(badge_id, hot);
            let painter = kit.painter();
            let centre = badge.center();
            let radius = 0.6 * rem * (1.0 + 0.15 * grow);
            painter.circle_filled(centre + vec2(0.0, 0.12 * rem), radius, theme::CRIMSON_LIP);
            painter.circle_filled(
                centre,
                radius,
                if hot {
                    theme::CRIMSON
                } else {
                    theme::CRIMSON_DEEP
                },
            );
            if hot {
                painter.circle_stroke(centre, radius + 1.5, ui::Stroke::new(2.0, theme::GOLD));
            }
            let arm = radius * 0.42;
            for (a, b) in [
                (vec2(-arm, -arm), vec2(arm, arm)),
                (vec2(-arm, arm), vec2(arm, -arm)),
            ] {
                painter.line_segment(
                    [centre + a, centre + b],
                    ui::Stroke::new(0.18 * rem, theme::WHITE),
                );
            }
            if badge_state.activated {
                remove = Some(team.index);
                if edit == Some(team.index) {
                    edit = None;
                }
            }
        }
        let add = Rect::from_min_size(
            pos2(inner.left() + 0.3 * rem, y + 0.15 * rem),
            vec2(inner.width() - 0.6 * rem, add_h),
        );
        let full = roster.len() >= 6;
        let state = kit.item(Id::new(ADD_TEAM), add, Kind::Button, !full && !busy);
        kit.describe(
            Id::new(ADD_TEAM),
            add,
            ui::WidgetType::Button,
            "Add team",
            !full,
        );
        let pop = kit.anim.focus(Id::new(ADD_TEAM), state.focused);
        let r = theme::scaled(add, 1.0 + 0.02 * pop);
        if state.focused {
            theme::rounded(
                &painter,
                r,
                0.8 * rem,
                Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 128)),
            );
        }
        dashed(
            &painter,
            r,
            0.8 * rem,
            0.55 * rem,
            3.0,
            if state.focused {
                theme::CRIMSON
            } else {
                theme::ink(0.4)
            },
        );
        let alpha = if full { 0.45 } else { 1.0 };
        let plus = theme::measure(
            painter.ctx(),
            "+",
            1.55 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON),
        );
        let label = theme::measure(
            painter.ctx(),
            "Add team",
            1.1 * rem,
            TextStyle::DisplayPlain(theme::INK_SOFT),
        );
        let x = r.center().x - (plus.x + 0.3 * rem + label.x) / 2.0;
        theme::text(
            &painter,
            pos2(x, r.center().y - plus.y / 2.0 - 0.05 * rem),
            "+",
            1.55 * rem,
            TextStyle::DisplayPlain(theme::with_alpha(theme::CRIMSON, alpha)),
        );
        theme::text(
            &painter,
            pos2(x + plus.x + 0.3 * rem, r.center().y - label.y / 2.0),
            "Add team",
            1.1 * rem,
            TextStyle::DisplayPlain(theme::with_alpha(theme::INK_SOFT, alpha)),
        );
        let clicked_blocked =
            full && state.hovered && kit.ui.input(|input| input.pointer.primary_clicked());
        if state.activated {
            self.play_open(kit, PlayModal::AddTeam);
        } else if full && ((state.focused && kit.nav.actions.activate) || clicked_blocked) {
            if clicked_blocked {
                kit.cue(Cue::Denied);
            }
            kit.toast("Six teams max", "Remove a team first");
        }
        if let Some(index) = remove {
            self.play_remove_team(kit, index);
        }
        if let Some(index) = edit {
            kit.cue(Cue::Open);
            self.menu_edit_setup_team(Some(index));
        }
        focused
    }

    fn play_team_row(
        &self,
        kit: &mut Kit,
        r: Rect,
        slot: usize,
        team: &SetupTeam,
        worms: u8,
        focused: bool,
    ) {
        let rem = kit.rem;
        let painter = kit.painter();
        let colour = theme::TEAM_COLOURS[slot % theme::TEAM_COLOURS.len()];
        let radius = 0.8 * rem;
        // Team-colour left border under a translucent white card.
        theme::rounded(
            &painter.with_clip_rect(Rect::from_min_max(
                r.min,
                pos2(r.left() + 0.45 * rem, r.bottom()),
            )),
            r,
            radius,
            Fill::Solid(colour),
        );
        theme::rounded(
            &painter.with_clip_rect(Rect::from_min_max(
                pos2(r.left() + 0.45 * rem, r.top() - 4.0),
                r.max + vec2(4.0, 4.0),
            )),
            r,
            radius,
            Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 128)),
        );
        if focused {
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(r.expand(2.0), radius + 2.0),
                2.0,
                theme::CRIMSON,
            );
        }
        let inner = r.shrink2(vec2(0.7 * rem, 0.4 * rem));
        let inner = Rect::from_min_max(pos2(inner.left() + 0.45 * rem, inner.top()), inner.max);
        let portrait_w = 4.4 * rem;
        let text_w = (inner.width() - portrait_w - 0.7 * rem).max(2.0 * rem);
        // Name, worm pips, controller line, centred as a block.
        let name_size = theme::fit_size(
            painter.ctx(),
            &team.name,
            1.15 * rem,
            text_w,
            TextStyle::DisplayPlain(theme::INK),
        );
        let name_h = name_size * 1.15;
        let block = name_h + 0.2 * rem + 0.7 * rem + 0.15 * rem + 0.95 * rem;
        let mut y = inner.center().y - block / 2.0;
        theme::text(
            &painter,
            pos2(inner.left(), y),
            &team.name,
            name_size,
            TextStyle::DisplayPlain(theme::INK),
        );
        y += name_h + 0.2 * rem;
        for worm in 0..8u8 {
            let pip = Rect::from_min_size(
                pos2(inner.left() + f32::from(worm) * 0.65 * rem, y),
                vec2(0.5 * rem, 0.7 * rem),
            );
            let alpha = if worm < worms { 1.0 } else { 0.2 };
            theme::rounded(
                &painter,
                pip,
                0.22 * rem,
                Fill::Vertical(
                    theme::with_alpha(colour, alpha),
                    theme::with_alpha(theme::brightness(colour, 0.75), alpha),
                ),
            );
        }
        y += 0.85 * rem;
        theme::text(
            &painter,
            pos2(inner.left(), y),
            &if team.cpu == 0 {
                "Human".to_owned()
            } else {
                format!("CPU · {}", team.cpu)
            },
            0.7 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let portrait = Rect::from_min_max(
            pos2(inner.right() - portrait_w, inner.center().y - 1.15 * rem),
            pos2(inner.right(), inner.center().y + 1.15 * rem),
        );
        if team.cpu == 0 {
            kit.image("s272", portrait, 0.0, Color32::WHITE);
        } else {
            kit.image("s270", portrait, -4.0, Color32::WHITE);
        }
    }

    fn play_remove_team(&mut self, kit: &mut Kit, index: usize) {
        let roster = self.modern_setup_roster();
        let at = roster.iter().position(|(team, _)| team.index == index);
        match self.modern_toggle_team(index) {
            Ok(()) => {
                kit.cue(Cue::Back);
                let next = at.and_then(|at| {
                    roster
                        .get(at + 1)
                        .or_else(|| at.checked_sub(1).and_then(|before| roster.get(before)))
                });
                kit.nav.set_focus(match next {
                    Some((team, _)) => team_id(team.index),
                    None => Id::new(ADD_TEAM),
                });
            }
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("Can't remove this team", &error);
            }
        }
    }

    // ---- Terrain ----------------------------------------------------------

    /// The diorama key of a terrain theme folder, if the battlefield has it.
    fn play_diorama_key(&self, theme_path: &str) -> Option<String> {
        let name = folder(theme_path);
        self.menu
            .diorama
            .themes()
            .iter()
            .find(|choice| choice.folder.eq_ignore_ascii_case(name))
            .map(|choice| choice.key.clone())
    }

    fn play_theme_label(&self, theme_path: &str) -> String {
        let name = folder(theme_path);
        self.menu
            .diorama
            .themes()
            .iter()
            .find(|choice| choice.folder.eq_ignore_ascii_case(name))
            .map(|choice| choice.label.clone())
            .unwrap_or_else(|| title_case(name))
    }

    /// Keep the battlefield behind the menu in the Setup terrain's theme.
    fn play_mirror_theme(&mut self) {
        let Some(theme) = self.modern_setup_terrain().theme else {
            return;
        };
        if self.menu.play.mirrored_theme.as_deref() == Some(theme.as_str()) {
            return;
        }
        if let Some(key) = self.play_diorama_key(&theme) {
            self.menu.diorama.set_theme(&key);
        }
        self.menu.play.mirrored_theme = Some(theme);
    }

    /// Ask for a terrain change: now if idle, else once the current one is
    /// ready (the latest request wins).
    fn play_terrain_change(&mut self, kit: &mut Kit, change: SetupTerrainChange) {
        if self.source.is_none() {
            kit.cue(Cue::Denied);
            kit.toast("No game data", "Choose original data in Settings first.");
            return;
        }
        if let SetupTerrainChange::Theme(theme) = &change
            && let Some(key) = self.play_diorama_key(theme)
        {
            self.menu.diorama.set_theme(&key);
            self.menu.play.mirrored_theme = Some(theme.clone());
        }
        kit.cue(if change == SetupTerrainChange::New {
            Cue::Pop
        } else {
            Cue::Adjust
        });
        self.menu.play.queued = Some(change);
        self.play_dispatch_terrain(kit);
    }

    fn play_dispatch_terrain(&mut self, kit: &mut Kit) {
        if self.menu.play.queued.is_none()
            || self.worker.busy()
            || self.modern_setup_terrain().preparing
        {
            return;
        }
        let change = self.menu.play.queued.take().expect("queued change");
        match self.modern_change_setup_terrain(change) {
            Ok(()) => self.modern_setup_terrain_started(),
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("Can't make terrain", &error);
            }
        }
    }

    fn play_terrain(&mut self, kit: &mut Kit, rect: Rect) {
        let rem = kit.rem;
        let inner = kit.panel(rect, Some("Terrain"), 42);
        let painter = kit.painter();
        let view: SetupTerrain = self.modern_setup_terrain();
        // What the controls show: a queued change wins over the current one.
        let (shown_theme, shown_kind) = match &self.menu.play.queued {
            Some(SetupTerrainChange::Theme(theme)) => (Some(theme.clone()), view.kind),
            Some(SetupTerrainChange::Kind(kind)) => (view.theme.clone(), Some(*kind)),
            _ => (view.theme.clone(), view.kind),
        };
        let meta = match (&view.code, view.drawn) {
            (_, true) => "Drawn terrain".to_owned(),
            (Some(code), false) => format!("Code {code}"),
            (None, false) if view.preparing => "Preparing…".to_owned(),
            (None, false) => "Original landscape".to_owned(),
        };
        theme::text_in(
            &painter,
            Rect::from_min_max(
                pos2(inner.left(), inner.top() - 2.6 * rem),
                pos2(inner.right(), inner.top() - 2.6 * rem + 2.0 * rem),
            ),
            vec2(1.0, 0.5),
            &meta,
            0.9 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );

        // Preview, controls and New terrain, centred below the head.
        let preview_h = inner.width() * 696.0 / 1920.0;
        let controls_h = 2.8 * rem;
        let button_h = 3.0 * rem;
        let block = preview_h + 1.0 * rem + controls_h + 0.8 * rem + button_h;
        let top = inner.top() + ((inner.height() - block) / 2.0).max(0.0);
        let preview = Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), preview_h));
        self.play_preview(kit, preview, view.preparing);

        let row_y = preview.bottom() + 1.0 * rem;
        let carousel_w = (12.5 * rem).min(inner.width() * 0.55);
        let segment_w = (10.0 * rem).min(inner.width() - carousel_w - 0.6 * rem);
        let left = inner.center().x - (carousel_w + 0.6 * rem + segment_w) / 2.0;
        let carousel = Rect::from_min_size(pos2(left, row_y), vec2(carousel_w, controls_h));
        let segment = Rect::from_min_size(
            pos2(carousel.right() + 0.6 * rem, row_y + 0.1 * rem),
            vec2(segment_w, controls_h - 0.2 * rem),
        );
        let themes = self.modern_setup_themes();
        let theme_label = shown_theme
            .as_deref()
            .map(|theme| self.play_theme_label(theme))
            .unwrap_or_else(|| "Theme".to_owned());
        let carousel_id = Id::new("menu-play-theme");
        kit.nav.prefer(carousel_id);
        let step = kit.carousel(carousel_id, carousel, "Theme", &theme_label);
        if step != 0 {
            match step_theme(&themes, shown_theme.as_deref(), step) {
                Some(next) => self.play_terrain_change(kit, SetupTerrainChange::Theme(next)),
                None => {
                    kit.cue(Cue::Denied);
                    kit.toast("No themes", "This data folder has no terrain themes.");
                }
            }
        }
        let mut kind = match shown_kind {
            Some(TerrainKind::Open) => 0,
            Some(TerrainKind::Cavern) => 1,
            None => usize::MAX,
        };
        if kit.segmented(
            Id::new("menu-play-kind"),
            segment,
            &["Open", "Cavern"],
            &mut kind,
        ) {
            let kind = if kind == 1 {
                TerrainKind::Cavern
            } else {
                TerrainKind::Open
            };
            self.play_terrain_change(kit, SetupTerrainChange::Kind(kind));
        }
        let new = Rect::from_center_size(
            pos2(
                inner.center().x,
                carousel.bottom() + 0.8 * rem + button_h / 2.0,
            ),
            vec2(11.5 * rem, button_h),
        );
        let state = kit.button(
            Id::new(NEW_TERRAIN),
            new,
            "New terrain",
            ButtonStyle::Primary,
            true,
        );
        kit.glyph(
            pos2(new.left() + 1.5 * rem, new.center().y),
            Action::Alt,
            kit.device(),
        );
        if state.activated {
            self.play_terrain_change(kit, SetupTerrainChange::New);
        }
    }

    fn play_preview(&mut self, kit: &mut Kit, rect: Rect, preparing: bool) {
        let rem = kit.rem;
        let id = Id::new("menu-play-terrain-preview");
        let state = kit.item(id, rect, Kind::Button, true);
        kit.describe(
            id,
            rect,
            ui::WidgetType::Button,
            "Terrain preview. Select to browse and edit terrain.",
            true,
        );
        let pop = kit.anim.focus(id, state.focused);
        let r = theme::scaled(rect, 1.0 + 0.015 * pop);
        let painter = kit.painter();
        let radius = 0.8 * rem;
        let outline = theme::rounded_outline(r, radius);
        theme::soft_shadow(
            &painter,
            &outline,
            vec2(0.0, 0.6 * rem),
            1.2 * rem,
            Color32::from_rgba_unmultiplied(0, 0, 0, 77),
        );
        theme::fill_outline(&painter, &outline, Fill::Solid(theme::SKY), 1.0);
        if let Some(texture) = &self.scene_texture {
            theme::fill_outline(
                &painter,
                &outline,
                Fill::Texture {
                    id: texture.id(),
                    cover: r,
                    uv: theme::full_uv(),
                    tint: Color32::WHITE,
                },
                1.0,
            );
        } else {
            theme::text_in(
                &painter,
                r,
                vec2(0.5, 0.5),
                if preparing || self.worker.busy() {
                    "Preparing terrain…"
                } else {
                    "No terrain yet"
                },
                1.0 * rem,
                TextStyle::Plain(theme::with_alpha(theme::WHITE, 0.7)),
            );
        }
        if preparing && self.scene_texture.is_some() {
            theme::fill_outline(&painter, &outline, Fill::Solid(theme::dusk(0.45)), 1.0);
            let dots = ".".repeat(1 + (kit.anim.time * 3.0) as usize % 3);
            theme::text_in(
                &painter,
                r,
                vec2(0.5, 0.5),
                &format!("Preparing terrain{dots}"),
                1.1 * rem,
                TextStyle::DisplayPlain(theme::WHITE),
            );
            kit.ui.ctx().request_repaint();
        }
        theme::stroke_outline(
            &painter,
            &outline,
            3.0,
            if state.focused {
                theme::CRIMSON
            } else {
                theme::INK_SOFT
            },
        );
        if state.focused || state.hovered {
            let label = "Browse terrain";
            let size = theme::measure(
                painter.ctx(),
                label,
                0.8 * rem,
                TextStyle::Plain(theme::WHITE),
            );
            let pill = Rect::from_min_max(
                pos2(
                    r.right() - 0.6 * rem - size.x - 1.6 * rem,
                    r.bottom() - 0.6 * rem - size.y - 0.6 * rem,
                ),
                r.max - vec2(0.6 * rem, 0.6 * rem),
            );
            theme::rounded(
                &painter,
                pill,
                pill.height() / 2.0,
                Fill::Solid(theme::dusk(0.75)),
            );
            theme::text_in(
                &painter,
                pill,
                vec2(0.5, 0.5),
                label,
                0.8 * rem,
                TextStyle::Plain(theme::WHITE),
            );
        }
        if state.activated {
            // The original Setup opens its landscape page from the thumbnail;
            // the menu draws that editor, starting on its browser.
            if self.worker.busy() {
                kit.cue(Cue::Denied);
                kit.toast("Terrain is preparing", "Try again in a moment.");
            } else {
                self.open_frontend_editor(EditorKind::Terrain);
                if self.shell.view() == View::Editor(EditorKind::Terrain) {
                    kit.cue(Cue::Open);
                    self.menu_terrain_enter(kit.anim.time, true);
                } else {
                    kit.cue(Cue::Denied);
                }
            }
        }
    }

    // ---- Rules ------------------------------------------------------------

    fn play_rules(&mut self, kit: &mut Kit, rect: Rect) {
        let rem = kit.rem;
        let inner = kit.panel(rect, Some("Rules"), 43);
        let gap = 0.45 * rem;
        let row_h = ((inner.height() - 6.0 * gap - 0.6 * rem) / 7.0).min(2.7 * rem);
        let mut y = inner.top();
        let mut row = |extra: f32| {
            let r = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), row_h + extra));
            y += row_h + extra + gap;
            r
        };
        let options_row = row(0.0);
        let worms_row = row(0.0);
        let turn_row = row(0.0);
        let round_row = row(0.0);
        let wins_row = row(0.0);
        let energy_row = row(0.0);
        let weapons_row = row(0.6 * rem);

        self.play_scheme_row(kit, options_row, SchemeKind::Options);

        let (worms, maximum, mixed) = self.modern_worms();
        let value = if mixed {
            "Mixed".to_owned()
        } else {
            worms.to_string()
        };
        let step = kit.stepper(
            Id::new("menu-play-worms"),
            worms_row,
            "Worms per team",
            &value,
            !self.worker.busy(),
        );
        if step != 0 {
            let next = (i32::from(worms) + step).clamp(1, i32::from(maximum)) as u8;
            if next == worms && !mixed {
                kit.cue(Cue::Denied);
            } else {
                self.modern_set_worms(next);
            }
        }
        self.play_option_stepper(kit, turn_row, "Turn time", TURN_WORD, |v| format!("{v} s"));
        self.play_option_stepper(kit, round_row, "Round time", ROUND_WORD, |v| {
            format!("{v} min")
        });
        let wins = self.modern_victories();
        let step = kit.stepper(
            Id::new("menu-play-wins"),
            wins_row,
            "Wins needed",
            &wins.to_string(),
            true,
        );
        if step != 0 {
            let next = (i32::from(wins) + step).clamp(1, 9) as u8;
            if next == wins {
                kit.cue(Cue::Denied);
            } else {
                self.modern_set_victories(next);
            }
        }
        self.play_option_stepper(kit, energy_row, "Starting energy", ENERGY_WORD, |v| {
            v.to_string()
        });
        self.play_scheme_row(kit, weapons_row, SchemeKind::Weapons);
    }

    fn play_option_stepper(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        label: &str,
        word: usize,
        format: impl Fn(i32) -> String,
    ) {
        let value = self.modern_option_word(word);
        let shown = value.map(&format).unwrap_or_else(|| "—".to_owned());
        let enabled = value.is_some() && !self.worker.busy();
        let id = Id::new(("menu-play-option", word));
        let step = kit.stepper(id, rect, label, &shown, enabled);
        if !enabled && kit.nav.focused() == Some(id) && kit.nav.actions.activate {
            kit.toast("No option scheme", "Choose an option scheme first.");
        }
        let Some(value) = value else {
            return;
        };
        if step != 0 {
            let (minimum, maximum) = option_range(word);
            let next = (value + step).clamp(minimum, maximum);
            if next == value {
                kit.cue(Cue::Denied);
            } else if let Err(error) = self.modern_set_option_word(word, next) {
                kit.cue(Cue::Denied);
                kit.toast("Can't change that", &error);
            }
        }
    }

    /// The Options row ("Default ›") and the Weapons loadout row. Left/right
    /// load the previous/next supplied scheme; Select opens its editor.
    fn play_scheme_row(&mut self, kit: &mut Kit, rect: Rect, kind: SchemeKind) {
        let rem = kit.rem;
        let (id, label) = match kind {
            SchemeKind::Options => (Id::new("menu-play-options"), "Options"),
            SchemeKind::Weapons => (Id::new("menu-play-weapons"), "Weapons"),
        };
        let busy = self.worker.busy();
        let state = kit.item(id, rect, Kind::Adjust, true);
        let scheme = self.modern_scheme_label(kind);
        kit.describe(
            id,
            rect,
            ui::WidgetType::ComboBox,
            &format!("{label}: {scheme}. Left and right change scheme; select to edit."),
            true,
        );
        let pop = kit.anim.focus(id, state.focused);
        let painter = kit.painter();
        match kind {
            SchemeKind::Options => {
                let inner = kit.field_row(rect, label, pop);
                let value = if state.focused {
                    format!("‹ {scheme} ›")
                } else {
                    format!("{scheme} ›")
                };
                let size = theme::fit_size(
                    painter.ctx(),
                    &value,
                    1.05 * rem,
                    inner.width() * 0.6,
                    TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
                );
                theme::text_in(
                    &painter,
                    inner,
                    vec2(1.0, 0.5),
                    &value,
                    size,
                    TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
                );
            }
            SchemeKind::Weapons => {
                let inner = kit.field_row(rect, "", pop);
                let text_top = inner.center().y - 1.15 * rem;
                theme::text(
                    &painter,
                    pos2(inner.left(), text_top),
                    label,
                    0.95 * rem,
                    TextStyle::Plain(theme::INK),
                );
                let name = if state.focused {
                    format!("‹ {scheme} ›")
                } else {
                    scheme.clone()
                };
                theme::text(
                    &painter,
                    pos2(inner.left(), text_top + 1.35 * rem),
                    &name,
                    0.75 * rem,
                    TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
                );
                let label_w = theme::measure(
                    painter.ctx(),
                    label,
                    0.95 * rem,
                    TextStyle::Plain(theme::INK),
                )
                .x
                .max(
                    theme::measure(
                        painter.ctx(),
                        &name,
                        0.75 * rem,
                        TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
                    )
                    .x,
                );
                let icons = self.play_loadout();
                let tile = 1.5 * rem;
                let room = inner.width() - label_w - 0.6 * rem;
                let fit = ((room + 0.15 * rem) / (tile + 0.15 * rem)).floor().max(0.0) as usize;
                let shown = icons.len().min(fit);
                let mut x = inner.right() - shown as f32 * (tile + 0.15 * rem) + 0.15 * rem;
                for icon in icons.iter().take(shown) {
                    let at = Rect::from_min_size(
                        pos2(x, inner.center().y - tile / 2.0),
                        vec2(tile, tile),
                    );
                    theme::rounded(&painter, at, 0.25 * rem, Fill::Solid(theme::dusk(0.85)));
                    kit.image(
                        &format!("weapon-{icon}"),
                        at.shrink(0.1 * rem),
                        0.0,
                        Color32::WHITE,
                    );
                    x += tile + 0.15 * rem;
                }
            }
        }
        if state.step != 0 {
            match self.modern_cycle_scheme(kind, state.step) {
                Ok(_) => kit.cue(Cue::Adjust),
                Err(error) => {
                    kit.cue(Cue::Denied);
                    kit.toast("Can't change scheme", &error);
                }
            }
        }
        if state.activated {
            if busy {
                kit.cue(Cue::Denied);
                kit.toast("Still loading", "Try again in a moment.");
            } else {
                let editor = match kind {
                    SchemeKind::Options => EditorKind::Options,
                    SchemeKind::Weapons => EditorKind::Weapons,
                };
                self.open_frontend_editor(editor);
                if self.shell.view() == View::Editor(editor) {
                    kit.cue(Cue::Open);
                    self.workshop_scheme_open(kind, kit.anim.time);
                } else {
                    kit.cue(Cue::Denied);
                }
            }
        }
    }

    /// Icons of the weapons the selected scheme stocks at the start.
    fn play_loadout(&self) -> Vec<&'static str> {
        use w2_formats::game_weapon_dispatch::GameWeaponId;
        use w2_formats::weapon_scheme::WeaponRowId;
        let Some(weapons) = self.shell.imported_weapons() else {
            return Vec::new();
        };
        let words = weapons.as_borrowed();
        LOADOUT
            .iter()
            .filter(|(label, _)| {
                WeaponRowId::iter().any(|row| {
                    GameWeaponId::from_wep_row(row).metadata().short_label == Some(*label)
                        && words.row(row).word_at(0).is_ok_and(|stock| stock != 0)
                })
            })
            .map(|(_, icon)| *icon)
            .collect()
    }

    // ---- Start and status -------------------------------------------------

    fn play_start_button(&mut self, kit: &mut Kit, screen: Rect, start: &SetupStart) -> bool {
        let rem = kit.rem;
        let label = if *start == SetupStart::Missions {
            "Missions"
        } else {
            "Start battle"
        };
        let size = vec2(19.0 * rem, 4.6 * rem);
        let rect = Rect::from_min_size(
            pos2(
                screen.right() - screen.width() * 0.04 - size.x,
                screen.bottom() - 5.2 * rem - size.y,
            ),
            size,
        );
        let ready = !matches!(start, SetupStart::Blocked(_));
        let id = Id::new(START);
        let state = kit.button(id, rect, label, ButtonStyle::Start, ready);
        kit.glyph(
            pos2(rect.right() - 2.0 * rem, rect.center().y),
            Action::Menu,
            kit.device(),
        );
        // Unavailable stays focusable: activating explains why.
        let clicked_blocked =
            !ready && state.hovered && kit.ui.input(|input| input.pointer.primary_clicked());
        let pressed_blocked = !ready && state.focused && kit.nav.actions.activate;
        state.activated || clicked_blocked || pressed_blocked
    }

    fn play_status(&mut self, kit: &mut Kit, area: Rect, screen: Rect) {
        let rem = kit.rem;
        let now = kit.anim.time;
        let status = self.modern_setup_status();
        let message = status.as_ref().map(|(text, _)| text.clone());
        if self.menu.play.status.as_ref().map(|(text, _)| text) != message.as_ref() {
            self.menu.play.status = message.map(|text| (text, now));
        }
        let Some((text, since)) = self.menu.play.status.clone() else {
            return;
        };
        let busy = status.is_some_and(|(_, busy)| busy);
        let age = (now - since) as f32;
        if text.is_empty() || (!busy && age > 8.0) {
            return;
        }
        let alpha = if busy {
            1.0
        } else {
            (8.0 - age).clamp(0.0, 1.0)
        };
        let painter = kit.painter();
        let width = (area.width() - 22.0 * rem).max(10.0 * rem);
        let galley = painter.layout(
            text.clone(),
            theme::body(0.85 * rem),
            theme::with_alpha(theme::WHITE, alpha),
            width - 1.8 * rem,
        );
        let height = galley.size().y + 0.9 * rem;
        let centre_y = screen.bottom() - 5.2 * rem - 2.3 * rem;
        let pill = Rect::from_min_size(
            pos2(area.left(), centre_y - height / 2.0),
            vec2(galley.size().x + 1.8 * rem, height),
        );
        theme::rounded(
            &painter,
            pill,
            0.8 * rem,
            Fill::Solid(theme::dusk(0.7 * alpha)),
        );
        painter.galley(
            pill.min + vec2(0.9 * rem, 0.45 * rem),
            galley,
            theme::with_alpha(theme::WHITE, alpha),
        );
        kit.ui.ctx().request_repaint();
    }

    // ---- Modals -----------------------------------------------------------

    fn play_open(&mut self, kit: &mut Kit, modal: PlayModal) {
        self.menu.play.modal = Some(modal);
        self.menu.play.opened = kit.anim.time;
        self.menu.play.modal_return = kit.nav.focused();
        self.menu.play.picker_scroll = 0.0;
        // The modal's default item (its scope has no remembered focus).
        kit.nav.set_focus(match modal {
            PlayModal::AddTeam => Id::new(("menu-play-pick", 0usize)),
            PlayModal::Ready => Id::new("menu-play-ready-go"),
        });
        // The press that opened the modal must not also activate its
        // default item this frame.
        kit.nav.actions.activate = false;
        kit.nav.actions.menu = false;
        kit.cue(Cue::Open);
    }

    fn play_close(&mut self, kit: &mut Kit, focus: Option<Id>) {
        self.menu.play.modal = None;
        if let Some(focus) = focus.or(self.menu.play.modal_return.take()) {
            kit.nav.set_focus(focus);
        }
    }

    /// Esc / B / right-click closes the open modal.
    fn play_modal_back(&mut self, kit: &mut Kit) -> bool {
        if kit.nav.actions.back {
            kit.nav.actions.back = false;
            kit.cue(Cue::Back);
            self.play_close(kit, None);
            return true;
        }
        false
    }

    fn play_add_team_modal(&mut self, kit: &mut Kit, screen: Rect) {
        let rem = kit.rem;
        if self.play_modal_back(kit) {
            return;
        }
        let rows_h = (self.modern_setup_library().len() + 1) as f32 * 3.4 * rem;
        let inner = kit.modal_box(
            screen,
            vec2(
                34.0 * rem,
                (rows_h + 15.5 * rem).clamp(22.0 * rem, 40.0 * rem),
            ),
            "Add a team",
            Some("s265"),
            self.menu.play.opened,
        );
        let selected: Vec<usize> = self
            .modern_setup_roster()
            .iter()
            .map(|(team, _)| team.index)
            .collect();
        let free: Vec<SetupTeam> = self
            .modern_setup_library()
            .into_iter()
            .filter(|team| !selected.contains(&team.index))
            .collect();
        let close_h = 3.0 * rem;
        let list = Rect::from_min_max(
            inner.min,
            pos2(inner.right(), inner.bottom() - close_h - 0.8 * rem),
        );
        let row_h = 2.9 * rem;
        let gap = 0.5 * rem;
        let rows = free.len() + 1;
        let content = rows as f32 * (row_h + gap) - gap;
        let max_scroll = (content - list.height()).max(0.0);
        // Wheel over the list scrolls it.
        if kit
            .ui
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|pos| list.contains(pos))
        {
            let wheel = kit.ui.input(|input| input.raw_scroll_delta.y);
            self.menu.play.picker_scroll -= wheel;
        }
        // Keep the focused row in view.
        let focused_row =
            (0..rows).find(|row| kit.nav.focused() == Some(Id::new(("menu-play-pick", *row))));
        if let Some(row) = focused_row {
            let top = row as f32 * (row_h + gap);
            let scroll = &mut self.menu.play.picker_scroll;
            if top < *scroll {
                *scroll = top;
            } else if top + row_h > *scroll + list.height() {
                *scroll = top + row_h - list.height();
            }
        }
        self.menu.play.picker_scroll = self.menu.play.picker_scroll.clamp(0.0, max_scroll);
        let scroll = self.menu.play.picker_scroll;
        let previous_clip = kit.ui.clip_rect();
        let (picked, create, close) = chrome::scoped(kit, |kit| {
            kit.nav.prefer(Id::new(("menu-play-pick", 0usize)));
            kit.ui.set_clip_rect(
                list.expand2(vec2(0.6 * rem, 0.3 * rem))
                    .intersect(previous_clip),
            );
            let mut picked = None;
            let mut create = false;
            for row in 0..rows {
                let r = Rect::from_min_size(
                    pos2(
                        list.left() + 0.4 * rem,
                        list.top() + row as f32 * (row_h + gap) - scroll,
                    ),
                    vec2(list.width() - 0.8 * rem, row_h),
                );
                let id = Id::new(("menu-play-pick", row));
                let team = free.get(row);
                let label = team.map_or("New team", |team| team.name.as_str());
                let state = kit.item(id, r, Kind::Button, true);
                kit.describe(id, r, ui::WidgetType::Button, label, true);
                if r.bottom() < list.top() - 1.0 || r.top() > list.bottom() + 1.0 {
                    continue;
                }
                let pop = kit.anim.focus(id, state.focused);
                let rr = theme::scaled(r, 1.0 + 0.03 * pop);
                let painter = kit.painter();
                match team {
                    Some(team) => {
                        theme::rounded(
                            &painter,
                            rr,
                            0.7 * rem,
                            Fill::Solid(if state.focused {
                                theme::WHITE
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 102)
                            }),
                        );
                        let inner = rr.shrink2(vec2(0.9 * rem, 0.0));
                        let voice = if team.cpu == 0 {
                            team.voice.clone()
                        } else {
                            format!("CPU {} · {}", team.cpu, team.voice)
                        };
                        let voice_w = theme::text_in(
                            &painter,
                            inner,
                            vec2(1.0, 0.5),
                            &voice,
                            0.75 * rem,
                            TextStyle::Plain(theme::INK_SOFT),
                        )
                        .width();
                        let size = theme::fit_size(
                            painter.ctx(),
                            &team.name,
                            1.15 * rem,
                            inner.width() - voice_w - 0.8 * rem,
                            TextStyle::DisplayPlain(theme::INK),
                        );
                        theme::text_in(
                            &painter,
                            inner,
                            vec2(0.0, 0.5),
                            &team.name,
                            size,
                            TextStyle::DisplayPlain(theme::INK),
                        );
                        if state.activated {
                            picked = Some(team.index);
                        }
                    }
                    None => {
                        if state.focused {
                            theme::rounded(
                                &painter,
                                rr,
                                0.7 * rem,
                                Fill::Solid(Color32::from_rgba_unmultiplied(255, 255, 255, 128)),
                            );
                        }
                        dashed(
                            &painter,
                            rr,
                            0.7 * rem,
                            0.5 * rem,
                            2.5,
                            if state.focused {
                                theme::CRIMSON
                            } else {
                                theme::ink(0.4)
                            },
                        );
                        theme::text_in(
                            &painter,
                            rr,
                            vec2(0.5, 0.5),
                            "+ New team",
                            1.1 * rem,
                            TextStyle::DisplayPlain(theme::INK_SOFT),
                        );
                        if state.activated {
                            create = true;
                        }
                    }
                }
            }
            kit.ui.set_clip_rect(previous_clip);
            let close = kit.button(
                Id::new("menu-play-pick-close"),
                Rect::from_center_size(
                    pos2(inner.center().x, inner.bottom() - close_h / 2.0),
                    vec2(9.0 * rem, close_h),
                ),
                "Close",
                ButtonStyle::Ghost,
                true,
            );
            (picked, create, close.activated)
        });
        if max_scroll > 0.0 {
            // A thin scroll thumb on the right edge.
            let painter = kit.painter();
            let track = Rect::from_min_max(
                pos2(list.right() + 0.3 * rem, list.top()),
                pos2(list.right() + 0.55 * rem, list.bottom()),
            );
            let share = list.height() / content;
            let thumb = Rect::from_min_size(
                pos2(
                    track.left(),
                    track.top() + track.height() * (scroll / content),
                ),
                vec2(track.width(), track.height() * share),
            );
            theme::rounded(&painter, track, 0.12 * rem, Fill::Solid(theme::ink(0.12)));
            theme::rounded(&painter, thumb, 0.12 * rem, Fill::Solid(theme::ink(0.45)));
        }
        if let Some(index) = picked {
            match self.modern_toggle_team(index) {
                Ok(()) => {
                    kit.cue(Cue::Splash);
                    self.play_close(kit, Some(team_id(index)));
                }
                Err(error) => {
                    kit.cue(Cue::Denied);
                    kit.toast("Can't add this team", &error);
                }
            }
        } else if create {
            self.play_close(kit, Some(Id::new(ADD_TEAM)));
            kit.cue(Cue::Open);
            self.menu_edit_setup_team(None);
        } else if close {
            kit.cue(Cue::Back);
            self.play_close(kit, None);
        }
    }

    fn play_ready_modal(&mut self, kit: &mut Kit, screen: Rect) {
        let rem = kit.rem;
        if self.play_modal_back(kit) {
            return;
        }
        let roster = self.modern_setup_roster();
        let terrain = self.modern_setup_terrain();
        let inner = kit.modal_box(
            screen,
            vec2(36.0 * rem, 27.0 * rem),
            "Ready for battle",
            None,
            self.menu.play.opened,
        );
        let painter = kit.painter();
        let names = roster
            .iter()
            .map(|(team, _)| team.name.as_str())
            .collect::<Vec<_>>()
            .join(" vs ");
        let galley = painter.layout(
            names,
            theme::display(1.15 * rem),
            theme::INK_SOFT,
            inner.width(),
        );
        let names_h = galley.size().y;
        painter.galley(
            pos2(inner.center().x - galley.size().x / 2.0, inner.top()),
            galley,
            theme::INK_SOFT,
        );
        let (worms, _, mixed) = self.modern_worms();
        let total: u32 = roster.iter().map(|(_, worms)| u32::from(*worms)).sum();
        let per_team = if mixed {
            "mixed per team".to_owned()
        } else {
            format!("{worms} per team")
        };
        let terrain_line = {
            let theme = terrain
                .theme
                .as_deref()
                .map(|theme| self.play_theme_label(theme));
            match (&terrain.code, terrain.drawn, theme) {
                (_, true, Some(theme)) => format!("Drawn · {theme}"),
                (Some(code), false, Some(theme)) => format!("Code {code} · {theme}"),
                _ => "Original landscape".to_owned(),
            }
        };
        let stats = [
            ("Worms", format!("{total} total · {per_team}")),
            (
                "Starting energy",
                self.modern_option_word(ENERGY_WORD)
                    .map_or_else(|| "—".to_owned(), |v| v.to_string()),
            ),
            ("Options", self.modern_scheme_label(SchemeKind::Options)),
            ("Weapons", self.modern_scheme_label(SchemeKind::Weapons)),
            ("Terrain", terrain_line),
            (
                "Water",
                terrain
                    .water
                    .as_deref()
                    .map_or_else(|| "—".to_owned(), |water| title_case(folder(water))),
            ),
            ("Wins needed", self.modern_victories().to_string()),
        ];
        let mut y = inner.top() + names_h + 1.0 * rem;
        let label_w = inner.width() * 0.42;
        for (label, value) in &stats {
            theme::text_in(
                &painter,
                Rect::from_min_size(pos2(inner.left(), y), vec2(label_w - 0.8 * rem, 1.7 * rem)),
                vec2(1.0, 0.5),
                label,
                0.9 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
            let width = inner.width() - label_w;
            let size = theme::fit_size(
                painter.ctx(),
                value,
                1.05 * rem,
                width,
                TextStyle::DisplayPlain(theme::INK),
            );
            theme::text_in(
                &painter,
                Rect::from_min_size(pos2(inner.left() + label_w, y), vec2(width, 1.7 * rem)),
                vec2(0.0, 0.5),
                value,
                size,
                TextStyle::DisplayPlain(theme::INK),
            );
            y += 1.8 * rem;
        }
        let buttons_y = inner.bottom() - 3.2 * rem;
        let width = 11.0 * rem;
        let back = Rect::from_min_size(
            pos2(inner.center().x - width - 0.5 * rem, buttons_y),
            vec2(width, 3.2 * rem),
        );
        let go = Rect::from_min_size(
            pos2(inner.center().x + 0.5 * rem, buttons_y),
            vec2(width, 3.2 * rem),
        );
        let menu = kit.nav.actions.menu;
        let (back, go) = chrome::scoped(kit, |kit| {
            kit.nav.prefer(Id::new("menu-play-ready-go"));
            let back = kit.button(
                Id::new("menu-play-ready-back"),
                back,
                "Back to setup",
                ButtonStyle::Ghost,
                true,
            );
            let go = kit.button(
                Id::new("menu-play-ready-go"),
                go,
                "Start battle",
                ButtonStyle::Primary,
                true,
            );
            (back.activated, go.activated || (menu && kit.nav.live()))
        });
        if back {
            kit.cue(Cue::Back);
            self.play_close(kit, None);
        } else if go {
            self.play_close(kit, None);
            kit.cue(Cue::Start);
            self.menu.diorama.boom_random();
            let lines = [
                audio::Line::Incoming,
                audio::Line::ComeOnThen,
                audio::Line::WatchThis,
            ];
            let line = lines[(kit.anim.time * 7.0) as usize % lines.len()];
            self.menu.audio.say(&mut self.audio, line);
            if let Err(error) = self.modern_start() {
                kit.cue(Cue::Denied);
                kit.toast("Can't start the battle", &error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_and_steps() {
        assert_eq!(folder("Data/LEVEL/CHEESE"), "CHEESE");
        assert_eq!(title_case("CHEESE"), "Cheese");
        assert_eq!(title_case("-ART_CLASS"), "Art Class");
        let themes = vec!["Data/LEVEL/A".to_owned(), "Data/LEVEL/B".to_owned()];
        assert_eq!(
            step_theme(&themes, Some("data/level/b"), 1).as_deref(),
            Some("Data/LEVEL/A")
        );
        assert_eq!(
            step_theme(&themes, None, -1).as_deref(),
            Some("Data/LEVEL/B")
        );
        assert_eq!(step_theme(&[], None, 1), None);
    }
}
