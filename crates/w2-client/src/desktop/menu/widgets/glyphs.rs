//! Control glyphs, section kickers and prompt-bar actions.

use w2_ui::{Color32, Pos2, Rect, Vec2, vec2};

use super::super::focus::Device;
use super::super::theme::{self, Fill, TextStyle};
use super::Kit;

impl Kit<'_> {
    /// A control glyph (keycap or pad button) centred at `centre`.
    pub fn glyph(&self, centre: Pos2, action: Action, device: Device) {
        let rem = self.rem;
        let painter = self.painter();
        let label = action.glyph(device);
        let size = 0.75 * rem;
        match device {
            Device::Xbox | Device::PlayStation
                if !matches!(action, Action::TabPrev | Action::TabNext) =>
            {
                let radius = 0.85 * rem;
                let (fill, text) = action.pad_colours(device);
                painter.circle_filled(centre, radius, fill);
                theme::text_in(
                    &painter,
                    Rect::from_center_size(centre, vec2(2.0 * radius, 2.0 * radius)),
                    vec2(0.5, 0.5),
                    label,
                    size * 1.1,
                    TextStyle::DisplayPlain(text),
                );
            }
            _ => {
                let width = theme::measure(
                    painter.ctx(),
                    label,
                    size,
                    TextStyle::DisplayPlain(theme::INK),
                )
                .x + 0.8 * rem;
                let r = Rect::from_center_size(centre, vec2(width.max(1.7 * rem), 1.7 * rem));
                theme::rounded(
                    &painter,
                    r.translate(vec2(0.0, 0.18 * rem)),
                    0.35 * rem,
                    Fill::Solid(Color32::from_rgb(0x9a, 0x8a, 0x70)),
                );
                theme::rounded(&painter, r, 0.35 * rem, Fill::Solid(theme::WHITE));
                theme::text_in(
                    &painter,
                    r,
                    vec2(0.5, 0.5),
                    label,
                    size,
                    TextStyle::DisplayPlain(theme::INK),
                );
            }
        }
    }

    /// A small section caption (kickers, column headers).
    pub fn kicker(&self, pos: Pos2, text: &str, colour: Color32) -> Vec2 {
        let spaced: String = text
            .to_uppercase()
            .chars()
            .flat_map(|c| [c, '\u{200a}'])
            .collect();
        theme::text(
            &self.painter(),
            pos,
            &spaced,
            0.72 * self.rem,
            TextStyle::Plain(colour),
        )
    }
}

/// Prompt-bar and glyph actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Confirm,
    Back,
    Alt,
    Menu,
    TabPrev,
    TabNext,
}

impl Action {
    pub fn glyph(self, device: Device) -> &'static str {
        match (self, device) {
            (Self::Confirm, Device::Keyboard) => "Enter",
            (Self::Confirm, Device::Mouse) => "Click",
            (Self::Confirm, Device::Xbox) => "A",
            (Self::Confirm, Device::PlayStation) => "✕",
            (Self::Back, Device::Keyboard) => "Esc",
            (Self::Back, Device::Mouse) => "Right-click",
            (Self::Back, Device::Xbox) => "B",
            (Self::Back, Device::PlayStation) => "○",
            (Self::Alt, Device::PlayStation) => "□",
            (Self::Alt, _) => "X",
            (Self::Menu, Device::Xbox) => "Y",
            (Self::Menu, Device::PlayStation) => "△",
            (Self::Menu, _) => "F1",
            (Self::TabPrev, Device::Xbox) => "LB",
            (Self::TabPrev, Device::PlayStation) => "L1",
            (Self::TabPrev, _) => "Q",
            (Self::TabNext, Device::Xbox) => "RB",
            (Self::TabNext, Device::PlayStation) => "R1",
            (Self::TabNext, _) => "E",
        }
    }

    fn pad_colours(self, device: Device) -> (Color32, Color32) {
        let xbox = |c| (c, Color32::WHITE);
        let ps = |c| (Color32::from_rgb(0x33, 0x33, 0x33), c);
        match (self, device) {
            (Self::Confirm, Device::Xbox) => xbox(Color32::from_rgb(0x3c, 0x9d, 0x34)),
            (Self::Back, Device::Xbox) => xbox(Color32::from_rgb(0xd0, 0x34, 0x2c)),
            (Self::Alt, Device::Xbox) => xbox(Color32::from_rgb(0x2d, 0x6b, 0xd0)),
            (Self::Menu, Device::Xbox) => (Color32::from_rgb(0xe0, 0xb3, 0x1f), theme::INK),
            (Self::Confirm, _) => ps(Color32::from_rgb(0x8f, 0xb6, 0xff)),
            (Self::Back, _) => ps(Color32::from_rgb(0xff, 0x7d, 0x7d)),
            (Self::Alt, _) => ps(Color32::from_rgb(0xff, 0x9b, 0xe6)),
            _ => ps(Color32::from_rgb(0x6f, 0xe0, 0xc4)),
        }
    }
}
