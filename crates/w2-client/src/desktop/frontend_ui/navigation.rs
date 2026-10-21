//! The original controls use the existing keyboard/controller route. Popups
//! consume Escape before the retained screen/editor Back transaction sees it.
use super::*;
use crate::StringErr;

impl DesktopShell {
    pub(in crate::desktop) fn original_frontend_popup_escape(&mut self, ctx: &ui::Context) -> bool {
        if self.menu_panel.original_texture(227).is_none()
            || !matches!(
                self.shell.view(),
                View::Home
                    | View::Setup
                    | View::Settings
                    | View::Editor(_)
                    | View::LibraryFeature(_)
            )
        {
            return false;
        }
        let escape = ctx.input(|input| input.key_pressed(ui::Key::Escape));
        if !escape {
            return false;
        }
        let repeated = ctx.input(|input| {
            !input.events.iter().any(|event| {
                matches!(
                    event,
                    ui::Event::Key {
                        key: ui::Key::Escape,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            })
        });
        if repeated || !ctx.input(|input| input.focused) {
            ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
            return true;
        }
        if ui::Popup::is_any_open(ctx) {
            controls::close_popup(ctx);
            ctx.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape));
            return true;
        }
        false
    }
}

const ATTRACT_IDLE_SECONDS: f64 = 120.0;

#[derive(Default)]
pub(super) struct Attract {
    idle_since: Option<f64>,
    snapshot: Option<Box<AttractSnapshot>>,
    phase: AttractPhase,
    seed_proposal: Option<crate::desktop::roster_seed::SeedProposal>,
    blocked_keys: Vec<ui::Key>,
    pad_activity: bool,
}

#[derive(Default, PartialEq, Eq)]
enum AttractPhase {
    #[default]
    Idle,
    Terrain,
    Preparing,
    Playing,
}

/// Move the real owners out of the temporary demonstration. In particular,
/// saved five-card state, user drawings and an installed custom factory are
/// never reconstructed from a preview or written back from the demo.
struct AttractSnapshot {
    shell: Shell,
    terrain: terrain_editor::TerrainPanel,
    factory: Option<Box<dyn hotseat::HotseatFactory>>,
    choices: crate::hotseat_match::SupportedMatchOptions,
    source: Arc<NativeDirectory>,
    root: Option<PathBuf>,
    discovery: u64,
    background: bool,
    focus_start: bool,
    message: String,
    data_message: String,
    landscape: String,
    loaded: Option<AssetPath>,
    anchor: SceneAnchor,
    scene: Option<Box<WorldScene>>,
    summary: String,
    texture: Option<ui::TextureHandle>,
    pixels: Option<Arc<ui::ColorImage>>,
    atlas_texture: Option<ui::TextureHandle>,
    atlas_pixels: Option<Arc<ui::ColorImage>>,
    atlas_identity: Option<crate::resource_identity::SceneResourceIdentity>,
    camera: Option<ViewerCamera>,
    sources_open: bool,
    focus_scene: bool,
}

impl DesktopShell {
    pub(in crate::desktop) fn note_frontend_attract_pad_activity(&mut self) {
        self.menu_panel.attract.pad_activity = true;
    }

    pub(in crate::desktop) fn frontend_attract_active(&self) -> bool {
        self.menu_panel.attract.snapshot.is_some()
    }

    pub(in crate::desktop) fn frontend_attract_input_pending(&self, input: &ui::RawInput) -> bool {
        !input.events.is_empty()
    }

    pub(in crate::desktop) fn capture_frontend_attract_input(
        &mut self,
        ctx: &ui::Context,
        input: &mut ui::RawInput,
        original_input: bool,
    ) -> bool {
        let pad_activity = std::mem::take(&mut self.menu_panel.attract.pad_activity);
        let activity = original_input || !input.events.is_empty() || pad_activity;
        let available = input.focused
            && !input
                .events
                .iter()
                .any(|event| matches!(event, ui::Event::WindowFocused(false)))
            && !input
                .viewports
                .get(&input.viewport_id)
                .is_some_and(|viewport| {
                    viewport.focused == Some(false)
                        || viewport.minimized == Some(true)
                        || viewport.occluded == Some(true)
                });
        if activity || !available {
            self.menu_panel.attract.idle_since = None;
        }
        // A held exit key cannot become an activation of the newly restored
        // Home button on a later key-repeat frame. Release is consumed too.
        input.events.retain(|event| {
            if let ui::Event::Key { key, pressed, .. } = event
                && let Some(index) = self
                    .menu_panel
                    .attract
                    .blocked_keys
                    .iter()
                    .position(|blocked| blocked == key)
            {
                if !pressed {
                    self.menu_panel.attract.blocked_keys.remove(index);
                }
                false
            } else {
                true
            }
        });
        if self.frontend_attract_active() && (activity || !available) {
            for event in &input.events {
                if let ui::Event::Key { key, pressed, .. } = event {
                    if *pressed && !self.menu_panel.attract.blocked_keys.contains(key) {
                        self.menu_panel.attract.blocked_keys.push(*key);
                    } else if !pressed {
                        self.menu_panel
                            .attract
                            .blocked_keys
                            .retain(|blocked| blocked != key);
                    }
                }
            }
            self.stop_frontend_attract(ctx);
            input.events.clear();
            self.game_input.pad_events.clear();
            self.controller_router = w2_platform::controller::MenuController::default();
            return true;
        }
        false
    }

