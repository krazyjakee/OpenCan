//! The barracks: team roster and team editor over the saved team library.
//!
//! Everything goes through the original panel's team transaction
//! (`team_editor::menu_access`): the library loads lazily as the original
//! panel does, the screen edits one draft at a time, Save commits the draft
//! with the library's own validation and writes the whole library in the
//! background. Leaving the screen, picking another team or Cancel drop
//! unsaved edits, as the original editor's Back does (`team_editor_back`).
//! Opened from Play, it sits over Setup and each save rebuilds Setup's team
//! pool from the library, so Play shows the edits on return.

use super::*;
use crate::desktop::team_editor::menu_access::MenuTeamLibrary;
use crate::team_library::{TeamFields, TeamRankingColumn, display_narrow};
use theme::{Fill, TextStyle};
use widgets::ButtonStyle;

mod editor;
mod parts;
mod play_link;
mod stats;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modal {
    Delete(u64),
    Statistics,
}

/// What the screen asked for this frame, applied after drawing.
enum Intent {
    Select(u64),
    New,
    Statistics,
    Save,
    Cancel,
    Delete(u64),
}

/// What the Teams screen remembers between frames.
#[derive(Default)]
pub(in crate::desktop) struct TeamsState {
    /// The menu's entry time this state was set up for.
    entered: Option<f64>,
    /// Entry setup waits for the library to load.
    setup: bool,
    /// Entered from Play: its teams, kept in step with the library.
    play: Option<play_link::PlayLink>,
    modal: Option<Modal>,
    modal_opened: f64,
    sort: TeamRankingColumn,
    /// A library save is in flight; its toast on success.
    saving: Option<&'static str>,
    leave_after_save: bool,
    roster_scroll: f32,
    stats_scroll: f32,
    last_focus: Option<Id>,
    voices: Vec<String>,
    /// Whether the voice list was built with saved banks loaded.
    voices_loaded: Option<bool>,
    line: usize,
}

/// Lines a voice says when chosen (the prototype's picks).
const PREVIEW_LINES: [&str; 4] = ["Hello.wav", "Laugh.wav", "Watchthis.wav", "victory.wav"];

/// The roster line under a team's name.
fn team_meta(cpu: i32, bank: &str) -> String {
    let who = if cpu == 0 {
        "Human".to_owned()
    } else {
        format!("Computer · skill {cpu}")
    };
    if bank.is_empty() {
        who
    } else {
        format!("{who} · {bank}")
    }
}

/// The scroll that shows `[top, bottom]` in a viewport `height` tall.
fn reveal(scroll: f32, top: f32, bottom: f32, height: f32) -> f32 {
    if top < scroll {
        top
    } else if bottom > scroll + height {
        bottom - height
    } else {
        scroll
    }
}

fn roster_id(team: u64) -> Id {
    Id::new(("menu-teams-roster", team))
}

const NAME_ID: &str = "menu-teams-name";

