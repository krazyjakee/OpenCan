//! Local setup terrain panel, preview and diorama theme mirroring.

use super::*;
use crate::desktop::terrain_editor::modern_setup::{SetupTerrain, SetupTerrainChange};
use focus::Kind;
use theme::{Fill, TextStyle};
use w2_terrain::TerrainKind;
use widgets::ButtonStyle;

/// The theme after `current` among `themes`, stepping by `step` (wrapping).
fn step_theme(themes: &[String], current: Option<&str>, step: i32) -> Option<String> {
    if themes.is_empty() {
        return None;
    }
    let count = themes.len() as i32;
    let at = current.and_then(|current| {
        themes
            .iter()
            .position(|theme| theme.eq_ignore_ascii_case(current))
    });
    let next = match at {
        Some(at) => (at as i32 + step).rem_euclid(count),
        None if step < 0 => count - 1,
        None => 0,
    };
    themes.get(next as usize).cloned()
}

impl DesktopShell {
    /// The diorama key of a terrain theme folder, if the battlefield has it.
    fn play_diorama_key(&self, theme_path: &str) -> Option<String> {
        let name = folder(theme_path);
        self.menu
            .diorama
            .themes()
            .iter()
            .find(|choice| choice.folder.eq_ignore_ascii_case(name))
            .map(|choice| choice.key.clone())
    }

    pub(super) fn play_theme_label(&self, theme_path: &str) -> String {
        let name = folder(theme_path);
        self.menu
            .diorama
            .themes()
            .iter()
            .find(|choice| choice.folder.eq_ignore_ascii_case(name))
            .map(|choice| choice.label.clone())
            .unwrap_or_else(|| title_case(name))
    }

    /// Keep the battlefield behind the menu in the Setup terrain's theme.
    pub(super) fn play_mirror_theme(&mut self) {
        let Some(theme) = self.modern_setup_terrain().theme else {
            return;
        };
        if self.menu.play.mirrored_theme.as_deref() == Some(theme.as_str()) {
            return;
        }
        if let Some(key) = self.play_diorama_key(&theme) {
            self.menu.diorama.set_theme(&key);
        }
        self.menu.play.mirrored_theme = Some(theme);
    }

    /// Ask for a terrain change: now if idle, else once the current one is
    /// ready (the latest request wins).
    pub(super) fn play_terrain_change(&mut self, kit: &mut Kit, change: SetupTerrainChange) {
        if self.source.is_none() {
            kit.cue(Cue::Denied);
            kit.toast("No game data", "Choose original data in Settings first.");
            return;
        }
        if let SetupTerrainChange::Theme(theme) = &change
            && let Some(key) = self.play_diorama_key(theme)
        {
            self.menu.diorama.set_theme(&key);
            self.menu.play.mirrored_theme = Some(theme.clone());
        }
        kit.cue(if change == SetupTerrainChange::New {
            Cue::Pop
        } else {
            Cue::Adjust
        });
        self.menu.play.queued = Some(change);
        self.play_dispatch_terrain(kit);
    }

