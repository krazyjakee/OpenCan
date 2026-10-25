//! The Controls page: the real gameplay bindings and classic shortcuts, in
//! Keyboard / Mouse / Controller columns, with the Settings capture flow.

use super::*;
use controller_input::gameplay::{Binding, Column, Control, Shortcut, Target, control_label};
use focus::Device;
use w2_platform::controller::GameButton;
use widgets::ButtonStyle;

const COLUMNS: [(Column, &str); 4] = [
    (Column::Key, "Keyboard"),
    (Column::AltKey, "Second key"),
    (Column::Mouse, "Mouse"),
    (Column::Pad, "Controller"),
];

/// Row height of the bindings table.
const LINE: f32 = 2.3;

fn key_name(key: ui::Key) -> &'static str {
    match key {
        ui::Key::ArrowUp => "Up",
        ui::Key::ArrowDown => "Down",
        ui::Key::ArrowLeft => "Left",
        ui::Key::ArrowRight => "Right",
        ui::Key::Escape => "Esc",
        ui::Key::Backspace => "Backspace",
        ui::Key::Backtick => "`",
        ui::Key::Minus => "-",
        ui::Key::Plus => "+",
        ui::Key::Equals => "=",
        ui::Key::Comma => ",",
        ui::Key::Period => ".",
        ui::Key::Slash => "/",
        ui::Key::Backslash => "\\",
        ui::Key::Semicolon => ";",
        ui::Key::Quote => "'",
        ui::Key::OpenBracket => "[",
        ui::Key::CloseBracket => "]",
        ui::Key::PageUp => "Page Up",
        ui::Key::PageDown => "Page Down",
        key => key.name(),
    }
}

fn mouse_name(button: ui::PointerButton) -> &'static str {
    match button {
        ui::PointerButton::Primary => "Left click",
        ui::PointerButton::Secondary => "Right click",
        ui::PointerButton::Middle => "Middle click",
        ui::PointerButton::Extra1 => "Mouse 4",
        ui::PointerButton::Extra2 => "Mouse 5",
    }
}

/// A pad button named as the player's controller labels it.
fn pad_name(button: GameButton, device: Device) -> &'static str {
    let playstation = device == Device::PlayStation;
    match button {
        GameButton::Up => "D-pad up",
        GameButton::Down => "D-pad down",
        GameButton::Left => "D-pad left",
        GameButton::Right => "D-pad right",
        GameButton::South if playstation => "✕",
        GameButton::East if playstation => "○",
        GameButton::West if playstation => "□",
        GameButton::North if playstation => "△",
        GameButton::South => "A",
        GameButton::East => "B",
        GameButton::West => "X",
        GameButton::North => "Y",
        GameButton::LeftShoulder if playstation => "L1",
        GameButton::RightShoulder if playstation => "R1",
        GameButton::LeftTrigger if playstation => "L2",
        GameButton::RightTrigger if playstation => "R2",
        GameButton::LeftShoulder => "LB",
        GameButton::RightShoulder => "RB",
        GameButton::LeftTrigger => "LT",
        GameButton::RightTrigger => "RT",
        GameButton::Start if playstation => "Options",
        GameButton::Select if playstation => "Share",
        GameButton::Start => "Menu",
        GameButton::Select => "View",
    }
}

fn binding_name(binding: Option<Binding>, device: Device) -> &'static str {
    match binding {
        None => "—",
        Some(Binding::Key(key)) => key_name(key),
        Some(Binding::Mouse(button)) => mouse_name(button),
        Some(Binding::Pad(button)) => pad_name(button, device),
    }
}

fn waiting(column: Column) -> &'static str {
    match column {
        Column::Key | Column::AltKey => "Press a key…",
        Column::Mouse => "Click a button…",
        Column::Pad => "Press a button…",
    }
}

