//! Original frontend baseline. Match/HUD/results UI belongs to `match_ui`.

use super::*;
use crate::frontend_menu::{self, BUNDLE_NAME, MAX_BUNDLE_BYTES, MenuAssets};
use std::collections::BTreeMap;

mod about;
mod audio;
mod background;
mod confirmation;
pub(in crate::desktop) mod controls;
pub(in crate::desktop) mod dialog_geometry;
mod help;
mod language;
mod navigation;
mod settings;
pub(super) use settings::video::display::DisplayStore;
pub(super) use settings::video::store::VideoDetailStore;
mod setup;

const MENU_SIZE: ui::Vec2 = ui::vec2(636.0, 431.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Configure,
    Multiplayer,
    Settings,
    Credits,
    Help,
    QuickTwo,
    QuickOne,
    Computers,
    Library,
    Exit,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Configure => "Play",
            Self::Multiplayer => "Multiplayer",
            Self::Settings => "Settings",
            Self::Credits => "Credits",
            Self::Help => "Help",
            Self::QuickTwo => "Quick 2 Player",
            Self::QuickOne => "Quick 1 Player",
            Self::Computers => "Computer vs computer",
            Self::Library => "Library",
            Self::Exit => "Exit",
        }
    }

    fn help(self) -> &'static str {
        match self {
            Self::Configure => "Set up a local game. Your teams, landscape and rules are retained.",
            Self::Multiplayer => "Connect to a multiplayer lobby or host a game.",
            Self::Settings => "Game settings, original data, audio, controls and accessibility.",
            Self::Credits => "Credits and the supplied About document.",
            Self::Help => "Client controls, supplied notes and Help availability.",
            Self::QuickTwo => "Prepare a two-human local match. Review the setup before starting.",
            Self::QuickOne => {
                "Prepare a game against the computer. Choose its difficulty in team details."
            }
            Self::Computers => {
                "Watch two computer teams play. Review their skills and rules in Setup."
            }
            Self::Library => "Teams, schemes, terrain and sound banks.",
            Self::Exit => "Exit Worms 2.",
        }
    }

    fn destination(self) -> Option<Destination> {
        match self {
            Self::Configure | Self::QuickTwo | Self::QuickOne | Self::Computers => {
                Some(Destination::Play)
            }
            Self::Multiplayer => Some(Destination::Multiplayer),
            Self::Settings => Some(Destination::Settings),
            Self::Library => Some(Destination::Library),
            Self::Credits | Self::Help | Self::Exit => None,
        }
    }

    fn default_for(destination: Destination) -> Self {
        match destination {
            Destination::Play => Self::Configure,
            Destination::Multiplayer => Self::Multiplayer,
            Destination::Library => Self::Library,
            Destination::Settings => Self::Settings,
        }
    }
}

#[derive(Default)]
pub(super) struct MenuPanel {
    textures: BTreeMap<u16, ui::TextureHandle>,
    video_textures: BTreeMap<u16, ui::TextureHandle>,
    icon_textures: BTreeMap<u16, ui::TextureHandle>,
    image_lists: crate::frontend_menu::image_lists::ImageLists,
    weapon_defaults: Option<Vec<u8>>,
    samples: BTreeMap<u16, Arc<[u8]>>,
    strings: Option<BTreeMap<u16, String>>,
    readout_units: Option<frontend_menu::ReadoutUnits>,
    templates: Option<BTreeMap<u16, frontend_menu::DialogTemplate>>,
    terrain_reserved_code: Option<String>,
    pub(in crate::desktop) terrain_colours: std::collections::BTreeMap<String, [u8; 3]>,
    random_names: Option<frontend_menu::RandomNames>,
    startup_labels: Option<Arc<[u8]>>,
    terrain_themes_unlocked: bool,
    source: Option<Arc<NativeDirectory>>,
    pending: Option<ArtworkRequest>,
    ready: Option<ReadyResources>,
    file_job_view: Option<View>,
    fallback_home_controls: Vec<(ui::Id, Destination)>,
    attempted: bool,
    message: String,
    art_cancel_focus: Option<ui::Id>,
    last_action: Option<Action>,
    restore_action: Option<Action>,
    modal: Option<Action>,
    exit_deadline: Option<f64>,
    exit_origin: Option<ui::Id>,
    about: about::AboutPanel,
    waveforms: audio::Waveforms,
    help: help::HelpPanel,
    language: language::LanguagePanel,
    setup: setup::SetupPanel,
    settings: settings::OriginalSettings,
    attract: navigation::Attract,
}