impl DesktopShell {
    pub(super) fn menu_teams(&mut self, kit: &mut Kit, area: Rect) {
        let rem = kit.rem;
        if self.menu.teams.entered != Some(self.menu.entered.0) {
            let from_play = self.shell.view() == View::Setup;
            let state = &mut self.menu.teams;
            if !from_play {
                state.play = None;
            }
            state.entered = Some(self.menu.entered.0);
            state.setup = true;
            state.modal = None;
            state.roster_scroll = 0.0;
            state.last_focus = None;
        }
        let screen = kit.ui.ctx().content_rect();
        let gap = screen.width() * 0.02;
        let top = area.top() + 3.5 * rem;
        let roster_width = (22.0 * rem).min(((area.width() - gap) * 0.3).max(15.0 * rem));
        let roster = Rect::from_min_max(
            pos2(area.left(), top),
            pos2(area.left() + roster_width, area.bottom()),
        );
        let editor = Rect::from_min_max(pos2(roster.right() + gap, top), area.max);
        self.teams_banner(kit, area, screen);

        match self.menu_team_library_status() {
            MenuTeamLibrary::Ready => {}
            MenuTeamLibrary::Loading => {
                let inner = kit.panel(editor, Some("Teams"), 7);
                theme::paragraph(
                    &kit.painter(),
                    inner.min,
                    inner.width(),
                    "Opening your team library…",
                    1.0 * rem,
                    theme::INK_SOFT,
                );
                kit.ui.ctx().request_repaint();
                return;
            }
            MenuTeamLibrary::Failed(message) => {
                let inner = kit.panel(editor, Some("Teams"), 7);
                let height = theme::paragraph(
                    &kit.painter(),
                    inner.min,
                    inner.width(),
                    &format!("Your team library could not be opened. {message}"),
                    1.0 * rem,
                    theme::INK,
                );
                let retry = Rect::from_min_size(
                    pos2(inner.left(), inner.top() + height + 1.2 * rem),
                    vec2(9.0 * rem, 2.8 * rem),
                );
                let id = Id::new("menu-teams-retry");
                kit.nav.prefer(id);
                if kit
                    .button(id, retry, "Try again", ButtonStyle::Primary, true)
                    .activated
                {
                    self.menu_team_library_retry();
                }
                return;
            }
        }
        if self.menu.teams.setup && !self.menu_team_saving() {
            self.menu.teams.setup = false;
            self.menu_team_revert(self.menu_team_selected());
            self.teams_open_for_play(kit);
            if self.menu_team_selected().is_none() {
                let _ = self.menu_team_create();
            }
            // Arrive on the team being edited.
            if let Some(id) = self.menu_team_selected() {
                kit.nav.set_focus(roster_id(id));
            }
        }
        self.teams_finish_save(kit);
        if let Some(id) = self.menu_team_selected() {
            kit.nav.prefer(roster_id(id));
        }
        // Saved banks join the voice list once they load (shared worker).
        let banks_loaded = !self.worker.busy() && self.ensure_bank_audio_loaded();
        if self.menu.teams.voices_loaded != Some(banks_loaded) {
            self.menu.teams.voices = self.bank_choices();
            self.menu.teams.voices_loaded = Some(banks_loaded);
        }

        let busy = self.worker.busy() || self.menu_team_saving();
        let original = self.menu_team_fields();
        let mut intent = self.teams_roster(kit, roster, original.as_ref(), busy);
        if let (Some(id), Some(mut fields)) = (self.menu_team_selected(), original.clone()) {
            if let Some(action) = self.teams_editor(kit, editor, id, &mut fields, busy) {
                intent = Some(action);
            }
            if fields.cpu != 0 {
                self.menu_team_remember_cpu(fields.cpu);
            }
            if Some(&fields) != original.as_ref() {
                self.menu_team_set_fields(fields);
            }
        }

        match self.menu.teams.modal {
            Some(Modal::Statistics) => {
                if self.teams_statistics(kit, screen) {
                    self.teams_close_modal(kit);
                }
            }
            Some(Modal::Delete(id)) => self.teams_delete_modal(kit, screen, id),
            None => {}
        }
        if self.menu.teams.modal.is_some() {
            self.menu.prompts = Some(vec![(Action::Confirm, "Select"), (Action::Back, "Close")]);
            if kit.nav.actions.back {
                kit.nav.actions.back = false;
                self.teams_close_modal(kit);
            }
        } else if kit.nav.live() {
            if kit.nav.actions.alt && !busy {
                self.teams_randomise(kit);
            }
            if kit.nav.actions.back {
                if self.menu_team_saving() {
                    // Finish the save first, as the original Back does.
                    kit.nav.actions.back = false;
                    self.menu.teams.leave_after_save = true;
                } else {
                    // Leaving drops unsaved edits (original team_editor_back).
                    self.menu_team_revert(self.menu_team_selected());
                }
            }
        }
        if let Some(intent) = intent {
            self.teams_apply(kit, intent);
        }
    }

