//! Frame around every screen: vignette, top bar, prompt bar, toasts and the
//! menu-wide dialogs (Quit, Credits, What's new, player card, update).

use super::*;
use theme::{Fill, TextStyle};

/// Darken the edges, and dim the battlefield behind deeper screens.
pub(super) fn vignette(painter: &ui::Painter, rect: Rect, depth: u8) {
    if depth > 0 {
        painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(8, 4, 12, 105));
    }
    // A radial vignette on a coarse grid: clear inside 55%, .55 black at the corners.
    let (cols, rows) = (16, 10);
    let mut mesh = ui::Mesh::default();
    for row in 0..=rows {
        for col in 0..=cols {
            let u = col as f32 / cols as f32;
            let v = row as f32 / rows as f32;
            let dx = (u - 0.5) * 2.0;
            let dy = (v - 0.45) * 2.0;
            let d = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;
            let radial = ((d - 0.55) / 0.45).clamp(0.0, 1.0) * 0.55;
            let top = ((0.18 - v) / 0.18).clamp(0.0, 1.0) * 0.35;
            let bottom = ((v - 0.8) / 0.2).clamp(0.0, 1.0) * 0.45;
            let alpha = 1.0 - (1.0 - radial) * (1.0 - top) * (1.0 - bottom);
            mesh.vertices.push(ui::Vertex {
                pos: pos2(
                    rect.left() + u * rect.width(),
                    rect.top() + v * rect.height(),
                ),
                uv: Pos2::ZERO,
                color: theme::with_alpha(Color32::BLACK, alpha),
            });
        }
    }
    let stride = cols as u32 + 1;
    for row in 0..rows as u32 {
        for col in 0..cols as u32 {
            let a = row * stride + col;
            mesh.indices
                .extend([a, a + 1, a + stride + 1, a, a + stride + 1, a + stride]);
        }
    }
    painter.add(ui::Shape::mesh(mesh));
}

/// Bottom-right prompts; returns a clicked prompt's action.
pub(super) fn prompt_bar(
    kit: &mut Kit,
    screen: Rect,
    prompts: &[(Action, &str)],
) -> Option<Action> {
    let rem = kit.rem;
    let device = kit.nav.device;
    let painter = kit.painter();
    let y = screen.bottom() - 1.3 * rem - 0.85 * rem;
    let mut x = screen.right() - screen.width() * 0.04;
    let mut clicked = None;
    for (index, (action, label)) in prompts.iter().enumerate().rev() {
        let label_size = theme::measure(
            painter.ctx(),
            label,
            0.9 * rem,
            TextStyle::Plain(theme::WHITE),
        );
        let glyph_text = action.glyph(device);
        let glyph_width = match device {
            Device::Xbox | Device::PlayStation
                if !matches!(action, Action::TabPrev | Action::TabNext) =>
            {
                1.7 * rem
            }
            _ => (theme::measure(
                painter.ctx(),
                glyph_text,
                0.75 * rem,
                TextStyle::DisplayPlain(theme::INK),
            )
            .x + 0.8 * rem)
                .max(1.7 * rem),
        };
        let width = glyph_width + 0.5 * rem + label_size.x;
        let rect = Rect::from_min_size(pos2(x - width, y - 0.85 * rem), vec2(width, 1.7 * rem));
        x -= width + 1.4 * rem;
        // Tabs show the previous-tab glyph bare beside the next-tab prompt.
        if *action == Action::TabNext {
            let prev = Action::TabPrev.glyph(device);
            let w = (theme::measure(
                painter.ctx(),
                prev,
                0.75 * rem,
                TextStyle::DisplayPlain(theme::INK),
            )
            .x + 0.8 * rem)
                .max(1.7 * rem);
            kit.glyph(
                pos2(x + 1.4 * rem - 0.5 * rem - w / 2.0 - 0.0, y),
                Action::TabPrev,
                device,
            );
            x -= w + 0.5 * rem;
        }
        kit.glyph(pos2(rect.left() + glyph_width / 2.0, y), *action, device);
        theme::text(
            &painter,
            pos2(
                rect.left() + glyph_width + 0.5 * rem,
                y - label_size.y / 2.0 + 0.05 * rem,
            ),
            label,
            0.9 * rem,
            TextStyle::Plain(theme::WHITE),
        );
        let response = kit
            .ui
            .interact(rect, Id::new(("menu-prompt", index)), ui::Sense::click());
        if response.clicked() {
            clicked = Some(*action);
        }
    }
    clicked
}

