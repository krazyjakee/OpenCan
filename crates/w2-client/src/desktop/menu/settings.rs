//! Settings: audio, display, music, controls, accessibility and game data.
//!
//! Every control is the client's real stored preference and saves as it
//! changes. The menu's own choices (menu size, live background, fullscreen,
//! classic menus) are kept in a small record beside the comfort choices.

use super::*;
use theme::TextStyle;
use workshop::controls::Scroll;

mod controls;
pub(super) mod match_options;
mod music;
mod pages;
mod reset;
mod store;

const TABS: [&str; 6] = [
    "Audio",
    "Display",
    "Music",
    "Controls",
    "Accessibility",
    "Game data",
];

/// Height of a field row and the gap below it.
const ROW: f32 = 2.7;
const GAP: f32 = 0.32;
/// Height of the help line under the rows.
const HELP: f32 = 2.6;
/// The scroll kept for the match menu's Options, after the tabs' own.
const MATCH_OPTIONS: usize = TABS.len();

/// What the Settings screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct SettingsState {
    tab: usize,
    /// Scroll offset, bar and last measured content height, per tab.
    scroll: [Scroll; TABS.len() + 1],
    last_focus: Option<Id>,
    prefs: store::MenuPrefs,
    store: Option<store::MenuStore>,
    /// The latest outcome, shown under the rows.
    message: String,
    /// Volume moved with the pointer still down; saved on release.
    audio_unsaved: bool,
    /// The CD track being previewed on the Music channel.
    preview: Option<u8>,
    /// The frame the screen was last drawn.
    drawn: u64,
    /// A binding capture started here and has not finished.
    capturing: bool,
    /// Send the saved fullscreen choice to the window.
    fullscreen_pending: bool,
    /// Focus the page's first item when it appears.
    autofocus: bool,
    /// A Game data reset waiting for its confirmation.
    reset: Option<crate::desktop::user_data::Reset>,
}

impl SettingsState {
    /// The player allows the launch look for a newer release.
    pub(super) fn updates_allowed(&self) -> bool {
        self.prefs.updates
    }

    /// The first-run controls choice has been made.
    pub(super) fn onboarded(&self) -> bool {
        self.prefs.onboarded
    }

    /// Whether fullscreen is currently enabled or queued for application.
    pub(in crate::desktop) fn fullscreen_active(&self) -> bool {
        self.prefs.fullscreen || self.fullscreen_pending
    }
}

/// Rows stacked down the panel's viewport, scrolled by the state's offset.
pub(super) struct Rows {
    view: Rect,
    origin: f32,
    y: f32,
    /// The focused row, for scrolling it into view.
    focused: Option<Rect>,
    /// Help for the focused row.
    help: Option<String>,
    first: bool,
    /// Focus the first item (the page just opened).
    autofocus: bool,
}

impl Rows {
    fn new(view: Rect, scroll: f32) -> Self {
        Self {
            view,
            origin: view.top() - scroll,
            y: view.top() - scroll,
            focused: None,
            help: None,
            first: true,
            autofocus: false,
        }
    }

    /// The next full-width row of `height`.
    pub fn row(&mut self, kit: &Kit, height: f32) -> Rect {
        let rect = Rect::from_min_size(
            pos2(self.view.left(), self.y),
            vec2(self.view.width(), height * kit.rem),
        );
        self.y = rect.bottom() + GAP * kit.rem;
        rect
    }

    /// Note an item drawn in `rect`: the first one is focused on entry, the
    /// focused one supplies the help line and is kept in view.
    pub fn track(&mut self, kit: &mut Kit, id: Id, rect: Rect, help: &str) {
        if std::mem::take(&mut self.first) {
            kit.nav.prefer(id);
            if std::mem::take(&mut self.autofocus) {
                kit.nav.set_focus(id);
            }
        }
        if kit.nav.focused() == Some(id) {
            self.focused = Some(rect);
            self.help = Some(help.to_owned());
        }
    }