struct ArtworkRequest {
    source: Arc<NativeDirectory>,
    root: Option<PathBuf>,
    discovery_revision: u64,
}

impl ArtworkRequest {
    fn matches(&self, desktop: &DesktopShell) -> bool {
        self.root == desktop.selected_root
            && self.discovery_revision == desktop.discovery_revision
            && desktop
                .source
                .as_ref()
                .is_some_and(|source| Arc::ptr_eq(source, &self.source))
    }
}

struct ReadyResources {
    request: ArtworkRequest,
    assets: MenuAssets,
    message: String,
}

fn pointer_interaction(ctx: &ui::Context) -> bool {
    ctx.is_using_pointer()
        || ctx.input(|input| {
            input.pointer.any_down()
                || input
                    .events
                    .iter()
                    .any(|event| matches!(event, ui::Event::PointerButton { .. }))
        })
}

impl MenuPanel {
    fn install(&mut self, ctx: &ui::Context, assets: MenuAssets) {
        self.image_lists = crate::frontend_menu::image_lists::ImageLists::from_images(
            assets.multiplayer_art.as_deref(),
        );
        self.settings.cd.install_titles(assets.cd_titles);
        self.weapon_defaults = assets.weapon_defaults;
        self.samples = assets.samples;
        self.strings = assets.strings;
        self.readout_units = assets.readout_units;
        self.templates = assets.templates;
        self.terrain_reserved_code = assets.terrain_reserved_code;
        self.terrain_colours = assets.terrain_colours;
        self.random_names = assets.random_names;
        self.startup_labels = assets.startup_labels;
        self.icon_textures = assets
            .editor_icons
            .into_iter()
            .flatten()
            .map(|image| {
                let pixels = ui::ColorImage::from_rgba_unmultiplied(
                    [usize::from(image.width), usize::from(image.height)],
                    &image.rgba,
                );
                (
                    image.id,
                    ctx.load_texture(
                        format!("original-frontend-icon-{}", image.id),
                        pixels,
                        ui::TextureOptions::NEAREST,
                    ),
                )
            })
            .collect();
        self.video_textures = assets
            .video_previews
            .into_iter()
            .flatten()
            .map(|image| {
                let pixels = ui::ColorImage::from_rgba_unmultiplied(
                    [usize::from(image.width), usize::from(image.height)],
                    &image.rgba,
                );
                (
                    image.id,
                    ctx.load_texture(
                        format!("original-video-preview-{}", image.id),
                        pixels,
                        ui::TextureOptions::NEAREST,
                    ),
                )
            })
            .collect();
        self.textures = assets
            .images
            .into_iter()
            .chain(assets.credits_background)
            .chain(assets.statistics_background)
            .chain(assets.mission_failure_background)
            .chain(assets.mission_start_faces.into_iter().flatten())
            .chain(assets.results_illustrations.into_iter().flatten())
            .chain(assets.multiplayer_art.into_iter().flatten())
            .map(|image| {
                let pixels = ui::ColorImage::from_rgba_unmultiplied(
                    [usize::from(image.width), usize::from(image.height)],
                    &image.rgba,
                );
                let texture = ctx.load_texture(
                    format!("original-frontend-menu-{}", image.id),
                    pixels,
                    ui::TextureOptions::NEAREST,
                );
                (image.id, texture)
            })
            .collect();
    }

    /// Shared immutable artwork for the ordinary Results owner.
    /// Loading, source replacement and texture lifetime remain with this panel.
    pub(in crate::desktop) fn original_texture(&self, id: u16) -> Option<&ui::TextureHandle> {
        self.textures.get(&id)
    }

    /// One immutable cell in the original startup image lists.
    pub(in crate::desktop) fn original_image_cell(
        &self,
        list: crate::frontend_menu::image_lists::List,
        index: usize,
    ) -> Option<(&ui::TextureHandle, ui::Rect, ui::Vec2)> {
        let cell = self.image_lists.cell(list, index)?;
        let texture = self.original_texture(cell.bitmap)?;
        let uv = ui::Rect::from_min_max(
            ui::pos2(f32::from(cell.x) / f32::from(cell.strip_width), 0.0),
            ui::pos2(
                f32::from(cell.x + cell.width) / f32::from(cell.strip_width),
                1.0,
            ),
        );
        Some((
            texture,
            uv,
            ui::vec2(f32::from(cell.width), f32::from(cell.height)),
        ))
    }

