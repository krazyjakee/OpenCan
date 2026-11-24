//! Local setup: teams, terrain, rules and Start battle (takes over Setup).
//!
//! Everything here reads and changes the original Setup's retained state
//! through `frontend_ui::setup::modern` and `terrain_editor::modern_setup`:
//! the team pool and selectors, worm counts, victory target, option and
//! weapon schemes, the Setup landscape, and the original Go button.

use super::*;
use crate::desktop::frontend_ui::setup::modern::SetupStart;
use crate::desktop::terrain_editor::modern_setup::SetupTerrainChange;
use crate::scheme_library::SchemeKind;
use theme::Fill;
use widgets::ButtonStyle;

mod modals;
mod rules;
mod teams;
mod terrain;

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
}
