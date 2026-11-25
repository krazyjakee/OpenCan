//! The Audio, Display, Accessibility and Game data pages.

use super::*;
use crate::ui_display::{Comfort, Selection, UiSize, WorldZoom};
use w2_platform::audio_settings::ChannelSettings;
use widgets::ButtonStyle;

const CHANNELS: [(AudioChannel, &str); 3] = [
    (
        AudioChannel::Music,
        "Battle music and the Music page's previews.",
    ),
    (
        AudioChannel::Effects,
        "Explosions, menu clicks, sheep. Menu sounds play at this level.",
    ),
    (
        AudioChannel::Speech,
        "Worm voices. Changing it plays a line.",
    ),
];

const ZOOMS: [(WorldZoom, &str); 3] = [
    (WorldZoom::Original, "Original"),
    (WorldZoom::MoreLandscape, "More landscape"),
    (WorldZoom::Wide, "Wide"),
];

/// A comfort switch: label, help and the field it changes.
type ComfortToggle = (&'static str, &'static str, fn(&mut Comfort) -> &mut bool);

/// Step through `count` choices from `index`; `None` at either end.
fn stepped(index: usize, step: i32, count: usize) -> Option<usize> {
    let next = index as i64 + i64::from(step);
    (0..count as i64).contains(&next).then_some(next as usize)
}

/// The comfort switches by index: label, help and the field each changes.
fn comfort_toggles() -> [ComfortToggle; 6] {
    [
        (
            "Reduce motion",
            "Calms the menus and battles: no tilting cards, bouncing art, camera shake or glide.",
            |c| &mut c.reduced_motion,
        ),
        (
            "High contrast",
            "White-on-black plain controls with a thick yellow focus ring.",
            |c| &mut c.high_contrast,
        ),
        (
            "Reduce flashing",
            "Steady clock, banners and mines; no whiteouts.",
            |c| &mut c.reduce_flashing,
        ),
        (
            "Battle captions",
            "Show sound and match captions during play.",
            |c| &mut c.captions,
        ),
        (
            "Smooth motion",
            "Draw battles between ticks for smoother movement.",
            |c| &mut c.smooth_motion,
        ),
        (
            "Follow action",
            "The battle camera follows the action.",
            |c| &mut c.follow_action,
        ),
    ]
}

/// The comfort switches at `picks` (indices into `comfort_toggles`), each
/// changing `next`.
pub(super) fn comfort_rows(kit: &mut Kit, rows: &mut Rows, next: &mut Comfort, picks: &[usize]) {
    let toggles = comfort_toggles();
    for &index in picks {
        let (label, help, field) = toggles[index];
        let id = Id::new(("menu-settings-comfort", index));
        let rect = rows.row(kit, ROW);
        kit.toggle(id, rect, label, field(next), true);
        rows.track(kit, id, rect, help);
    }
}

