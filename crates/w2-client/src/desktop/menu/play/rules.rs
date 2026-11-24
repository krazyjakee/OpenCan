//! Local setup rules panel and weapon loadout strip.

use super::*;
use crate::desktop::frontend_ui::setup::modern::{
    ENERGY_WORD, ROUND_WORD, TURN_WORD, option_range,
};
use crate::scheme_library::SchemeKind;
use focus::Kind;
use theme::{Fill, TextStyle};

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

impl DesktopShell {
    pub(super) fn play_rules(&mut self, kit: &mut Kit, rect: Rect) {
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
}
