//! Menu widgets on the parchment theme. Each registers with the shared focus
//! model, paints itself and reports what happened.

use std::collections::HashMap;

use w2_ui as ui;
use w2_ui::{Color32, Id, Pos2, Rect, pos2, vec2};

use super::art::MenuArt;
use super::focus::{Device, ItemState, Kind, Nav};
use super::theme::{self, Fill, TextStyle};

mod button;
mod glyphs;
mod inputs;

pub use button::ButtonStyle;
pub use glyphs::Action;

/// A sound the menu plays in response to input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    Move,
    Confirm,
    Back,
    Tab,
    Adjust,
    Toggle,
    Denied,
    Open,
    Start,
    Pop,
    Boom,
    Splash,
}

/// Eased per-widget values (focus pops, presses).
#[derive(Default)]
pub struct Anim {
    values: HashMap<Id, f32>,
    pub dt: f32,
    pub time: f64,
    pub reduce_motion: bool,
    /// Solid paper with ink outlines instead of texture and torn edges.
    pub high_contrast: bool,
}

impl Anim {
    /// Move the value for `id` toward `target` at `speed` per second.
    pub fn toward(&mut self, id: Id, target: f32, speed: f32) -> f32 {
        let value = self.values.entry(id).or_insert(target);
        if self.reduce_motion {
            *value = target;
        } else {
            let step = speed * self.dt;
            if (*value - target).abs() <= step {
                *value = target;
            } else {
                *value += step * (target - *value).signum();
            }
        }
        *value
    }

    /// Focus amount with the pop curve: 0 → 1 (overshoots slightly).
    pub fn focus(&mut self, id: Id, focused: bool) -> f32 {
        let raw = self.toward(
            id.with("focus"),
            if focused { 1.0 } else { 0.0 },
            1.0 / 0.28,
        );
        if focused {
            theme::ease_pop(raw)
        } else {
            theme::ease_out(raw)
        }
    }
}

/// Everything a screen needs to draw one frame.
pub struct Kit<'a> {
    pub ui: &'a mut ui::Ui,
    pub nav: &'a mut Nav,
    pub art: &'a MenuArt,
    pub anim: &'a mut Anim,
    pub cues: &'a mut Vec<Cue>,
    /// The menu's size unit, in points.
    pub rem: f32,
    /// A message shown big in the middle of the screen.
    pub toast: &'a mut Option<Toast>,
}

#[derive(Clone)]
pub struct Toast {
    pub title: String,
    pub sub: String,
    pub started: f64,
}