    /// Selected immutable RT_GROUP_ICON colour face, distinct from bitmap IDs.
    pub(in crate::desktop) fn original_icon_texture(&self, id: u16) -> Option<&ui::TextureHandle> {
        self.icon_textures.get(&id)
    }

    fn original_video_preview(&self, detail: u8) -> Option<&ui::TextureHandle> {
        crate::frontend_menu::PREVIEW_IDS
            .get(usize::from(detail))
            .and_then(|id| self.video_textures.get(id))
    }

    fn image(&self, painter: &ui::Painter, id: u16, origin: ui::Pos2) {
        if let Some(texture) = self.textures.get(&id) {
            painter.image(
                texture.id(),
                ui::Rect::from_min_size(origin, texture.size_vec2()),
                ui::Rect::from_min_max(ui::Pos2::ZERO, ui::pos2(1.0, 1.0)),
                ui::Color32::WHITE,
            );
        }
    }

    pub(in crate::desktop) fn original_weapon_defaults(&self) -> Option<&[u8]> {
        self.weapon_defaults.as_deref()
    }

    pub(in crate::desktop) fn original_sample(&self, id: u16) -> Option<Arc<[u8]>> {
        self.samples.get(&id).cloned()
    }

    pub(in crate::desktop) fn original_string(&self, id: u16) -> Option<&str> {
        //3500 is the canonical About filename, not a presentation label.
        if id != 3500
            && let Some(document) = &self.language.document
        {
            return document.text(id).filter(|text| !text.is_empty());
        }
        self.strings.as_ref()?.get(&id).map(String::as_str)
    }

    pub(in crate::desktop) fn original_readout_units(
        &self,
    ) -> Option<&frontend_menu::ReadoutUnits> {
        self.readout_units.as_ref()
    }

    pub(in crate::desktop) fn original_template(
        &self,
        id: u16,
    ) -> Option<&frontend_menu::DialogTemplate> {
        self.templates.as_ref()?.get(&id)
    }

    ///Selected dialog language only. Explicit client-label mode never falls
    ///back to the default-language artwork bundle's control captions.
    pub(in crate::desktop) fn original_dialog_caption(
        &self,
        dialog: u16,
        control: Option<u32>,
    ) -> Option<&str> {
        if let Some(document) = &self.language.document {
            return document
                .dialog_caption(dialog, control)
                .filter(|text| !text.is_empty());
        }
        let template = self.original_template(dialog)?;
        match control {
            Some(control) => template.control_text.get(&control).map(String::as_str),
            None => Some(template.title.as_str()),
        }
        .filter(|text| !text.is_empty())
    }

    pub(in crate::desktop) fn startup_label_bytes(&self) -> Option<&[u8]> {
        self.startup_labels.as_deref()
    }

    pub(in crate::desktop) fn terrain_reserved_code(&self) -> Option<&str> {
        self.terrain_reserved_code.as_deref()
    }

    pub(in crate::desktop) fn random_names(&self) -> Option<&frontend_menu::RandomNames> {
        self.random_names.as_ref()
    }

    pub(in crate::desktop) fn terrain_themes_unlocked(&self) -> bool {
        self.terrain_themes_unlocked
    }

    pub(in crate::desktop) fn unlock_terrain_themes(&mut self) {
        self.terrain_themes_unlocked = true;
    }

