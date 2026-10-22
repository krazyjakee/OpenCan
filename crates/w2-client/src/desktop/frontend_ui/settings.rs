//! Original dialog195/207/208 settings pages on the parchment frontend canvas.
//! Modern audio, display, music-order and data controls are an explicit themed
//! extension below the original canvas; they never crowd the original pages.

use super::dialog_geometry;
use super::*;

mod cd;
// Shared with the modern menu's Settings screen.
mod modern;
mod samples;
pub(in crate::desktop) use cd::modern::MusicEdit;

pub(in crate::desktop) mod video;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    /// Original pages, in their captured tab order.
    #[default]
    Video,
    Audio,
    Cd,
    /// Modern extension pages, opened from the row below the canvas.
    Levels,
    Display,
    MusicOrder,
    Data,
}

/// Captured tab strip: string id, fallback, source x and width; y 3..24.
const PAGES: [(Tab, u16, &str, f32, f32); 3] = [
    (Tab::Video, 2129, "Video options", 4.0, 89.0),
    (Tab::Audio, 2130, "Audio options", 96.0, 89.0),
    (Tab::Cd, 2131, "Music options", 188.0, 90.0),
];
const EXTENSIONS: [(Tab, &str, f32, f32); 4] = [
    (Tab::Levels, "Audio levels and device", 0.0, 154.0),
    (Tab::Display, "Display size and framing", 160.0, 154.0),
    (Tab::MusicOrder, "Music order tools", 320.0, 154.0),
    (Tab::Data, "Data and controls", 480.0, 154.0),
];

#[derive(Default)]
pub(super) struct OriginalSettings {
    tab: Tab,
    samples: samples::Samples,
    pub(super) cd: cd::CdSettings,
    video: video::VideoSettings,
    last_frame: Option<u64>,
    video_restore_focus: bool,
}

fn rect(origin: ui::Pos2, x: f32, y: f32, w: f32, h: f32) -> ui::Rect {
    ui::Rect::from_min_size(origin + ui::vec2(x, y), ui::vec2(w, h))
}

impl DesktopShell {
    /// Control1122: filter incoming multiplayer chat.
    pub(in crate::desktop) fn censor_chat(&self) -> bool {
        self.menu_panel.settings.video.censor
    }