impl Kit<'_> {
    pub fn painter(&self) -> ui::Painter {
        self.ui.painter().clone()
    }

    pub fn cue(&mut self, cue: Cue) {
        self.cues.push(cue);
    }

    /// Drop the click of the button just activated, when its action plays a
    /// sound of its own.
    pub fn silence_confirm(&mut self) {
        if self.cues.last() == Some(&Cue::Confirm) {
            self.cues.pop();
        }
    }

    /// A scroll bar holds the pointer this frame: rows it passes over must
    /// not take the held button for a drag of their own.
    pub fn hold_scroll(&self) {
        let ctx = self.ui.ctx();
        let frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|data| data.insert_temp(Id::new("menu-scroll-held"), frame));
    }

    /// Whether a scroll bar held the pointer this frame or the last.
    pub fn scroll_held(&self) -> bool {
        let ctx = self.ui.ctx();
        let frame = ctx.cumulative_frame_nr();
        ctx.data(|data| data.get_temp::<u64>(Id::new("menu-scroll-held")))
            .is_some_and(|held| held + 1 >= frame)
    }

    pub fn toast(&mut self, title: &str, sub: &str) {
        *self.toast = Some(Toast {
            title: title.to_owned(),
            sub: sub.to_owned(),
            started: self.anim.time,
        });
    }

    pub fn device(&self) -> Device {
        self.nav.device
    }

    /// Draw with a child Ui clipped to `clip`: items outside it are neither
    /// painted nor clickable, but still take part in directional focus.
    pub fn clipped<R>(&mut self, clip: Rect, add: impl FnOnce(&mut Kit) -> R) -> R {
        let clip = clip.intersect(self.ui.clip_rect());
        let mut child = self.ui.new_child(ui::UiBuilder::new().max_rect(clip));
        child.set_clip_rect(clip);
        let mut inner = Kit {
            ui: &mut child,
            nav: &mut *self.nav,
            art: self.art,
            anim: &mut *self.anim,
            cues: &mut *self.cues,
            rem: self.rem,
            toast: &mut *self.toast,
        };
        add(&mut inner)
    }

    /// Register an interactive item, play move/denied cues.
    pub fn item(&mut self, id: Id, rect: Rect, kind: Kind, enabled: bool) -> ItemState {
        let state = self.nav.item(self.ui, id, rect, kind, enabled);
        if state.gained && self.nav.moved {
            self.cues.push(Cue::Move);
        }
        if !enabled && state.focused && self.nav.actions.activate {
            self.cues.push(Cue::Denied);
        }
        state
    }

    /// Accessibility description for an item.
    pub fn describe(&self, id: Id, rect: Rect, typ: ui::WidgetType, label: &str, enabled: bool) {
        let response = self.ui.interact(rect, id, ui::Sense::hover());
        response.widget_info(|| ui::WidgetInfo::labeled(typ, enabled, label));
    }

    /// The parchment fill for a panel over `rect`, or plain paper colour.
    pub fn paper_fill(&self, rect: Rect) -> Fill {
        match self.art.get("paper") {
            Some(paper) => Fill::Texture {
                id: paper.id,
                cover: theme::cover(rect, paper.size),
                uv: theme::full_uv(),
                tint: Color32::WHITE,
            },
            None => Fill::Solid(theme::PAPER),
        }
    }

    /// A torn parchment panel with a hard lip and soft drop shadow.
    pub fn paper(&self, rect: Rect, radius: f32, seed: u32) {
        let painter = self.ui.painter();
        if self.anim.high_contrast {
            let outline = theme::rounded_outline(rect, radius);
            theme::fill_outline(painter, &outline, Fill::Solid(theme::PAPER), 1.0);
            theme::stroke_outline(painter, &outline, 3.0, theme::INK);
            return;
        }
        let outline = theme::torn_outline(rect, radius, 0.32 * self.rem, seed);
        theme::soft_shadow(
            painter,
            &outline,
            vec2(0.0, 1.2 * self.rem),
            1.4 * self.rem,
            Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        );
        let lip: Vec<Pos2> = outline
            .iter()
            .map(|p| *p + vec2(0.0, 0.35 * self.rem))
            .collect();
        theme::fill_outline(painter, &lip, Fill::Solid(theme::ink(0.55)), 1.0);
        theme::fill_outline(painter, &outline, self.paper_fill(rect), 1.0);
    }

    /// A titled paper panel; returns the content rect below the title.
    pub fn panel(&mut self, rect: Rect, title: Option<&str>, seed: u32) -> Rect {
        self.paper(rect, 1.2 * self.rem, seed);
        let inner = rect.shrink2(vec2(1.4 * self.rem, 1.3 * self.rem));
        match title {
            Some(title) => {
                let painter = self.painter();
                theme::text(&painter, inner.min, title, 1.7 * self.rem, TextStyle::Title);
                Rect::from_min_max(pos2(inner.left(), inner.top() + 2.6 * self.rem), inner.max)
            }
            None => inner,
        }
    }

    /// A dark translucent rounded box (join box, lobby bar).
    pub fn dusk_box(&self, rect: Rect, radius: f32, alpha: f32) {
        theme::rounded(
            self.ui.painter(),
            rect,
            radius,
            Fill::Solid(theme::dusk(alpha)),
        );
    }

    /// Draw a named art texture contained in `rect`; returns where it landed.
    pub fn image(&self, name: &str, rect: Rect, degrees: f32, tint: Color32) -> Option<Rect> {
        let texture = self.art.get(name)?;
        let at = theme::contain(rect, texture.size);
        theme::image_rotated(
            self.ui.painter(),
            texture.id,
            at,
            theme::full_uv(),
            degrees,
            tint,
        );
        Some(at)
    }
}