    /// Wrapped body text across the viewport.
    pub fn text(&mut self, kit: &Kit, text: &str, size: f32, colour: Color32) {
        let painter = kit.painter();
        let galley = painter.layout(
            text.to_owned(),
            theme::body(size * kit.rem),
            colour,
            self.view.width(),
        );
        let height = galley.size().y;
        painter.galley(pos2(self.view.left(), self.y), galley, colour);
        self.y += height + GAP * kit.rem;
    }

    /// A small caption above a group of rows.
    pub fn kicker(&mut self, kit: &Kit, text: &str) {
        self.y += 0.6 * kit.rem;
        kit.kicker(pos2(self.view.left(), self.y), text, theme::CRIMSON_DEEP);
        self.y += 1.3 * kit.rem;
    }

    fn height(&self) -> f32 {
        self.y - self.origin
    }
}

impl DesktopShell {
    pub(super) fn menu_settings(&mut self, kit: &mut Kit, area: Rect) {
        let rem = kit.rem;
        let frame = kit.ui.ctx().cumulative_frame_nr();
        if frame > self.menu.settings.drawn + 1 {
            // Just opened: focus the page's first item once it has one.
            self.menu.settings.autofocus = true;
        }
        self.menu.settings.drawn = frame;
        let capturing = self.game_input.capturing().is_some();
        let mut tab = self.menu.settings.tab;
        let changed = kit.tabs(
            Id::new("menu-settings-tabs"),
            pos2(area.center().x, area.top()),
            &TABS,
            &mut tab,
        );
        // Q/E belong to a capture in progress; clicking a tab cancels it.
        if changed && !capturing {
            self.menu.settings.tab = tab;
            self.menu.settings.message.clear();
            kit.nav.reset();
            self.menu.settings.autofocus = true;
            self.leave_settings_page();
        }
        let tab = self.menu.settings.tab;

        let width = area.width().min(46.0 * rem);
        let top = area.top() + 4.6 * rem;
        let pad = vec2(1.4 * rem, 1.3 * rem);
        let content = self.menu.settings.scroll[tab].content();
        let height = (content + 2.0 * pad.y + HELP * rem)
            .clamp(10.0 * rem, (area.bottom() - top).max(10.0 * rem));
        let panel = Rect::from_min_size(
            pos2(area.center().x - width / 2.0, top),
            vec2(width, height),
        );
        kit.paper(panel, 1.2 * rem, 41);
        self.settings_rows(kit, panel.shrink2(pad), tab, |shell, kit, rows| match tab {
            0 => shell.settings_audio(kit, rows),
            1 => shell.settings_display(kit, rows),
            2 => shell.settings_music(kit, rows),
            3 => shell.settings_controls(kit, rows),
            4 => shell.settings_access(kit, rows),
            _ => shell.settings_data(kit, rows),
        });

        self.settings_reset_dialog(kit);
        self.menu.prompts = Some(if self.menu.settings.reset.is_some() {
            vec![(Action::Confirm, "Select"), (Action::Back, "Keep it")]
        } else if self.game_input.capturing().is_some() {
            vec![(Action::Back, "Cancel")]
        } else if tab == 3 {
            vec![
                (Action::TabNext, "Switch tab"),
                (Action::Confirm, "Rebind"),
                (Action::Alt, "Clear"),
                (Action::Back, "Back"),
            ]
        } else {
            vec![
                (Action::TabNext, "Switch tab"),
                (Action::Confirm, "Change"),
                (Action::Back, "Back"),
            ]
        });
        // Leaving the screen ends previews and captures.
        if kit.nav.actions.back && kit.nav.live() {
            self.leave_settings_page();
        }
    }

