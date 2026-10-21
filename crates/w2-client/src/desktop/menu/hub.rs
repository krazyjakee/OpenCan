//! Home: six cards over the battlefield, quick games, Quit, Help, Credits.

use super::*;
use theme::{Fill, TextStyle};
use widgets::ButtonStyle;

struct Card {
    screen: Screen,
    kicker: &'static str,
    title: &'static str,
    art: (&'static str, &'static str),
    line: audio::Line,
}

const CARDS: [Card; 6] = [
    Card {
        screen: Screen::Play,
        kicker: "Local battle",
        title: "Play",
        art: ("s211", "s218"),
        line: audio::Line::ComeOnThen,
    },
    Card {
        screen: Screen::Online,
        kicker: "Multiplayer",
        title: "Online",
        art: ("s438", "s439"),
        line: audio::Line::Hello,
    },
    Card {
        screen: Screen::Missions,
        kicker: "Campaign",
        title: "Missions",
        art: ("s262", "s264"),
        line: audio::Line::YesSir,
    },
    Card {
        screen: Screen::Teams,
        kicker: "Barracks",
        title: "Teams",
        art: ("s265", "s266"),
        line: audio::Line::Excellent,
    },
    Card {
        screen: Screen::Workshop,
        kicker: "Editors",
        title: "Workshop",
        art: ("s216", "s217"),
        line: audio::Line::WatchThis,
    },
    Card {
        screen: Screen::Settings,
        kicker: "Options",
        title: "Settings",
        art: ("s334", "s335"),
        line: audio::Line::Hmm,
    },
];

/// Resting tilt of each card's art, in degrees.
const TILTS: [f32; 6] = [0.0, 1.4, -1.2, 1.0, -1.6, 1.2];

