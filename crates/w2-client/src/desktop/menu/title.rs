//! The title: the flag over the battlefield and "Press any button".

use super::*;
use theme::{Fill, TextStyle};

impl DesktopShell {
    pub(super) fn menu_title(&mut self, kit: &mut Kit, screen: Rect) {
        let rem = kit.rem;
        let time = kit.anim.time as f32;
        let entrance = theme::ease_pop((self.menu.entrance(1.0) * 1.0).min(1.0));
        let painter = kit.painter();
        let mut y = screen.top() + screen.height() * 0.09;
        let brand: String = "OPENCAN".chars().flat_map(|c| [c, '\u{2009}']).collect();
        let brand = brand.trim_end();
        let size = 3.6 * rem;
        let measured = theme::measure(painter.ctx(), brand, size, TextStyle::Heading);
        let label = "Press any button";
        let label_size = theme::measure(
            painter.ctx(),
            label,
            1.6 * rem,
            TextStyle::DisplayPlain(theme::WHITE),
        );
        let footer = Rect::from_min_max(
            pos2(screen.left(), screen.bottom() - 2.4 * rem),
            pos2(screen.right(), screen.bottom() - 0.8 * rem),
        );
        if let Some(logo) = kit.art.get("logo") {
            // Everything under the logo (brand, subtitle and the pulsing
            // pill) must end above the version footer.
            // Short, wide screens shrink the logo rather than overlap it.
            let pill_height = (label_size.y + 1.6 * rem) * 1.06 + 8.0;
            let below =
                -2.0 * rem + measured.y + 0.2 * rem + 3.2 * rem + 2.0 * rem + pill_height / 2.0;
            let room = (footer.top() - 0.4 * rem - y - below).max(0.0);
            let width = (screen.width() * 0.46)
                .min(screen.height() * 0.7)
                .min(room * logo.size.x / logo.size.y);
            let height = logo.size.y / logo.size.x * width;
            let drop = (1.0 - entrance) * -0.4 * screen.height();
            let sway = if kit.anim.reduce_motion {
                0.0
            } else {
                2.5 * (time * std::f32::consts::TAU / 4.0).sin()
            };
            let degrees = -25.0 * (1.0 - entrance) + sway;
            let rect = Rect::from_min_size(
                pos2(screen.center().x - width / 2.0, y + drop),
                vec2(width, height),
            );
            theme::image_rotated(
                &painter,
                logo.id,
                rect.translate(vec2(0.0, 0.6 * rem)),
                theme::full_uv(),
                degrees,
                Color32::from_rgba_unmultiplied(0, 0, 0, 100),
            );
            theme::image_rotated(
                &painter,
                logo.id,
                rect,
                theme::full_uv(),
                degrees,
                Color32::WHITE,
            );
            y = rect.bottom() - 2.0 * rem;
        } else {
            y += 8.0 * rem;
        }
        // Brand line, letter-spaced, with an ink outline.
        let pos = pos2(screen.center().x - measured.x / 2.0, y);
        for (dx, dy) in [
            (-2.0, 0.0),
            (2.0, 0.0),
            (0.0, -2.0),
            (0.0, 2.0),
            (-1.4, -1.4),
            (1.4, 1.4),
            (-1.4, 1.4),
            (1.4, -1.4),
        ] {
            theme::text(
                &painter,
                pos + vec2(dx, dy),
                brand,
                size,
                TextStyle::DisplayPlain(theme::INK),
            );
        }
        theme::text(&painter, pos, brand, size, TextStyle::Heading);
        y += measured.y + 0.2 * rem;
        let sub = "A MODERN, UNOFFICIAL WORMS REBUILD";
        let sub: String = sub.chars().flat_map(|c| [c, '\u{200a}']).collect();
        theme::text_in(
            &painter,
            Rect::from_min_size(pos2(screen.left(), y), vec2(screen.width(), 1.6 * rem)),
            vec2(0.5, 0.5),
            &sub,
            1.0 * rem,
            TextStyle::Plain(theme::with_alpha(theme::WHITE, 0.85)),
        );
        y += 3.2 * rem;

        // Press any button.
        let pulse = if kit.anim.reduce_motion {
            0.0
        } else {
            0.5 + 0.5 * (time * std::f32::consts::TAU / 1.6).sin()
        };
        let pill = Rect::from_center_size(
            pos2(screen.center().x, y + 2.0 * rem),
            label_size + vec2(4.0 * rem, 1.6 * rem),
        );
        let id = Id::new("menu-title-start");
        kit.nav.prefer(id);
        let state = kit.item(id, pill, focus::Kind::Button, true);
        kit.describe(id, pill, ui::WidgetType::Button, label, true);
        let pill = theme::scaled(pill, 1.0 + 0.06 * pulse);
        let outline = theme::rounded_outline(pill, pill.height() / 2.0);
        theme::soft_shadow(
            &painter,
            &outline,
            Vec2::ZERO,
            1.6 * rem,
            theme::with_alpha(theme::GOLD, 0.35 * pulse),
        );
        theme::fill_outline(&painter, &outline, Fill::Solid(theme::dusk(0.75)), 1.0);
        theme::stroke_outline(&painter, &outline, 3.0, theme::GOLD);
        theme::stroke_outline(
            &painter,
            &theme::rounded_outline(pill.expand(4.0), pill.height() / 2.0 + 4.0),
            2.5,
            theme::CRIMSON,
        );
        theme::text_in(
            &painter,
            pill,
            vec2(0.5, 0.5),
            label,
            1.6 * rem * (1.0 + 0.06 * pulse),
            TextStyle::DisplayPlain(theme::WHITE),
        );
        let version = format!("v{} · OpenCan", env!("CARGO_PKG_VERSION"));
        // Centred along the bottom, clear of the prompt bar on the right.
        theme::text_in(
            &painter,
            footer,
            vec2(0.5, 0.5),
            &version,
            0.75 * rem,
            TextStyle::Plain(theme::with_alpha(theme::WHITE, 0.55)),
        );

        // A click away from the button drops a bomb on the island.
        let clicked_elsewhere = !state.hovered
            && kit.ui.input(|input| input.pointer.primary_clicked())
            && kit.nav.live();
        if clicked_elsewhere && let Some(pos) = kit.ui.input(|input| input.pointer.interact_pos()) {
            self.menu.diorama.boom_at(pos, 22.0);
        }
        let any = kit.nav.actions.any
            || kit.nav.actions.activate
            || kit.nav.actions.back
            || state.activated;
        if any && !clicked_elsewhere {
            kit.nav.actions = focus::Actions::default();
            self.menu.greeted = true;
            self.menu.audio.say(&mut self.audio, audio::Line::Hello);
            kit.cue(Cue::Confirm);
            // First run asks for the controls before Home (onboarding.rs).
            let next = self.menu_after_title();
            self.menu.request(Request::Reset(next));
        }
    }
}