    fn attract_setup(&self) -> Result<Shell, String> {
        let mut shell = self.shell.clone();
        shell.enter(Destination::Play).string_err()?;
        shell.hotseat().string_err()?;
        //40a3f0 supplies the signed launch byte -100 for both temporary CPU
        //teams. Native team records retain its positive strength100.
        let mut editor =
            crate::team_library::TeamEditor::new(crate::team_library::TeamLibrary::default());
        for team in 0..2 {
            let id = editor.create()?;
            let mut fields =
                crate::team_library::TeamFields::from_record(editor.library().team(id)?.record());
            //40a3f0 supplies resource178/team +179..182/four live worms,
            //then183/team +184..187/four live worms. The existing imported
            //language owner provides these bytes; missing labels retain the
            //portable fallback without changing launch or random state.
            let first_label = 178 + team as u16 * 5;
            fields.name = self
                .menu_panel
                .original_string(first_label)
                .map_or_else(|| format!("Demo CPU {}", team + 1), str::to_owned);
            fields.cpu = 100;
            fields.bank = "Default".to_owned();
            fields.worms = std::array::from_fn(|worm| {
                let label = (worm < 4)
                    .then_some(first_label + 1 + worm as u16)
                    .and_then(|id| self.menu_panel.original_string(id));
                label.map_or_else(|| format!("Worm {}", worm + 1), str::to_owned)
            });
            editor.edit(id, &fields)?;
        }
        shell.import_teams(
            crate::team_import::TeamImport::from_bytes(&editor.library().pool_bytes())?,
            [0, 1, -1, -1, -1, -1],
        )?;
        shell.import_options(
            w2_formats::option_rules::ImportedOptions::frontend_defaults().string_err()?,
        )?;
        shell.import_weapons(
            self.menu_panel
                .original_weapon_defaults()
                .ok_or("Original demonstration weapons are unavailable.")?,
        )?;
        //426f1b and40a3f0 each request LogicSeed before the accepted
        //launch seed becomes explicit. Do not inherit the player's seed.
        shell.edit_seed("")?;
        Ok(shell)
    }

    fn begin_frontend_attract(&mut self, factor: u32) -> Result<(), String> {
        let mut setup = self.attract_setup()?;
        let proposal = self
            .prepare_roster_seed(setup.app().draft(), false)?
            .ok_or("The demonstration needs an automatic launch seed.")?;
        setup.edit_seed(&proposal.seed.to_string())?;
        //42bf6c reseeds and consumes24 CRT draws before40a359 prepares
        //fresh terrain. Only discard ordinal images here: the normal factory
        //owns the actual team permutation from the same explicit seed.
        let mut terrain_random = w2_content::FrontendRandom::new(proposal.seed);
        w2_content::roster_shuffle::shuffle_roster(&mut terrain_random, proposal.seed, &mut [0, 1])
            .string_err()?;
        let source = Arc::clone(self.source.as_ref().ok_or("Choose original data first.")?);
        let snapshot = AttractSnapshot {
            shell: std::mem::replace(&mut self.shell, setup),
            terrain: self.take_demo_terrain_state(),
            factory: self
                .hotseat
                .factory
                .replace(Box::new(crate::hotseat_match::NormalHotseatFactory)),
            choices: self.hotseat_options,
            source,
            root: self.selected_root.clone(),
            discovery: self.discovery_revision,
            background: self.hotseat.background_preparation,
            focus_start: self.hotseat.focus_start,
            message: self.hotseat.message.clone(),
            data_message: self.data_message.clone(),
            landscape: std::mem::replace(
                &mut self.scene_landscape_path,
                "Data/land.dat".to_owned(),
            ),
            loaded: self.scene_loaded_landscape.take(),
            anchor: self.scene_anchor,
            scene: self.scene.take(),
            summary: std::mem::take(&mut self.scene_summary),
            texture: self.scene_texture.take(),
            pixels: self.scene_pixels.take(),
            atlas_texture: self.scene_atlas_texture.take(),
            atlas_pixels: self.scene_atlas_pixels.take(),
            atlas_identity: self.scene_atlas_identity.take(),
            camera: self.scene_camera.take(),
            sources_open: self.scene_sources_open,
            focus_scene: self.focus_scene,
        };
        self.menu_panel.attract.snapshot = Some(Box::new(snapshot));
        self.menu_panel.attract.phase = AttractPhase::Terrain;
        self.menu_panel.attract.seed_proposal = Some(proposal);
        let previous_random = self.frontend_random_snapshot();
        if !self.commit_frontend_random(previous_random, terrain_random) {
            return Err("The demonstration terrain random owner changed.".to_owned());
        }
        self.hotseat_options.worms_per_team = [4, 4, 0, 0, 0, 0];
        self.hotseat_options.first_team = 0;
        self.hotseat.background_preparation = true;
        self.reset_quick_terrain(factor)
    }

