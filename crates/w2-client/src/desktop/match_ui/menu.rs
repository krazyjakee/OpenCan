//! Original three-choice match menu and its separate Yes/No confirmation.
//! Rendering emits scoped intents; the runtime remains the action owner.
use crate::desktop::frontend_ui::controls;
use crate::desktop::hotseat::HudTeam;
use w2_app::SessionId;
use w2_app::round_series::RoundSeries;
use w2_ui as ui;

const STATE_KEY: &str = "original-match-menu131";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum MatchMenuCommand {
    SuddenDeath,
    Draw,
    Quit,
}

impl MatchMenuCommand {
    pub(in crate::desktop) fn label(self) -> &'static str {
        match self {
            Self::SuddenDeath => "Force sudden death",
            Self::Draw => "Draw game",
            Self::Quit => "Quit game",
        }
    }
    pub(in crate::desktop) fn question(self) -> &'static str {
        match self {
            Self::SuddenDeath => "Start sudden death?",
            Self::Draw => "End this round as a draw?",
            Self::Quit => "Quit this match and return to setup?",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct MatchMenuRequest {
    pub owner: SessionId,
    pub command: MatchMenuCommand,
}

#[derive(Clone)]
struct State {
    owner: SessionId,
    open: bool,
    pending: Option<MatchMenuCommand>,
    restore_choice: Option<MatchMenuCommand>,
    restore_no: bool,
    restore_entry: bool,
    anchor: Option<ui::Id>,
    last_dispatch_frame: Option<u64>,
    /// This frame's original menu sound, taken by the caller.
    cue: Option<u32>,
    /// The menu's last drawn area, where a click that hits no item beeps.
    area: Option<ui::Rect>,
    marker: Option<MenuMarker>,
}

///A decorative draw request for the same selected accessible action. Retaining
///only layer/geometry avoids storing a Painter/Context cycle in Context data.
#[derive(Clone, Copy)]
pub(in crate::desktop) struct MenuMarker {
    pub layer: ui::LayerId,
    pub clip: ui::Rect,
    pub position: ui::Pos2,
    pub response: ui::Id,
}

pub(in crate::desktop) fn match_menu_marker(
    ctx: &ui::Context,
    owner: SessionId,
) -> Option<MenuMarker> {
    let state = load(ctx, owner);
    state.open.then_some(state.marker).flatten()
}

impl State {
    fn new(owner: SessionId) -> Self {
        Self {
            owner,
            open: false,
            pending: None,
            restore_choice: None,
            restore_no: false,
            restore_entry: false,
            anchor: None,
            last_dispatch_frame: None,
            cue: None,
            area: None,
            marker: None,
        }
    }
    fn cancel_confirmation(&mut self) {
        self.restore_choice = self.pending.take();
        self.restore_no = false;
    }
}

fn load(ctx: &ui::Context, owner: SessionId) -> State {
    ctx.data(|data| data.get_temp::<State>(ui::Id::new(STATE_KEY)))
        .filter(|state| state.owner == owner)
        .unwrap_or_else(|| State::new(owner))
}

/// CursorSelect for a click that hits a menu or confirmation item.
pub(in crate::desktop) const MENU_SELECT: u32 = 0x20053;
/// WarningBeep for a click inside the menu that hits no item.
pub(in crate::desktop) const MENU_MISS: u32 = 0x20054;

/// 447ba1 (menu) and 447f35 (confirmation): one presentation-only world
/// sound at priority 8 with unity words, never a match command.
pub(in crate::desktop) fn take_match_menu_cue(
    ctx: &ui::Context,
    owner: SessionId,
) -> Option<[u32; 5]> {
    let mut state = ctx
        .data(|data| data.get_temp::<State>(ui::Id::new(STATE_KEY)))
        .filter(|state| state.owner == owner)?;
    let cue = state.cue.take()?;
    ctx.data_mut(|data| data.insert_temp(ui::Id::new(STATE_KEY), state));
    Some([cue, 8, 0x10000, 0x10000, 0])
}

pub(in crate::desktop) fn match_menu_is_open(ctx: &ui::Context, owner: SessionId) -> bool {
    load(ctx, owner).open
}

/// Open or close the menu when the modern menu draws it instead of the
/// original panel (menu/match_menu.rs); every query above sees the change.
pub(in crate::desktop) fn set_match_menu_open(ctx: &ui::Context, owner: SessionId, open: bool) {
    let mut state = load(ctx, owner);
    state.open = open;
    state.pending = None;
    state.cue = None;
    state.marker = None;
    ctx.data_mut(|data| data.insert_temp(ui::Id::new(STATE_KEY), state));
}

/// Roll back presentation only when the same runtime rejects menu entry.
pub(in crate::desktop) fn close_match_menu(ctx: &ui::Context, owner: SessionId) {
    let Some(mut state) = ctx
        .data(|data| data.get_temp::<State>(ui::Id::new(STATE_KEY)))
        .filter(|state| state.owner == owner)
    else {
        return;
    };
    state.open = false;
    state.pending = None;
    state.restore_entry = true;
    ctx.data_mut(|data| data.insert_temp(ui::Id::new(STATE_KEY), state));
}

pub(in crate::desktop) fn match_menu(
    ui: &mut ui::Ui,
    owner: SessionId,
    enabled: bool,
    draw_enabled: bool,
    sudden_death_enabled: bool,
    series: Option<&RoundSeries>,
    teams: &[HudTeam],
) -> Option<MatchMenuRequest> {
    let mut state = load(ui.ctx(), owner);
    state.cue = None;
    state.marker = None;
    if !enabled {
        state = State::new(owner);
    }
    if (state.pending == Some(MatchMenuCommand::SuddenDeath) && !sudden_death_enabled)
        || (state.pending == Some(MatchMenuCommand::Draw) && !draw_enabled)
    {
        state.cancel_confirmation();
    }
    let immersive = ui.ctx().data(|data| {
        data.get_temp::<bool>(ui::Id::new("immersive-match"))
            .unwrap_or(false)
    });
    // Immersive play already has a visible, named world focus anchor. A
    // zero-sized surrogate here would add an unnamed stop to Tab and AT.
    let entry =
        (!immersive).then(|| ui.add_enabled(enabled && !state.open, ui::Button::new("Match menu")));
    let entry_id = entry.as_ref().map_or_else(
        || ui::Id::new((Some(owner), "gameplay-world")),
        |response| response.id,
    );
    if state.restore_entry && enabled {
        ui.ctx().memory_mut(|memory| memory.request_focus(entry_id));
        state.restore_entry = false;
    }
    if let Some(entry) = &entry {
        controls::focus(ui, entry);
    }
    let open_escape = enabled
        && !state.open
        && ui.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
    if entry.as_ref().is_some_and(ui::Response::clicked) || open_escape {
        state.open = true;
        state.anchor = Some(entry_id);
    }
    let mut request = None;
    if state.open {
        let was_confirmation = state.pending.is_some();
        let mut activated = false;
        let response = ui::Modal::new(ui::Id::new((STATE_KEY, "modal"))).show(ui.ctx(), |ui| {
            controls::match_menu_style(ui);
            ui.set_max_width((ui.ctx().content_rect().width() - 40.0).clamp(240.0, 420.0));
            ui::ScrollArea::vertical()
                .id_salt("original-match-menu-body")
                .max_height((ui.ctx().content_rect().height() - 48.0).max(1.0))
                .show(ui, |ui| {
            if let Some(choice) = state.pending {
                ui.heading(choice.question());
                if choice == MatchMenuCommand::Draw {
                    ui.label("The round ends without a winner. Living worms and their inventory are retained in the result.");
                }
                let mut cancel = false;
                ui.horizontal(|ui| {
                    let yes = ui.button("Yes");
                    controls::match_menu_focus(ui, &yes);
                    activated |= yes.clicked();
                    if yes.clicked() && state.last_dispatch_frame != Some(ui.ctx().cumulative_frame_nr()) {
                        state.last_dispatch_frame = Some(ui.ctx().cumulative_frame_nr());
                        request = Some(MatchMenuRequest { owner, command: choice });
                    }
                    let no = ui.button("No");
                    if state.restore_no { no.request_focus(); state.restore_no = false; }
                    controls::match_menu_focus(ui, &no);
                    cancel = no.clicked();
                    activated |= cancel;
                });
                if cancel { state.cancel_confirmation(); }
                false
            } else {
                ui.heading("Match menu");
                ui.label("Round victories");
                if let Some(progress) = series.and_then(RoundSeries::progress) {
                    for row in progress {
                        let name = teams.iter().find(|team| team.id == row.team)
                            .map(|team| team.name.as_str()).unwrap_or("Team name unavailable");
                        ui.label(format!("{name}: {}", row.wins));
                    }
                } else {
                    ui.label("Round victories are unavailable until the series profile is accepted.");
                }
                for choice in [MatchMenuCommand::SuddenDeath, MatchMenuCommand::Draw, MatchMenuCommand::Quit] {
                    let available = match choice {
                        MatchMenuCommand::SuddenDeath => sudden_death_enabled,
                        MatchMenuCommand::Draw => draw_enabled,
                        MatchMenuCommand::Quit => true,
                    };
                    let response = ui.add_enabled(available, ui::Button::new(choice.label()));
                    if state.restore_choice == Some(choice) {
                        response.request_focus(); state.restore_choice = None;
                    }
                    controls::match_menu_focus(ui, &response);
                    if response.clicked() { state.pending = Some(choice); state.restore_no = true; activated = true; }
                }
                if !sudden_death_enabled { ui.label("Sudden death is unavailable for this match state."); }
                if !draw_enabled { ui.label("Draw game is unavailable for this match state."); }
                let back = ui.button("Return to match");
                controls::default_focus(ui, &back);
                controls::match_menu_focus(ui, &back);
                activated |= back.clicked();
                back.clicked()
            }
                }).inner
        });
        //The original plays CursorSelect on an item hit and WarningBeep when
        //a click inside the menu misses every available item.
        state.area = Some(response.response.rect);
        state.marker = ui
            .input(|input| input.pointer.hover_pos())
            .filter(|point| response.response.rect.contains(*point))
            .map(|position| MenuMarker {
                layer: response.response.layer_id,
                clip: ui.ctx().content_rect(),
                position,
                response: response.response.id,
            });
        let missed = !activated
            && ui.input(|input| {
                input.pointer.primary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .zip(state.area)
                        .is_some_and(|(point, area)| area.contains(point))
            });
        state.cue = if activated {
            Some(MENU_SELECT)
        } else if missed {
            Some(MENU_MISS)
        } else {
            None
        };
        let should_close = response.should_close();
        if request.is_some() || response.inner || (should_close && !was_confirmation) {
            state.open = false;
            state.pending = None;
            state.restore_entry = true;
            if let Some(anchor) = state.anchor {
                ui.ctx().memory_mut(|memory| memory.request_focus(anchor));
            }
        } else if should_close && was_confirmation {
            state.cancel_confirmation();
        }
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(ui::Id::new(STATE_KEY), state));
    request
}