    /// Rows scrolled inside `inner`, with the focused row's help (or the
    /// latest outcome) along the bottom. `slot` keeps this panel's scroll.
    fn settings_rows(
        &mut self,
        kit: &mut Kit,
        inner: Rect,
        slot: usize,
        draw: impl FnOnce(&mut Self, &mut Kit, &mut Rows),
    ) {
        let rem = kit.rem;
        let content = self.menu.settings.scroll[slot].content();
        let view = Rect::from_min_max(inner.min, pos2(inner.right(), inner.bottom() - HELP * rem));
        let max_scroll = (content - view.height()).max(0.0);
        // The wheel over the rows and a held bar scroll the page; the
        // controls under the pointer never take the wheel.
        let mut scroll = self.menu.settings.scroll[slot].begin(kit, view);

        let clip = kit.ui.clip_rect();
        kit.ui
            .set_clip_rect(view.expand2(vec2(0.9 * rem, 0.12 * rem)).intersect(clip));
        let mut rows = Rows::new(view, scroll);
        rows.autofocus = self.menu.settings.autofocus;
        draw(self, kit, &mut rows);
        kit.ui.set_clip_rect(clip);
        let content = rows.height();
        self.menu.settings.autofocus = rows.autofocus;

        // Keep a newly focused row inside the viewport.
        let focus = kit.nav.focused();
        if focus != self.menu.settings.last_focus
            && let Some(rect) = rows.focused
        {
            let top = rect.top() - view.top() + scroll;
            let margin = 0.4 * rem;
            if top < scroll {
                scroll = (top - margin).max(0.0);
            } else if top + rect.height() > scroll + view.height() {
                scroll = (top + rect.height() - view.height() + margin).min(max_scroll);
            }
        }
        self.menu.settings.last_focus = focus;
        // The bar at the viewport's right edge, which can be held and dragged.
        let bar = &mut self.menu.settings.scroll[slot];
        bar.offset = scroll;
        bar.end(kit, view, content);

        let painter = kit.painter();
        let help = match rows.help {
            Some(help) if self.menu.settings.message.is_empty() => help,
            _ => self.menu.settings.message.clone(),
        };
        let help_rect =
            Rect::from_min_max(pos2(inner.left(), view.bottom() + 0.5 * rem), inner.max);
        painter.line_segment(
            [
                pos2(inner.left(), view.bottom() + 0.25 * rem),
                pos2(inner.right(), view.bottom() + 0.25 * rem),
            ],
            ui::Stroke::new(1.0, theme::with_alpha(theme::DIVIDER, 0.6)),
        );
        let galley = painter.layout(
            help,
            theme::body(0.8 * rem),
            theme::INK_SOFT,
            help_rect.width(),
        );
        painter
            .with_clip_rect(help_rect)
            .galley(help_rect.min, galley, theme::INK_SOFT);
    }

    /// Stop what a page started: a music preview, a binding capture.
    pub(super) fn leave_settings_page(&mut self) {
        if self.menu.settings.preview.take().is_some() {
            self.audio.stop(AudioChannel::Music);
            self.menu.audio.music_on = false;
        }
        if self.menu.settings.capturing {
            self.game_input.cancel_capture();
        }
        if self.menu.settings.audio_unsaved {
            self.menu.settings.audio_unsaved = false;
            self.apply_audio_settings();
        }
    }

    /// Load the menu's saved choices at startup.
    pub(in crate::desktop) fn configure_menu_preferences(
        &mut self,
        directory: Result<Option<std::path::PathBuf>, String>,
    ) {
        let loaded = directory.and_then(|directory| {
            let Some(directory) = directory else {
                return Ok(None);
            };
            let store = store::MenuStore::new(directory)?;
            self.user_storage_allowed(store.directory())?;
            let loaded = store.load();
            self.menu.settings.store = Some(store);
            loaded
        });
        match loaded {
            Ok(Some(prefs)) => {
                self.menu.settings.prefs = prefs;
                self.menu.menu_size = f32::from(prefs.size) / 100.0;
                self.menu.live_background = prefs.live_background;
                self.menu.rumble = prefs.rumble;
                if prefs.classic {
                    self.menu.enabled = false;
                }
                self.set_censor_chat(prefs.censor_chat);
                self.menu.settings.fullscreen_pending = prefs.fullscreen;
            }
            Ok(None) => {}
            Err(error) => {
                self.menu.settings.message =
                    format!("Menu choices not loaded: {error}. Defaults retained.")
            }
        }
    }