/// The big centred toast.
pub(super) fn toast(kit: &mut Kit, screen: Rect) {
    let Some(toast) = kit.toast.clone() else {
        return;
    };
    let t = ((kit.anim.time - toast.started) / 1.8) as f32;
    if t >= 1.0 {
        *kit.toast = None;
        return;
    }
    kit.ui.ctx().request_repaint();
    let rem = kit.rem;
    let (scale, alpha) = if t < 0.2 {
        (0.3 + 0.75 * theme::ease_out(t / 0.2), (t / 0.2).min(1.0))
    } else if t < 0.8 {
        (1.05 - 0.05 * ((t - 0.2) / 0.6), 1.0)
    } else {
        (1.0 + 0.2 * (t - 0.8) / 0.2, 1.0 - (t - 0.8) / 0.2)
    };
    let painter = kit.painter();
    let size = 4.2 * rem * scale;
    let centre = pos2(screen.center().x, screen.top() + screen.height() * 0.42);
    let measured = theme::measure(painter.ctx(), &toast.title, size, TextStyle::Heading);
    let pos = centre - measured / 2.0;
    for (dx, dy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
        theme::text(
            &painter,
            pos + vec2(dx, dy),
            &toast.title,
            size,
            TextStyle::DisplayPlain(theme::with_alpha(theme::INK, alpha)),
        );
    }
    theme::text(
        &painter,
        pos + vec2(0.0, 0.25 * rem),
        &toast.title,
        size,
        TextStyle::DisplayPlain(theme::with_alpha(theme::CRIMSON_DEEP, alpha)),
    );
    theme::text(
        &painter,
        pos,
        &toast.title,
        size,
        TextStyle::DisplayPlain(theme::with_alpha(theme::WHITE, alpha)),
    );
    if !toast.sub.is_empty() {
        let sub = Rect::from_center_size(
            centre + vec2(0.0, measured.y / 2.0 + 1.2 * rem),
            vec2(screen.width(), 2.0 * rem),
        );
        theme::text_in(
            &painter,
            sub,
            vec2(0.5, 0.5),
            &toast.sub,
            1.2 * rem,
            TextStyle::Plain(theme::with_alpha(theme::WHITE, alpha)),
        );
    }
}

impl Kit<'_> {
    /// Backdrop and paper box of a modal; returns the inner rect. Draw the
    /// modal's items inside `nav.scoped`.
    pub fn modal_box(
        &mut self,
        screen: Rect,
        size: Vec2,
        title: &str,
        art: Option<&str>,
        opened: f64,
    ) -> Rect {
        let rem = self.rem;
        let t = if self.anim.reduce_motion {
            1.0
        } else {
            (((self.anim.time - opened) / 0.45) as f32).clamp(0.0, 1.0)
        };
        let painter = self.painter();
        painter.rect_filled(
            screen,
            0.0,
            Color32::from_rgba_unmultiplied(10, 4, 0, (140.0 * (t * 2.0).min(1.0)) as u8),
        );
        let pop = theme::ease_pop(t);
        let size = vec2(
            size.x.min(screen.width() * 0.9),
            size.y.min(screen.height() * 0.88),
        );
        let rect = Rect::from_center_size(
            screen.center() + vec2(0.0, (1.0 - pop) * 3.0 * rem),
            size * (0.85 + 0.15 * pop),
        );
        self.paper(rect, 1.3 * rem, 11);
        let mut top = rect.top() + 1.6 * rem;
        if let Some(art) = art {
            let art_rect = Rect::from_center_size(
                pos2(rect.center().x, rect.top() - 0.4 * rem),
                vec2(8.0 * rem, 8.0 * rem),
            );
            if self.image(art, art_rect, 0.0, Color32::WHITE).is_some() {
                top = art_rect.bottom() + 0.4 * rem;
            }
        }
        if !title.is_empty() {
            let size = theme::fit_size(
                painter.ctx(),
                title,
                2.2 * rem,
                rect.width() - 3.6 * rem,
                TextStyle::Title,
            );
            let measured = theme::measure(painter.ctx(), title, size, TextStyle::Title);
            theme::text(
                &painter,
                pos2(rect.center().x - measured.x / 2.0, top),
                title,
                size,
                TextStyle::Title,
            );
            top += measured.y + 0.8 * rem;
        }
        if t < 1.0 {
            painter.ctx().request_repaint();
        }
        Rect::from_min_max(
            pos2(rect.left() + 1.8 * rem, top),
            pos2(rect.right() - 1.8 * rem, rect.bottom() - 1.6 * rem),
        )
    }
}