    pub(in crate::desktop) fn original_settings(&mut self, ui: &mut ui::Ui) -> bool {
        if self.shell.view() != View::Settings || self.menu_panel.original_texture(227).is_none() {
            return false;
        }
        //488023's24-byte switch table ends at48803b. The complete handler
        //delegates activation, restores the selected2002..2007 radio on
        //activation, then transfers native focus; it has no new settings value.
        let frame = ui.ctx().cumulative_frame_nr();
        let entering = self
            .menu_panel
            .settings
            .last_frame
            .is_none_or(|last| last.checked_add(1) != Some(frame));
        let activated = ui.input(|input| {
            input
                .events
                .iter()
                .any(|event| matches!(event, ui::Event::WindowFocused(true)))
        });
        self.menu_panel.settings.last_frame = Some(frame);
        self.menu_panel.settings.video_restore_focus |=
            self.menu_panel.settings.tab == Tab::Video && (entering || activated);
        ui::CentralPanel::default()
            .frame(ui::Frame::NONE.fill(ui::Color32::BLACK))
            .show(ui, |ui| {
                let viewport = ui.available_size();
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let extent = viewport.max(MENU_SIZE + ui::vec2(0.0, 22.0));
                        let (space, _) = ui.allocate_exact_size(extent, ui::Sense::hover());
                        // The extension row does not participate in centring.
                        let offset = ((viewport - MENU_SIZE).max(ui::Vec2::ZERO) / 2.0).floor();
                        let origin = space.min + offset;
                        self.menu_panel.paint_background(ui.painter(), 227, origin);
                        controls::at(
                            ui,
                            ui::Rect::from_min_size(origin, MENU_SIZE),
                            "original-settings",
                            |ui| self.original_settings_canvas(ui, origin),
                        );
                        controls::at(
                            ui,
                            rect(origin, 0.0, MENU_SIZE.y, MENU_SIZE.x, 22.0),
                            "original-settings-extensions",
                            |ui| self.original_settings_extensions(ui, origin),
                        );
                    });
            });
        self.maintain_original_samples();
        true
    }

    fn original_settings_canvas(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        // Bitmap 249 is the light parchment property page (exact at (3,5) in
        // the reference capture); 248 is the Setup/editor panel.
        self.menu_panel
            .image(ui.painter(), 227, origin + ui::vec2(0.0, -23.0));
        self.menu_panel
            .image(ui.painter(), 249, origin + ui::vec2(3.0, 5.0));
        controls::at(
            ui,
            rect(origin, 4.0, controls::TAB_Y, 274.0, controls::TAB_HEIGHT),
            "original-settings-tabs",
            |ui| {
                let mut tabs = Vec::new();
                for (index, (tab, id, fallback, x, width)) in PAGES.into_iter().enumerate() {
                    let label = self
                        .menu_panel
                        .original_string(id)
                        .unwrap_or(fallback)
                        .to_owned();
                    let selected = self.menu_panel.settings.tab == tab;
                    let response = controls::selection_button(
                        ui,
                        rect(origin, x, controls::TAB_Y, width, controls::TAB_HEIGHT),
                        ("original-settings-page", id),
                        &label,
                        true,
                        selected,
                    );
                    self.original_root_tab_hint(ui, &response, 280 + index as u16);
                    if controls::button_press(ui, &response) {
                        self.request_frontend_control_waveform(24);
                    }
                    if response.clicked() {
                        self.menu_panel.settings.tab = tab;
                    }
                    tabs.push(response);
                }
                if let Some(index) = controls::tab_navigation(ui, &tabs) {
                    self.menu_panel.settings.tab = PAGES[index].0;
                    self.request_frontend_waveform(24);
                }
                let selected = PAGES
                    .iter()
                    .position(|page| page.0 == self.menu_panel.settings.tab)
                    .unwrap_or(PAGES.len());
                controls::tab_semantics(ui, "Settings pages", &tabs, selected);
            },
        );
        let back = controls::bitmap_button(
            ui,
            &self.menu_panel,
            rect(origin, 554.0, 0.0, 80.0, 25.0),
            [451, 452, 451],
            "Back",
            true,
            false,
        );
        if back.clicked() {
            self.request_back();
        }
        match self.menu_panel.settings.tab {
            Tab::Video => self.original_video_settings(ui, origin),
            Tab::Audio => self.original_audio_settings(ui, origin),
            Tab::Cd => self.original_cd_settings(ui, origin),
            extension => self.original_settings_extension(ui, origin, extension),
        }
        controls::at(
            ui,
            rect(origin, 119.0, 384.0, 490.0, 39.0),
            "original-setting-status",
            |ui| {
                let message = match self.menu_panel.settings.tab {
                    Tab::Audio => self.original_audio_status(),
                    Tab::Levels => self.audio_message.clone(),
                    Tab::Cd | Tab::MusicOrder => self.menu_panel.settings.cd.status().to_owned(),
                    Tab::Video | Tab::Display => self.menu_panel.settings.video.status().to_owned(),
                    Tab::Data => self.data_message.clone(),
                };
                controls::hint_status(ui, &message);
            },
        );
    }

    /// Themed modern controls kept outside the original 636x431 canvas.
    fn original_settings_extensions(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        controls::bevel(
            ui.painter(),
            rect(origin, 0.0, MENU_SIZE.y, MENU_SIZE.x, 22.0),
            false,
            Some(controls::GRAY),
        );
        for (tab, label, x, width) in EXTENSIONS {
            let selected = self.menu_panel.settings.tab == tab;
            let response = controls::selection_button(
                ui,
                rect(origin, x, MENU_SIZE.y, width, 22.0),
                ("original-settings-extension", label),
                label,
                true,
                selected,
            );
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description("Additional setting, not part of the original game.");
            });
            if response.clicked() {
                self.menu_panel.settings.tab = tab;
            }
        }
    }

    fn original_settings_extension(&mut self, ui: &mut ui::Ui, origin: ui::Pos2, tab: Tab) {
        let title = EXTENSIONS
            .iter()
            .find(|extension| extension.0 == tab)
            .map_or("Additional settings", |extension| extension.1);
        let area = rect(origin, 15.0, 35.0, 606.0, 325.0);
        controls::bevel(ui.painter(), area, true, Some(controls::GRAY));
        controls::label(
            ui,
            rect(origin, 21.0, 39.0, 594.0, 18.0),
            format!("{title} — additional setting, not part of the original game"),
        );
        controls::at(
            ui,
            rect(origin, 21.0, 61.0, 594.0, 293.0),
            ("original-settings-extension-page", title),
            |ui| {
                controls::modern_text_style(ui);
                ui::ScrollArea::vertical()
                    .max_height(293.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| match tab {
                        Tab::Levels => self.audio_levels_extension(ui),
                        Tab::Display => self.display_settings(ui),
                        Tab::MusicOrder => self.music_order_extension(ui),
                        _ => {
                            self.modern_menu_switch(ui);
                            self.settings(ui);
                        }
                    });
            },
        );
    }

    fn original_audio_status(&self) -> String {
        if !self.original_samples_ready() {
            "Import original frontend sample resources in Data and controls.".to_owned()
        } else if !self.audio_message.is_empty() {
            // The latest Play/Stop/retry outcome stays visible on the page.
            self.audio_message.clone()
        } else if matches!(
            self.audio.status().device,
            DeviceStatus::Unavailable | DeviceStatus::Lost
        ) {
            "Audio output is unavailable. Retry it in Audio levels and device.".to_owned()
        } else {
            self.audio_preferences_status.clone()
        }
    }

    fn original_audio_settings(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let layout =
            dialog_geometry::Layout::new(&self.menu_panel, 207, origin + ui::vec2(3.0, 25.0));
        layout.apply_font(ui);
        // Dialog207 shows only 2026, 2028 and 2001. Its volume trackbars are
        // created without WS_VISIBLE; client channel levels live in the
        // Audio levels extension. No combined-volume conversion is invented.
        let caption = self
            .menu_panel
            .original_string(2026)
            .unwrap_or("Sound effects and speech volume")
            .to_owned();
        let caption_rect = layout.control(2026, [103, 59, 207, 8]);
        ui.painter().text(
            caption_rect.center(),
            ui::Align2::CENTER_CENTER,
            &caption,
            controls::font_roles::current(ui),
            ui::Color32::BLACK,
        );
        let label = ui.interact(
            caption_rect,
            ui.id().with("original-audio-caption"),
            ui::Sense::hover(),
        );
        label.widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, true, &caption));
        controls::control_hint(ui, &label, &self.menu_panel, 2026);
        let (caption, fallback) = if self.menu_panel.settings.samples.looping() {
            (2133, "Stop samples")
        } else {
            (2028, "Play sound effect")
        };
        let sample_label = self
            .menu_panel
            .original_string(caption)
            .unwrap_or(fallback)
            .to_owned();
        let sample_enabled = self.menu_panel.settings.samples.looping()
            || (self.original_samples_ready() && !self.worker.busy());
        let restore_sample = self.restore_sample_retry_focus(ui.ctx(), sample_enabled);
        let sample = controls::button(
            ui,
            layout.control(2028, [102, 77, 207, 14]),
            "original-play-audio",
            &sample_label,
            sample_enabled,
            restore_sample,
        );
        layout.track(2028, &sample);
        controls::control_hint(ui, &sample, &self.menu_panel, 2028);
        if controls::button_press(ui, &sample) {
            self.request_frontend_control_waveform(24);
        }
        let sample_help = "Samples follow Effects volume. Choose Apply audio settings in Audio levels and device to use pending volume changes.";
        ui.ctx().accesskit_node_builder(sample.id, |node| {
            node.set_description(sample_help);
        });
        if sample.clicked() {
            self.toggle_original_samples();
        }
        sample.on_hover_text(sample_help);
        let loop_label = self
            .menu_panel
            .original_string(2001)
            .unwrap_or("Loop samples")
            .to_owned();
        layout.at(ui, 2001, [118, 102, 166, 10], |ui| {
            let repeat = ui.add_enabled(
                self.original_samples_ready(),
                ui::Checkbox::new(&mut self.menu_panel.settings.samples.repeat, loop_label),
            );
            controls::control_hint(ui, &repeat, &self.menu_panel, 2001);
            controls::focus(ui, &repeat);
            if repeat.changed() {
                self.stop_original_samples();
            }
        });
        layout.finish(ui);
    }

    fn audio_levels_extension(&mut self, ui: &mut ui::Ui) {
        // Retry is owned here; a failed or abandoned retry releases its caller.
        let _ = self.restore_sample_retry_focus(ui.ctx(), false);
        ui.label("Channel levels");
        for channel in [
            AudioChannel::Effects,
            AudioChannel::Speech,
            AudioChannel::Music,
        ] {
            let current = self.audio_draft.channel(channel);
            let mut volume = current.volume();
            let mut muted = current.muted();
            ui.horizontal_wrapped(|ui| {
                let title = ui.label(audio_channel_label(channel));
                ui.spacing_mut().slider_width = 130.0;
                let slider = ui
                    .add(ui::Slider::new(&mut volume, 0..=100))
                    .labelled_by(title.id);
                slider.widget_info(|| {
                    ui::WidgetInfo::slider(
                        slider.enabled(),
                        f64::from(volume),
                        format!("{} volume", audio_channel_label(channel)),
                    )
                });
                controls::focus(ui, &slider);
                let mute = ui.checkbox(&mut muted, "Mute");
                mute.widget_info(|| {
                    ui::WidgetInfo::selected(
                        ui::WidgetType::Checkbox,
                        mute.enabled(),
                        muted,
                        format!("Mute {}", audio_channel_label(channel)),
                    )
                });
                controls::focus(ui, &mute);
                if slider.changed() || mute.changed() {
                    self.audio_draft = self.audio_draft.with_channel(
                        channel,
                        ChannelSettings::new(volume, muted).expect("bounded channel volume"),
                    );
                }
            });
        }
        if self.original_samples_ready()
            && matches!(
                self.audio.status().device,
                DeviceStatus::Unavailable | DeviceStatus::Lost
            )
        {
            let retry = ui.add(ui::Button::new("Retry audio device"));
            controls::focus(ui, &retry);
            if retry.clicked() {
                self.request_original_sample_retry(retry.id);
            }
        }
        ui.horizontal_wrapped(|ui| {
            let apply = ui.add(ui::Button::new("Apply audio settings"));
            controls::focus(ui, &apply);
            if apply.clicked() {
                self.apply_audio_settings();
            }
            let cancel = ui.add(ui::Button::new("Cancel audio changes"));
            controls::focus(ui, &cancel);
            if cancel.clicked() {
                self.audio_draft = self.audio.settings();
            }
        });
        controls::status(ui, &self.audio_message);
    }

    pub(in crate::desktop) fn original_video_detail(&self) -> u8 {
        self.menu_panel.settings.video.detail
    }

    /// Restore a checked portable preference; the host owns persistence and
    /// applying the same value to installed/replaced normal runtimes.
    pub(in crate::desktop) fn restore_original_video_detail(
        &mut self,
        detail: u8,
    ) -> Result<(), String> {
        if detail > 5 {
            return Err("Original video detail must be between 0 and 5.".to_owned());
        }
        self.menu_panel.settings.video.detail = detail;
        self.menu_panel.settings.video.message = video::SELECTION_SCOPE.to_owned();
        Ok(())
    }

    fn original_video_settings(&mut self, ui: &mut ui::Ui, origin: ui::Pos2) {
        let layout =
            dialog_geometry::Layout::new(&self.menu_panel, 195, origin + ui::vec2(3.0, 25.0));
        layout.apply_font(ui);
        // 487c82 supplies the missing-profile fallback3; the six captured
        // command handlers synchronously select0..5. The host bridge applies
        // this presentation setting without changing core/GAME state.
        let mut selected = self.original_video_detail();
        for (index, fallback) in video::LEVELS.into_iter().enumerate() {
            let label = self
                .menu_panel
                .original_string(2002 + index as u16)
                .unwrap_or(fallback)
                .to_owned();
            layout.at(
                ui,
                2002 + index as u32,
                [24, 33 + 26 * index as i32, 158, 10],
                |ui| {
                    let response = ui.radio_value(
                        &mut selected,
                        u8::try_from(index).expect("six video choices"),
                        label,
                    );
                    if self.menu_panel.settings.video_restore_focus
                        && usize::from(selected) == index
                        && response.enabled()
                    {
                        response.request_focus();
                        self.menu_panel.settings.video_restore_focus = false;
                    }
                    controls::focus(ui, &response);
                    //487d94..487def sets24 on each of the six radio objects.
                    if controls::button_press(ui, &response) {
                        self.request_frontend_waveform(24);
                    }
                    controls::control_hint(ui, &response, &self.menu_panel, 2002 + index as u16);
                    response.on_hover_text(video::SELECTION_SCOPE);
                },
            );
        }
        if selected != self.original_video_detail() {
            match self.apply_original_video_detail(selected) {
                Ok(()) => {
                    self.restore_original_video_detail(selected)
                        .expect("selected original video level is bounded");
                }
                Err(message) => self.menu_panel.settings.video.message = message,
            }
        }
        // Static frame1259 and owner-draw button1258. 487b10 maps the level
        // through 487f3e to one bitmap and loads it into all four button
        // states; the static picture is stretched to the 308x237 client.
        let frame = layout.control(1259, [187, 27, 210, 149]);
        controls::bevel(ui.painter(), frame, true, Some(ui::Color32::BLACK));
        let button = layout.control(1258, [189, 29, 205, 146]);
        let preview = ui.interact(
            button,
            ui.id().with("original-video-preview"),
            ui::Sense::hover(),
        );
        preview.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Image, true, "Video detail preview")
        });
        ui.ctx().accesskit_node_builder(preview.id, |node| {
            node.remove_action(ui::accesskit::Action::Focus);
            node.remove_action(ui::accesskit::Action::Click);
        });
        controls::control_hint(ui, &preview, &self.menu_panel, 1258);
        if let Some(texture) = self
            .menu_panel
            .original_video_preview(self.original_video_detail())
        {
            let uv = ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0));
            ui.painter()
                .image(texture.id(), button, uv, ui::Color32::WHITE);
        } else {
            ui.painter().text(
                button.center(),
                ui::Align2::CENTER_CENTER,
                "Original video preview unavailable in this import.",
                ui::FontId::proportional(12.0),
                ui::Color32::WHITE,
            );
        }
        let censor = self
            .menu_panel
            .original_string(442)
            .unwrap_or("Censor Messages in multiplayer games.")
            .to_owned();
        layout.at(ui, 1122, [187, 181, 231, 10], |ui| {
            let response = ui.checkbox(&mut self.menu_panel.settings.video.censor, censor);
            //487d51 binds the same cue24 to the Censor object+a0.
            if controls::button_press(ui, &response) {
                self.request_frontend_waveform(24);
            }
            controls::control_hint(ui, &response, &self.menu_panel, 1122);
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description(video::CENSOR_SCOPE);
            });
            controls::focus(ui, &response);
        });
        layout.finish(ui);
    }
}