impl DesktopShell {
    pub(super) fn settings_controls(&mut self, kit: &mut Kit, rows: &mut Rows) {
        let rem = kit.rem;
        self.finish_capture(kit);
        let capturing = self.game_input.capturing();

        // The two presets, as on the original Settings page.
        let rect = rows.row(kit, ROW);
        let half = (rect.width() - 0.8 * rem) / 2.0;
        let modern = Rect::from_min_size(rect.min, vec2(half, rect.height()));
        let classic = Rect::from_min_size(
            pos2(modern.right() + 0.8 * rem, rect.top()),
            vec2(half, rect.height()),
        );
        for (rect, classic, label, help) in [
            (
                modern,
                false,
                "Modern controls",
                "The classic keys plus WASD; the mouse aims, fires, picks worms and moves the camera.",
            ),
            (
                classic,
                true,
                "Classic controls",
                "Exactly the original game's keys, shortcuts and mouse.",
            ),
        ] {
            let id = Id::new(("menu-settings-preset", classic));
            if kit
                .button(id, rect, label, ButtonStyle::Ghost, capturing.is_none())
                .activated
            {
                self.game_input.choose_preset(classic);
                self.settle_controls(kit);
            }
            rows.track(kit, id, rect, help);
        }

        type Field = fn(&mut controller_input::gameplay::MousePlay) -> &mut bool;
        let switches: [(&str, &str, &str, Field); 3] = [
            (
                "menu-settings-mouse-aim",
                "Mouse aims",
                "The crosshair follows the pointer. The arrow keys still aim.",
                |play| &mut play.aim,
            ),
            (
                "menu-settings-wheel-worm",
                "Wheel selects worm",
                "Each wheel notch over the battlefield selects the next worm, when the rules allow it.",
                |play| &mut play.wheel_worm,
            ),
            (
                "menu-settings-edge-pan",
                "Edge scrolling",
                "Rest the pointer at a screen edge to move the camera. Dragging no longer pans.",
                |play| &mut play.edge_pan,
            ),
        ];
        for (name, label, help, field) in switches {
            let id = Id::new(name);
            let rect = rows.row(kit, ROW);
            let mut value = *field(self.game_input.mouse_play());
            if kit.toggle(id, rect, label, &mut value, capturing.is_none()) {
                *field(self.game_input.mouse_play()) = value;
                self.settle_controls(kit);
            }
            rows.track(kit, id, rect, help);
        }

        // Column headers.
        let rect = rows.row(kit, 1.2);
        let cells = cell_rects(rect, rem);
        kit.kicker(rect.min, "Action", theme::CRIMSON_DEEP);
        for ((_, name), cell) in COLUMNS.iter().zip(cells) {
            kit.kicker(
                pos2(cell.left() + 0.4 * rem, rect.top()),
                name,
                theme::CRIMSON_DEEP,
            );
        }

        for control in Control::ALL {
            self.binding_row(kit, rows, Target::Control(control), control_label(control));
        }
        rows.kicker(kit, "Classic shortcuts");
        for shortcut in Shortcut::ALL.into_iter().filter(|s| s.remappable()) {
            let label = shortcut.label();
            self.binding_row(kit, rows, Target::Shortcut(shortcut), &label);
        }
        rows.text(
            kit,
            "The stick also walks and aims. Double-tap vertical jump for a backflip. Escape and Tab stay with the menus.",
            0.8,
            theme::INK_SOFT,
        );
    }