    fn show(
        &self,
        ui: &mut ui::Ui,
        restore: Option<Action>,
        viewport: ui::Vec2,
    ) -> (Option<Action>, Option<u32>) {
        let mut clicked = None;
        let mut cue = None;
        let reference = dialog_geometry::Layout::new(self, 102, ui::Pos2::ZERO).size([424, 265]);
        let size = viewport.max(reference);
        let (space, _) = ui.allocate_exact_size(size, ui::Sense::hover());
        let origin = (space.center() - reference * 0.5).floor();
        let shell = dialog_geometry::Layout::new(self, 102, origin);
        shell.apply_font(ui);
        //The source tab client retains its one-pixel client inset.
        let page_origin = shell.control(1302, [2, 15, 419, 218]).min + ui::vec2(0.0, 1.0);
        let page = dialog_geometry::Layout::new(self, 209, page_origin);
        let canvas = ui::Rect::from_min_size(origin, reference);
        let painter = ui
            .painter()
            .with_clip_rect(canvas.intersect(ui.clip_rect()));
        // The observed 636x431 reference window shows the lower 431 rows of
        // background 227. Cached capture sampling places panel 333 at (3,5).
        self.image(&painter, 227, origin + ui::vec2(0.0, -23.0));
        self.image(&painter, 333, origin + ui::vec2(3.0, 5.0));
        // Retained initial capture: caption frame spans x4..60,y3..23.
        // Its native font/brush rasterization remains a separate acceptance
        // gate; reuse the existing classic control instead of a bare white box.
        let caption = ui::Rect::from_min_size(origin + ui::vec2(4.0, 3.0), ui::vec2(57.0, 21.0));
        controls::bevel(&painter, caption, true, Some(ui::Color32::WHITE));
        // Retained4097f8 loads119 before the cached SetWindowTextA wrapper.
        let title = self.original_string(119).unwrap_or("Worms2");
        painter
            .with_clip_rect(caption.shrink(2.0).intersect(painter.clip_rect()))
            .text(
                ui::pos2(origin.x + 10.0, caption.center().y),
                ui::Align2::LEFT_CENTER,
                title,
                if self.original_template(102).is_some() {
                    controls::font_roles::current(ui)
                } else {
                    ui::FontId::proportional(11.0)
                },
                ui::Color32::BLACK,
            );
        let title_response = ui.interact(
            caption,
            ui.id().with("original-home-caption"),
            ui::Sense::hover(),
        );
        title_response
            .widget_info(|| ui::WidgetInfo::labeled(ui::WidgetType::Label, ui.is_enabled(), title));
        title_response.on_hover_text(title);

        page.apply_font(ui);
        //Original bitmap controls use source209 hit rectangles and retain their
        //native pixels. Old data-only caches preserve the pinned source view.
        for (action, control, normal, active, x, y, fallback) in [
            (
                Action::Configure,
                1214,
                211,
                218,
                368.0,
                241.0,
                [243, 133, 83, 54],
            ),
            (
                Action::Multiplayer,
                1215,
                334,
                335,
                502.0,
                228.0,
                [1, 1, 1, 1],
            ),
            (
                Action::Settings,
                1216,
                217,
                216,
                433.0,
                54.0,
                [286, 17, 67, 71],
            ),
            (
                Action::Credits,
                1217,
                212,
                219,
                540.0,
                37.0,
                [358, 8, 53, 80],
            ),
            (
                Action::QuickTwo,
                1252,
                272,
                273,
                23.0,
                287.0,
                [14, 161, 77, 38],
            ),
            (
                Action::QuickOne,
                1253,
                270,
                271,
                22.0,
                227.0,
                [14, 124, 77, 35],
            ),
            (Action::Exit, 1248, 323, 324, 609.0, 0.0, [405, 0, 18, 15]),
        ] {
            let texture = &self.textures[&normal];
            let legacy = ui::Rect::from_min_size(origin + ui::vec2(x, y), texture.size_vec2());
            let mut from_template = if action == Action::Exit {
                self.original_template(102).is_some()
            } else {
                self.original_template(209).is_some()
            };
            let mut rect = if !from_template {
                legacy
            } else if action == Action::Exit {
                shell.control(control, fallback)
            } else {
                page.control(control, fallback)
            };
            //The supplied profile deliberately suppresses1215 to1x1DU and its
            //215/214 art is absent. Preserve the documented usable334/335
            //restoration as an explicit accommodation, never a hidden focus stop.
            if action == Action::Multiplayer && (rect.width() <= 2.0 || rect.height() <= 2.0) {
                rect = legacy;
                from_template = false;
            }
            let response = ui.interact(
                rect,
                ui.id().with(("original-menu", action.label())),
                ui::Sense::click(),
            );
            let state = controls::State::of(&response);
            if restore == Some(action) && state.enabled {
                response.request_focus();
                response.scroll_to_me(Some(ui::Align::Center));
            }
            response.widget_info(|| {
                ui::WidgetInfo::labeled(ui::WidgetType::Button, state.enabled, action.label())
            });
            controls::resource_hint(ui, &response, Some(action.help()));
            if action == Action::Exit {
                shell.track(control, &response);
            } else {
                page.track(control, &response);
                shell.track(1216, &response);
            }
            let default = if action == Action::Exit {
                shell.default_button()
            } else {
                page.default_button()
            };
            if restore.is_none() && default == Some(control) {
                controls::default_focus(ui, &response);
            }
            cue = cue.or_else(|| controls::control_press_cue(ui, &response, control as u16));
            let highlighted = state.hovered || state.focused || state.pressed;
            self.image(
                &painter,
                if highlighted { active } else { normal },
                if from_template {
                    rect.min + ((rect.size() - texture.size_vec2()) * 0.5).floor()
                } else {
                    rect.min
                },
            );
            if action == Action::Multiplayer {
                painter.text(
                    rect.center_bottom() + ui::vec2(0.0, 7.0),
                    ui::Align2::CENTER_CENTER,
                    "Multiplayer",
                    ui::FontId::proportional(12.0),
                    ui::Color32::BLACK,
                );
            }
            if state.focused {
                painter.rect_stroke(
                    rect.shrink(1.0),
                    2.0,
                    ui::Stroke::new(1.0, ui::Color32::from_rgb(120, 0, 20)),
                    ui::StrokeKind::Inside,
                );
                if response.gained_focus() {
                    response.scroll_to_me(Some(ui::Align::Center));
                }
            }
            if response.clicked() {
                if action == Action::Exit {
                    //Semantic Click does not imply Focus. Keep the real
                    //caller for327's return, as pointer/keyboard activation do.
                    response.request_focus();
                }
                clicked = Some(action);
            }
        }
        //Order frame children before refining the source page's own group.
        shell.finish(ui);
        page.finish(ui);
        // The additional library shortcut preserves existing editor access; it
        // does not replace one of the original menu's illustrated controls.
        let library = ui.put(
            ui::Rect::from_min_size(origin + ui::vec2(66.0, 2.0), ui::vec2(70.0, 22.0)),
            ui::Button::new(
                ui::RichText::new("Library")
                    .size(12.0)
                    .color(ui::Color32::BLACK),
            )
            .frame(false),
        );
        if restore == Some(Action::Library) && library.enabled() {
            library.request_focus();
            library.scroll_to_me(Some(ui::Align::Center));
        }
        library.widget_info(|| {
            ui::WidgetInfo::labeled(ui::WidgetType::Button, ui.is_enabled(), "Library")
        });
        controls::focus(ui, &library);
        controls::resource_hint(ui, &library, Some(Action::Library.help()));
        if library.clicked() {
            clicked = Some(Action::Library);
        }
        let help_button = ui.put(
            ui::Rect::from_min_size(origin + ui::vec2(139.0, 2.0), ui::vec2(57.0, 22.0)),
            ui::Button::new(
                ui::RichText::new("Help")
                    .size(12.0)
                    .color(ui::Color32::BLACK),
            )
            .frame(false),
        );
        if restore == Some(Action::Help) && help_button.enabled() {
            help_button.request_focus();
        }
        controls::focus(ui, &help_button);
        help_button.clone().on_hover_text(Action::Help.help());
        controls::resource_hint(ui, &help_button, Some(Action::Help.help()));
        if help_button.clicked() {
            clicked = Some(Action::Help);
        }
        let computers = ui.put(
            ui::Rect::from_min_size(origin + ui::vec2(200.0, 2.0), ui::vec2(165.0, 22.0)),
            ui::Button::new(
                ui::RichText::new(Action::Computers.label())
                    .size(12.0)
                    .color(ui::Color32::BLACK),
            )
            .frame(false),
        );
        if restore == Some(Action::Computers) && computers.enabled() {
            computers.request_focus();
        }
        controls::focus(ui, &computers);
        controls::resource_hint(ui, &computers, Some(Action::Computers.help()));
        if computers.clicked() {
            clicked = Some(Action::Computers);
        }
        shell.apply_font(ui);
        let footer = if self.original_template(102).is_some() {
            shell.control(1003, [79, 228, 325, 30])
        } else {
            ui::Rect::from_min_size(origin + ui::vec2(119.0, 377.0), ui::vec2(487.0, 44.0))
        };
        let footer_font = if self.original_template(102).is_some() {
            controls::font_roles::current(ui)
        } else {
            ui::FontId::proportional(14.0)
        };
        controls::hint_status_at(ui, footer, "original-home-help", "", footer_font);

        (clicked, cue)
    }
}

