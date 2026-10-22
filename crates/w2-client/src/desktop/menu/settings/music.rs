//! The Music page: the original battle playlist (checked CD titles, in
//! order), with preview, reordering and the original Shuffle.

use super::*;
use frontend_ui::MusicEdit;
use widgets::ButtonStyle;

/// The shapes drawn on the small round buttons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Icon {
    Play,
    Stop,
    Up,
    Down,
}

impl DesktopShell {
    pub(super) fn settings_music(&mut self, kit: &mut Kit, rows: &mut Rows) {
        let rem = kit.rem;
        rows.text(kit, "Music for battles, in this order.", 0.95, theme::INK);
        if !self.menu_music_titles() {
            let status = self.menu_music_status().to_owned();
            rows.text(kit, &status, 0.85, theme::INK_SOFT);
            return;
        }
        let Some(tracks) = self.menu_music_rows() else {
            rows.text(
                kit,
                "No battle music is chosen yet, so battles play none.",
                0.85,
                theme::INK_SOFT,
            );
            let id = Id::new("menu-settings-music-default");
            let rect = rows.row(kit, ROW);
            let button = Rect::from_min_size(rect.min, vec2(16.0 * rem, rect.height()));
            if kit
                .button(
                    id,
                    button,
                    "Choose battle music",
                    ButtonStyle::Primary,
                    true,
                )
                .activated
            {
                self.music_edit(kit, MusicEdit::Default);
            }
            rows.track(kit, id, button, "Every track, in the disc's order.");
            return;
        };
        let count = tracks.len();
        let mut edit = None;
        let mut refocus = None;
        for (row, track) in tracks.iter().enumerate() {
            let rect = rows.row(kit, ROW);
            let icon = 2.4 * rem;
            let gap = 0.45 * rem;
            let toggle = Rect::from_min_max(
                rect.min,
                pos2(rect.right() - 3.0 * (icon + gap), rect.bottom()),
            );
            let id = Id::new(("menu-settings-track", row));
            let mut checked = track.checked;
            if kit.toggle(id, toggle, &track.title, &mut checked, true) {
                edit = Some(MusicEdit::Toggle(row));
            }
            rows.track(
                kit,
                id,
                toggle,
                &format!("Play this in battles (Track {:02}).", track.track),
            );
            let playing = self.menu.settings.preview == Some(track.track);
            let buttons = [
                (
                    "preview",
                    if playing { Icon::Stop } else { Icon::Play },
                    true,
                    if playing {
                        "Stop the preview."
                    } else {
                        "Preview this track."
                    },
                ),
                ("up", Icon::Up, row > 0, "Play this track earlier."),
                (
                    "down",
                    Icon::Down,
                    row + 1 < count,
                    "Play this track later.",
                ),
            ];
            for (index, (name, shape, enabled, help)) in buttons.into_iter().enumerate() {
                let centre = pos2(
                    toggle.right() + gap + icon / 2.0 + index as f32 * (icon + gap),
                    rect.center().y,
                );
                let r = Rect::from_center_size(centre, vec2(icon, icon));
                let id = Id::new(("menu-settings-track", name, row));
                if icon_button(kit, id, r, shape, enabled).activated {
                    match shape {
                        Icon::Play => self.preview_track(kit, Some(track.track)),
                        Icon::Stop => self.preview_track(kit, None),
                        Icon::Up => {
                            edit = Some(MusicEdit::Up(row));
                            refocus = Some(Id::new(("menu-settings-track", name, row - 1)));
                        }
                        Icon::Down => {
                            edit = Some(MusicEdit::Down(row));
                            refocus = Some(Id::new(("menu-settings-track", name, row + 1)));
                        }
                    }
                }
                rows.track(kit, id, r, help);
            }
        }
        let id = Id::new("menu-settings-shuffle");
        let rect = rows.row(kit, ROW);
        let button = Rect::from_min_size(
            rect.min + vec2(0.0, 0.2 * rem),
            vec2(12.0 * rem, rect.height() - 0.2 * rem),
        );
        if kit
            .button(id, button, "Shuffle order", ButtonStyle::Ghost, true)
            .activated
        {
            edit = Some(MusicEdit::Shuffle);
        }
        rows.track(kit, id, button, "Deal the tracks into a new order.");
        if let Some(edit) = edit {
            self.music_edit(kit, edit);
            if let Some(id) = refocus {
                kit.nav.set_focus(id);
            }
        }
    }

