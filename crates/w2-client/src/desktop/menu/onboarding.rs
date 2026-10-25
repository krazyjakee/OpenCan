//! Onboarding: on first run the title leads here once, so the player picks
//! Classic or Modern controls before any battle. A choice applies and saves
//! the same preset as Settings → Controls, and the menu's record notes it was
//! made so the screen never returns.

use super::*;
use controller_input::gameplay::Bindings;
use theme::{Fill, TextStyle};

/// Classic comes first and takes the initial focus: it is the default, and
/// what Skip chooses.
const CHOICES: [(bool, &str, &str); 2] = [
    (
        true,
        "Classic controls",
        "Exactly the original game's keys, shortcuts and mouse. The arrows walk \
         and aim, Space fires.",
    ),
    (
        false,
        "Modern controls",
        "The classic keys plus WASD. The mouse aims, a click fires, the wheel \
         picks worms and the screen edges move the camera.",
    ),
];

impl DesktopShell {
    /// Where the title leads: the one-time controls choice, else Home.
    pub(super) fn menu_after_title(&mut self) -> Screen {
        if self.menu.settings.onboarded() {
            return Screen::Hub;
        }
        // Controls that differ from the built-in default were chosen in
        // Settings already; a preset would replace them, so do not ask.
        if self.game_input.applied != Bindings::default() {
            self.finish_onboarding();
            return Screen::Hub;
        }
        Screen::Onboarding
    }

    /// Apply and save the chosen preset as Settings → Controls does, and note
    /// the choice as made. A failed save still applies for this run.
    pub(super) fn choose_onboarding_controls(&mut self, classic: bool) -> Result<(), String> {
        self.game_input.choose_preset(classic);
        let saved = self.commit_game_controls();
        self.finish_onboarding();
        saved
    }

    pub(super) fn menu_onboarding(&mut self, kit: &mut Kit, screen: Rect) {
        let rem = kit.rem;
        let size = vec2(
            (46.0 * rem).min(screen.width() * 0.92),
            (25.0 * rem).min(screen.height() * 0.8),
        );
        let entrance = theme::ease_pop(self.menu.entrance(0.6));
        let panel = Rect::from_center_size(
            screen.center() + vec2(0.0, (1.0 - entrance) * 3.0 * rem),
            size,
        );
        kit.paper(panel, 1.3 * rem, 7);
        let inner = panel.shrink2(vec2(2.2 * rem, 1.8 * rem));
        let painter = kit.painter().with_clip_rect(panel);
        let mut y = inner.top();
        kit.kicker(
            pos2(inner.left(), y),
            "Before you play",
            theme::CRIMSON_DEEP,
        );
        y += 1.3 * rem;
        let title = "Choose your controls";
        let title_size = theme::fit_size(
            painter.ctx(),
            title,
            2.6 * rem,
            inner.width(),
            TextStyle::Title,
        );
        theme::text(
            &painter,
            pos2(inner.left(), y),
            title,
            title_size,
            TextStyle::Title,
        );
        y += title_size * 1.25 + 0.4 * rem;
        y += theme::paragraph(
            &painter,
            pos2(inner.left(), y),
            inner.width(),
            "Change this any time in Settings → Controls.",
            1.0 * rem,
            theme::INK_SOFT,
        );
        y += 1.0 * rem;

        let gap = 1.0 * rem;
        let width = (inner.width() - gap) / 2.0;
        let height = (inner.bottom() - y).max(6.0 * rem);
        let mut chosen = None;
        for (index, (classic, label, about)) in CHOICES.into_iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(inner.left() + index as f32 * (width + gap), y),
                vec2(width, height),
            );
            let id = Id::new(("menu-onboarding", classic));
            if classic {
                kit.nav.prefer(id);
            }
            if choice_card(kit, id, rect, label, about, classic) {
                chosen = Some(classic);
            }
        }
        // Skip (Back) takes the default rather than leaving the choice open.
        if kit.nav.actions.back && kit.nav.live() {
            kit.nav.actions.back = false;
            chosen = Some(true);
        }
        if let Some(classic) = chosen {
            kit.cue(Cue::Confirm);
            let label = if classic {
                "Classic controls"
            } else {
                "Modern controls"
            };
            match self.choose_onboarding_controls(classic) {
                Ok(()) => kit.toast(label, "Change them any time in Settings → Controls."),
                Err(error) => kit.toast(label, &error),
            }
            self.menu.request(Request::Reset(Screen::Hub));
        }
    }
}

/// One choice: a card that lifts when focused. True when chosen.
fn choice_card(kit: &mut Kit, id: Id, rect: Rect, label: &str, about: &str, default: bool) -> bool {
    let rem = kit.rem;
    let state = kit.item(id, rect, focus::Kind::Button, true);
    kit.describe(
        id,
        rect,
        ui::WidgetType::Button,
        &format!("{label}. {about}"),
        true,
    );
    let pop = kit.anim.focus(id, state.focused);
    let painter = kit.painter();
    let r = theme::scaled(rect, 1.0 + 0.03 * pop);
    let fill = theme::lerp_colour(
        theme::ink(0.08),
        Color32::from_rgba_unmultiplied(255, 255, 255, 150),
        pop.clamp(0.0, 1.0),
    );
    theme::rounded(&painter, r, 0.9 * rem, Fill::Solid(fill));
    if state.focused {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(r, 0.9 * rem),
            3.0,
            theme::CRIMSON,
        );
    }
    let inner = r.shrink2(vec2(1.1 * rem, 1.0 * rem));
    let mut y = inner.top();
    if default {
        kit.kicker(pos2(inner.left(), y), "Default", theme::CRIMSON_DEEP);
    }
    y += 1.2 * rem;
    let style = TextStyle::DisplayPlain(theme::INK);
    let size = theme::fit_size(painter.ctx(), label, 1.5 * rem, inner.width(), style);
    theme::text(&painter, pos2(inner.left(), y), label, size, style);
    y += size * 1.3;
    theme::paragraph(
        &painter.with_clip_rect(inner),
        pos2(inner.left(), y),
        inner.width(),
        about,
        0.9 * rem,
        theme::INK_SOFT,
    );
    state.activated
}