impl DesktopShell {
    pub(super) fn note_fallback_home_focus(
        &mut self,
        destination: Destination,
        response: &ui::Response,
    ) {
        if !response.enabled() {
            return;
        }
        // Keep the four actual IDs, not just the response focused during
        // rendering: deferred native Tab navigation can settle at end_pass,
        // immediately before an artwork completion replaces the fallback.
        if let Some((id, _)) = self
            .menu_panel
            .fallback_home_controls
            .iter_mut()
            .find(|(_, previous)| *previous == destination)
        {
            *id = response.id;
        } else {
            self.menu_panel
                .fallback_home_controls
                .push((response.id, destination));
        }
    }

    /// The source worker admits one job at a time. File actions without a
    /// retained editor Operation record keep only their originating view here;
    /// completion clears it before another request can be admitted.
    pub(in crate::desktop) fn remember_frontend_file_job(&mut self) {
        self.menu_panel.file_job_view = Some(self.shell.view());
    }

    pub(in crate::desktop) fn owns_frontend_file_job(&self) -> bool {
        self.menu_panel.file_job_view == Some(self.shell.view())
    }

    pub(in crate::desktop) fn cancel_frontend_file_job(&mut self) -> bool {
        if !self.owns_frontend_file_job() {
            return false;
        }
        self.menu_panel.file_job_view = None;
        self.worker.cancel();
        true
    }