impl DesktopShell {
    pub(super) fn settings_audio(&mut self, kit: &mut Kit, rows: &mut Rows) {
        for (channel, help) in CHANNELS {
            let id = Id::new(("menu-settings-volume", channel.index()));
            let rect = rows.row(kit, ROW);
            let current = self.audio_draft.channel(channel);
            let mut value = f32::from(current.volume()) / 100.0;
            if kit.slider(id, rect, audio_channel_label(channel), &mut value) {
                let volume = (value * 100.0).round().clamp(0.0, 100.0) as u8;
                if let Ok(settings) = ChannelSettings::new(volume, current.muted()) {
                    self.audio_draft = self.audio_draft.with_channel(channel, settings);
                    // Heard at once; saved when the pointer lets go.
                    self.audio.apply_settings(self.audio_draft);
                    self.menu.settings.audio_unsaved = true;
                }
                if channel == AudioChannel::Speech {
                    let lines = [
                        audio::Line::Hello,
                        audio::Line::Oops,
                        audio::Line::Hmm,
                        audio::Line::Perfect,
                    ];
                    let line = lines[(kit.anim.time * 7.0) as usize % lines.len()];
                    self.menu.audio.say(&mut self.audio, line);
                }
            }
            rows.track(kit, id, rect, help);
        }
        rows.kicker(kit, "Mute");
        for (channel, _) in CHANNELS {
            let id = Id::new(("menu-settings-mute", channel.index()));
            let rect = rows.row(kit, ROW);
            let current = self.audio_draft.channel(channel);
            let mut muted = current.muted();
            let label = format!("Mute {}", audio_channel_label(channel).to_lowercase());
            if kit.toggle(id, rect, &label, &mut muted, true)
                && let Ok(settings) = ChannelSettings::new(current.volume(), muted)
            {
                self.audio_draft = self.audio_draft.with_channel(channel, settings);
                self.menu.settings.audio_unsaved = true;
            }
            rows.track(kit, id, rect, "Silences the channel and keeps its level.");
        }
        let device = self.audio.status().device;
        if matches!(device, DeviceStatus::Unavailable | DeviceStatus::Lost) {
            let id = Id::new("menu-settings-audio-retry");
            let rect = rows.row(kit, ROW);
            let button = Rect::from_min_size(rect.min, vec2(14.0 * kit.rem, rect.height()));
            if kit
                .button(id, button, "Retry sound output", ButtonStyle::Primary, true)
                .activated
            {
                self.audio_retry_requested = true;
                kit.ui.ctx().request_repaint();
            }
            rows.track(
                kit,
                id,
                button,
                "Sound output is unavailable. Try opening it again.",
            );
        }
        if self.menu.settings.audio_unsaved && !kit.ui.input(|input| input.pointer.primary_down()) {
            self.menu.settings.audio_unsaved = false;
            self.apply_audio_settings();
            self.menu.settings.message = if self.audio_preferences_status == "Audio settings saved."
            {
                String::new()
            } else {
                self.audio_preferences_status.clone()
            };
        }
    }

    pub(super) fn settings_display(&mut self, kit: &mut Kit, rows: &mut Rows) {
        self.settings_fullscreen(kit, rows);

        let mut prefs = self.menu.settings.prefs;
        let id = Id::new("menu-settings-menu-size");
        let rect = rows.row(kit, ROW);
        let index = store::SIZES
            .iter()
            .position(|size| *size == prefs.size)
            .unwrap_or(1);
        let step = kit.stepper(
            id,
            rect,
            "Menu size",
            &format!("{}%", store::SIZES[index]),
            true,
        );
        if step != 0 {
            match stepped(index, step, store::SIZES.len()) {
                Some(next) => {
                    prefs.size = store::SIZES[next];
                    self.menu.menu_size = f32::from(prefs.size) / 100.0;
                }
                None => kit.cue(Cue::Denied),
            }
        }
        rows.track(
            kit,
            id,
            rect,
            "Menu size, separate from the battlefield zoom.",
        );

        let id = Id::new("menu-settings-live");
        let rect = rows.row(kit, ROW);
        if kit.toggle(
            id,
            rect,
            "Live background",
            &mut prefs.live_background,
            true,
        ) {
            self.menu.live_background = prefs.live_background;
        }
        rows.track(kit, id, rect, "The live battlefield behind the menus.");

        let id = Id::new("menu-settings-title-font");
        let rect = rows.row(kit, ROW);
        let available = kit.art.title_font().is_some();
        let game = available && prefs.titles.game();
        let value = if game { "Game font" } else { "System font" };
        let step = kit.stepper(id, rect, "Menu titles", value, available);
        if step != 0 {
            match stepped(usize::from(!game), step, 2) {
                Some(0) => prefs.titles = store::TitleFont::Game,
                Some(_) => prefs.titles = store::TitleFont::System,
                None => kit.cue(Cue::Denied),
            }
        }
        rows.track(
            kit,
            id,
            rect,
            if available {
                "Titles and buttons in the game's own lettering, or in a font on this computer."
            } else {
                "The game's lettering needs Data/Gfx/Gfx.dir; titles use a font on this computer."
            },
        );

        if prefs != self.menu.settings.prefs {
            self.menu.settings.prefs = prefs;
            self.save_menu_prefs();
        }

        self.settings_censor(kit, rows);
        self.settings_world_zoom(kit, rows);

        let current = self.display_preferences;
        let id = Id::new("menu-settings-ui-size");
        let rect = rows.row(kit, ROW);
        let maximum = Selection::max_integer(kit.ui.ctx()).max(1);
        let mut sizes = vec![UiSize::Auto];
        sizes.extend((1..=maximum).map(UiSize::Integer));
        if let UiSize::Integer(saved) = current.ui_size()
            && saved > maximum
        {
            sizes.push(current.ui_size());
        }
        let size = sizes
            .iter()
            .position(|size| *size == current.ui_size())
            .unwrap_or(0);
        let label = match sizes[size] {
            UiSize::Auto => "Auto".to_owned(),
            UiSize::Integer(value) => format!("{value}x"),
        };
        let step = kit.stepper(id, rect, "Original pages size", &label, true);
        if step != 0 {
            match stepped(size, step, sizes.len()) {
                Some(next) => self.menu_display_choice(kit, sizes[next], current.world_zoom()),
                None => kit.cue(Cue::Denied),
            }
        }
        rows.track(
            kit,
            id,
            rect,
            "Whole-pixel size of the original game pages and editors. Auto picks the largest that fits.",
        );

        let id = Id::new("menu-settings-classic");
        let rect = rows.row(kit, ROW);
        let mut classic = false;
        if kit.toggle(id, rect, "Classic menus", &mut classic, true) {
            self.set_classic_menus(true);
        }
        rows.track(
            kit,
            id,
            rect,
            "Use the original game's menu pages. Turn \"Modern menus\" on in their Settings, Data and controls, to come back.",
        );
    }

