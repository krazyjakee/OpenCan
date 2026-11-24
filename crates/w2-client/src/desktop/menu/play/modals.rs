//! Local setup modals: Add a team and Ready for battle.

use super::*;
use crate::desktop::frontend_ui::setup::modern::{ENERGY_WORD, SetupTeam};
use crate::scheme_library::SchemeKind;
use focus::Kind;
use theme::{Fill, TextStyle};
use widgets::ButtonStyle;

impl DesktopShell {
    pub(super) fn play_open(&mut self, kit: &mut Kit, modal: PlayModal) {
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

    pub(super) fn play_add_team_modal(&mut self, kit: &mut Kit, screen: Rect) {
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
        if kit
            .ui
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|pos| list.contains(pos))
        {
            let wheel = kit.ui.input(|input| input.raw_scroll_delta.y);
            self.menu.play.picker_scroll -= wheel;
        }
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

    pub(super) fn play_ready_modal(&mut self, kit: &mut Kit, screen: Rect) {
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