    pub(super) fn maintain_frontend_art(&mut self, ctx: &ui::Context) {
        self.maintain_original_samples();
        self.maintain_frontend_waveforms(ctx);
        let changed = match (&self.menu_panel.source, &self.source) {
            (Some(previous), Some(current)) => !Arc::ptr_eq(previous, current),
            (None, None) => false,
            _ => true,
        };
        if changed {
            self.stop_original_samples();
            self.reset_frontend_about();
            self.menu_panel.source = self.source.clone();
            self.menu_panel.textures.clear();
            self.menu_panel.video_textures.clear();
            self.menu_panel.icon_textures.clear();
            self.menu_panel.image_lists = crate::frontend_menu::image_lists::ImageLists::default();
            self.menu_panel.weapon_defaults = None;
            self.menu_panel.samples.clear();
            self.menu_panel.strings = None;
            self.menu_panel.readout_units = None;
            self.menu_panel.templates = None;
            self.menu_panel.terrain_reserved_code = None;
            self.menu_panel.terrain_colours.clear();
            self.menu_panel.random_names = None;
            self.menu_panel.startup_labels = None;
            self.menu_panel.settings.cd.install_titles(None);
            self.menu_panel.attempted = false;
            self.menu_panel.message.clear();
            self.menu_panel.art_cancel_focus = None;
            self.menu_panel.ready = None;
            self.menu_panel.setup.source_changed();
        }
        if self
            .menu_panel
            .ready
            .as_ref()
            .is_some_and(|ready| !ready.request.matches(self))
        {
            self.menu_panel.ready = None;
            self.menu_panel.message = "Artwork result belongs to a previous data-folder selection. Previously accepted resources are retained. Retry from Settings.".to_owned();
        }
        if self.menu_panel.ready.is_some() {
            if pointer_interaction(ctx) {
                ctx.request_repaint_after(Duration::from_millis(50));
            } else {
                let ready = self
                    .menu_panel
                    .ready
                    .take()
                    .expect("ready original frontend resources");
                self.install_frontend_menu(ctx, ready.assets, ready.message);
            }
        }
        if self.menu_panel.pending.is_some() && !self.worker.busy() {
            self.menu_panel.pending = None;
        }
        if self.menu_panel.attempted
            || self.worker.busy()
            || !matches!(self.shell.view(), View::Home | View::Settings)
        {
            return;
        }
        let Some(source) = self.source.clone() else {
            return;
        };
        let cache = self.walk_preferences.as_ref().and_then(|preferences| {
            crate::profile_store::ContentStore::new(
                preferences.directory().join("ui"),
                self.selected_root.iter().cloned().collect(),
                BUNDLE_NAME,
                MAX_BUNDLE_BYTES,
            )
            .ok()
        });
        self.menu_panel.attempted = true;
        let supplied = source.files().any(|info| {
            info.path.eq_ignore_ascii_case("frontend.exe")
                || info
                    .path
                    .eq_ignore_ascii_case(crate::frontend_menu::DATA_BUNDLE_PATH)
        });
        if !supplied && cache.is_none() {
            self.menu_panel.message = "Original menu artwork has not been imported. Play remains available; choose an original installation or a data-only artwork bundle in Settings.".to_owned();
            return;
        }
        match self.worker.frontend_menu(source.clone(), cache) {
            Ok(()) => {
                self.menu_panel.pending = Some(ArtworkRequest {
                    source,
                    root: self.selected_root.clone(),
                    discovery_revision: self.discovery_revision,
                });
                self.menu_panel.message = "Loading original menu artwork…".to_owned();
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Err(error) => self.menu_panel.message = error,
        }
    }

    pub(super) fn note_frontend_completion(&mut self, result: &WorkerPoll) {
        self.note_frontend_about_completion(result);
        if !matches!(result, WorkerPoll::Pending) {
            self.menu_panel.file_job_view = None;
        }
        if self.menu_panel.pending.is_none() {
            return;
        }
        match result {
            WorkerPoll::Finished(Err(error)) => {
                self.menu_panel.pending = None;
                self.menu_panel.message = error.clone();
            }
            WorkerPoll::Cancelled => {
                self.menu_panel.pending = None;
                self.menu_panel.message =
                    "Menu artwork loading was cancelled. Retry from Settings.".to_owned();
            }
            _ => {}
        }
    }

    pub(super) fn accept_frontend_menu(
        &mut self,
        ctx: &ui::Context,
        assets: MenuAssets,
        message: String,
    ) {
        let Some(pending) = self.menu_panel.pending.take() else {
            return;
        };
        if !pending.matches(self) {
            self.menu_panel.message = "Artwork result belongs to a previous data-folder selection. Previously accepted resources are retained. Retry from Settings.".to_owned();
            return;
        }
        if pointer_interaction(ctx) {
            self.menu_panel.ready = Some(ReadyResources {
                request: pending,
                assets,
                message,
            });
            self.menu_panel.message = "Original frontend resources are ready. Finish the current pointer interaction to apply them.".to_owned();
            ctx.request_repaint();
            return;
        }
        self.install_frontend_menu(ctx, assets, message);
    }

    fn install_frontend_menu(&mut self, ctx: &ui::Context, assets: MenuAssets, message: String) {
        let first_original_view = self.menu_panel.textures.is_empty();
        self.menu_panel.install(ctx, assets);
        self.menu_panel.message = message;
        if self.shell.view() == View::Home
            && first_original_view
            && self.menu_panel.modal.is_none()
            && !self.menu_panel.about.open
            && !self.frontend_help_open()
        {
            let focused = ctx.memory(|memory| memory.focused());
            let fallback = self
                .menu_panel
                .fallback_home_controls
                .iter()
                .find(|(id, _)| focused == Some(*id))
                .map(|(_, destination)| *destination);
            if self.focus_home.is_none() && self.menu_panel.restore_action.is_none() {
                if let Some(destination) = fallback {
                    // A focused fallback Play button identifies Play itself,
                    // not a previously used Quick One/Two shortcut sharing its
                    // coarse destination. Explicit return requests stay above.
                    self.menu_panel.restore_action = Some(Action::default_for(destination));
                } else {
                    self.focus_home = Some(Destination::Play);
                }
            }
        }
    }

    //Main102's derived480760 tab class sends480d1b click event24.
    //4805af/480620 bind a per-tab string ID, not control-ID+500.
    pub(in crate::desktop) fn original_root_tab_hint(
        &self,
        ui: &ui::Ui,
        response: &ui::Response,
        hint: u16,
    ) {
        controls::resource_hint(ui, response, self.menu_panel.original_string(hint));
    }

    pub(super) fn original_home(&mut self, ui: &mut ui::Ui) -> bool {
        self.maintain_frontend_help_return();
        if self.menu_panel.help.open {
            self.show_frontend_help(ui.ctx());
            return true;
        }
        if self.menu_panel.about.open {
            self.original_frontend_about(ui.ctx());
            return true;
        }
        if self.menu_panel.textures.is_empty() {
            return false;
        }
        let destination = self.focus_home.take();
        let restore = self.menu_panel.restore_action.take().or_else(|| {
            destination.map(|destination| {
                self.menu_panel
                    .last_action
                    .filter(|action| action.destination() == Some(destination))
                    .unwrap_or_else(|| Action::default_for(destination))
            })
        });
        let (action, cue) = ui::CentralPanel::default()
            .frame(ui::Frame::NONE.fill(ui::Color32::BLACK))
            .show(ui, |ui| {
                if self.menu_panel.modal.is_some() {
                    ui.disable();
                }
                let viewport = ui.available_size();
                ui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.menu_panel.show(ui, restore, viewport))
                    .inner
            })
            .inner;
        if let Some(event) = cue {
            self.request_frontend_control_waveform(event);
        }
        if let Some(action) = action {
            self.menu_panel.last_action = Some(action);
            match action {
                Action::QuickOne => {
                    self.open_quick_game(team_editor::ai_games::QuickTeams::HumanComputer)
                }
                Action::QuickTwo => self.open_quick_game(team_editor::ai_games::QuickTeams::Humans),
                Action::Computers => {
                    self.open_quick_game(team_editor::ai_games::QuickTeams::Computers)
                }
                Action::Credits => self.open_frontend_about(),
                Action::Help => self.open_frontend_help(ui.ctx()),
                Action::Exit => self.request_frontend_exit(ui.ctx()),
                _ => {
                    if let Some(destination) = action.destination() {
                        let _ = self.shell.enter(destination);
                        self.focus_hotseat = destination == Destination::Play;
                        if action == Action::Configure
                            && self.menu_panel.original_texture(248).is_some()
                        {
                            let _ = self.shell.hotseat();
                        }
                    }
                }
            }
        }
        if let Some(action) = self.menu_panel.modal
            && action != Action::Exit
        {
            let response =
                ui::Modal::new(ui::Id::new("original-menu-information")).show(ui.ctx(), |ui| {
                    ui.heading(action.label());
                    ui.label(action.help());
                    let back = ui.button("Back");
                    controls::default_focus(ui, &back);
                    back.clicked()
                });
            if !self.menu_panel.about.open && (response.inner || response.should_close()) {
                self.menu_panel.modal = None;
                self.menu_panel.restore_action = Some(action);
            }
        }
        self.original_frontend_about(ui.ctx());
        self.show_frontend_help(ui.ctx());
        true
    }