    pub(super) fn settings_fullscreen(&mut self, kit: &mut Kit, rows: &mut Rows) {
        let id = Id::new("menu-settings-fullscreen");
        let rect = rows.row(kit, ROW);
        let mut fullscreen = self.menu.settings.prefs.fullscreen;
        if kit.toggle(id, rect, "Fullscreen", &mut fullscreen, true) {
            kit.ui
                .ctx()
                .send_viewport_cmd(ui::ViewportCommand::Fullscreen(fullscreen));
            self.menu.settings.prefs.fullscreen = fullscreen;
            self.save_menu_prefs();
        }
        rows.track(kit, id, rect, "Fill the screen.");
    }

    pub(super) fn settings_censor(&mut self, kit: &mut Kit, rows: &mut Rows) {
        let id = Id::new("menu-settings-censor");
        let rect = rows.row(kit, ROW);
        let mut censor = self.menu.settings.prefs.censor_chat;
        if kit.toggle(id, rect, "Censor chat", &mut censor, true) {
            self.set_censor_chat(censor);
            self.menu.settings.prefs.censor_chat = censor;
            self.save_menu_prefs();
        }
        rows.track(
            kit,
            id,
            rect,
            "Filters other players' multiplayer chat with the installation's word list.",
        );
    }

    pub(super) fn settings_world_zoom(&mut self, kit: &mut Kit, rows: &mut Rows) {
        let current = self.display_preferences;
        let id = Id::new("menu-settings-world-zoom");
        let rect = rows.row(kit, ROW);
        let zoom = ZOOMS
            .iter()
            .position(|(zoom, _)| *zoom == current.world_zoom())
            .unwrap_or(0);
        let step = kit.stepper(id, rect, "Battle framing", ZOOMS[zoom].1, true);
        if step != 0 {
            match stepped(zoom, step, ZOOMS.len()) {
                Some(next) => self.menu_display_choice(kit, current.ui_size(), ZOOMS[next].0),
                None => kit.cue(Cue::Denied),
            }
        }
        rows.track(
            kit,
            id,
            rect,
            "How much landscape a battle shows. It never changes the battle itself.",
        );
    }

    fn menu_display_choice(&mut self, kit: &Kit, size: UiSize, zoom: WorldZoom) {
        match self.apply_display_preferences(size, zoom) {
            Ok(()) => {
                self.display_preferences.publish(kit.ui.ctx());
                self.menu.settings.message = if self.display_store.is_some() {
                    String::new()
                } else {
                    "Display choices apply for this run.".to_owned()
                };
            }
            Err(error) => {
                self.menu.settings.message =
                    format!("Not applied: {error}. Current choice retained.");
            }
        }
    }

