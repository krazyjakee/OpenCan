//! Workshop: four tool cards opening the terrain, weapon, option and
//! speech-bank editors.
//!
//! The editors are the shell's Library features. Opening one enters the
//! Library and the feature view as the original frontend does; the menu then
//! draws Options, Weapons and Voices as modals over the cards, and Terrain as
//! its own screen above the Workshop (terrain.rs, shared with Play). Leaving
//! any editor returns through the Library to Home, where the menu resumes on
//! the Workshop.

use super::*;
use theme::TextStyle;

mod banks;
pub(super) mod controls;
mod schemes;
mod terrain;

/// What the Workshop screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct WorkshopState {
    /// The Workshop entered the shell's Library to open an editor.
    away: bool,
    /// When the open editor modal appeared.
    opened: f64,
    schemes: schemes::SchemeModal,
    banks: banks::BankModal,
    terrain: terrain::TerrainScreen,
}

struct Tool {
    kind: EditorKind,
    title: &'static str,
    sub: &'static str,
    art: (&'static str, &'static str),
}

const TOOLS: [Tool; 4] = [
    Tool {
        kind: EditorKind::Terrain,
        title: "Terrain",
        sub: "Draw · Import · Generate",
        art: ("238", "239"),
    },
    Tool {
        kind: EditorKind::Weapons,
        title: "Weapons",
        sub: "Ammo · Delay · Power",
        art: ("235", "237"),
    },
    Tool {
        kind: EditorKind::Options,
        title: "Options",
        sub: "Timing · Wind · Crates",
        art: ("275", "278"),
    },
    Tool {
        kind: EditorKind::SoundBanks,
        title: "Voices",
        sub: "Preview · Import WAV",
        art: ("257", "258"),
    },
];

/// Editors the menu draws as modals over the cards.
fn modern_editor(kind: EditorKind) -> bool {
    matches!(
        kind,
        EditorKind::Options | EditorKind::Weapons | EditorKind::SoundBanks
    )
}

impl DesktopShell {
    pub(super) fn menu_workshop(&mut self, kit: &mut Kit, area: Rect) {
        let open = match self.shell.view() {
            View::LibraryFeature(kind) if self.menu_workshop_owns(kind) => Some(kind),
            _ => None,
        };
        if let Some(tool) = self.workshop_cards(kit, area)
            && open.is_none()
        {
            self.workshop_open(kit, tool);
        }
        let screen = kit.ui.ctx().content_rect();
        match open {
            Some(EditorKind::Options) => {
                self.workshop_scheme_modal(kit, screen, crate::scheme_library::SchemeKind::Options)
            }
            Some(EditorKind::Weapons) => {
                self.workshop_scheme_modal(kit, screen, crate::scheme_library::SchemeKind::Weapons)
            }
            Some(EditorKind::SoundBanks) => self.workshop_bank_modal(kit, screen),
            _ => {}
        }
    }

    /// The four cards, centred in a row. Returns the activated tool.
    fn workshop_cards(&mut self, kit: &mut Kit, area: Rect) -> Option<usize> {
        let rem = kit.rem;
        let screen = kit.ui.ctx().content_rect();
        let row = area.shrink2(vec2(screen.width() * 0.04, 0.0));
        let gap = screen.width() * 0.02;
        let width = (row.width() - 3.0 * gap) / 4.0;
        let focused = (0..TOOLS.len())
            .find(|index| kit.nav.focused() == Some(Id::new(("menu-workshop-tool", *index))));
        // The focused card rises above its neighbours.
        let mut order: Vec<usize> = (0..TOOLS.len()).filter(|i| Some(*i) != focused).collect();
        order.extend(focused);
        let mut chosen = None;
        for index in order {
            let tool = &TOOLS[index];
            let id = Id::new(("menu-workshop-tool", index));
            if index == 0 {
                kit.nav.prefer(id);
            }
            let art_width = width * 0.72;
            let art_height = kit.art.get(tool.art.0).map_or(art_width, |texture| {
                texture.size.y / texture.size.x * art_width
            });
            let height = 1.4 * rem
                + art_height
                + 0.7 * rem
                + 0.6 * rem
                + 2.4 * rem
                + 0.4 * rem
                + 1.1 * rem
                + 1.6 * rem;
            let rect = Rect::from_min_size(
                pos2(
                    row.left() + index as f32 * (width + gap),
                    row.center().y - height / 2.0,
                ),
                vec2(width, height),
            );
            if self
                .workshop_card(kit, id, rect, index, art_height)
                .activated
            {
                chosen = Some(index);
            }
        }
        chosen
    }

