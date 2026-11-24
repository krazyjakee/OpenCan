//! Team draft editor panel, name randomisation and voice previews.

use std::io::Cursor;

use super::*;
use w2_assets::AssetSource;
use w2_platform::audio::{AudioFormat, AudioInput};
use w2_platform::audio_settings::AudioChannel;

/// CPU skill presets, as the original editor's extension.
const PRESETS: [(&str, i32); 3] = [("Easy", 1), ("Good", 50), ("Hard", 100)];

/// One step of CPU skill, kept within 1–100.
pub(super) fn step_skill(cpu: i32, step: i32) -> i32 {
    cpu.saturating_add(step).clamp(1, 100)
}

/// The voice `step` places from `current` (case-insensitive), wrapping. An
/// unknown current voice steps onto the first or last choice.
pub(super) fn step_voice<'a>(choices: &'a [String], current: &str, step: i32) -> Option<&'a str> {
    if choices.is_empty() {
        return None;
    }
    let count = choices.len() as i32;
    let next = match choices
        .iter()
        .position(|choice| choice.eq_ignore_ascii_case(current))
    {
        Some(at) => (at as i32 + step).rem_euclid(count),
        None if step > 0 => 0,
        None => count - 1,
    };
    Some(&choices[next as usize])
}

impl DesktopShell {
    pub(super) fn teams_editor(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        id: u64,
        fields: &mut TeamFields,
        busy: bool,
    ) -> Option<Intent> {
        let rem = kit.rem;
        let inner = kit.panel(rect, None, 7);
        let editable = self.menu_team_controller_editable(id);
        let mut intent = None;

        let head = Rect::from_min_size(inner.min, vec2(inner.width(), 3.8 * rem));
        let dice = Rect::from_min_max(
            pos2(head.right() - parts::dice_width(kit), head.top()),
            head.max,
        );
        let kind = if fields.cpu == 0 { "Human" } else { "Computer" };
        let pill_width = theme::measure(
            kit.ui.ctx(),
            kind,
            1.0 * rem,
            TextStyle::DisplayPlain(theme::INK),
        )
        .x + 1.8 * rem;
        let pill = Rect::from_center_size(
            pos2(dice.left() - 1.0 * rem - pill_width / 2.0, head.center().y),
            vec2(pill_width, 2.2 * rem),
        );
        let name = Rect::from_min_max(
            pos2(head.left(), head.center().y - 1.6 * rem),
            pos2(pill.left() - 1.0 * rem, head.center().y + 1.6 * rem),
        );
        let limit = fields.name.chars().count().max(16);
        parts::input(
            kit,
            Id::new(NAME_ID),
            name,
            "Team name",
            &mut fields.name,
            limit,
            2.0 * rem,
            theme::CRIMSON,
            !busy,
        );
        let pill_state = parts::controller_pill(
            kit,
            Id::new("menu-teams-controller"),
            pill,
            kind,
            fields.cpu != 0,
            editable && !busy,
        );
        if pill_state.activated {
            if fields.cpu == 0 {
                fields.cpu = self.menu_team_cpu_memory().clamp(1, 100);
            } else {
                self.menu_team_remember_cpu(fields.cpu);
                fields.cpu = 0;
            }
        } else if !editable
            && (pill_state.click_at.is_some() || (pill_state.focused && kit.nav.actions.activate))
        {
            if pill_state.click_at.is_some() {
                kit.cue(Cue::Denied);
            }
            kit.toast(
                "Controller is fixed",
                "Choose Human or Computer when creating a team.",
            );
        }
        if parts::dice(kit, Id::new("menu-teams-dice"), dice, !busy).activated {
            self.teams_roll(kit, fields, None);
        }

        let grid_top = head.bottom() + 1.0 * rem;
        let column_gap = 0.9 * rem;
        let column = (inner.width() - column_gap) / 2.0;
        for worm in 0..8 {
            let (col, row) = (worm % 2, worm / 2);
            let row_rect = Rect::from_min_size(
                pos2(
                    inner.left() + col as f32 * (column + column_gap),
                    grid_top + row as f32 * 2.6 * rem,
                ),
                vec2(column, 2.1 * rem),
            );
            parts::badge(
                kit,
                pos2(row_rect.left() + 0.8 * rem, row_rect.center().y),
                worm + 1,
            );
            let field = Rect::from_min_max(
                pos2(row_rect.left() + 2.1 * rem, row_rect.top()),
                pos2(row_rect.right() - 2.3 * rem, row_rect.bottom()),
            );
            let limit = fields.worms[worm].chars().count().max(16);
            parts::input(
                kit,
                Id::new(("menu-teams-worm", worm)),
                field,
                &format!("Worm {} name", worm + 1),
                &mut fields.worms[worm],
                limit,
                1.05 * rem,
                theme::INK,
                !busy,
            );
            if parts::random_button(
                kit,
                Id::new(("menu-teams-worm-random", worm)),
                pos2(row_rect.right() - 0.85 * rem, row_rect.center().y),
                &format!("Random name for worm {}", worm + 1),
                !busy,
            )
            .activated
            {
                self.teams_roll(kit, fields, Some(worm));
            }
        }

        let actions = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 2.6 * rem), inner.max);
        let row_bottom = actions.top() - 0.9 * rem;
        let field_height = 2.9 * rem;
        let preset_height = 1.9 * rem;
        let half = (inner.width() - 1.0 * rem) / 2.0;
        let field_top = if fields.cpu != 0 {
            row_bottom - preset_height - 0.4 * rem - field_height
        } else {
            row_bottom - field_height
        };
        let voice = Rect::from_min_size(pos2(inner.left(), field_top), vec2(half, field_height));
        let shown = if fields.bank.is_empty() {
            "None".to_owned()
        } else {
            fields.bank.clone()
        };
        let step = kit.stepper(Id::new("menu-teams-voice"), voice, "Voice", &shown, !busy);
        if step != 0 {
            match step_voice(&self.menu.teams.voices, &fields.bank, step).map(str::to_owned) {
                Some(next) => {
                    fields.bank = next;
                    let line = PREVIEW_LINES[self.menu.teams.line % PREVIEW_LINES.len()];
                    self.menu.teams.line += 1;
                    self.teams_preview_voice(&fields.bank, line);
                }
                None => kit.cue(Cue::Denied),
            }
        }
        if fields.cpu != 0 {
            let skill = Rect::from_min_size(
                pos2(voice.right() + 1.0 * rem, field_top),
                vec2(half, field_height),
            );
            let step = kit.stepper(
                Id::new("menu-teams-skill"),
                skill,
                "CPU skill",
                &fields.cpu.to_string(),
                !busy,
            );
            if step != 0 {
                let next = step_skill(fields.cpu, step);
                if next == fields.cpu {
                    kit.cue(Cue::Denied);
                }
                fields.cpu = next;
            }
            let mut x = skill.right();
            for (label, value) in PRESETS.iter().rev() {
                let width = theme::measure(
                    kit.ui.ctx(),
                    label,
                    0.95 * rem,
                    TextStyle::DisplayPlain(theme::INK),
                )
                .x + 1.6 * rem;
                let chip = Rect::from_min_size(
                    pos2(x - width, row_bottom - preset_height),
                    vec2(width, preset_height),
                );
                x -= width + 0.4 * rem;
                if parts::chip(
                    kit,
                    Id::new(("menu-teams-preset", *value)),
                    chip,
                    label,
                    fields.cpu == *value,
                    !busy,
                )
                .activated
                {
                    fields.cpu = *value;
                }
            }
        }

        let delete = Rect::from_min_size(
            pos2(actions.left() + 0.2 * rem, actions.top()),
            vec2(8.0 * rem, actions.height()),
        );
        if parts::danger_link(
            kit,
            Id::new("menu-teams-delete"),
            delete,
            "Delete team",
            !busy,
        )
        .activated
        {
            intent = Some(Intent::Delete(id));
        }
        let save = Rect::from_min_max(
            pos2(actions.right() - 7.0 * rem, actions.top()),
            actions.max,
        );
        let cancel = Rect::from_min_size(
            pos2(save.left() - 0.8 * rem - 7.0 * rem, actions.top()),
            vec2(7.0 * rem, actions.height()),
        );
        if kit
            .button(
                Id::new("menu-teams-cancel"),
                cancel,
                "Cancel",
                ButtonStyle::Ghost,
                !busy,
            )
            .activated
        {
            intent = Some(Intent::Cancel);
        }
        if kit
            .button(
                Id::new("menu-teams-save"),
                save,
                "Save",
                ButtonStyle::Primary,
                !busy,
            )
            .activated
        {
            intent = Some(Intent::Save);
        }
        intent
    }

    /// Randomise from X anywhere on the screen.
    pub(super) fn teams_randomise(&mut self, kit: &mut Kit) {
        let Some(mut fields) = self.menu_team_fields() else {
            return;
        };
        self.teams_roll(kit, &mut fields, None);
        self.menu_team_set_fields(fields);
    }

    /// Draw names from the original random list.
    fn teams_roll(&mut self, kit: &mut Kit, fields: &mut TeamFields, worm: Option<usize>) {
        match self.roll_original_team_names(fields, worm) {
            Ok(()) => {
                kit.cue(Cue::Pop);
                if worm.is_none() {
                    self.menu.audio.say(&mut self.audio, audio::Line::Laugh);
                }
            }
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("No random names", &error);
            }
        }
    }

    /// Say `line` in `bank`'s voice, resolved as a match resolves team
    /// speech: a saved bank's own sound, else the original bank folder, else
    /// the default speech.
    pub(super) fn teams_preview_voice(&mut self, bank: &str, line: &str) {
        let Some(source) = self.source.clone() else {
            return;
        };
        if !bank.is_empty()
            && let Some(resolver) = self.bank_panel.audio_resolver()
            && let Ok(Some(resolved)) = resolver.resolve(&source, AudioChannel::Speech, bank, line)
        {
            let _ = self.audio.replace(AudioChannel::Speech, resolved.input);
            return;
        }
        let read = |path: String| source.read(&path).ok().map(|data| data.bytes);
        let bytes = (!bank.is_empty() && !bank.contains(['/', '\\']))
            .then(|| read(format!("Data/Wav/Speech/{bank}/{line}")))
            .flatten()
            .or_else(|| read(format!("Data/Wav/Speech/{line}")));
        if let Some(bytes) = bytes {
            let length = bytes.len() as u64;
            if let Ok(input) = AudioInput::new(Cursor::new(bytes), length, AudioFormat::Wav) {
                let _ = self.audio.replace(AudioChannel::Speech, input);
            }
        }
    }
}