    pub(super) fn settings_access(&mut self, kit: &mut Kit, rows: &mut Rows) {
        let mut next = self.comfort_draft();
        comfort_rows(kit, rows, &mut next, &[0, 1, 2, 3, 4, 5]);

        let id = Id::new("menu-settings-text-size");
        let rect = rows.row(kit, ROW);
        let index = Comfort::TEXT_PERCENTS
            .iter()
            .position(|value| *value == next.text_percent)
            .unwrap_or(0);
        let step = kit.stepper(
            id,
            rect,
            "Text size",
            &format!("{}%", next.text_percent),
            true,
        );
        if step != 0 {
            match stepped(index, step, Comfort::TEXT_PERCENTS.len()) {
                Some(index) => next.text_percent = Comfort::TEXT_PERCENTS[index],
                None => kit.cue(Cue::Denied),
            }
        }
        rows.track(
            kit,
            id,
            rect,
            "Enlarges the plain text of the editors and diagnostics.",
        );

        // Offered only while a connected pad can rumble; the choice is kept
        // either way.
        let supported = self
            .controller
            .as_ref()
            .is_some_and(|controller| controller.rumble_supported());
        let id = Id::new("menu-settings-rumble");
        let rect = rows.row(kit, ROW);
        let asked = kit.nav.focused() == Some(id) && kit.nav.actions.activate
            || kit.ui.input(|input| {
                input.pointer.primary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| rect.contains(pos))
            });
        let mut rumble = self.menu.settings.prefs.rumble;
        if kit.toggle(id, rect, "Rumble", &mut rumble, supported) {
            self.menu.settings.prefs.rumble = rumble;
            self.menu.rumble = rumble;
            self.save_menu_prefs();
        }
        if !supported && asked && kit.nav.live() {
            kit.toast("Rumble", "No connected controller supports rumble.");
        }
        rows.track(
            kit,
            id,
            rect,
            if supported {
                "Controller rumble on navigation, changes and explosions."
            } else {
                "Rumble on navigation, changes and explosions. Needs a controller that can rumble."
            },
        );