    /// Every frame: mirror the comfort choices the menu follows, apply the
    /// saved fullscreen choice once, and end previews when Settings closes.
    pub(in crate::desktop) fn sync_menu_preferences(&mut self, ctx: &ui::Context) {
        self.menu.reduce_motion = self.comfort.reduced_motion;
        self.menu.high_contrast = self.comfort.high_contrast;
        if std::mem::take(&mut self.menu.settings.fullscreen_pending) {
            ctx.send_viewport_cmd(ui::ViewportCommand::Fullscreen(
                self.menu.settings.prefs.fullscreen,
            ));
        }
        // The theme draws titles and buttons in whichever face is published.
        let titles = self.menu.settings.prefs.titles;
        let face = self.menu.core.art.title_font().filter(|_| titles.game());
        bitmap_text::publish(ctx, face.cloned());
        let shown = ctx.cumulative_frame_nr() <= self.menu.settings.drawn + 1;
        if !shown
            && (self.menu.settings.preview.is_some()
                || self.menu.settings.capturing
                || self.menu.settings.audio_unsaved)
        {
            self.leave_settings_page();
            self.menu.settings.capturing = false;
        }
        // The original Video page changes censoring for the session only;
        // keep the saved choice in step with it.
        let censor = self.censor_chat();
        if censor != self.menu.settings.prefs.censor_chat && self.menu.settings.store.is_some() {
            self.menu.settings.prefs.censor_chat = censor;
            self.save_menu_prefs();
        }
    }

    /// Save the menu's own choices; the outcome shows under the rows.
    fn save_menu_prefs(&mut self) {
        let prefs = self.menu.settings.prefs;
        let result = match &self.menu.settings.store {
            Some(store) => self
                .user_storage_allowed(store.directory())
                .and_then(|()| store.save(prefs)),
            None => Err("user storage is unavailable".to_owned()),
        };
        self.menu.settings.message = match result {
            Ok(()) => String::new(),
            Err(error) => format!("Applies for this run; not saved: {error}."),
        };
    }

    /// Note the first-run controls choice as made, so it is never asked again.
    pub(super) fn finish_onboarding(&mut self) {
        self.menu.settings.prefs.onboarded = true;
        self.save_menu_prefs();
    }

    /// Switch between the modern menu and the original screens, and save it.
    pub(in crate::desktop) fn set_classic_menus(&mut self, classic: bool) {
        self.menu.enabled = !classic;
        self.menu.settings.prefs.classic = classic;
        self.save_menu_prefs();
    }

    /// Toggle fullscreen from the global keyboard shortcut and save the choice.
    pub(in crate::desktop) fn toggle_fullscreen(&mut self, ctx: &ui::Context) {
        let fullscreen = !self.menu.settings.prefs.fullscreen;
        self.menu.settings.prefs.fullscreen = fullscreen;
        self.menu.settings.fullscreen_pending = false;
        ctx.send_viewport_cmd(ui::ViewportCommand::Fullscreen(fullscreen));
        self.save_menu_prefs();
    }
}

/// Paint `text` left-aligned in `rect`, shrunk to fit its width.
pub(super) fn fitted(kit: &Kit, rect: Rect, text: &str, size: f32, style: TextStyle, align: f32) {
    let painter = kit.painter();
    let size = theme::fit_size(painter.ctx(), text, size, rect.width(), style);
    theme::text_in(&painter, rect, vec2(align, 0.5), text, size, style);
}

#[cfg(test)]
mod restart_tests;