    fn music_edit(&mut self, kit: &mut Kit, edit: MusicEdit) {
        match self.menu_music_edit(edit) {
            Ok(()) => {
                self.menu.settings.message.clear();
                kit.cue(match edit {
                    MusicEdit::Shuffle => Cue::Pop,
                    MusicEdit::Toggle(_) => Cue::Toggle,
                    _ => Cue::Adjust,
                });
            }
            Err(error) => {
                self.menu.settings.message = error;
                kit.cue(Cue::Denied);
            }
        }
    }

    /// Play CD track `track`'s music file on the Music channel, or stop.
    fn preview_track(&mut self, kit: &mut Kit, track: Option<u8>) {
        self.audio.stop(AudioChannel::Music);
        self.menu.settings.preview = None;
        let Some(track) = track else {
            // The menu's own music returns after a preview.
            self.menu.audio.music_on = false;
            return;
        };
        let result = (|| {
            let source = self
                .source
                .clone()
                .ok_or("No game-data folder is selected.")?;
            let path = self.menu_music_file(track)?;
            let format = if path.as_str().to_ascii_lowercase().ends_with(".wav") {
                w2_platform::audio::AudioFormat::Wav
            } else {
                w2_platform::audio::AudioFormat::Vorbis
            };
            let stream = source
                .open_stream(path.as_str(), w2_platform::audio::MAX_INPUT_BYTES)
                .map_err(|error| format!("{} could not be opened: {error}", path.as_str()))?;
            let bytes = stream.info().bytes;
            let input = w2_platform::audio::AudioInput::new(stream, bytes, format)
                .map_err(|error| format!("{error}"))?;
            self.audio
                .play(AudioChannel::Music, input)
                .map_err(|error| format!("{error}"))
        })();
        match result {
            Ok(()) => {
                self.menu.settings.preview = Some(track);
                self.menu.settings.message.clear();
            }
            Err(error) => {
                self.menu.settings.message = format!("Track {track:02} can't play: {error}");
                kit.cue(Cue::Denied);
            }
        }
    }
}

/// A small round button with a drawn icon.
fn icon_button(kit: &mut Kit, id: Id, rect: Rect, icon: Icon, enabled: bool) -> focus::ItemState {
    let label = match icon {
        Icon::Play => "Preview",
        Icon::Stop => "Stop preview",
        Icon::Up => "Move up",
        Icon::Down => "Move down",
    };
    let state = kit.item(id, rect, focus::Kind::Button, enabled);
    kit.describe(id, rect, ui::WidgetType::Button, label, enabled);
    let pop = kit.anim.focus(id, state.focused);
    let painter = kit.painter();
    let r = theme::scaled(rect, 1.0 + 0.12 * pop);
    let alpha = if enabled { 1.0 } else { 0.35 };
    let radius = r.width() / 2.0;
    painter.circle_filled(
        r.center() + vec2(0.0, 0.15 * kit.rem),
        radius,
        theme::with_alpha(theme::CRIMSON_LIP, alpha),
    );
    painter.circle_filled(
        r.center(),
        radius,
        theme::with_alpha(
            if state.focused {
                theme::CRIMSON
            } else {
                theme::CRIMSON_DEEP
            },
            alpha,
        ),
    );
    if state.focused {
        painter.circle_stroke(r.center(), radius + 2.0, ui::Stroke::new(2.0, theme::GOLD));
    }
    let c = r.center();
    let s = radius * 0.45;
    let white = theme::with_alpha(theme::WHITE, alpha.max(0.6));
    let points = match icon {
        Icon::Play => vec![
            c + vec2(-0.7 * s, -s),
            c + vec2(1.0 * s, 0.0),
            c + vec2(-0.7 * s, s),
        ],
        Icon::Stop => vec![
            c + vec2(-0.75 * s, -0.75 * s),
            c + vec2(0.75 * s, -0.75 * s),
            c + vec2(0.75 * s, 0.75 * s),
            c + vec2(-0.75 * s, 0.75 * s),
        ],
        Icon::Up => vec![
            c + vec2(0.0, -0.9 * s),
            c + vec2(0.95 * s, 0.6 * s),
            c + vec2(-0.95 * s, 0.6 * s),
        ],
        Icon::Down => vec![
            c + vec2(-0.95 * s, -0.6 * s),
            c + vec2(0.95 * s, -0.6 * s),
            c + vec2(0.0, 0.9 * s),
        ],
    };
    painter.add(ui::Shape::convex_polygon(
        points,
        white,
        ui::Stroke::new(0.0, Color32::TRANSPARENT),
    ));
    state
}