    pub(super) fn play_dispatch_terrain(&mut self, kit: &mut Kit) {
        if self.menu.play.queued.is_none()
            || self.worker.busy()
            || self.modern_setup_terrain().preparing
        {
            return;
        }
        let change = self.menu.play.queued.take().expect("queued change");
        match self.modern_change_setup_terrain(change) {
            Ok(()) => self.modern_setup_terrain_started(),
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("Can't make terrain", &error);
            }
        }
    }

    pub(super) fn play_terrain(&mut self, kit: &mut Kit, rect: Rect) {
        let rem = kit.rem;
        let inner = kit.panel(rect, Some("Terrain"), 42);
        let painter = kit.painter();
        let view: SetupTerrain = self.modern_setup_terrain();
        // What the controls show: a queued change wins over the current one.
        let (shown_theme, shown_kind) = match &self.menu.play.queued {
            Some(SetupTerrainChange::Theme(theme)) => (Some(theme.clone()), view.kind),
            Some(SetupTerrainChange::Kind(kind)) => (view.theme.clone(), Some(*kind)),
            _ => (view.theme.clone(), view.kind),
        };
        let meta = match (&view.code, view.drawn) {
            (_, true) => "Drawn terrain".to_owned(),
            (Some(code), false) => format!("Code {code}"),
            (None, false) if view.preparing => "Preparing…".to_owned(),
            (None, false) => "Original landscape".to_owned(),
        };
        theme::text_in(
            &painter,
            Rect::from_min_max(
                pos2(inner.left(), inner.top() - 2.6 * rem),
                pos2(inner.right(), inner.top() - 2.6 * rem + 2.0 * rem),
            ),
            vec2(1.0, 0.5),
            &meta,
            0.9 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        );

        let preview_h = inner.width() * 696.0 / 1920.0;
        let controls_h = 2.8 * rem;
        let button_h = 3.0 * rem;
        let block = preview_h + 1.0 * rem + controls_h + 0.8 * rem + button_h;
        let top = inner.top() + ((inner.height() - block) / 2.0).max(0.0);
        let preview = Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), preview_h));
        self.play_preview(kit, preview, view.preparing);

        let row_y = preview.bottom() + 1.0 * rem;
        let carousel_w = (12.5 * rem).min(inner.width() * 0.55);
        let segment_w = (10.0 * rem).min(inner.width() - carousel_w - 0.6 * rem);
        let left = inner.center().x - (carousel_w + 0.6 * rem + segment_w) / 2.0;
        let carousel = Rect::from_min_size(pos2(left, row_y), vec2(carousel_w, controls_h));
        let segment = Rect::from_min_size(
            pos2(carousel.right() + 0.6 * rem, row_y + 0.1 * rem),
            vec2(segment_w, controls_h - 0.2 * rem),
        );
        let themes = self.modern_setup_themes();
        let theme_label = shown_theme
            .as_deref()
            .map(|theme| self.play_theme_label(theme))
            .unwrap_or_else(|| "Theme".to_owned());
        let carousel_id = Id::new("menu-play-theme");
        kit.nav.prefer(carousel_id);
        let step = kit.carousel(carousel_id, carousel, "Theme", &theme_label);
        if step != 0 {
            match step_theme(&themes, shown_theme.as_deref(), step) {
                Some(next) => self.play_terrain_change(kit, SetupTerrainChange::Theme(next)),
                None => {
                    kit.cue(Cue::Denied);
                    kit.toast("No themes", "This data folder has no terrain themes.");
                }
            }
        }
        let mut kind = match shown_kind {
            Some(TerrainKind::Open) => 0,
            Some(TerrainKind::Cavern) => 1,
            None => usize::MAX,
        };
        if kit.segmented(
            Id::new("menu-play-kind"),
            segment,
            &["Open", "Cavern"],
            &mut kind,
        ) {
            let kind = if kind == 1 {
                TerrainKind::Cavern
            } else {
                TerrainKind::Open
            };
            self.play_terrain_change(kit, SetupTerrainChange::Kind(kind));
        }
        let new = Rect::from_center_size(
            pos2(
                inner.center().x,
                carousel.bottom() + 0.8 * rem + button_h / 2.0,
            ),
            vec2(11.5 * rem, button_h),
        );
        let state = kit.button(
            Id::new(NEW_TERRAIN),
            new,
            "New terrain",
            ButtonStyle::Primary,
            true,
        );
        kit.glyph(
            pos2(new.left() + 1.5 * rem, new.center().y),
            Action::Alt,
            kit.device(),
        );
        if state.activated {
            self.play_terrain_change(kit, SetupTerrainChange::New);
        }
    }

    fn play_preview(&mut self, kit: &mut Kit, rect: Rect, preparing: bool) {
        let rem = kit.rem;
        let id = Id::new("menu-play-terrain-preview");
        let state = kit.item(id, rect, Kind::Button, true);
        kit.describe(
            id,
            rect,
            ui::WidgetType::Button,
            "Terrain preview. Select to browse and edit terrain.",
            true,
        );
        let pop = kit.anim.focus(id, state.focused);
        let r = theme::scaled(rect, 1.0 + 0.015 * pop);
        let painter = kit.painter();
        let radius = 0.8 * rem;
        let outline = theme::rounded_outline(r, radius);
        theme::soft_shadow(
            &painter,
            &outline,
            vec2(0.0, 0.6 * rem),
            1.2 * rem,
            Color32::from_rgba_unmultiplied(0, 0, 0, 77),
        );
        theme::fill_outline(&painter, &outline, Fill::Solid(theme::SKY), 1.0);
        if let Some(texture) = &self.scene_texture {
            theme::fill_outline(
                &painter,
                &outline,
                Fill::Texture {
                    id: texture.id(),
                    cover: r,
                    uv: theme::full_uv(),
                    tint: Color32::WHITE,
                },
                1.0,
            );
        } else {
            theme::text_in(
                &painter,
                r,
                vec2(0.5, 0.5),
                if preparing || self.worker.busy() {
                    "Preparing terrain…"
                } else {
                    "No terrain yet"
                },
                1.0 * rem,
                TextStyle::Plain(theme::with_alpha(theme::WHITE, 0.7)),
            );
        }
        if preparing && self.scene_texture.is_some() {
            theme::fill_outline(&painter, &outline, Fill::Solid(theme::dusk(0.45)), 1.0);
            let dots = ".".repeat(1 + (kit.anim.time * 3.0) as usize % 3);
            theme::text_in(
                &painter,
                r,
                vec2(0.5, 0.5),
                &format!("Preparing terrain{dots}"),
                1.1 * rem,
                TextStyle::DisplayPlain(theme::WHITE),
            );
            kit.ui.ctx().request_repaint();
        }
        theme::stroke_outline(
            &painter,
            &outline,
            3.0,
            if state.focused {
                theme::CRIMSON
            } else {
                theme::INK_SOFT
            },
        );
        if state.focused || state.hovered {
            let label = "Browse terrain";
            let size = theme::measure(
                painter.ctx(),
                label,
                0.8 * rem,
                TextStyle::Plain(theme::WHITE),
            );
            let pill = Rect::from_min_max(
                pos2(
                    r.right() - 0.6 * rem - size.x - 1.6 * rem,
                    r.bottom() - 0.6 * rem - size.y - 0.6 * rem,
                ),
                r.max - vec2(0.6 * rem, 0.6 * rem),
            );
            theme::rounded(
                &painter,
                pill,
                pill.height() / 2.0,
                Fill::Solid(theme::dusk(0.75)),
            );
            theme::text_in(
                &painter,
                pill,
                vec2(0.5, 0.5),
                label,
                0.8 * rem,
                TextStyle::Plain(theme::WHITE),
            );
        }
        if state.activated {
            // The original Setup opens its landscape page from the thumbnail;
            // the menu draws that editor, starting on its browser.
            if self.worker.busy() {
                kit.cue(Cue::Denied);
                kit.toast("Terrain is preparing", "Try again in a moment.");
            } else {
                self.open_frontend_editor(EditorKind::Terrain);
                if self.shell.view() == View::Editor(EditorKind::Terrain) {
                    kit.cue(Cue::Open);
                    self.menu_terrain_enter(kit.anim.time, true);
                } else {
                    kit.cue(Cue::Denied);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_and_steps() {
        assert_eq!(folder("Data/LEVEL/CHEESE"), "CHEESE");
        assert_eq!(title_case("CHEESE"), "Cheese");
        assert_eq!(title_case("-ART_CLASS"), "Art Class");
        let themes = vec!["Data/LEVEL/A".to_owned(), "Data/LEVEL/B".to_owned()];
        assert_eq!(
            step_theme(&themes, Some("data/level/b"), 1).as_deref(),
            Some("Data/LEVEL/A")
        );
        assert_eq!(
            step_theme(&themes, None, -1).as_deref(),
            Some("Data/LEVEL/B")
        );
        assert_eq!(step_theme(&[], None, 1), None);
    }
}