impl DesktopShell {
    pub(super) fn menu_top_bar(&mut self, kit: &mut Kit, screen: Rect) {
        let rem = kit.rem;
        let painter = kit.painter();
        let left = screen.left() + screen.width() * 0.04;
        let top = screen.top() + 1.0 * rem;
        let mut x = left;
        if let Some(logo) = kit.art.get("logo") {
            let height = 4.4 * rem;
            let width = logo.size.x / logo.size.y * height;
            let rect = Rect::from_min_size(pos2(x, top - 0.6 * rem), vec2(width, height));
            theme::image_rotated(
                &painter,
                logo.id,
                rect.translate(vec2(0.0, 0.25 * rem)),
                theme::full_uv(),
                -4.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 90),
            );
            theme::image_rotated(
                &painter,
                logo.id,
                rect,
                theme::full_uv(),
                -4.0,
                Color32::WHITE,
            );
            x += width + 1.2 * rem;
        }
        // Breadcrumbs.
        let stack = self.menu.stack.clone();
        let crumbs: Vec<&str> = stack
            .iter()
            .filter(|s| **s != Screen::Title)
            .map(|s| s.crumb())
            .collect();
        let base = top + 0.6 * rem;
        for (index, crumb) in crumbs.iter().enumerate() {
            let last = index + 1 == crumbs.len();
            let size = if last { 2.1 * rem } else { 2.1 * rem * 0.7 };
            let y = base + (2.1 * rem - size) * 0.7;
            let measured = if last {
                theme::text(&painter, pos2(x, y), crumb, size, TextStyle::Heading)
            } else {
                theme::text(
                    &painter,
                    pos2(x, y),
                    crumb,
                    size,
                    TextStyle::DisplayPlain(theme::with_alpha(theme::WHITE, 0.65)),
                )
            };
            x += measured.x + 0.6 * rem;
            if !last {
                theme::text(
                    &painter,
                    pos2(x, y),
                    "›",
                    size,
                    TextStyle::DisplayPlain(theme::with_alpha(theme::WHITE, 0.65)),
                );
                x += 1.4 * rem;
            }
        }
        // Profile chip: nation flag and player name.
        let (name, nation) = self.multiplayer.identity();
        let name = if name.is_empty() {
            "Player".to_owned()
        } else {
            name.to_owned()
        };
        let label_size = theme::measure(
            painter.ctx(),
            &name,
            1.1 * rem,
            TextStyle::DisplayPlain(theme::WHITE),
        );
        let chip_w = label_size.x + 5.0 * rem;
        let chip = Rect::from_min_size(
            pos2(screen.right() - screen.width() * 0.04 - chip_w, top),
            vec2(chip_w, 3.0 * rem),
        );
        let id = Id::new("menu-profile-chip");
        let state = kit.item(id, chip, focus::Kind::Button, true);
        kit.describe(
            id,
            chip,
            ui::WidgetType::Button,
            &format!("Player card: {name}"),
            true,
        );
        let pop = kit.anim.focus(id, state.focused);
        let r = theme::scaled(chip, 1.0 + 0.08 * pop);
        let outline = theme::rounded_outline(r, r.height() / 2.0);
        let fill = if state.focused {
            theme::with_alpha(Color32::from_rgb(138, 13, 34), 0.85)
        } else {
            theme::dusk(0.62)
        };
        theme::fill_outline(&painter, &outline, Fill::Solid(fill), 1.0);
        theme::stroke_outline(
            &painter,
            &outline,
            2.0,
            if state.focused {
                theme::GOLD
            } else {
                Color32::from_rgba_unmultiplied(255, 250, 240, 64)
            },
        );
        let flag = Rect::from_center_size(
            pos2(r.left() + 0.5 * rem + 1.2 * rem, r.center().y),
            vec2(2.4 * rem, 2.0 * rem),
        );
        if let Some(art) = flags::Flag::of(kit.art, nation) {
            theme::rounded(
                &painter,
                flag.expand(1.0),
                0.3 * rem,
                Fill::Solid(theme::INK),
            );
            art.paint(&painter, flag);
        }
        theme::text(
            &painter,
            pos2(flag.right() + 0.6 * rem, r.center().y - label_size.y / 2.0),
            &name,
            1.1 * rem,
            TextStyle::DisplayPlain(theme::WHITE),
        );
        if state.activated {
            kit.cue(Cue::Open);
            self.menu.request(Request::Open(Dialog::PlayerCard));
        }
    }

    pub(super) fn menu_dialog(&mut self, kit: &mut Kit, screen: Rect, dialog: Dialog) {
        let rem = kit.rem;
        match dialog {
            Dialog::Quit => self.quit_dialog(kit, screen, rem),
            Dialog::Credits => self.credits_dialog(kit, screen, rem),
            Dialog::Changelog => self.changelog_dialog(kit, screen, rem),
            Dialog::PlayerCard => self.player_card(kit, screen, rem),
            Dialog::Update => self.update_dialog(kit, screen, rem),
        }
    }

    fn quit_dialog(&mut self, kit: &mut Kit, screen: Rect, rem: f32) {
        let inner = kit.modal_box(
            screen,
            vec2(34.0 * rem, 22.0 * rem),
            "Leaving so soon?",
            None,
            0.0,
        );
        let painter = kit.painter();
        let art_rect = Rect::from_center_size(
            pos2(inner.center().x, inner.top() + 3.4 * rem),
            vec2(6.0 * rem, 6.0 * rem),
        );
        let message_top = art_rect.bottom() + 0.8 * rem;
        theme::text_in(
            &painter,
            Rect::from_min_size(
                pos2(inner.left(), message_top),
                vec2(inner.width(), 1.5 * rem),
            ),
            vec2(0.5, 0.5),
            "The worms will only start a war without you.",
            1.0 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        let buttons_y = inner.bottom() - 3.4 * rem;
        let width = 9.0 * rem;
        let stay = Rect::from_min_size(
            pos2(inner.center().x - width - 0.5 * rem, buttons_y),
            vec2(width, 3.0 * rem),
        );
        let quit = Rect::from_min_size(
            pos2(inner.center().x + 0.5 * rem, buttons_y),
            vec2(width, 3.0 * rem),
        );
        let (stay_state, quit_state) = scoped(kit, |kit| {
            kit.nav.prefer(Id::new("menu-quit-stay"));
            let stay = kit.button(
                Id::new("menu-quit-stay"),
                stay,
                "Stay",
                ButtonStyle::Ghost,
                true,
            );
            let quit = kit.button(
                Id::new("menu-quit-go"),
                quit,
                "Quit",
                ButtonStyle::Primary,
                true,
            );
            (stay, quit)
        });
        kit.image(
            if quit_state.focused { "234" } else { "233" },
            art_rect,
            0.0,
            Color32::WHITE,
        );
        if stay_state.activated {
            self.menu.request(Request::Close);
        }
        if quit_state.activated {
            self.menu.audio.say(&mut self.audio, audio::Line::ByeBye);
            self.menu.request(Request::Quit);
        }
    }

    fn credits_dialog(&mut self, kit: &mut Kit, screen: Rect, rem: f32) {
        let inner = kit.modal_box(screen, vec2(36.0 * rem, 24.0 * rem), "Credits", None, 0.0);
        let painter = kit.painter();
        let mut y = inner.top();
        theme::text(
            &painter,
            pos2(inner.left(), y),
            "Worms 2",
            1.4 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );
        y += 2.0 * rem;
        y += theme::paragraph(
            &painter,
            pos2(inner.left(), y),
            inner.width(),
            "Worms 2 is © Team17 Software, 1997. The art, sounds and music in these menus are read from your own copy of the game.",
            0.95 * rem,
            theme::INK,
        );
        y += 1.0 * rem;
        theme::paragraph(
            &painter,
            pos2(inner.left(), y),
            inner.width(),
            "OpenCan is an unofficial, open-source port. It is not affiliated with or endorsed by Team17.",
            0.95 * rem,
            theme::INK,
        );
        let close = Rect::from_center_size(
            pos2(inner.center().x, inner.bottom() - 1.5 * rem),
            vec2(9.0 * rem, 3.0 * rem),
        );
        let state = scoped(kit, |kit| {
            kit.nav.prefer(Id::new("menu-credits-close"));
            kit.button(
                Id::new("menu-credits-close"),
                close,
                "Close",
                ButtonStyle::Primary,
                true,
            )
        });
        if state.activated {
            self.menu.request(Request::Close);
        }
    }

    fn player_card(&mut self, kit: &mut Kit, screen: Rect, rem: f32) {
        let inner = kit.modal_box(
            screen,
            vec2(56.0 * rem, 40.0 * rem),
            "Player card",
            None,
            0.0,
        );
        let (name, nation) = {
            let (name, nation) = self.multiplayer.identity();
            (name.to_owned(), nation)
        };
        let painter = kit.painter();
        theme::text(
            &painter,
            inner.min,
            "Name",
            0.95 * rem,
            TextStyle::Plain(theme::INK),
        );
        let mut draft = name.clone();
        let field = Rect::from_min_size(
            inner.min + vec2(0.0, 1.6 * rem),
            vec2(inner.width().min(24.0 * rem), 2.8 * rem),
        );
        let grid = Rect::from_min_max(pos2(inner.left(), field.bottom() + 1.2 * rem), inner.max);
        // Unknown (no nation), then Nations 1 to 49 as the original offers.
        let nations: Vec<u8> = (0..=49).collect();
        // Fit every flag: the most columns of at least 4.4rem, rows to suit.
        let columns = ((grid.width() / (4.4 * rem)).floor() as usize).max(1);
        let rows = nations.len().div_ceil(columns);
        let cell = vec2(
            grid.width() / columns as f32,
            (grid.height() / rows as f32).min(4.6 * rem),
        );
        let names: Vec<String> = nations.iter().map(|n| self.nation_name(*n)).collect();
        let chosen = scoped(kit, |kit| {
            kit.text_field(
                Id::new("menu-player-name"),
                field,
                &mut draft,
                "Your name",
                16,
                false,
            );
            let mut chosen = None;
            for (index, (&choice, label)) in nations.iter().zip(&names).enumerate() {
                let at = pos2(
                    grid.left() + (index % columns) as f32 * cell.x,
                    grid.top() + (index / columns) as f32 * cell.y,
                );
                let rect = Rect::from_min_size(at, cell - vec2(0.3 * rem, 0.3 * rem));
                let id = Id::new(("menu-nation", choice));
                let state = kit.item(id, rect, focus::Kind::Button, true);
                kit.describe(id, rect, ui::WidgetType::RadioButton, label, true);
                let painter = kit.painter();
                let selected = nation == choice;
                if selected || state.focused {
                    theme::rounded(
                        &painter,
                        rect,
                        0.5 * rem,
                        Fill::Solid(if selected {
                            theme::with_alpha(theme::CRIMSON, 0.85)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 140)
                        }),
                    );
                }
                let label_height = (0.62 * rem).min(rect.height() * 0.25);
                let flag_area = Rect::from_min_max(
                    rect.min + vec2(0.2 * rem, 0.15 * rem),
                    pos2(
                        rect.right() - 0.2 * rem,
                        rect.bottom() - label_height - 0.25 * rem,
                    ),
                );
                if let Some(art) = flags::Flag::of(kit.art, choice) {
                    art.paint(&painter, theme::contain(flag_area, vec2(44.0, 36.0)));
                }
                let size = theme::fit_size(
                    painter.ctx(),
                    label,
                    label_height,
                    rect.width() - 0.2 * rem,
                    TextStyle::Plain(theme::INK),
                );
                let colour = if selected { theme::WHITE } else { theme::INK };
                theme::text_in(
                    &painter,
                    Rect::from_min_max(pos2(rect.left(), flag_area.bottom()), rect.max),
                    vec2(0.5, 0.5),
                    label,
                    size,
                    TextStyle::Plain(colour),
                );
                if state.activated {
                    chosen = Some(choice);
                }
            }
            chosen
        });
        if draft != name || chosen.is_some() {
            self.set_player_identity(&draft, chosen.unwrap_or(nation));
        }
        if chosen.is_some() {
            kit.cue(Cue::Toggle);
            self.menu.request(Request::Close);
        }
    }
}

impl DesktopShell {
    /// A nation's name from the original string table (392 Unknown, 391 the
    /// United Kingdom, then 393 onwards), or its number.
    fn nation_name(&self, nation: u8) -> String {
        let id = match nation {
            0 => 392,
            1 => 391,
            n => 391 + u16::from(n),
        };
        self.menu_panel
            .original_string(id)
            // The original table runs "Puerto Rico" together.
            .map(|name| match name {
                "Puertorico" => "Puerto Rico".to_owned(),
                name => name.to_owned(),
            })
            .unwrap_or_else(|| match nation {
                0 => "Unknown".to_owned(),
                n => format!("Nation {n}"),
            })
    }
}

use widgets::ButtonStyle;

/// Run `add` with items in the scope above the screen's.
pub(super) fn scoped<R>(kit: &mut Kit, add: impl FnOnce(&mut Kit) -> R) -> R {
    kit.nav.enter_scope();
    let result = add(kit);
    kit.nav.leave_scope();
    result
}