    fn workshop_card(
        &mut self,
        kit: &mut Kit,
        id: Id,
        rect: Rect,
        index: usize,
        art_height: f32,
    ) -> focus::ItemState {
        let rem = kit.rem;
        let tool = &TOOLS[index];
        let state = kit.item(id, rect, focus::Kind::Button, true);
        kit.describe(
            id,
            rect,
            ui::WidgetType::Button,
            &format!("{}: {}", tool.title, tool.sub),
            true,
        );
        let pop = kit.anim.focus(id, state.focused);
        // Cards rise in one after another as the screen opens.
        let stagger = ((self.menu.now - self.menu.entered.0) as f32 - index as f32 * 0.05) / 0.55;
        let rise = if kit.anim.reduce_motion {
            1.0
        } else {
            theme::ease_pop(stagger.clamp(0.0, 1.0))
        };
        if stagger < 1.0 {
            kit.ui.ctx().request_repaint();
        }
        let r = theme::scaled(rect, 1.0 + 0.05 * pop)
            .translate(vec2(0.0, (1.0 - rise) * 2.2 * rem - rem * pop));
        kit.paper(r, 1.2 * rem, 200 + index as u32);
        let painter = kit.painter();
        if state.focused {
            theme::stroke_outline(
                &painter,
                &theme::rounded_outline(r.expand(4.0), 1.3 * rem),
                3.0,
                theme::CRIMSON,
            );
        }
        let scale = r.width() / rect.width();
        let art_width = r.width() * 0.72;
        let art = Rect::from_min_size(
            pos2(r.center().x - art_width / 2.0, r.top() + 1.4 * rem * scale),
            vec2(art_width, art_height * scale),
        );
        let name = if state.focused {
            tool.art.1
        } else {
            tool.art.0
        };
        if let Some(texture) = kit.art.get(name) {
            let at = theme::scaled(theme::contain(art, texture.size), 1.0 + 0.06 * pop);
            let tilt = -4.0 * pop;
            theme::image_rotated(
                &painter,
                texture.id,
                at.translate(vec2(0.0, 0.35 * rem)),
                theme::full_uv(),
                tilt,
                Color32::from_rgba_unmultiplied(0, 0, 0, 60),
            );
            theme::image_rotated(
                &painter,
                texture.id,
                at,
                theme::full_uv(),
                tilt,
                Color32::WHITE,
            );
        }
        let mut y = art.bottom() + 1.3 * rem;
        let title_size = theme::fit_size(
            painter.ctx(),
            tool.title,
            2.0 * rem,
            r.width() - 2.0 * rem,
            TextStyle::Title,
        );
        let title = theme::measure(painter.ctx(), tool.title, title_size, TextStyle::Title);
        theme::text(
            &painter,
            pos2(r.center().x - title.x / 2.0, y),
            tool.title,
            title_size,
            TextStyle::Title,
        );
        y += title.y + 0.4 * rem;
        theme::text_in(
            &painter,
            Rect::from_min_size(pos2(r.left(), y), vec2(r.width(), 1.1 * rem)),
            vec2(0.5, 0.5),
            tool.sub,
            0.8 * rem,
            TextStyle::Plain(theme::INK_SOFT),
        );
        state
    }

    /// Enter the Library feature for a tool, as the original frontend does.
    fn workshop_open(&mut self, kit: &mut Kit, index: usize) {
        let kind = TOOLS[index].kind;
        if self.shell.view() != View::Home || self.shell.enter(Destination::Library).is_err() {
            kit.cue(Cue::Denied);
            return;
        }
        self.menu.workshop.away = true;
        self.open_frontend_editor(kind);
        if self.shell.view() != View::LibraryFeature(kind) {
            self.workshop_return_home();
            kit.cue(Cue::Denied);
            return;
        }
        kit.cue(Cue::Open);
        self.menu.workshop.opened = kit.anim.time;
        match kind {
            EditorKind::Options | EditorKind::Weapons => {
                self.data_message.clear();
                let scheme = if kind == EditorKind::Options {
                    crate::scheme_library::SchemeKind::Options
                } else {
                    crate::scheme_library::SchemeKind::Weapons
                };
                let defaults = self.modern_scheme_start(scheme);
                self.menu.workshop.schemes.reset(defaults);
            }
            EditorKind::SoundBanks => self.menu.workshop.banks.reset(),
            EditorKind::Terrain => self.menu_terrain_enter(kit.anim.time, false),
            _ => {}
        }
    }

    /// Leave the open editor (its own Back), then return Home.
    pub(super) fn workshop_close_editor(&mut self) {
        if matches!(self.shell.view(), View::LibraryFeature(_)) {
            self.back();
        }
        self.workshop_return_home();
    }

    /// From the Library the Workshop came through, back to Home.
    pub(super) fn workshop_return_home(&mut self) {
        if self.shell.view() == View::Library {
            self.back();
        }
        if self.shell.view() == View::Home {
            self.menu.workshop.away = false;
        }
    }

    /// Whether the Workshop draws this Library feature as a modal.
    pub(super) fn menu_workshop_owns(&self, kind: EditorKind) -> bool {
        self.menu.workshop.away && modern_editor(kind)
    }

    /// The Terrain screen went back to the Library: continue Home, where the
    /// menu resumes the Workshop.
    pub(super) fn menu_workshop_resume(&mut self) {
        if self.menu.workshop.away && matches!(self.shell.view(), View::Library | View::Home) {
            self.workshop_return_home();
        }
    }
}