    pub(super) fn frontend_art_settings(&mut self, ui: &mut ui::Ui) {
        controls::font_roles::diagnostic_status(ui);
        let artwork = ui.collapsing("Original frontend artwork", |ui| {
            controls::status(ui, if self.menu_panel.message.is_empty() {
                "Choose your original game-data folder to import its menu artwork."
            } else { &self.menu_panel.message });
            ui.label("Artwork imports stay in your user settings folder. The imported data works without the original executable.");
            let retry = ui.add_enabled(!self.worker.busy() && self.source.is_some(), ui::Button::new("Retry original menu artwork"));
            if retry.enabled() && let Some(origin) = self.menu_panel.art_cancel_focus.take() {
                // An operation finishing must not steal another control's focus.
                if ui.ctx().memory(|memory| memory.focused().is_none_or(|id| id == origin)) {
                    retry.request_focus();
                    retry.scroll_to_me(Some(ui::Align::Center));
                }
            }
            controls::focus(ui, &retry);
            if retry.clicked() {
                self.menu_panel.attempted = false;
            }
            if self.menu_panel.pending.is_some() && self.worker.busy() {
                let cancel = ui.button("Cancel original menu artwork loading");
                controls::focus(ui, &cancel);
                if cancel.clicked() {
                    self.menu_panel.art_cancel_focus = Some(cancel.id);
                    self.worker.cancel();
                    self.menu_panel.pending = None;
                    self.menu_panel.message = "Original artwork loading cancelled. Previously accepted artwork is retained. Retry when the data operation has finished.".to_owned();
                }
            }
        });
        controls::focus(ui, &artwork.header_response);
    }
}

#[cfg(test)]
pub(in crate::desktop) mod tests;
