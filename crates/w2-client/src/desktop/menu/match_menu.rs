//! The match's Escape menu in the modern style: round victories, Options,
//! Force sudden death, Draw game and Quit game, each command asked again
//! before it runs. Options (settings/match_options.rs) holds the sound and
//! presentation choices that never touch the battle, so it is offered in
//! every match, online included.
//!
//! Only the presentation is new. Whether the menu is open stays with
//! `match_ui::menu`, which the runtime, input routing and HUD consult, and
//! the chosen command returns to the caller exactly as the original's does.

use super::*;
use crate::desktop::hotseat::HudTeam;
use crate::desktop::match_ui::{self, MatchMenuCommand, MatchMenuRequest};
use chrome::scoped;
use theme::TextStyle;
use w2_app::SessionId;
use w2_app::round_series::RoundSeries;
use widgets::ButtonStyle;

const RETURN: &str = "menu-match-return";
const OPTIONS: &str = "menu-match-options";
const NO: &str = "menu-match-no";

/// What the menu's own page asks for.
enum Choice {
    Return,
    Options,
    Command(MatchMenuCommand),
}

const CHOICES: [MatchMenuCommand; 3] = [
    MatchMenuCommand::SuddenDeath,
    MatchMenuCommand::Draw,
    MatchMenuCommand::Quit,
];

/// Each team's round victories, when the series keeps them.
pub(in crate::desktop) fn match_menu_wins(
    series: Option<&RoundSeries>,
    teams: &[HudTeam],
) -> Option<Vec<(String, i32)>> {
    let rows = series.and_then(RoundSeries::progress)?;
    Some(
        rows.iter()
            .map(|row| {
                let name = teams
                    .iter()
                    .find(|team| team.id == row.team)
                    .map_or("Team", |team| team.name.as_str());
                (name.to_owned(), row.wins)
            })
            .collect(),
    )
}

/// What the match menu keeps between frames.
#[derive(Default)]
pub(in crate::desktop) struct MatchMenu {
    owner: Option<SessionId>,
    /// The command waiting for Yes or No.
    pending: Option<MatchMenuCommand>,
    /// The Options page is showing.
    options: bool,
    /// Focus for the page that shows next. Set once that page is drawing:
    /// focus kept from the page before would be dropped as unknown.
    refocus: Option<Id>,
    /// When the current page appeared.
    opened: f64,
}

fn choice_id(choice: MatchMenuCommand) -> Id {
    Id::new(("menu-match-choice", choice.label()))
}

