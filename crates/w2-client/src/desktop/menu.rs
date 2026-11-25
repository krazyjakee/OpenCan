//! The modern menu: a full-window parchment-and-crimson frontend over a live
//! battlefield, driven alike by mouse, keyboard and controller.
//!
//! The menu keeps its own screen stack while the shell stays on Home, and
//! takes over the shell's own views (Setup as Play, Multiplayer as Online,
//! Results, the Library's editors). The match keeps its own view, with its
//! Escape menu drawn here (match_menu.rs); when it returns to Home the menu
//! resumes where it was.

use std::collections::HashMap;

use w2_ui as ui;
use w2_ui::{Color32, Id, Pos2, Rect, Vec2, pos2, vec2};

use super::*;

mod art;
mod audio;
mod bitmap_text;
mod changelog;
mod chrome;
mod diorama;
mod flags;
mod focus;
mod hub;
mod match_menu;
pub(super) use match_menu::match_menu_wins;
mod missions;
mod onboarding;
mod online;
mod play;
mod results;
mod settings;
mod synth;
mod teams;
mod theme;
mod title;
mod update;
mod welcome;
mod widgets;
mod workshop;

use focus::{Device, Nav};

/// The menu plays this music track while it is open.
pub(in crate::desktop) const MENU_TRACK: u8 = 3;
use widgets::{Action, Anim, Cue, Kit, Toast};

/// A modern menu screen. Depth 0 screens show the battlefield clearly;
/// deeper screens dim it behind their panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Screen {
    /// No game data yet: find the player's Worms 2 folder (welcome.rs).
    Welcome,
    Title,
    /// Once, after the first title: Classic or Modern controls (onboarding.rs).
    Onboarding,
    Hub,
    Play,
    Online,
    Missions,
    Teams,
    Workshop,
    Settings,
    /// After a battle: Results, a mission's result or between rounds.
    Results,
    /// The terrain editor over Play or the Workshop (workshop/terrain.rs).
    Terrain,
}

impl Screen {
    fn crumb(self) -> &'static str {
        match self {
            Self::Welcome | Self::Title | Self::Onboarding => "",
            Self::Hub => "Home",
            Self::Play => "Play",
            Self::Online => "Online",
            Self::Missions => "Missions",
            Self::Teams => "Teams",
            Self::Workshop => "Workshop",
            Self::Settings => "Settings",
            Self::Results => "Results",
            Self::Terrain => "Terrain",
        }
    }

    fn depth(self) -> u8 {
        match self {
            Self::Welcome | Self::Title | Self::Onboarding | Self::Hub => 0,
            _ => 1,
        }
    }

    /// The prompt bar for this screen.
    fn prompts(self) -> &'static [(Action, &'static str)] {
        match self {
            Self::Welcome => &[(Action::Confirm, "Select"), (Action::Back, "Quit")],
            Self::Title => &[(Action::Confirm, "Start")],
            Self::Onboarding => &[(Action::Confirm, "Choose"), (Action::Back, "Skip")],
            Self::Hub => &[(Action::Confirm, "Select"), (Action::Back, "Quit")],
            Self::Play => &[
                (Action::Confirm, "Select"),
                (Action::Alt, "New terrain"),
                (Action::Menu, "Start battle"),
                (Action::Back, "Back"),
            ],
            Self::Online => &[
                (Action::TabNext, "Switch tab"),
                (Action::Confirm, "Join"),
                (Action::Back, "Back"),
            ],
            Self::Missions => &[
                (Action::TabNext, "Tier"),
                (Action::Confirm, "Play"),
                (Action::Back, "Back"),
            ],
            Self::Teams => &[
                (Action::Confirm, "Edit"),
                (Action::Alt, "Randomise"),
                (Action::Back, "Back"),
            ],
            Self::Workshop => &[(Action::Confirm, "Open"), (Action::Back, "Back")],
            Self::Settings => &[
                (Action::TabNext, "Switch tab"),
                (Action::Confirm, "Change"),
                (Action::Back, "Back"),
            ],
            Self::Results => &[(Action::Confirm, "Select"), (Action::Back, "Back")],
            Self::Terrain => &[(Action::Confirm, "Select"), (Action::Back, "Cancel")],
        }
    }
}