        self.settings_comfort_choice(next);
    }

    /// The comfort choices as the pages edit them, text size included.
    pub(super) fn comfort_draft(&self) -> Comfort {
        let percent = ((self.text_scale * 100.0).round() as u16).clamp(100, 200);
        Comfort {
            text_percent: percent,
            ..self.comfort
        }
    }

    /// Apply and save `next` when a row changed it.
    pub(super) fn settings_comfort_choice(&mut self, next: Comfort) {
        if next == self.comfort_draft() {
            return;
        }
        self.menu.settings.message = match self.apply_comfort(next) {
            Ok(()) if self.comfort_store.is_some() => String::new(),
            Ok(()) => "Comfort choices apply for this run.".to_owned(),
            Err(error) => format!("Not applied: {error}. Current choices retained."),
        };
        self.menu.reduce_motion = self.comfort.reduced_motion;
        self.menu.high_contrast = self.comfort.high_contrast;
    }

    pub(super) fn settings_data(&mut self, kit: &mut Kit, rows: &mut Rows) {
        let rem = kit.rem;
        let idle = !self.worker.busy() && !self.game_pick_pending;

        rows.kicker(kit, "Game data folder");
        let folder = match &self.selected_root {
            Some(root) => format!("{} · {} files", root.display(), self.file_count),
            None => "No folder chosen".to_owned(),
        };
        let rect = rows.row(kit, ROW);
        let button = Rect::from_min_size(
            pos2(rect.right() - 11.0 * rem, rect.top()),
            vec2(11.0 * rem, rect.height()),
        );
        let text = Rect::from_min_max(rect.min, pos2(button.left() - rem, rect.bottom()));
        fitted(
            kit,
            text,
            &folder,
            0.95 * rem,
            TextStyle::Plain(theme::INK),
            0.0,
        );
        let id = Id::new("menu-settings-locate");
        if kit
            .button(id, button, "Locate game…", ButtonStyle::Primary, idle)
            .activated
        {
            let ctx = kit.ui.ctx().clone();
            self.locate_game(&ctx);
        }
        rows.track(
            kit,
            id,
            button,
            "Choose your Worms 2 folder to supply the game data. No original executable is required or run.",
        );
        let message = self.data_message.clone();
        rows.text(kit, &message, 0.85, theme::INK_SOFT);
        if let Some(health) = self.data_health.clone()
            && health.has_problems()
        {
            for (path, problem) in health.checklist() {
                let (status, colour) = match problem {
                    None => ("OK", Color32::from_rgb(0x1f, 0x6f, 0x32)),
                    Some(problem) => (problem.short_label(), theme::CRIMSON_DEEP),
                };
                rows.text(kit, &format!("{path} — {status}"), 0.85, colour);
            }
        }

        rows.kicker(kit, "Original menu artwork");
        let status = self.artwork_status().to_owned();
        let rect = rows.row(kit, ROW);
        let button = Rect::from_min_size(
            pos2(rect.right() - 11.0 * rem, rect.top()),
            vec2(11.0 * rem, rect.height()),
        );
        let text = Rect::from_min_max(rect.min, pos2(button.left() - rem, rect.bottom()));
        let painter = kit.painter();
        let galley = painter.layout(
            status,
            theme::body(0.85 * rem),
            theme::INK_SOFT,
            text.width(),
        );
        let y = text.center().y - galley.size().y / 2.0;
        painter.galley(pos2(text.left(), y), galley, theme::INK_SOFT);
        let id = Id::new("menu-settings-artwork");
        if kit
            .button(
                id,
                button,
                "Import again",
                ButtonStyle::Primary,
                !self.worker.busy() && self.source.is_some(),
            )
            .activated
        {
            self.retry_artwork();
        }
        rows.track(
            kit,
            id,
            button,
            "Imports stay in your user settings folder and work without the original program.",
        );

        rows.kicker(kit, "Controller");
        let rect = rows.row(kit, ROW);
        let button = Rect::from_min_size(
            pos2(rect.right() - 11.0 * rem, rect.top()),
            vec2(11.0 * rem, rect.height()),
        );
        let text = Rect::from_min_max(rect.min, pos2(button.left() - rem, rect.bottom()));
        let message = self.controller_message.clone();
        let painter = kit.painter();
        let galley = painter.layout(
            message,
            theme::body(0.85 * rem),
            theme::INK_SOFT,
            text.width(),
        );
        let y = text.center().y - galley.size().y / 2.0;
        painter.galley(pos2(text.left(), y), galley, theme::INK_SOFT);
        let id = Id::new("menu-settings-controller");
        if kit
            .button(id, button, "Look again", ButtonStyle::Primary, true)
            .activated
        {
            self.cancel_game_controls();
            self.controller_init_requested = true;
            kit.ui.ctx().request_repaint();
        }
        rows.track(
            kit,
            id,
            button,
            "Reconnects controller input, for a pad plugged in after launch.",
        );

        rows.kicker(kit, "Updates");
        let id = Id::new("menu-settings-updates");
        let rect = rows.row(kit, ROW);
        let mut prefs = self.menu.settings.prefs;
        if kit.toggle(id, rect, "Check for updates", &mut prefs.updates, true) {
            self.menu.settings.prefs = prefs;
            self.save_menu_prefs();
        }
        rows.track(
            kit,
            id,
            rect,
            "Looks for a newer OpenCan on GitHub each time the game starts.",
        );
        let rect = rows.row(kit, ROW);
        let button = Rect::from_min_size(
            pos2(rect.right() - 11.0 * rem, rect.top()),
            vec2(11.0 * rem, rect.height()),
        );
        let text = Rect::from_min_max(rect.min, pos2(button.left() - rem, rect.bottom()));
        let status = self.update_status();
        let painter = kit.painter();
        let galley = painter.layout(
            status,
            theme::body(0.85 * rem),
            theme::INK_SOFT,
            text.width(),
        );
        let y = text.center().y - galley.size().y / 2.0;
        painter.galley(pos2(text.left(), y), galley, theme::INK_SOFT);
        let id = Id::new("menu-settings-update-check");
        if kit
            .button(
                id,
                button,
                "Check now",
                ButtonStyle::Primary,
                !self.update_busy(),
            )
            .activated
        {
            let ctx = kit.ui.ctx().clone();
            self.check_for_updates(&ctx);
        }
        rows.track(
            kit,
            id,
            button,
            "Looks for a newer release now. Home shows an Update button when one is out.",
        );
        self.settings_reset_rows(kit, rows);
    }
}

#[cfg(test)]
mod tests {
    use super::stepped;

    #[test]
    fn steps_stop_at_the_ends() {
        assert_eq!(stepped(0, -1, 5), None);
        assert_eq!(stepped(0, 1, 5), Some(1));
        assert_eq!(stepped(4, 1, 5), None);
        assert_eq!(stepped(4, -1, 5), Some(3));
        assert_eq!(stepped(0, 1, 0), None);
    }
}