impl DesktopShell {
    /// Draw the open menu, or open it on Escape. Returns the command chosen
    /// and confirmed this frame.
    pub(in crate::desktop) fn modern_match_menu(
        &mut self,
        ui: &ui::Ui,
        owner: SessionId,
        enabled: bool,
        draw_enabled: bool,
        sudden_death_enabled: bool,
        wins: Option<Vec<(String, i32)>>,
    ) -> Option<MatchMenuRequest> {
        let ctx = ui.ctx().clone();
        if self.menu.match_menu.owner != Some(owner) {
            self.menu.match_menu = MatchMenu {
                owner: Some(owner),
                ..MatchMenu::default()
            };
        }
        let open = match_ui::match_menu_is_open(&ctx, owner);
        if !enabled {
            if open {
                match_ui::set_match_menu_open(&ctx, owner, false);
            }
            self.menu.match_menu.pending = None;
            self.menu.match_menu.options = false;
            return None;
        }
        let state = &mut self.menu.match_menu;
        if (state.pending == Some(MatchMenuCommand::SuddenDeath) && !sudden_death_enabled)
            || (state.pending == Some(MatchMenuCommand::Draw) && !draw_enabled)
        {
            state.pending = None;
        }
        self.menu_clock(&ctx);
        let now = self.menu.now;
        if !open {
            self.menu.match_menu.pending = None;
            self.menu.match_menu.options = false;
            self.menu.match_menu.refocus = None;
            if !ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape)) {
                return None;
            }
            match_ui::set_match_menu_open(&ctx, owner, true);
            self.menu.match_menu.opened = now;
            self.menu.core.nav.reset();
            self.menu.core.cues.push(Cue::Open);
            self.play_menu_cues();
            ctx.request_repaint();
            return None;
        }

        let screen = ctx.content_rect();
        let rem = theme::rem_for(screen, self.menu.menu_size);
        self.menu_input(&ctx);
        let mut core = std::mem::take(&mut self.menu.core);
        let mut request = None;
        let mut close = false;
        // Above the battlefield and its HUD text, as the original modal is.
        let id = Id::new("menu-match-layer");
        let layer = ui::LayerId::new(ui::Order::Foreground, id);
        ctx.register_floating_area(layer, screen);
        let mut overlay = ui::Ui::new(
            ctx.clone(),
            id,
            ui::UiBuilder::new().max_rect(screen).layer_id(layer),
        );
        overlay.set_clip_rect(screen);
        {
            let mut kit = core.kit(&mut overlay, rem);
            let pending = self.menu.match_menu.pending;
            let options = self.menu.match_menu.options;
            let opened = self.menu.match_menu.opened;
            let back = std::mem::take(&mut kit.nav.actions.back);
            if let Some(id) = self.menu.match_menu.refocus.take() {
                kit.nav.set_focus(id);
            }
            match pending {
                None if options => {
                    if self.match_options(&mut kit, screen, opened) || back {
                        kit.cue(Cue::Back);
                        self.close_match_options();
                        self.menu.match_menu.options = false;
                        self.menu.match_menu.opened = now;
                        self.menu.match_menu.refocus = Some(Id::new(OPTIONS));
                    }
                }
                Some(choice) => {
                    let (yes, no) = confirm_page(&mut kit, screen, choice, opened);
                    if yes {
                        kit.cue(Cue::Confirm);
                        request = Some(MatchMenuRequest {
                            owner,
                            command: choice,
                        });
                        close = true;
                    } else if no || back {
                        kit.cue(Cue::Back);
                        self.menu.match_menu.pending = None;
                        self.menu.match_menu.opened = now;
                        self.menu.match_menu.refocus = Some(choice_id(choice));
                    }
                }
                None => {
                    let available = |choice| match choice {
                        MatchMenuCommand::SuddenDeath => sudden_death_enabled,
                        MatchMenuCommand::Draw => draw_enabled,
                        MatchMenuCommand::Quit => true,
                    };
                    match menu_page(&mut kit, screen, wins.as_deref(), &available, opened) {
                        Some(Choice::Command(choice)) => {
                            kit.cue(Cue::Open);
                            self.menu.match_menu.pending = Some(choice);
                            self.menu.match_menu.opened = now;
                            self.menu.match_menu.refocus = Some(Id::new(NO));
                        }
                        Some(Choice::Options) => {
                            kit.cue(Cue::Open);
                            self.open_match_options();
                            self.menu.match_menu.options = true;
                            self.menu.match_menu.opened = now;
                            kit.nav.reset();
                        }
                        Some(Choice::Return) => {
                            kit.cue(Cue::Back);
                            close = true;
                        }
                        None if back => {
                            kit.cue(Cue::Back);
                            close = true;
                        }
                        None => {}
                    }
                }
            }
            let confirm = if self.menu.match_menu.options {
                "Change"
            } else {
                "Select"
            };
            if let Some(action) = chrome::prompt_bar(
                &mut kit,
                screen,
                &[(Action::Confirm, confirm), (Action::Back, "Back")],
            ) {
                self.menu.prompt_click = Some(action);
            }
            chrome::toast(&mut kit, screen);
        }
        self.menu.core = core;
        if close {
            match_ui::set_match_menu_open(&ctx, owner, false);
            self.menu.match_menu.pending = None;
            self.menu.match_menu.options = false;
        }
        self.play_menu_cues();
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        request
    }
}