    /// The worm strip over the editor's top-right corner.
    fn teams_banner(&self, kit: &mut Kit, area: Rect, screen: Rect) {
        let rem = kit.rem;
        let Some(texture) = kit.art.get("wormStrip") else {
            return;
        };
        let width = (screen.width() * 0.38).min(30.0 * rem);
        let height = texture.size.y / texture.size.x * width;
        let rect = Rect::from_min_size(
            pos2(area.right() - width, screen.top() + 5.2 * rem),
            vec2(width, height),
        );
        kit.image(
            "wormStrip",
            rect.translate(vec2(0.0, 0.4 * rem)),
            0.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 110),
        );
        kit.image("wormStrip", rect, 0.0, Color32::WHITE);
    }

    /// Toast a finished save; leave if Back waited for it.
    fn teams_finish_save(&mut self, kit: &mut Kit) {
        let Some(title) = self.menu.teams.saving else {
            return;
        };
        if self.menu_team_saving() {
            return;
        }
        self.menu.teams.saving = None;
        if self.menu_team_dirty() {
            kit.cue(Cue::Denied);
            let message = self.menu_team_message().to_owned();
            kit.toast("Not saved", &message);
        } else {
            kit.toast(title, "");
            self.teams_refresh_play(kit);
        }
        if std::mem::take(&mut self.menu.teams.leave_after_save) {
            self.menu_team_revert(self.menu_team_selected());
            self.menu.request(Request::Back);
        }
    }

    fn teams_roster(
        &mut self,
        kit: &mut Kit,
        rect: Rect,
        draft: Option<&TeamFields>,
        busy: bool,
    ) -> Option<Intent> {
        let rem = kit.rem;
        let selected = self.menu_team_selected();
        let teams: Vec<(u64, String, String)> = self
            .menu_team_library()
            .teams()
            .iter()
            .map(|team| {
                let record = team.record();
                match draft.filter(|_| Some(team.id()) == selected) {
                    Some(fields) => (
                        team.id(),
                        fields.name.clone(),
                        team_meta(fields.cpu, &fields.bank),
                    ),
                    None => (
                        team.id(),
                        display_narrow(record.team_name().unwrap_or(record.team_name_window())),
                        team_meta(
                            record.cpu_raw(),
                            &display_narrow(
                                record.speech_bank().unwrap_or(record.speech_bank_window()),
                            ),
                        ),
                    ),
                }
            })
            .collect();
        let pad = 0.5 * rem;
        let entry = 3.9 * rem;
        let action = 2.8 * rem;
        let spacing = 0.6 * rem;
        let content = pad * 2.0 + teams.len() as f32 * (entry + spacing) + 2.0 * action + spacing;
        let view = rect.height();
        let state = &mut self.menu.teams;
        if kit.nav.live()
            && kit
                .ui
                .input(|input| input.pointer.hover_pos())
                .is_some_and(|pos| rect.contains(pos))
        {
            state.roster_scroll -= kit.ui.input(|input| input.raw_scroll_delta.y);
        }
        let focus = kit.nav.focused();
        if focus != state.last_focus {
            let index = teams
                .iter()
                .position(|team| Some(roster_id(team.0)) == focus)
                .or_else(|| {
                    [Id::new("menu-teams-new"), Id::new("menu-teams-stats")]
                        .iter()
                        .position(|id| Some(*id) == focus)
                        .map(|at| teams.len() + at)
                });
            if let Some(index) = index {
                let top = pad
                    + if index < teams.len() {
                        index as f32 * (entry + spacing)
                    } else {
                        teams.len() as f32 * (entry + spacing)
                            + (index - teams.len()) as f32 * (action + spacing)
                    };
                let height = if index < teams.len() { entry } else { action };
                state.roster_scroll =
                    reveal(state.roster_scroll, top - pad, top + height + pad, view);
            }
        }
        state.last_focus = focus;
        state.roster_scroll = state.roster_scroll.clamp(0.0, (content - view).max(0.0));
        let scroll = state.roster_scroll;
        // Wide enough for the focus slide and shadows; clipped top and bottom.
        let clip = Rect::from_min_max(
            pos2(rect.left() - 1.5 * rem, rect.top() - 0.4 * rem),
            pos2(rect.right() + 2.0 * rem, rect.bottom()),
        );
        kit.clipped(clip, |kit| {
            let mut intent = None;
            let mut y = rect.top() + pad - scroll;
            let width = rect.width() - 2.0 * pad;
            for (index, (id, name, meta)) in teams.iter().enumerate() {
                let card = Rect::from_min_size(pos2(rect.left() + pad, y), vec2(width, entry));
                y += entry + spacing;
                let state = parts::roster_card(
                    kit,
                    roster_id(*id),
                    card,
                    name,
                    meta,
                    Some(*id) == selected,
                    300 + index as u32,
                );
                if state.activated {
                    kit.cue(Cue::Confirm);
                    intent = Some(Intent::Select(*id));
                }
            }
            let new = Rect::from_min_size(pos2(rect.left() + pad, y), vec2(width, action));
            y += action + spacing;
            if parts::roster_action(
                kit,
                Id::new("menu-teams-new"),
                new,
                "+ New team",
                false,
                !busy,
            )
            .activated
            {
                intent = Some(Intent::New);
            }
            let statistics = Rect::from_min_size(pos2(rect.left() + pad, y), vec2(width, action));
            if parts::roster_action(
                kit,
                Id::new("menu-teams-stats"),
                statistics,
                "Statistics",
                true,
                true,
            )
            .activated
            {
                intent = Some(Intent::Statistics);
            }
            intent
        })
    }

    fn teams_apply(&mut self, kit: &mut Kit, intent: Intent) {
        match intent {
            Intent::Select(id) => {
                if self.menu_team_selected() != Some(id) {
                    self.menu_team_revert(Some(id));
                }
                if let Some(fields) = self.menu_team_fields() {
                    self.teams_preview_voice(&fields.bank, PREVIEW_LINES[0]);
                }
                kit.nav.set_focus(Id::new(NAME_ID));
            }
            Intent::New => match self.menu_team_create() {
                Ok(_) => {
                    kit.cue(Cue::Splash);
                    // A fresh team gets names from the original list.
                    if let Some(mut fields) = self.menu_team_fields()
                        && self.roll_original_team_names(&mut fields, None).is_ok()
                    {
                        self.menu_team_set_fields(fields);
                    }
                    kit.nav.set_focus(Id::new(NAME_ID));
                }
                Err(error) => {
                    kit.cue(Cue::Denied);
                    kit.toast("No room", &error);
                }
            },
            Intent::Statistics => self.teams_open_modal(kit, Modal::Statistics),
            Intent::Save => match self.menu_team_save() {
                Ok(true) => self.menu.teams.saving = Some("Team saved"),
                Ok(false) => {
                    kit.toast(
                        "Kept for now",
                        "User storage is unavailable, so this team lasts until you quit.",
                    );
                    self.teams_refresh_play(kit);
                }
                Err(error) => {
                    kit.cue(Cue::Denied);
                    kit.toast("Can't save yet", &error);
                }
            },
            Intent::Cancel => {
                kit.cue(Cue::Back);
                self.menu_team_revert(self.menu_team_selected());
                if self.menu_team_selected().is_none() {
                    let _ = self.menu_team_create();
                }
            }
            Intent::Delete(id) => self.teams_open_modal(kit, Modal::Delete(id)),
        }
    }

    fn teams_open_modal(&mut self, kit: &mut Kit, modal: Modal) {
        kit.cue(Cue::Open);
        self.menu.teams.modal = Some(modal);
        self.menu.teams.modal_opened = kit.anim.time;
        self.menu.teams.stats_scroll = 0.0;
    }

    fn teams_close_modal(&mut self, kit: &mut Kit) {
        kit.cue(Cue::Back);
        self.menu.teams.modal = None;
    }

    fn teams_delete_modal(&mut self, kit: &mut Kit, screen: Rect, id: u64) {
        let rem = kit.rem;
        let name = self
            .menu_team_fields()
            .filter(|_| self.menu_team_selected() == Some(id))
            .map(|fields| fields.name)
            .unwrap_or_default();
        let inner = kit.modal_box(
            screen,
            vec2(34.0 * rem, 17.0 * rem),
            &format!("Delete {name}?"),
            Some("s265"),
            self.menu.teams.modal_opened,
        );
        let width = 9.0 * rem;
        let y = inner.bottom() - 3.0 * rem;
        let keep = Rect::from_min_size(
            pos2(inner.center().x - width - 0.5 * rem, y),
            vec2(width, 3.0 * rem),
        );
        let delete = Rect::from_min_size(
            pos2(inner.center().x + 0.5 * rem, y),
            vec2(width, 3.0 * rem),
        );
        let busy = self.worker.busy() || self.menu_team_saving();
        let (keep, delete) = chrome::scoped(kit, |kit| {
            kit.nav.prefer(Id::new("menu-teams-delete-keep"));
            (
                kit.button(
                    Id::new("menu-teams-delete-keep"),
                    keep,
                    "Cancel",
                    ButtonStyle::Ghost,
                    true,
                ),
                kit.button(
                    Id::new("menu-teams-delete-go"),
                    delete,
                    "Delete team",
                    ButtonStyle::Primary,
                    !busy,
                ),
            )
        });
        if keep.activated {
            self.teams_close_modal(kit);
        }
        if delete.activated {
            self.menu.teams.modal = None;
            match self.menu_team_delete(id) {
                Ok(true) => self.menu.teams.saving = Some("Team deleted"),
                Ok(false) => {
                    kit.toast("Team removed", "");
                    self.teams_refresh_play(kit);
                }
                Err(error) => {
                    kit.cue(Cue::Denied);
                    kit.toast("Not deleted", &error);
                }
            }
            if self.menu_team_selected().is_none() {
                let _ = self.menu_team_create();
            }
            if let Some(id) = self.menu_team_selected() {
                kit.nav.set_focus(roster_id(id));
            }
        }
    }
}