    fn binding_row(&mut self, kit: &mut Kit, rows: &mut Rows, target: Target, label: &str) {
        let rem = kit.rem;
        let rect = rows.row(kit, LINE);
        let cells = cell_rects(rect, rem);
        let name = Rect::from_min_max(rect.min, pos2(cells[0].left() - 0.6 * rem, rect.bottom()));
        fitted(
            kit,
            name,
            label,
            0.9 * rem,
            TextStyle::Plain(theme::INK),
            0.0,
        );
        let capturing = self.game_input.capturing();
        let device = kit.device();
        for ((column, column_name), cell) in COLUMNS.into_iter().zip(cells) {
            let id = Id::new(("menu-settings-binding", format!("{target:?}"), column as u8));
            let waiting_here = capturing == Some((target, column));
            // Shortcuts have no second key.
            let single = matches!((target, column), (Target::Shortcut(_), Column::AltKey));
            let state = kit.item(
                id,
                cell,
                focus::Kind::Button,
                !single && (capturing.is_none() || waiting_here),
            );
            let value = binding_name(self.game_input.cell_binding(target, column), device);
            kit.describe(
                id,
                cell,
                ui::WidgetType::Button,
                &format!("{label}, {column_name}: {value}"),
                true,
            );
            paint_cell(
                kit,
                id,
                cell,
                if waiting_here { waiting(column) } else { value },
                state.focused,
                waiting_here,
            );
            if capturing.is_none() && state.activated {
                kit.ui.ctx().memory_mut(|memory| memory.request_focus(id));
                self.game_input.begin_capture(target, column, id);
                self.menu.settings.capturing = true;
                self.menu.settings.message.clear();
                kit.cue(Cue::Open);
            } else if capturing.is_none() && state.focused && kit.nav.actions.alt {
                kit.nav.actions.alt = false;
                match self.game_input.clear_binding(target, column) {
                    Ok(()) => {
                        kit.cue(Cue::Toggle);
                        self.settle_controls(kit);
                    }
                    Err(error) => {
                        kit.cue(Cue::Denied);
                        self.menu.settings.message = error.to_owned();
                    }
                }
            }
            let help = if waiting_here {
                match column {
                    Column::Pad => "Press one controller button. Select cancels.".to_owned(),
                    Column::AltKey if matches!(target, Target::Shortcut(_)) => {
                        "Shortcuts take one key.".to_owned()
                    }
                    _ => "Press one input. Escape cancels.".to_owned(),
                }
            } else {
                format!("Select to rebind {}. X clears it.", label.to_lowercase())
            };
            rows.track(kit, id, cell, &help);
        }
    }

    /// A capture that started here has ended: apply what it chose.
    fn finish_capture(&mut self, kit: &mut Kit) {
        if !self.menu.settings.capturing || self.game_input.capturing().is_some() {
            return;
        }
        self.menu.settings.capturing = false;
        if let Some(id) = kit.nav.focused() {
            kit.ui.ctx().memory_mut(|memory| memory.surrender_focus(id));
        }
        if self.game_input.draft_pending() {
            kit.cue(Cue::Toggle);
            self.settle_controls(kit);
        } else {
            // Canceled, or refused (taken, reserved): the reason is shown.
            kit.cue(Cue::Back);
            self.menu.settings.message = self.game_input.message.clone();
        }
    }

    /// Apply and save the draft bindings at once.
    fn settle_controls(&mut self, kit: &mut Kit) {
        self.menu.settings.message = match self.commit_game_controls() {
            Ok(()) => String::new(),
            Err(error) => {
                kit.cue(Cue::Denied);
                error
            }
        };
    }
}

/// Keyboard, Second key, Mouse and Controller cells at the right of a row.
fn cell_rects(rect: Rect, rem: f32) -> [Rect; 4] {
    let width = 7.4 * rem;
    let gap = 0.5 * rem;
    let mut x = rect.right() - 4.0 * width - 3.0 * gap;
    [0, 1, 2, 3].map(|_| {
        let cell = Rect::from_min_size(
            pos2(x, rect.top() + 0.15 * rem),
            vec2(width, rect.height() - 0.3 * rem),
        );
        x += width + gap;
        cell
    })
}

fn paint_cell(kit: &mut Kit, id: Id, rect: Rect, text: &str, focused: bool, waiting: bool) {
    let rem = kit.rem;
    let pop = kit.anim.focus(id, focused);
    let painter = kit.painter();
    let r = theme::scaled(rect, 1.0 + 0.04 * pop);
    let fill = if waiting {
        let pulse = 0.5 + 0.5 * (kit.anim.time as f32 * 5.0).sin();
        kit.ui.ctx().request_repaint();
        theme::lerp_colour(theme::GOLD, theme::PAPER, 0.5 * pulse)
    } else {
        theme::lerp_colour(
            theme::ink(0.08),
            Color32::from_rgba_unmultiplied(255, 255, 255, 150),
            pop.clamp(0.0, 1.0),
        )
    };
    theme::rounded(&painter, r, 0.5 * rem, theme::Fill::Solid(fill));
    if focused || waiting {
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(r, 0.5 * rem),
            2.0,
            theme::CRIMSON,
        );
    }
    let colour = if text == "—" {
        theme::ink(0.4)
    } else {
        theme::INK
    };
    let inner = r.shrink2(vec2(0.4 * rem, 0.0));
    fitted(
        kit,
        inner,
        text,
        0.9 * rem,
        TextStyle::DisplayPlain(colour),
        0.5,
    );
}