/// The menu's own page and what was chosen on it this frame.
fn menu_page(
    kit: &mut Kit,
    screen: Rect,
    wins: Option<&[(String, i32)]>,
    available: &dyn Fn(MatchMenuCommand) -> bool,
    opened: f64,
) -> Option<Choice> {
    let rem = kit.rem;
    let rows = wins.map_or(1, <[_]>::len) as f32;
    let button = 2.8 * rem;
    let gap = 0.6 * rem;
    let height = 7.0 * rem + 1.3 * rem + rows * 1.7 * rem + 1.0 * rem + 5.0 * (button + gap);
    let inner = kit.modal_box(screen, vec2(28.0 * rem, height), "Match menu", None, opened);
    let painter = kit.painter();
    let mut y = inner.top();
    kit.kicker(
        pos2(inner.left(), y),
        "Round victories",
        theme::CRIMSON_DEEP,
    );
    y += 1.3 * rem;
    match wins {
        Some(wins) => {
            for (index, (name, count)) in wins.iter().enumerate() {
                let row =
                    Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 1.7 * rem));
                theme::rounded(
                    &painter,
                    Rect::from_center_size(
                        pos2(row.left() + 0.3 * rem, row.center().y),
                        vec2(0.4 * rem, 1.1 * rem),
                    ),
                    0.2 * rem,
                    theme::Fill::Solid(theme::TEAM_COLOURS[index % theme::TEAM_COLOURS.len()]),
                );
                theme::text_in(
                    &painter,
                    row.translate(vec2(1.0 * rem, 0.0)),
                    vec2(0.0, 0.5),
                    name,
                    1.0 * rem,
                    TextStyle::DisplayPlain(theme::INK),
                );
                theme::text_in(
                    &painter,
                    row,
                    vec2(1.0, 0.5),
                    &count.to_string(),
                    1.1 * rem,
                    TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
                );
                kit.describe(
                    Id::new(("menu-match-wins", index)),
                    row,
                    ui::WidgetType::Label,
                    &format!("{name}: {count} round wins"),
                    true,
                );
                y += 1.7 * rem;
            }
        }
        None => {
            theme::text_in(
                &painter,
                Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 1.7 * rem)),
                vec2(0.0, 0.5),
                "Round victories appear once the series begins.",
                0.85 * rem,
                TextStyle::Plain(theme::INK_SOFT),
            );
            y += 1.7 * rem;
        }
    }
    y += 1.0 * rem;
    scoped(kit, |kit| {
        kit.nav.prefer(Id::new(RETURN));
        let mut chosen = None;
        let back = kit.button(
            Id::new(RETURN),
            Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), button)),
            "Return to match",
            ButtonStyle::Primary,
            true,
        );
        if back.activated {
            chosen = Some(Choice::Return);
        }
        y += button + gap;
        let options = kit.button(
            Id::new(OPTIONS),
            Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), button)),
            "Options",
            ButtonStyle::Ghost,
            true,
        );
        if options.activated {
            chosen = Some(Choice::Options);
        }
        y += button + gap;
        for choice in CHOICES {
            let enabled = available(choice);
            let state = kit.button(
                choice_id(choice),
                Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), button)),
                choice.label(),
                ButtonStyle::Ghost,
                enabled,
            );
            if state.activated {
                if enabled {
                    chosen = Some(Choice::Command(choice));
                } else {
                    kit.cue(Cue::Denied);
                    kit.toast(choice.label(), "Not available at this point in the match.");
                }
            }
            y += button + gap;
        }
        chosen
    })
}

/// Yes or No for `choice`. Returns (yes, no).
fn confirm_page(
    kit: &mut Kit,
    screen: Rect,
    choice: MatchMenuCommand,
    opened: f64,
) -> (bool, bool) {
    let rem = kit.rem;
    let detail = match choice {
        MatchMenuCommand::Draw => {
            "The round ends without a winner. Living worms and their inventory are kept in the result."
        }
        MatchMenuCommand::SuddenDeath => "The round goes straight to sudden death.",
        MatchMenuCommand::Quit => "The match ends and you return to the game setup.",
    };
    let inner = kit.modal_box(
        screen,
        vec2(30.0 * rem, 17.0 * rem),
        choice.question(),
        None,
        opened,
    );
    theme::paragraph(
        &kit.painter(),
        inner.min,
        inner.width(),
        detail,
        1.0 * rem,
        theme::INK_SOFT,
    );
    let width = 9.0 * rem;
    let top = inner.bottom() - 3.0 * rem;
    scoped(kit, |kit| {
        kit.nav.prefer(Id::new(NO));
        let no = kit.button(
            Id::new(NO),
            Rect::from_min_size(
                pos2(inner.center().x - width - 0.5 * rem, top),
                vec2(width, 3.0 * rem),
            ),
            "No",
            ButtonStyle::Ghost,
            true,
        );
        let yes = kit.button(
            Id::new("menu-match-yes"),
            Rect::from_min_size(
                pos2(inner.center().x + 0.5 * rem, top),
                vec2(width, 3.0 * rem),
            ),
            "Yes",
            ButtonStyle::Primary,
            true,
        );
        (yes.activated, no.activated)
    })
}

#[cfg(test)]
mod options_tests;
