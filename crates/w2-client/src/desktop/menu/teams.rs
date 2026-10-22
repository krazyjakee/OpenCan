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
use std::io::Cursor;
use theme::{Fill, TextStyle};
use w2_assets::AssetSource;
use w2_platform::audio::{AudioFormat, AudioInput};
use w2_platform::audio_settings::AudioChannel;
use widgets::ButtonStyle;

mod parts;
mod stats;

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
    /// A team another screen asked to open.
    open_team: Option<u64>,
    /// Entered from Play: its teams, kept in step with the library.
    play: Option<PlayLink>,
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

/// Setup's team pool as Teams sees it while editing for Play. Pool entries
/// are physical records; the library knows teams by ID. Records pair with
/// library teams by exact bytes (the original Setup's own reconciliation),
/// which holds because every save here rebuilds the pool from the library.
struct PlayLink {
    records: Vec<Vec<u8>>,
    /// Each record's library team, once the library has loaded; `None` for a
    /// record the library never held.
    ids: Vec<Option<u64>>,
    /// Setup's selection: pool entries in slot order, with worm counts.
    selected: Vec<(usize, u8)>,
    /// What to open once the library is ready: a pool entry, or a new team.
    open: Option<Option<usize>>,
    /// A record the library lacked, opened as an unsaved team.
    adopted: Option<(usize, u64)>,
    /// A new team asked for by Play's picker; it joins Play once saved.
    created: Option<u64>,
}

/// Each pool record's library team by exact bytes. A library team answers
/// for one record at most, so identical records stay distinct.
fn pool_ids(records: &[Vec<u8>], library: &[(u64, &[u8])]) -> Vec<Option<u64>> {
    let mut taken = Vec::new();
    records
        .iter()
        .map(|record| {
            let id = library
                .iter()
                .find(|(id, bytes)| *bytes == record.as_slice() && !taken.contains(id))
                .map(|(id, _)| *id);
            taken.extend(id);
            id
        })
        .collect()
}

/// Setup's pool rebuilt over the library: the library's teams in order, then
/// the records it never held (`links` of `None`). Returns those records'
/// entries and the selection's new pool indices; deleted teams drop out.
fn rebuild_pool(
    library: &[u64],
    links: &[Option<u64>],
    selected: &[(usize, u8)],
) -> (Vec<usize>, Vec<(usize, u8)>) {
    let extras: Vec<usize> = links
        .iter()
        .enumerate()
        .filter(|(_, id)| id.is_none())
        .map(|(at, _)| at)
        .collect();
    let selection = selected
        .iter()
        .filter_map(|(entry, worms)| {
            let index = match links.get(*entry)? {
                Some(id) => library.iter().position(|team| team == id)?,
                None => library.len() + extras.iter().position(|at| at == entry)?,
            };
            Some((index, *worms))
        })
        .collect();
    (extras, selection)
}

/// Lines a voice says when chosen (the prototype's picks).
const PREVIEW_LINES: [&str; 4] = ["Hello.wav", "Laugh.wav", "Watchthis.wav", "victory.wav"];
/// CPU skill presets, as the original editor's extension.
const PRESETS: [(&str, i32); 3] = [("Easy", 1), ("Good", 50), ("Hard", 100)];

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

/// One step of CPU skill, kept within 1–100.
fn step_skill(cpu: i32, step: i32) -> i32 {
    cpu.saturating_add(step).clamp(1, 100)
}