/// A menu-wide dialog drawn over any screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dialog {
    Quit,
    Credits,
    Changelog,
    PlayerCard,
    Update,
}

/// Shared drawing state, taken out of the shell while a screen draws so the
/// screen can borrow the rest of the shell mutably.
#[derive(Default)]
pub(super) struct Core {
    pub nav: Nav,
    pub art: art::MenuArt,
    pub anim: Anim,
    pub cues: Vec<Cue>,
    pub toast: Option<Toast>,
}

impl Core {
    fn kit<'a>(&'a mut self, ui: &'a mut ui::Ui, rem: f32) -> Kit<'a> {
        Kit {
            ui,
            nav: &mut self.nav,
            art: &self.art,
            anim: &mut self.anim,
            cues: &mut self.cues,
            rem,
            toast: &mut self.toast,
        }
    }
}

pub(super) struct MenuUi {
    pub core: Core,
    pub diorama: diorama::Diorama,
    pub audio: audio::MenuAudio,
    stack: Vec<Screen>,
    /// When the current screen was entered, and whether by going back.
    entered: (f64, bool),
    pub dialog: Option<Dialog>,
    /// What's new: its scroll offset, and the height of its notes last frame.
    changelog_scroll: f32,
    changelog_height: f32,
    /// Focus to restore when a dialog closes.
    dialog_return: Option<Id>,
    /// The Quit fade: when it started.
    quitting: Option<f64>,
    /// Remembered focus per screen, restored on return.
    remembered: HashMap<Screen, Id>,
    /// Shown once per launch: the title screen has been passed.
    pub greeted: bool,
    /// Menu size setting (1.0 = 100%).
    pub menu_size: f32,
    pub live_background: bool,
    pub reduce_motion: bool,
    pub high_contrast: bool,
    pub rumble: bool,
    /// Prompt clicked last frame, replayed as input this frame.
    prompt_click: Option<Action>,
    pub last_screen: Option<Screen>,
    /// Navigation asked for while a screen draws, applied after it.
    requests: Vec<Request>,
    /// This frame's clock, readable while the core is lent to a screen.
    now: f64,
    /// A screen's own prompts for this frame, replacing its defaults.
    pub prompts: Option<Vec<(Action, &'static str)>>,
    /// A screen to open once data is ready (OPENCAN_MENU_SCREEN).
    start: Option<Screen>,
    /// The modern menu draws Home; off, the original screens do.
    pub enabled: bool,
    pub play: play::PlayState,
    pub online: online::OnlineState,
    pub missions: missions::MissionsState,
    pub teams: teams::TeamsState,
    pub workshop: workshop::WorkshopState,
    pub settings: settings::SettingsState,
    pub results: results::ResultsState,
    pub match_menu: match_menu::MatchMenu,
    pub updates: update::Updates,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Request {
    Go(Screen),
    Back,
    Reset(Screen),
    Open(Dialog),
    Close,
    Quit,
}

impl Default for MenuUi {
    fn default() -> Self {
        // OPENCAN_MENU_SCREEN=hub|play|online|missions|teams|workshop|settings
        // |onboarding opens that screen at launch (headless render checks).
        let start = std::env::var("OPENCAN_MENU_SCREEN").ok().and_then(|name| {
            Some(match name.as_str() {
                "hub" => Screen::Hub,
                "play" => Screen::Play,
                "online" => Screen::Online,
                "missions" => Screen::Missions,
                "teams" => Screen::Teams,
                "workshop" => Screen::Workshop,
                "settings" => Screen::Settings,
                "onboarding" => Screen::Onboarding,
                _ => return None,
            })
        });
        let stack = match start {
            None => vec![Screen::Title],
            Some(Screen::Hub | Screen::Play | Screen::Online) => vec![Screen::Hub],
            Some(screen) => vec![Screen::Hub, screen],
        };
        Self {
            core: Core::default(),
            diorama: diorama::Diorama::new(),
            audio: audio::MenuAudio::default(),
            greeted: start.is_some(),
            stack,
            entered: (0.0, false),
            dialog: None,
            changelog_scroll: 0.0,
            changelog_height: 0.0,
            dialog_return: None,
            quitting: None,
            remembered: HashMap::new(),
            menu_size: 1.0,
            live_background: true,
            reduce_motion: false,
            high_contrast: false,
            rumble: true,
            prompt_click: None,
            last_screen: None,
            requests: Vec::new(),
            now: 0.0,
            prompts: None,
            start: start.filter(|screen| matches!(screen, Screen::Play | Screen::Online)),
            // Unit tests drive the original screens unless they opt in.
            enabled: !cfg!(test),
            play: Default::default(),
            online: Default::default(),
            missions: Default::default(),
            teams: Default::default(),
            workshop: Default::default(),
            settings: Default::default(),
            results: Default::default(),
            match_menu: Default::default(),
            updates: Default::default(),
        }
    }
}

impl MenuUi {
    pub fn screen(&self) -> Screen {
        *self.stack.last().unwrap_or(&Screen::Hub)
    }

    /// Ask for a navigation change; it applies after the frame's screen.
    pub fn request(&mut self, request: Request) {
        self.requests.push(request);
    }

    fn apply_requests(&mut self) {
        for request in std::mem::take(&mut self.requests) {
            match request {
                Request::Go(screen) => {
                    if let Some(focus) = self.core.nav.focused() {
                        self.remembered.insert(self.screen(), focus);
                    }
                    self.stack.push(screen);
                    self.entered = (self.core.anim.time, false);
                    self.core.nav.reset();
                }
                Request::Back => {
                    if self.dialog.is_some() {
                        self.apply_close();
                    } else if self.stack.len() > 1 && self.screen() != Screen::Hub {
                        self.stack.pop();
                        self.entered = (self.core.anim.time, true);
                        self.core.nav.reset();
                        if let Some(focus) = self.remembered.get(&self.screen()).copied() {
                            self.core.nav.set_focus(focus);
                        }
                        self.core.cues.push(Cue::Back);
                    } else if self.screen() == Screen::Hub {
                        self.apply_open(Dialog::Quit);
                    }
                }
                Request::Reset(screen) => {
                    self.stack = if screen == Screen::Hub {
                        vec![Screen::Hub]
                    } else {
                        vec![Screen::Hub, screen]
                    };
                    self.entered = (self.core.anim.time, true);
                    self.core.nav.reset();
                }
                Request::Open(dialog) => self.apply_open(dialog),
                Request::Close => self.apply_close(),
                Request::Quit => {
                    self.dialog = None;
                    self.quitting = Some(self.core.anim.time);
                }
            }
        }
    }

    fn apply_open(&mut self, dialog: Dialog) {
        self.dialog_return = self.core.nav.focused();
        self.dialog = Some(dialog);
        self.changelog_scroll = 0.0;
        self.core.cues.push(Cue::Open);
    }

    fn apply_close(&mut self) {
        self.dialog = None;
        if let Some(focus) = self.dialog_return.take() {
            self.core.nav.set_focus(focus);
        }
        self.core.cues.push(Cue::Back);
    }

    /// The pad was used for menu input; prompts take its button labels.
    pub fn note_pad(&mut self, kind: w2_platform::controller::PadKind) {
        self.core.nav.note_pad(Device::pad(kind));
    }

    /// Seconds since the current screen opened, eased 0..1 over `span`.
    fn entrance(&self, span: f64) -> f32 {
        if self.reduce_motion {
            return 1.0;
        }
        (((self.now - self.entered.0) / span) as f32).clamp(0.0, 1.0)
    }
}

/// Screen layout: the region inside the top bar and prompt bar.
pub(super) fn content_rect(screen: Rect, rem: f32) -> Rect {
    Rect::from_min_max(
        pos2(
            screen.left() + screen.width() * 0.04,
            screen.top() + 6.2 * rem,
        ),
        pos2(
            screen.right() - screen.width() * 0.04,
            screen.bottom() - 5.5 * rem,
        ),
    )
}

impl DesktopShell {
    /// Draw the modern menu when it owns the current view. False hands the
    /// frame to the original screens.
    pub(super) fn modern_menu(&mut self, ui: &mut ui::Ui) -> bool {
        if !self.menu.enabled {
            return false;
        }
        // Without usable game data only Welcome draws; once healthy data loads, Title.
        let data_problems = self
            .data_health
            .as_ref()
            .is_some_and(crate::data_health::DataHealth::has_problems);
        if self.source.is_none() || (self.menu.screen() == Screen::Welcome && data_problems) {
            if self.shell.view() != View::Home {
                return false;
            }
            if self.menu.stack != [Screen::Welcome] {
                self.menu.stack = vec![Screen::Welcome];
                self.menu.entered = (ctx_time(ui), false);
                self.menu.core.nav.reset();
            }
        } else if self.menu.screen() == Screen::Welcome {
            self.menu.stack = vec![Screen::Title];
            self.menu.entered = (ctx_time(ui), false);
            self.menu.core.nav.reset();
        }
        if self.shell.view() == View::Home
            && let Some(screen) = self.menu.start.take()
        {
            self.menu_enter(screen);
        }
        // Workshop: an original-screen editor that went back resumes Home.
        self.menu_workshop_resume();
        // Play and Online draw views the shell owns; the rest stack on Home.
        let shell_screen = match self.shell.view() {
            View::Home if !self.frontend_document_open() => None,
            View::Setup if self.menu_play_owns() => Some(Screen::Play),
            // Play's Options and Weapons rows: the scheme modal (play.rs).
            view if play::play_scheme_editor(view).is_some() && self.menu_play_owns() => {
                Some(Screen::Play)
            }
            View::Multiplayer if self.menu_online_owns() => Some(Screen::Online),
            // Results and the network between-rounds lobby (results.rs).
            View::Results | View::Multiplayer if self.menu_results_owns() => Some(Screen::Results),
            // Missions: the original page lives in the Play view (missions.rs).
            View::Play if self.menu_missions_owns() => Some(Screen::Missions),
            // Workshop: its editor modals draw over the shell's Library features.
            View::LibraryFeature(kind) if self.menu_workshop_owns(kind) => Some(Screen::Workshop),
            View::Editor(EditorKind::Terrain) | View::LibraryFeature(EditorKind::Terrain)
                if self.menu_terrain_owns() =>
            {
                Some(Screen::Terrain)
            }
            _ => return false,
        };
        // Teams may sit over Play while it edits Play's teams (teams.rs).
        if let Some(screen) = shell_screen
            && self.menu.stack.last() != Some(&screen)
            && !self.menu.stack.ends_with(&[screen, Screen::Teams])
        {
            self.menu.stack = vec![Screen::Hub, screen];
            self.menu.entered = (ctx_time(ui), false);
            self.menu.core.nav.reset();
        }
        if shell_screen.is_none()
            && matches!(
                self.menu.screen(),
                Screen::Play | Screen::Online | Screen::Results
            )
        {
            self.menu.stack = vec![Screen::Hub];
            self.menu.entered = (ctx_time(ui), true);
            self.menu.core.nav.reset();
        }
        // The terrain editor went back to Home: resume the Workshop under it.
        if shell_screen.is_none() && self.menu.screen() == Screen::Terrain {
            self.menu.stack.pop();
            self.menu.entered = (ctx_time(ui), true);
            self.menu.core.nav.reset();
            if let Some(focus) = self.menu.remembered.get(&self.menu.screen()).copied() {
                self.menu.core.nav.set_focus(focus);
            }
        }
        let ctx = ui.ctx().clone();
        self.menu.core.art.set_source(self.source.clone());
        self.menu.core.art.poll(&ctx);
        self.menu.diorama.set_source(self.source.clone());
        self.menu.audio.set_source(self.source.clone());
        self.menu_clock(&ctx);
        if self.menu.last_screen.is_none()
            && self.menu.greeted
            && self.menu.screen() == Screen::Title
        {
            self.menu.request(Request::Reset(Screen::Hub));
            self.menu.apply_requests();
        }

        // The match keeps the music channel through Results.
        if !self.menu.audio.music_on
            && self.shell.view() != View::Results
            && let Ok(path) = self.music_track_path(MENU_TRACK)
        {
            self.menu.audio.start_music(&mut self.audio, &path);
        }
        let screen_rect = ctx.content_rect();
        let rem = theme::rem_for(screen_rect, self.menu.menu_size);
        self.menu_input(&ctx);

        let screen = self.menu.screen();
        self.menu.last_screen = Some(screen);
        let painter = ui.painter().clone();
        painter.rect_filled(screen_rect, 0.0, Color32::BLACK);
        self.menu.diorama.set_live(self.menu.live_background);
        let look = ctx
            .input(|input| input.pointer.hover_pos())
            .filter(|_| self.menu.core.nav.device == Device::Mouse)
            .map(|pos| {
                vec2(
                    (pos.x - screen_rect.center().x) / (screen_rect.width() / 2.0),
                    (pos.y - screen_rect.center().y) / (screen_rect.height() / 2.0),
                )
            })
            .unwrap_or(Vec2::ZERO);
        self.menu.diorama.set_look(look);
        self.menu.diorama.paint(&ctx, &painter, screen_rect);
        chrome::vignette(&painter, screen_rect, screen.depth());

        let mut core = std::mem::take(&mut self.menu.core);
        {
            let mut kit = core.kit(ui, rem);
            let (span, backwards) = (0.55, self.menu.entered.1);
            let t = theme::ease_out(self.menu.entrance(span));
            let shift = (1.0 - t) * screen_rect.width() * if backwards { -0.04 } else { 0.06 };
            let area = content_rect(screen_rect, rem).translate(vec2(shift, 0.0));
            if !matches!(screen, Screen::Welcome | Screen::Title | Screen::Onboarding) {
                self.menu_top_bar(&mut kit, screen_rect);
            }
            match screen {
                Screen::Welcome => self.menu_welcome(&mut kit, screen_rect),
                Screen::Title => self.menu_title(&mut kit, screen_rect),
                Screen::Onboarding => self.menu_onboarding(&mut kit, screen_rect),
                Screen::Hub => self.menu_hub(&mut kit, area),
                Screen::Play => self.menu_play(&mut kit, area),
                Screen::Online => self.menu_online(&mut kit, area),
                Screen::Missions => self.menu_missions(&mut kit, area),
                Screen::Teams => self.menu_teams(&mut kit, area),
                Screen::Workshop => self.menu_workshop(&mut kit, area),
                Screen::Settings => self.menu_settings(&mut kit, area),
                Screen::Results => self.menu_results(&mut kit, area),
                Screen::Terrain => self.menu_terrain(&mut kit, area),
            }
            if let Some(dialog) = self.menu.dialog {
                self.menu_dialog(&mut kit, screen_rect, dialog);
            }
            // Back that nothing on the screen consumed.
            if kit.nav.actions.back
                && !matches!(screen, Screen::Welcome | Screen::Title | Screen::Onboarding)
            {
                kit.nav.actions.back = false;
                if shell_screen == Some(screen) && self.menu.dialog.is_none() {
                    kit.cue(Cue::Back);
                    self.back();
                } else {
                    self.menu.request(Request::Back);
                }
            }
            let custom = self.menu.prompts.take();
            let prompts = if self.menu.dialog.is_some() {
                &[(Action::Confirm, "Select"), (Action::Back, "Close")][..]
            } else if let Some(custom) = &custom {
                custom.as_slice()
            } else {
                screen.prompts()
            };
            if let Some(action) = chrome::prompt_bar(&mut kit, screen_rect, prompts) {
                self.menu.prompt_click = Some(action);
            }
            chrome::toast(&mut kit, screen_rect);
            if let Some(started) = self.menu.quitting {
                let fade = ((kit.anim.time - started) / 1.2) as f32;
                kit.painter().rect_filled(
                    screen_rect,
                    0.0,
                    theme::with_alpha(Color32::BLACK, fade.clamp(0.0, 1.0)),
                );
                ctx.request_repaint();
                if fade >= 1.0 {
                    self.menu.quitting = None;
                    self.worker.cancel();
                    ctx.send_viewport_cmd(ui::ViewportCommand::Close);
                }
            }
        }
        // Screens may have pushed cues on the shell's copy while drawing.
        let mut cues = std::mem::take(&mut core.cues);
        cues.append(&mut self.menu.core.cues);
        core.cues = cues;
        self.menu.core = core;
        self.menu.apply_requests();
        let mut boom = 0.0f32;
        for event in self.menu.diorama.take_events() {
            match event {
                diorama::DioramaEvent::Boom { strength } => {
                    self.menu.core.cues.push(Cue::Boom);
                    boom = boom.max(strength);
                }
            }
        }
        self.menu_rumble(boom);
        self.play_menu_cues();
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        true
    }

    /// This frame's clock and the motion and contrast choices.
    fn menu_clock(&mut self, ctx: &ui::Context) {
        let time = ctx.input(|input| input.time);
        let dt = ctx.input(|input| input.predicted_dt).clamp(0.0, 0.1);
        self.menu.core.anim.time = time;
        self.menu.now = time;
        self.menu.core.anim.dt = dt;
        self.menu.core.anim.reduce_motion = self.menu.reduce_motion;
        self.menu.core.anim.high_contrast = self.menu.high_contrast;
    }

    /// Read this frame's input, replaying a prompt clicked last frame.
    fn menu_input(&mut self, ctx: &ui::Context) {
        self.menu.core.nav.begin(ctx);
        if let Some(action) = self.menu.prompt_click.take() {
            let actions = &mut self.menu.core.nav.actions;
            match action {
                Action::Confirm => actions.activate = true,
                Action::Back => actions.back = true,
                Action::Alt => actions.alt = true,
                Action::Menu => actions.menu = true,
                Action::TabPrev => actions.tab_prev = true,
                Action::TabNext => actions.tab_next = true,
            }
        }
    }

    /// One short, light pulse a frame for the strongest thing that happened,
    /// only while a pad drives the menu (mouse hovers must not buzz it).
    fn menu_rumble(&mut self, boom: f32) {
        if !self.menu.rumble || !self.menu.core.nav.device.is_pad() {
            return;
        }
        let Some(pad) = self.controller_router.active_pad() else {
            return;
        };
        // (strength 0..1, milliseconds); explosions scale with their size.
        let pulse = |cue: &Cue| match cue {
            Cue::Move => Some((0.12, 40)),
            Cue::Adjust | Cue::Toggle => Some((0.18, 50)),
            Cue::Tab => Some((0.25, 70)),
            Cue::Start => Some((0.6, 300)),
            _ => None,
        };
        let strongest = self
            .menu
            .core
            .cues
            .iter()
            .filter_map(pulse)
            .chain((boom > 0.0).then_some((0.4 * boom.min(1.5), 180)))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let (Some((strength, duration)), Some(controller)) =
            (strongest, self.controller.as_mut())
        {
            controller.rumble(pad, strength, duration);
        }
    }

    fn play_menu_cues(&mut self) {
        let cues = std::mem::take(&mut self.menu.core.cues);
        let mut played = Vec::new();
        for cue in cues {
            if !played.contains(&cue) {
                played.push(cue);
                self.menu.audio.cue(&mut self.audio, cue);
            }
        }
    }

    /// Open a screen from the hub. Play and Online enter the shell's own
    /// views (Setup, Multiplayer), drawn here once those screens own them.
    fn menu_open(&mut self, kit: &mut Kit, screen: Screen) {
        kit.cue(Cue::Confirm);
        self.menu_enter(screen);
    }

    fn menu_enter(&mut self, screen: Screen) {
        match screen {
            Screen::Play => {
                if self.shell.enter(Destination::Play).is_ok() {
                    let _ = self.shell.hotseat();
                    self.focus_hotseat = true;
                }
            }
            Screen::Online => {
                let _ = self.shell.enter(Destination::Multiplayer);
            }
            _ => self.menu.request(Request::Go(screen)),
        }
    }
}

fn ctx_time(ui: &ui::Ui) -> f64 {
    ui.input(|input| input.time)
}