    fn stop_frontend_attract(&mut self, ctx: &ui::Context) {
        self.menu_panel.attract.seed_proposal = None;
        let Some(snapshot) = self.menu_panel.attract.snapshot.take() else {
            return;
        };
        self.stop_hotseat();
        if self.terrain_setup_regeneration_active() {
            self.cancel_setup_terrain_regeneration();
        }
        self.worker.cancel();
        //Return through AppState, retaining the consumed session allocator.
        if matches!(self.shell.view(), View::Match | View::Results) {
            let _ = self.shell.back();
        }
        if self.shell.view() == View::Setup
            && let Err(error) = self.shell.restore_frontend_snapshot(&snapshot.shell)
        {
            self.data_message = error;
        }
        let same_source = self.selected_root == snapshot.root
            && self.discovery_revision == snapshot.discovery
            && self
                .source
                .as_ref()
                .is_some_and(|source| Arc::ptr_eq(source, &snapshot.source));
        self.terrain_panel = snapshot.terrain;
        self.hotseat.factory = snapshot.factory;
        self.hotseat_options = snapshot.choices;
        self.hotseat.background_preparation = snapshot.background;
        self.hotseat.focus_start = snapshot.focus_start;
        self.hotseat.message = snapshot.message;
        self.data_message = snapshot.data_message;
        self.scene_landscape_path = snapshot.landscape;
        self.scene_loaded_landscape = snapshot.loaded;
        self.scene_anchor = snapshot.anchor;
        self.scene = snapshot.scene;
        self.scene_summary = snapshot.summary;
        self.scene_texture = snapshot.texture;
        self.scene_pixels = snapshot.pixels;
        self.scene_atlas_texture = snapshot.atlas_texture;
        self.scene_atlas_pixels = snapshot.atlas_pixels;
        self.scene_atlas_identity = snapshot.atlas_identity;
        self.scene_camera = snapshot.camera;
        self.scene_sources_open = snapshot.sources_open;
        self.focus_scene = snapshot.focus_scene;
        if !same_source {
            self.scene = None;
            self.scene_loaded_landscape = None;
            self.scene_texture = None;
            self.scene_pixels = None;
            self.scene_atlas_texture = None;
            self.scene_atlas_pixels = None;
            self.scene_atlas_identity = None;
            self.scene_camera = None;
            self.scene_landscape_path = "Data/land.dat".to_owned();
            self.select_original_hotseat_terrain();
        }
        self.menu_panel.attract.phase = AttractPhase::Idle;
        self.menu_panel.attract.idle_since = Some(ctx.input(|input| input.time));
        self.focus_home = Some(Destination::Play);
        ctx.request_repaint();
    }