/// The voice `step` places from `current` (case-insensitive), wrapping. An
/// unknown current voice steps onto the first or last choice.
fn step_voice<'a>(choices: &'a [String], current: &str, step: i32) -> Option<&'a str> {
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
    /// Open Teams with `team` (a team-library ID) selected. For other
    /// screens (Play's team rows).
    #[allow(dead_code)]
    pub(in crate::desktop) fn menu_open_team(&mut self, team: u64) {
        self.menu.teams.open_team = Some(team);
        self.menu.request(Request::Go(Screen::Teams));
    }

    /// Open Teams over Play on pool entry `index`'s team, or on a new team
    /// (None) that joins Play's selection once saved.
    pub(in crate::desktop) fn menu_edit_setup_team(&mut self, index: Option<usize>) {
        let records = self
            .shell
            .imported_teams()
            .map(|pool| {
                pool.pool()
                    .records()
                    .map(|record| record.raw_bytes().to_vec())
                    .collect()
            })
            .unwrap_or_default();
        let selected = self
            .shell
            .team_selectors()
            .into_iter()
            .filter_map(|selector| usize::try_from(selector).ok())
            .zip(self.hotseat_options.worms_per_team)
            .collect();
        self.menu.teams.play = Some(PlayLink {
            records,
            ids: Vec::new(),
            selected,
            open: Some(index),
            adopted: None,
            created: None,
        });
        self.menu.request(Request::Go(Screen::Teams));
    }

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
            let target = self
                .menu
                .teams
                .open_team
                .take()
                .or(self.menu_team_selected());
            self.menu_team_revert(target);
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

        // Modals over the screen.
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

    /// Play's request, once the library is ready: pair Setup's pool with
    /// library teams, then open the chosen one (adopting a record the library
    /// lacks) or start a new team.
    fn teams_open_for_play(&mut self, kit: &mut Kit) {
        let Some(link) = self.menu.teams.play.as_ref() else {
            return;
        };
        let Some(target) = link.open else {
            return;
        };
        let ids = {
            let library: Vec<(u64, &[u8])> = self
                .menu_team_library()
                .teams()
                .iter()
                .map(|team| (team.id(), team.record().raw_bytes()))
                .collect();
            pool_ids(&link.records, &library)
        };
        let record = target.and_then(|entry| link.records.get(entry).cloned());
        let found = target.and_then(|entry| ids.get(entry).copied().flatten());
        if let Some(link) = self.menu.teams.play.as_mut() {
            link.ids = ids;
            link.open = None;
        }
        match (target, found, record) {
            (Some(_), Some(id), _) => self.menu_team_revert(Some(id)),
            (Some(entry), None, Some(record)) => match self.menu_team_adopt(&record) {
                Ok(id) => {
                    if let Some(link) = self.menu.teams.play.as_mut() {
                        link.adopted = Some((entry, id));
                    }
                }
                Err(error) => {
                    kit.cue(Cue::Denied);
                    kit.toast("Can't open this team", &error);
                }
            },
            (Some(_), None, None) => {}
            (None, _, _) => {
                self.teams_apply(kit, Intent::New);
                let created = self
                    .menu_team_selected()
                    .filter(|id| self.menu_team_controller_editable(*id));
                if let Some(link) = self.menu.teams.play.as_mut() {
                    link.created = created;
                }
            }
        }
    }

    /// After a save, rebuild Setup's pool from the library so Play shows the
    /// edits, keeps its selection and gains the team its picker asked for.
    fn teams_refresh_play(&mut self, kit: &mut Kit) {
        if self.shell.view() != View::Setup {
            return;
        }
        let Some(link) = self
            .menu
            .teams
            .play
            .as_ref()
            .filter(|link| link.open.is_none())
        else {
            return;
        };
        let library = self.menu_team_library();
        let teams: Vec<u64> = library.teams().iter().map(|team| team.id()).collect();
        // An adopted record stands for its library team only once saved.
        let links: Vec<Option<u64>> = link
            .ids
            .iter()
            .enumerate()
            .map(|(entry, id)| match link.adopted {
                Some((adopted, team)) if adopted == entry && teams.contains(&team) => Some(team),
                _ => *id,
            })
            .collect();
        let (extras, mut selection) = rebuild_pool(&teams, &links, &link.selected);
        if let Some(index) = link
            .created
            .and_then(|id| teams.iter().position(|team| *team == id))
            && selection.len() < 6
            && !selection.iter().any(|(at, _)| *at == index)
        {
            // As adding a team in Setup: the current count, within the limit.
            let maximum = [8, 6, 4, 3, 3][(selection.len() + 1).clamp(2, 6) - 2];
            let worms = self.hotseat_options.worms_per_team[0].clamp(1, maximum);
            selection.push((index, worms));
        }
        let mut records: Vec<Vec<u8>> = library
            .teams()
            .iter()
            .map(|team| team.record().raw_bytes().to_vec())
            .collect();
        records.extend(extras.iter().map(|entry| link.records[*entry].clone()));
        let ids = teams
            .iter()
            .map(|id| Some(*id))
            .chain(extras.iter().map(|_| None))
            .collect();
        let mut selectors = [-1; 6];
        for (slot, (index, _)) in selection.iter().enumerate() {
            selectors[slot] = *index as i32;
        }
        let result = crate::team_import::TeamImport::from_bytes(&records.concat())
            .and_then(|import| self.shell.import_teams(import, selectors));
        match result {
            Ok(()) => {
                self.team_choices = selectors;
                self.hotseat_options.worms_per_team =
                    std::array::from_fn(|slot| selection.get(slot).map_or(0, |(_, worms)| *worms));
                self.menu.teams.play = Some(PlayLink {
                    records,
                    ids,
                    selected: selection,
                    open: None,
                    adopted: None,
                    created: None,
                });
            }
            Err(error) => {
                kit.cue(Cue::Denied);
                kit.toast("Play's teams weren't updated", &error);
            }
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
        parts::clipped(kit, clip, |kit| {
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

    fn teams_editor(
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

        // Name, controller, dice.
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

        // Eight worms in two columns.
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

        // Voice and CPU skill above the actions.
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

        // Delete, Cancel, Save.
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
    fn teams_randomise(&mut self, kit: &mut Kit) {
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
    fn teams_preview_voice(&mut self, bank: &str, line: &str) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_names_controller_skill_and_voice() {
        assert_eq!(team_meta(0, "French"), "Human · French");
        assert_eq!(team_meta(50, "Stifflip"), "Computer · skill 50 · Stifflip");
        assert_eq!(team_meta(0, ""), "Human");
    }

    #[test]
    fn skill_stays_in_range() {
        assert_eq!(step_skill(50, 1), 51);
        assert_eq!(step_skill(1, -1), 1);
        assert_eq!(step_skill(100, 1), 100);
        // Imported words outside 1–100 come back into range on a step.
        assert_eq!(step_skill(250, -1), 100);
        assert_eq!(step_skill(i32::MAX, 1), 100);
    }

    #[test]
    fn voices_wrap_and_match_case_insensitively() {
        let voices: Vec<String> = ["Australian", "Default", "French"]
            .iter()
            .map(|v| v.to_string())
            .collect();
        assert_eq!(step_voice(&voices, "default", 1), Some("French"));
        assert_eq!(step_voice(&voices, "French", 1), Some("Australian"));
        assert_eq!(step_voice(&voices, "Australian", -1), Some("French"));
        assert_eq!(step_voice(&voices, "Missing", 1), Some("Australian"));
        assert_eq!(step_voice(&voices, "Missing", -1), Some("French"));
        assert_eq!(step_voice(&[], "French", 1), None);
    }

    #[test]
    fn play_pool_follows_the_library_by_identity() {
        let (a, b, stale) = (vec![1u8; 4], vec![2u8; 4], vec![9u8; 4]);
        let library = [(7, a.as_slice()), (8, b.as_slice()), (9, a.as_slice())];
        // Identical records pair with distinct library teams.
        let pool = [b.clone(), a.clone(), stale, a.clone(), a.clone()];
        let ids = pool_ids(&pool, &library);
        assert_eq!(ids, [Some(8), Some(7), None, Some(9), None]);
        // Team 8 was renamed and 7 deleted; 10 was added. Selected: 8, the
        // unknown record, then 7.
        let (extras, selection) = rebuild_pool(&[8, 9, 10], &ids, &[(0, 4), (2, 3), (1, 2)]);
        assert_eq!(extras, [2, 4]);
        assert_eq!(selection, [(0, 4), (3, 3)]);
    }

    #[test]
    fn reveal_scrolls_just_enough() {
        assert_eq!(reveal(0.0, 10.0, 20.0, 100.0), 0.0);
        assert_eq!(reveal(50.0, 10.0, 20.0, 100.0), 10.0);
        assert_eq!(reveal(0.0, 90.0, 130.0, 100.0), 30.0);
    }
}