impl DesktopShell {
    pub(super) fn menu_hub(&mut self, kit: &mut Kit, area: Rect) {
        let rem = kit.rem;
        let screen = kit.ui.ctx().content_rect();
        let narrow = screen.width() / screen.height() < 4.0 / 3.0;
        let gap = screen.width() * 0.016;
        let cards_top = area.top() + screen.height() * 0.05;
        let card_height = (screen.height() * 0.42).min(24.0 * rem);
        let hero_height = (screen.height() * 0.5).min(29.0 * rem);
        let base = cards_top + hero_height + 2.0 * rem;

        // Column widths: 1.55fr for Play, 1fr for the rest (3 columns when narrow).
        let rects: Vec<Rect> = if narrow {
            let width = (area.width() - 2.0 * gap) / 3.0;
            let height = card_height * 0.7;
            (0..6)
                .map(|i| {
                    let (col, row) = (i % 3, i / 3);
                    Rect::from_min_size(
                        pos2(
                            area.left() + col as f32 * (width + gap),
                            cards_top + 3.0 * rem + row as f32 * (height + 3.5 * rem),
                        ),
                        vec2(width, height),
                    )
                })
                .collect()
        } else {
            let unit = (area.width() - 5.0 * gap) / 6.55;
            let mut x = area.left();
            (0..6)
                .map(|i| {
                    let width = if i == 0 { unit * 1.55 } else { unit };
                    let height = if i == 0 { hero_height } else { card_height };
                    let rect = Rect::from_min_max(pos2(x, base - height), pos2(x + width, base));
                    x += width + gap;
                    rect
                })
                .collect()
        };
        let teams = self.team_panel.library_count();
        let online_sub = "Internet · Local network";
        let mut chosen = None;
        let focused_index = CARDS
            .iter()
            .position(|card| kit.nav.focused() == Some(Id::new(("menu-hub-card", card.title))));
        // Draw unfocused cards first so the focused one rises above them.
        let mut order: Vec<usize> = (0..6).collect();
        if let Some(focused) = focused_index {
            order.retain(|i| *i != focused);
            order.push(focused);
        }
        for index in order {
            let card = &CARDS[index];
            let id = Id::new(("menu-hub-card", card.title));
            if index == 0 {
                kit.nav.prefer(id);
            }
            let sub = match card.screen {
                Screen::Play => "Hotseat · vs Computer · up to 6 teams".to_owned(),
                Screen::Online => online_sub.to_owned(),
                Screen::Missions => "45 missions · Password resume".to_owned(),
                Screen::Teams => match teams {
                    Some(count) => format!("{count} teams · {} worms", count * 8),
                    None => "Your squads and their voices".to_owned(),
                },
                Screen::Workshop => "Terrain · Schemes · Voices".to_owned(),
                _ => "Audio · Video · Controls".to_owned(),
            };
            let state = self.hub_card(
                kit,
                id,
                rects[index],
                card,
                &sub,
                index,
                focused_index.is_some_and(|f| f != index),
            );
            if state.activated {
                chosen = Some(index);
            }
        }

        // Quick games and the footer.
        let row = base + 1.6 * rem;
        let quick = vec2(10.0 * rem, 2.8 * rem);
        let one = Rect::from_min_size(pos2(area.left(), row), quick);
        let two = Rect::from_min_size(pos2(one.right() + 0.8 * rem, row), quick);
        let quick_one = kit.button(
            Id::new("menu-hub-quick-1"),
            one,
            "Quick 1 Player",
            ButtonStyle::Primary,
            true,
        );
        let quick_two = kit.button(
            Id::new("menu-hub-quick-2"),
            two,
            "Quick 2 Player",
            ButtonStyle::Primary,
            true,
        );
        let footer = one.bottom() + 1.2 * rem;
        let door = Rect::from_min_size(pos2(area.left(), footer), vec2(8.0 * rem, 4.0 * rem));
        let quit = self.hub_door(kit, door);
        let help = Rect::from_min_size(
            pos2(door.right() + 0.8 * rem, footer + 0.6 * rem),
            vec2(5.0 * rem, 2.6 * rem),
        );
        let credits = Rect::from_min_size(
            pos2(help.right() + 0.8 * rem, help.top()),
            vec2(6.2 * rem, 2.6 * rem),
        );
        let help = kit.button(
            Id::new("menu-hub-help"),
            help,
            "Help",
            ButtonStyle::Ghost,
            true,
        );
        let credits = kit.button(
            Id::new("menu-hub-credits"),
            credits,
            "Credits",
            ButtonStyle::Ghost,
            true,
        );

        if kit.nav.actions.menu && kit.nav.live() {
            kit.nav.set_focus(Id::new(("menu-hub-card", "Play")));
        }
        if let Some(index) = chosen {
            let card = &CARDS[index];
            self.menu.audio.say(&mut self.audio, card.line);
            self.menu_open(kit, card.screen);
        }
        if quick_one.activated {
            self.open_quick_game(super::team_editor::ai_games::QuickTeams::HumanComputer);
        }
        if quick_two.activated {
            self.open_quick_game(super::team_editor::ai_games::QuickTeams::Humans);
        }
        if quit {
            self.menu.request(Request::Open(Dialog::Quit));
        }
        if help.activated {
            let ctx = kit.ui.ctx().clone();
            self.open_frontend_help(&ctx);
        }
        if credits.activated {
            self.menu.request(Request::Open(Dialog::Credits));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn hub_card(
        &mut self,
        kit: &mut Kit,
        id: Id,
        rect: Rect,
        card: &Card,
        sub: &str,
        index: usize,
        dimmed: bool,
    ) -> focus::ItemState {
        let rem = kit.rem;
        let state = kit.item(id, rect, focus::Kind::Button, true);
        kit.describe(
            id,
            rect,
            ui::WidgetType::Button,
            &format!("{}: {sub}", card.title),
            true,
        );
        let pop = kit.anim.focus(id, state.focused);
        let hero = index == 0;
        // Cards rise from below as the hub opens, one after another.
        let stagger =
            ((self.menu.now - self.menu.entered.0) as f32 - 0.08 - index as f32 * 0.045) / 0.6;
        let rise = if kit.anim.reduce_motion {
            1.0
        } else {
            theme::ease_pop(stagger.clamp(0.0, 1.0))
        };
        let r = theme::scaled(rect, 1.0 + 0.07 * pop)
            .translate(vec2(0.0, -1.6 * rem * pop + (1.0 - rise) * 2.2 * rem));
        kit.paper(r, 1.1 * rem, 100 + index as u32);
        let painter = kit.painter();
        if state.focused {
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(r.expand(4.0), 1.2 * rem),
                3.0,
                theme::CRIMSON,
            );
        }
        // Art sticks out of the top of the card.
        let wiggle = if state.focused && !kit.anim.reduce_motion {
            let t = kit.anim.toward(id.with("wiggle"), 1.0, 2.0);
            let w = (t * 3.0 * std::f32::consts::PI).sin() * 6.0 * (1.0 - t);
            -3.0 + w
        } else {
            kit.anim.toward(id.with("wiggle"), 0.0, 1e6);
            TILTS[index]
        };
        let art_width = r.width() * if hero { 0.66 } else { 0.82 };
        let name = if state.focused {
            card.art.1
        } else {
            card.art.0
        };
        if let Some(texture) = kit.art.get(name) {
            let height = texture.size.y / texture.size.x * art_width;
            let scale = 1.0 + 0.12 * pop;
            let art = Rect::from_center_size(
                pos2(r.center().x, r.top() + height * (0.5 - 0.34)),
                vec2(art_width, height) * scale,
            );
            theme::image_rotated(
                &painter,
                texture.id,
                art.translate(vec2(0.0, 0.4 * rem)),
                theme::full_uv(),
                wiggle,
                Color32::from_rgba_unmultiplied(0, 0, 0, 70),
            );
            theme::image_rotated(
                &painter,
                texture.id,
                art,
                theme::full_uv(),
                wiggle,
                Color32::WHITE,
            );
        }
        // Text block at the bottom.
        let inner = r.shrink2(vec2(1.1 * rem, 1.2 * rem));
        let title_size = theme::fit_size(
            painter.ctx(),
            card.title,
            if hero { 3.4 * rem } else { 2.3 * rem },
            inner.width(),
            TextStyle::Title,
        );
        let sub_galley = painter.layout(
            sub.to_owned(),
            theme::body(0.8 * rem),
            theme::INK_SOFT,
            inner.width(),
        );
        let icons = if hero { 2.6 * rem } else { 0.0 };
        let title_h = theme::measure(painter.ctx(), card.title, title_size, TextStyle::Title).y;
        let mut y = inner.bottom() - icons - sub_galley.size().y - title_h - 1.4 * rem;
        kit.kicker(pos2(inner.left(), y), card.kicker, theme::CRIMSON_DEEP);
        y += 1.2 * rem;
        theme::text(
            &painter,
            pos2(inner.left(), y),
            card.title,
            title_size,
            TextStyle::Title,
        );
        y += title_h + 0.2 * rem;
        painter.galley(pos2(inner.left(), y), sub_galley.clone(), theme::INK_SOFT);
        if hero {
            let y = inner.bottom() - 2.2 * rem;
            for (i, icon) in [
                "bazooka",
                "grenade",
                "sheep",
                "banana",
                "holy",
                "supersheep",
            ]
            .iter()
            .enumerate()
            {
                let tile = Rect::from_min_size(
                    pos2(inner.left() + i as f32 * 2.3 * rem, y),
                    vec2(1.9 * rem, 1.9 * rem),
                );
                theme::rounded(&painter, tile, 0.35 * rem, Fill::Solid(theme::dusk(0.85)));
                kit.image(
                    &format!("weapon-{icon}"),
                    tile.shrink(0.15 * rem),
                    0.0,
                    Color32::WHITE,
                );
            }
        }
        if dimmed {
            let outline = theme::torn_outline(r, 1.1 * rem, 0.32 * rem, 100 + index as u32);
            theme::fill_outline(
                &painter,
                &outline,
                Fill::Solid(Color32::from_rgba_unmultiplied(20, 8, 2, 40)),
                1.0,
            );
        }
        if stagger < 1.0 {
            kit.ui.ctx().request_repaint();
        }
        state
    }

    /// The Quit door: art 233, opening (234) when focused.
    fn hub_door(&mut self, kit: &mut Kit, rect: Rect) -> bool {
        let rem = kit.rem;
        let id = Id::new("menu-hub-quit");
        let state = kit.item(id, rect, focus::Kind::Button, true);
        kit.describe(id, rect, ui::WidgetType::Button, "Quit", true);
        let pop = kit.anim.focus(id, state.focused);
        let r = theme::scaled(rect, 1.0 + 0.05 * pop);
        let painter = kit.painter();
        theme::rounded(
            &painter,
            r,
            0.8 * rem,
            Fill::Solid(if state.focused {
                theme::with_alpha(Color32::from_rgb(138, 13, 34), 0.85)
            } else {
                theme::dusk(0.6)
            }),
        );
        if state.focused {
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(r, 0.8 * rem),
                2.0,
                theme::GOLD,
            );
        }
        let art = Rect::from_min_size(
            r.min + vec2(0.4 * rem, 0.3 * rem),
            vec2(2.8 * rem, r.height() - 0.6 * rem),
        );
        kit.image(
            if state.focused { "234" } else { "233" },
            art,
            0.0,
            Color32::WHITE,
        );
        theme::text_in(
            &painter,
            Rect::from_min_max(pos2(art.right() + 0.5 * rem, r.top()), r.max),
            vec2(0.0, 0.5),
            "Quit",
            1.3 * rem,
            TextStyle::DisplayPlain(theme::WHITE),
        );
        if state.activated {
            kit.cue(Cue::Open);
        }
        state.activated
    }
}