    ///40a6e9 timer400 and40a740 activation arm a120-second active-window
    ///deadline. Work, rendering and CPU turns use the ordinary owners.
    pub(in crate::desktop) fn original_attract_ui(&mut self, ui: &mut ui::Ui) -> bool {
        let now = ui.input(|input| input.time);
        if !self.frontend_attract_active() {
            if self.shell.view() != View::Home
                || !ui.input(|input| input.focused)
                || self.worker.busy()
                || self.hotseat.preparation.is_some()
                || self.has_active_hotseat()
                || self.source.is_none()
                || self.menu_panel.textures.is_empty()
                || self.menu_panel.modal.is_some()
                || self.menu_panel.about.open
                || self.frontend_help_open()
                || self.folder_browser_open
            {
                self.menu_panel.attract.idle_since = None;
                return false;
            }
            let since = *self.menu_panel.attract.idle_since.get_or_insert(now);
            if now < since + ATTRACT_IDLE_SECONDS {
                ui.ctx().request_repaint_after(Duration::from_secs_f64(
                    (since + ATTRACT_IDLE_SECONDS - now).max(0.01),
                ));
                return false;
            }
            let result = Self::terrain_frontend_factor()
                .and_then(|factor| self.begin_frontend_attract(factor));
            if let Err(error) = result {
                self.stop_frontend_attract(ui.ctx());
                self.menu_panel.attract.idle_since = Some(now);
                self.data_message = format!("Automatic demonstration unavailable: {error}");
                return false;
            }
        }
        let stale = self
            .menu_panel
            .attract
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| {
                self.selected_root != snapshot.root
                    || self.discovery_revision != snapshot.discovery
                    || !self
                        .source
                        .as_ref()
                        .is_some_and(|source| Arc::ptr_eq(source, &snapshot.source))
            });
        if stale || !ui.input(|input| input.focused) {
            self.stop_frontend_attract(ui.ctx());
            return true;
        }
        if self.menu_panel.attract.phase == AttractPhase::Playing {
            let expired = self.frontend_demo_expired();
            if self.shell.view() == View::Match && !expired {
                return false;
            }
            if self.shell.view() == View::Results || expired {
                //Completed games and the original600-second outer limit both
                //restore temporary owners before preparing a fresh demo.
                self.stop_frontend_attract(ui.ctx());
                let result = Self::terrain_frontend_factor()
                    .and_then(|factor| self.begin_frontend_attract(factor));
                if let Err(error) = result {
                    self.stop_frontend_attract(ui.ctx());
                    self.data_message = format!("Automatic demonstration stopped: {error}");
                    return true;
                }
            } else {
                self.stop_frontend_attract(ui.ctx());
                return true;
            }
        }
        if self.menu_panel.attract.phase == AttractPhase::Terrain {
            self.poll_worker(ui.ctx());
            self.maintain_setup_terrain_regeneration();
            if !self.worker.busy() && !self.terrain_setup_regeneration_active() {
                if self.scene_landscape_path != "UserTerrain/Selected.lnd" {
                    let error = self.data_message.clone();
                    self.stop_frontend_attract(ui.ctx());
                    self.data_message = format!("Automatic demonstration unavailable: {error}");
                    return true;
                }
                self.menu_panel.attract.phase = AttractPhase::Preparing;
                if let Err(error) = self.start_hotseat() {
                    self.stop_frontend_attract(ui.ctx());
                    self.data_message = format!("Automatic demonstration unavailable: {error}");
                    return true;
                }
            }
        }
        if self.menu_panel.attract.phase == AttractPhase::Preparing {
            //Normal native logic polls this first. This also makes an automated
            //frame export drive the SAME admission without a second worker.
            if self.shell.view() != View::Match {
                self.hotseat_logic(ui.ctx());
            }
            if self.shell.view() == View::Match {
                //Use the ordinary portable success-only storage transaction.
                //Cancellation or failed preparation consumes no profile seed;
                //accepted demonstrations retain the original two-call advance.
                if let Some(proposal) = self.menu_panel.attract.seed_proposal.take()
                    && let Err(error) = self.commit_roster_seed(proposal)
                {
                    self.stop_frontend_attract(ui.ctx());
                    self.data_message = format!("Automatic demonstration unavailable: {error}");
                    return true;
                }
                self.menu_panel.attract.phase = AttractPhase::Playing;
                return false;
            }
            if self.hotseat.preparation.is_none() {
                let error = self.hotseat.message.clone();
                self.stop_frontend_attract(ui.ctx());
                self.data_message = format!("Automatic demonstration unavailable: {error}");
                return true;
            }
        }
        ui::CentralPanel::default().show(ui, |ui| {
            ui.heading("Preparing computer demonstration");
            ui.label("Press a key, move the pointer or use your controller to return to the menu.");
        });
        ui.ctx().request_repaint_after(Duration::from_millis(20));
        true
    }
}
