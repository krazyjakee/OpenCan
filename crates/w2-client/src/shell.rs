//! Headless behavior shared by the desktop adapter and synthetic tests.

use crate::StringErr;
use crate::team_import::TeamImport;
use w2_app::{
    AppError, AppState, EditorKind, FrozenSession, HomeAction, MatchDraft, MatchResult,
    RematchSeed, Screen, SessionId, ValidationAcceptance,
};
use w2_app::{ProfileId, TeamId, TeamSelection};
use w2_formats::game_weapon_settings::{GameWeaponSettings, GameWeaponSettingsError};
use w2_formats::option_projection::OptionProjection;
use w2_formats::option_rules::ImportedOptions;
use w2_formats::setup_rule_effects::SupportedSetupEffects;
use w2_formats::weapon_projection::WeaponProjection;
use w2_formats::weapon_scheme::OwnedWeaponScheme;

pub const ENGINE_UNAVAILABLE: &str =
    "Match play is not implemented yet. Your setup remains editable.";
pub const MAX_NOTE_CHARS: usize = 512;
pub const MAX_PATH_CHARS: usize = 4096;
const SEED_ERROR: &str = "Enter a decimal seed from 0 through 4294967295, or leave it blank.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Destination {
    Play,
    Multiplayer,
    Library,
    Settings,
}

impl Destination {
    pub fn label(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Multiplayer => "Multiplayer",
            Self::Library => "Library",
            Self::Settings => "Settings",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Play => "Local hotseat and missions",
            Self::Multiplayer => "Host or join a game",
            Self::Library => "Teams, schemes, terrain and sound banks",
            Self::Settings => "Game-data folder, display and accessibility",
        }
    }
}

/// Unconditional ordering, independent of assets and network availability.
pub const HOME_DESTINATIONS: [Destination; 4] = [
    Destination::Play,
    Destination::Multiplayer,
    Destination::Library,
    Destination::Settings,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Play,
    Setup,
    ScenePreview,
    Match,
    Results,
    Multiplayer,
    Library,
    ResourceViewer,
    Settings,
    Editor(EditorKind),
    LibraryFeature(EditorKind),
}

/// Original initialized byte or an explicit accepted GAME configuration byte.
/// Neither case performs an inferred terrain/service lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrictionSource {
    FrontendInitialization,
    ImportedSetup,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedOptionProjection {
    source_id: ProfileId,
    default_friction_byte: u8,
    friction_source: FrictionSource,
    projection: OptionProjection,
}

impl RetainedOptionProjection {
    pub fn source_id(&self) -> ProfileId {
        self.source_id
    }
    pub fn default_friction_byte(&self) -> u8 {
        self.default_friction_byte
    }
    pub fn friction_source(&self) -> FrictionSource {
        self.friction_source
    }
    pub fn projection(&self) -> &OptionProjection {
        &self.projection
    }
}

/// Immutable setup effect plan with exact retained source identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedSetupEffects {
    pub options_source: ProfileId,
    pub weapons_source: ProfileId,
    pub unlimited_profile: bool,
    pub effects: SupportedSetupEffects,
}

/// One immutable imported weapon owner; raw source remains independently retained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedWeaponConfiguration {
    source_id: ProfileId,
    projection: WeaponProjection,
    settings: Result<GameWeaponSettings, GameWeaponSettingsError>,
}
impl RetainedWeaponConfiguration {
    pub fn source_id(&self) -> ProfileId {
        self.source_id
    }
    pub fn projection(&self) -> &WeaponProjection {
        &self.projection
    }
    pub fn settings(&self) -> Result<&GameWeaponSettings, &GameWeaponSettingsError> {
        self.settings.as_ref()
    }
}

/// UI draft text is retained in memory; only valid seed edits enter AppState.
#[derive(Clone)]
pub struct Shell {
    app: AppState,
    view: View,
    seed_text: String,
    notes: String,
    error: Option<String>,
    return_focus: Destination,
    options: Option<ImportedOptions>,
    option_projection: Option<RetainedOptionProjection>,
    retained_friction_byte: u8,
    imported_scene_detail: Option<u8>,
    /// The saved Video detail, standing in for the original VideoSetting.
    video_setting: u8,
    existing_inventories: [[u8; 49]; 6],
    friction_source: FrictionSource,
    teams: Option<TeamImport>,
    team_selectors: [i32; 6],
    weapons: Option<OwnedWeaponScheme>,
    weapon_configuration: Option<RetainedWeaponConfiguration>,
    next_content_id: u64,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            app: AppState::new(MatchDraft::default()).expect("empty draft is valid"),
            view: View::Home,
            seed_text: String::new(),
            notes: String::new(),
            error: None,
            return_focus: Destination::Play,
            options: None,
            option_projection: None,
            retained_friction_byte: 96,
            imported_scene_detail: None,
            video_setting: 3,
            existing_inventories: [[0; 49]; 6],
            friction_source: FrictionSource::FrontendInitialization,
            teams: None,
            team_selectors: [-1; 6],
            weapons: None,
            weapon_configuration: None,
            next_content_id: 1,
        }
    }
}

impl Shell {
    /// Compare retained Start inputs while a background proposal is pending.
    /// Presentation notes/focus are irrelevant; seed edits, rules, roster,
    /// imported baseline inventory and scene provenance must still agree.
    pub(crate) fn same_match_inputs(&self, other: &Self) -> bool {
        self.app.draft() == other.app.draft()
            && self.seed_text == other.seed_text
            && self.options.as_ref().map(|value| value.raw_bytes())
                == other.options.as_ref().map(|value| value.raw_bytes())
            && self.weapons.as_ref().map(|value| value.raw_bytes())
                == other.weapons.as_ref().map(|value| value.raw_bytes())
            && self.teams.as_ref().map(|value| value.raw_bytes())
                == other.teams.as_ref().map(|value| value.raw_bytes())
            && self.team_selectors == other.team_selectors
            && self.retained_friction_byte == other.retained_friction_byte
            && self.friction_source == other.friction_source
            && self.imported_scene_detail == other.imported_scene_detail
            && self.video_setting == other.video_setting
            && self.existing_inventories == other.existing_inventories
    }

    ///Supplied checked GAMEccf, copied by4403e0 to live9db7/shared8fb8.
    ///This preserves import provenance separately from the proved fresh
    ///frontend fallback. Failed GAME reconciliation cannot replace it.
    pub(crate) fn imported_scene_detail_byte(&self) -> Option<u8> {
        self.imported_scene_detail
    }

    ///Actual normal frontend source when no applied GAME supplies its byte.
    ///42bb04 calls4deea6("Worms2", "VideoSetting",3); the captured getter
    ///and exact import cells bind RegQueryValueExA/GetPrivateProfileIntA.
    ///Their missing-setting fallback reaches the caller's AL store unchanged.
    ///The saved Video detail is that VideoSetting (3 when never saved), so
    ///debris advances at the same detail it is drawn at. An applied checked
    ///GAME still takes precedence, with no clamping or OPT alias.
    pub(crate) fn scene_detail_byte(&self) -> u8 {
        self.imported_scene_detail_byte()
            .unwrap_or(self.video_setting)
    }

    pub(crate) fn set_video_setting(&mut self, detail: u8) {
        self.video_setting = detail;
    }

    pub fn imported_options(&self) -> Option<&ImportedOptions> {
        self.options.as_ref()
    }
    pub fn option_projection(&self) -> Option<&RetainedOptionProjection> {
        self.option_projection.as_ref()
    }
    /// Construct one plan from retained inputs, never re-stock a previous plan.
    /// The caller resolves the original special-name provider independently;
    /// ordinary Setup inspection supplies false, without claiming that provider.
    pub fn setup_effects(
        &self,
        unlimited_profile: bool,
    ) -> Result<Option<RetainedSetupEffects>, String> {
        let (Some(options), Some(weapons), Some(projection), Some(weapons_source)) = (
            self.options.as_ref(),
            self.weapons.as_ref(),
            self.option_projection.as_ref(),
            self.app.draft().weapons,
        ) else {
            return Ok(None);
        };
        let rules = options.validated().string_err()?;
        let replenishment = w2_formats::weapon_dispatch::frontend_replenishment(
            weapons.as_borrowed(),
            unlimited_profile,
        );
        let mut baseline = self.existing_inventories;
        //A completed round, not a previously merged preview, supplies the next
        //baseline. Back-to-Setup/new-series inspection keeps the imported GAME
        //baseline. A failed factory/continuation cannot install either output.
        if matches!(self.view, View::Results | View::Match)
            && let Some(series) = self.app.round_series()
            && self
                .app
                .session()
                .is_some_and(|session| session.id() == series.current_session())
            && let Some(completed) = series.rounds().last()
            && let Some(inventories) = completed.inventories()
        {
            let prior = completed.session().draft();
            let current = self.app.draft();
            if prior.teams == current.teams
                && prior.options == current.options
                && prior.weapons == current.weapons
                && prior.terrain == current.terrain
            {
                let selected = self
                    .teams
                    .as_ref()
                    .ok_or("The retained team pool is unavailable.")?
                    .selected(self.team_selectors)?;
                if selected.len() != current.teams.len() {
                    return Err("The retained team slots do not match the completed round.".into());
                }
                let slots = current
                    .teams
                    .iter()
                    .zip(selected)
                    .map(|(team, selected)| (team.team, selected.slot))
                    .collect::<Vec<_>>();
                baseline = w2_app::round_series::physical_inventory_baseline(
                    &baseline,
                    &slots,
                    inventories,
                )?;
            }
        }
        Ok(Some(RetainedSetupEffects {
            options_source: projection.source_id,
            weapons_source,
            unlimited_profile,
            effects: SupportedSetupEffects::from_rules(&rules, &baseline, &replenishment),
        }))
    }

    pub fn imported_teams(&self) -> Option<&TeamImport> {
        self.teams.as_ref()
    }
    pub fn team_selectors(&self) -> [i32; 6] {
        self.team_selectors
    }
    pub fn imported_weapons(&self) -> Option<&OwnedWeaponScheme> {
        self.weapons.as_ref()
    }

    pub fn weapon_configuration(&self) -> Option<&RetainedWeaponConfiguration> {
        self.weapon_configuration.as_ref()
    }

    fn require_setup_import(&self) -> Result<(), String> {
        if self.view != View::Setup {
            return Err(
                "Open local hotseat setup to import selections. Previous setup retained."
                    .to_owned(),
            );
        }
        Ok(())
    }

    pub fn import_options(&mut self, imported: ImportedOptions) -> Result<(), String> {
        self.require_setup_import()?;
        let rules = imported.validated().string_err()?;
        let projection = RetainedOptionProjection {
            source_id: ProfileId(self.next_content_id),
            default_friction_byte: self.retained_friction_byte,
            friction_source: self.friction_source,
            projection: OptionProjection::from_rules(&rules, self.retained_friction_byte),
        };
        let next = self
            .next_content_id
            .checked_add(1)
            .ok_or_else(|| "Setup identity space is exhausted".to_owned())?;
        let mut draft = self.app.draft().clone();
        draft.options = Some(ProfileId(self.next_content_id));
        self.app.replace_draft(draft).string_err()?;
        self.options = Some(imported);
        self.option_projection = Some(projection);
        self.next_content_id = next;
        self.error = None;
        Ok(())
    }

    /// Replace the stored pool and the explicitly selected physical records in
    /// one transaction. Opaque app IDs identify retained imports, not ST1 words.
    pub fn import_teams(
        &mut self,
        imported: TeamImport,
        selectors: [i32; 6],
    ) -> Result<(), String> {
        self.require_setup_import()?;
        let selected = imported.selected(selectors)?;
        let next = self
            .next_content_id
            .checked_add(selected.len() as u64)
            .ok_or_else(|| "Setup identity space is exhausted".to_owned())?;
        let mut draft = self.app.draft().clone();
        draft.teams = selected
            .iter()
            .enumerate()
            .map(|(ordinal, _)| TeamSelection {
                team: TeamId(self.next_content_id + ordinal as u64),
                sound_bank: None,
            })
            .collect();
        self.app.replace_draft(draft).string_err()?;
        self.teams = Some(imported);
        self.team_selectors = selectors;
        self.next_content_id = next;
        self.error = None;
        Ok(())
    }

    pub fn select_imported_teams(&mut self, selectors: [i32; 6]) -> Result<(), String> {
        let imported = self
            .teams
            .clone()
            .ok_or_else(|| "Import a team pool first".to_owned())?;
        self.import_teams(imported, selectors)
    }

    pub fn import_weapons(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.require_setup_import()?;
        let imported = OwnedWeaponScheme::parse(bytes).string_err()?;
        let projection = WeaponProjection::from_scheme(imported.as_borrowed());
        let settings = GameWeaponSettings::from_projection(&projection);
        let configuration = RetainedWeaponConfiguration {
            source_id: ProfileId(self.next_content_id),
            projection,
            settings,
        };
        let next = self
            .next_content_id
            .checked_add(1)
            .ok_or_else(|| "Setup identity space is exhausted".to_owned())?;
        let mut draft = self.app.draft().clone();
        draft.weapons = Some(ProfileId(self.next_content_id));
        self.app.replace_draft(draft).string_err()?;
        self.weapons = Some(imported);
        self.weapon_configuration = Some(configuration);
        self.next_content_id = next;
        self.error = None;
        Ok(())
    }

    /// Commit complete option bytes, projection and identity through a staged
    /// Shell. Any validation/editor failure leaves the caller entirely intact.
    pub fn apply_option_edits(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.view != View::Editor(EditorKind::Options)
            || self.app.screen() != Screen::Editor(EditorKind::Options)
        {
            return Err(
                "Open the Setup option editor before applying its configuration.".to_owned(),
            );
        }
        let imported = ImportedOptions::parse(bytes).string_err()?;
        let rules = imported.validated().string_err()?;
        let mut staged = self.clone();
        let projection = RetainedOptionProjection {
            source_id: ProfileId(staged.next_content_id),
            default_friction_byte: staged.retained_friction_byte,
            friction_source: staged.friction_source,
            projection: OptionProjection::from_rules(&rules, staged.retained_friction_byte),
        };
        let next = staged
            .next_content_id
            .checked_add(1)
            .ok_or_else(|| "Setup identity space is exhausted".to_owned())?;
        let mut draft = staged
            .app
            .editor_draft()
            .ok_or_else(|| "The Setup option editor is no longer open.".to_owned())?
            .clone();
        draft.options = Some(projection.source_id);
        staged.app.replace_editor_draft(draft).string_err()?;
        staged.app.commit_editor().string_err()?;
        staged.options = Some(imported);
        staged.option_projection = Some(projection);
        staged.next_content_id = next;
        staged.view = View::Setup;
        staged.error = if !staged.seed_text.trim().is_empty()
            && staged.seed_text.trim().parse::<u32>().is_err()
        {
            Some(SEED_ERROR.to_owned())
        } else {
            None
        };
        *self = staged;
        Ok(())
    }

    /// Commit the Setup editor's complete resource and draft identity together.
    /// Library editing remains independent of the selected match configuration.
    pub fn apply_weapon_edits(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.view != View::Editor(EditorKind::Weapons)
            || self.app.screen() != Screen::Editor(EditorKind::Weapons)
        {
            return Err(
                "Open the Setup weapon editor before applying its configuration.".to_owned(),
            );
        }
        let imported = OwnedWeaponScheme::parse(bytes).string_err()?;
        let projection = WeaponProjection::from_scheme(imported.as_borrowed());
        let configuration = RetainedWeaponConfiguration {
            source_id: ProfileId(self.next_content_id),
            settings: GameWeaponSettings::from_projection(&projection),
            projection,
        };
        let next = self
            .next_content_id
            .checked_add(1)
            .ok_or_else(|| "Setup identity space is exhausted".to_owned())?;
        let mut draft = self
            .app
            .editor_draft()
            .ok_or_else(|| "The Setup weapon editor is no longer open.".to_owned())?
            .clone();
        draft.weapons = Some(configuration.source_id);
        self.app.replace_editor_draft(draft).string_err()?;
        // replace_editor_draft succeeded with the checked editor still present;
        // closing it performs no fallible allocation or identity increment.
        self.app.commit_editor().string_err()?;
        self.weapons = Some(imported);
        self.weapon_configuration = Some(configuration);
        self.next_content_id = next;
        self.view = View::Setup;
        self.error =
            if !self.seed_text.trim().is_empty() && self.seed_text.trim().parse::<u32>().is_err() {
                Some(SEED_ERROR.to_owned())
            } else {
                None
            };
        Ok(())
    }

    /// Apply the Teams editor through the same retained pool used by normal
    /// Start. Validate every selector/name before changing either draft owner.
    pub fn apply_team_edits(&mut self, bytes: &[u8], selectors: [i32; 6]) -> Result<(), String> {
        if self.view != View::Editor(EditorKind::Teams)
            || self.app.screen() != Screen::Editor(EditorKind::Teams)
        {
            return Err("Open the Setup team editor before applying team selections.".to_owned());
        }
        let imported = TeamImport::from_bytes(bytes)?;
        let selected = imported.selected(selectors)?;
        let next = self
            .next_content_id
            .checked_add(selected.len() as u64)
            .ok_or("Setup identity space is exhausted")?;
        let mut draft = self
            .app
            .editor_draft()
            .ok_or("The Setup team editor is no longer open.")?
            .clone();
        draft.teams = selected
            .iter()
            .enumerate()
            .map(|(ordinal, _)| TeamSelection {
                team: TeamId(self.next_content_id + ordinal as u64),
                sound_bank: None,
            })
            .collect();
        self.app.replace_editor_draft(draft).string_err()?;
        self.app.commit_editor().string_err()?;
        self.teams = Some(imported);
        self.team_selectors = selectors;
        self.next_content_id = next;
        self.view = View::Setup;
        self.error =
            if !self.seed_text.trim().is_empty() && self.seed_text.trim().parse::<u32>().is_err() {
                Some(SEED_ERROR.to_owned())
            } else {
                None
            };
        Ok(())
    }

    /// The desktop validates complete terrain bytes before committing this
    /// reference. Library-only editing never writes a Setup draft.
    pub fn apply_terrain_edits(&mut self) -> Result<(), String> {
        if self.view != View::Editor(EditorKind::Terrain)
            || self.app.screen() != Screen::Editor(EditorKind::Terrain)
        {
            return Err("Open the Setup terrain editor before applying a landscape.".to_owned());
        }
        let next = self
            .next_content_id
            .checked_add(1)
            .ok_or("Setup identity space is exhausted")?;
        let mut draft = self
            .app
            .editor_draft()
            .ok_or("The Setup terrain editor is no longer open.")?
            .clone();
        draft.terrain = Some(w2_app::ResourceId(self.next_content_id));
        self.app.replace_editor_draft(draft).string_err()?;
        self.app.commit_editor().string_err()?;
        self.next_content_id = next;
        self.view = View::Setup;
        self.error =
            if !self.seed_text.trim().is_empty() && self.seed_text.trim().parse::<u32>().is_err() {
                Some(SEED_ERROR.to_owned())
            } else {
                None
            };
        Ok(())
    }

    /// GAME seed and, when a pool is retained, its proved selected identities
    /// commit together. A failed reconciliation changes neither field.
    pub fn import_game_choices(&mut self, game: &[u8]) -> Result<(), String> {
        self.require_setup_import()?;
        let record = w2_formats::game_config::GameConfigRecord::parse(game).string_err()?;
        let seed = record.seed_word();
        let retained_friction_byte = record.raw_bytes()[0xa9c];
        let imported_scene_detail = record.raw_bytes()[0xccf];
        let mut existing_inventories = [[0; 49]; 6];
        for (slot, inventory) in existing_inventories.iter_mut().enumerate() {
            let start = 0x47b + slot * 0x108;
            inventory.copy_from_slice(&record.raw_bytes()[start..start + 49]);
        }
        let projection = match (self.options.as_ref(), self.option_projection.as_ref()) {
            (Some(imported), Some(previous)) => {
                let rules = imported.validated().string_err()?;
                Some(RetainedOptionProjection {
                    source_id: previous.source_id,
                    default_friction_byte: retained_friction_byte,
                    friction_source: FrictionSource::ImportedSetup,
                    projection: OptionProjection::from_rules(&rules, retained_friction_byte),
                })
            }
            _ => None,
        };
        let mut draft = self.app.draft().clone();
        let mut next = self.next_content_id;
        let selectors = if let Some(pool) = self.teams.as_ref() {
            let selectors = pool.selectors_for_game(game)?;
            let selected = pool.selected(selectors)?;
            next = next
                .checked_add(selected.len() as u64)
                .ok_or_else(|| "Setup identity space is exhausted".to_owned())?;
            draft.teams = selected
                .iter()
                .enumerate()
                .map(|(ordinal, _)| TeamSelection {
                    team: TeamId(self.next_content_id + ordinal as u64),
                    sound_bank: None,
                })
                .collect();
            Some(selectors)
        } else {
            None
        };
        draft.seed = Some(seed);
        self.app.replace_draft(draft).string_err()?;
        if let Some(selectors) = selectors {
            self.team_selectors = selectors;
        }
        self.next_content_id = next;
        self.retained_friction_byte = retained_friction_byte;
        self.imported_scene_detail = Some(imported_scene_detail);
        self.existing_inventories = existing_inventories;
        self.friction_source = FrictionSource::ImportedSetup;
        self.option_projection = projection;
        self.seed_text = seed.to_string();
        self.error = None;
        Ok(())
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn app(&self) -> &AppState {
        &self.app
    }

    pub fn seed_text(&self) -> &str {
        &self.seed_text
    }

    pub fn notes(&self) -> &str {
        &self.notes
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn return_focus(&self) -> Destination {
        self.return_focus
    }

    pub fn enter(&mut self, destination: Destination) -> Result<(), AppError> {
        if self.view != View::Home {
            return Err(AppError::InvalidTransition {
                screen: self.app.screen(),
                operation: "shell home destination",
            });
        }
        self.view = match destination {
            Destination::Play => View::Play,
            Destination::Multiplayer => {
                self.app.activate_home(HomeAction::Multiplayer)?;
                View::Multiplayer
            }
            Destination::Library => View::Library,
            Destination::Settings => View::Settings,
        };
        self.return_focus = destination;
        self.error = None;
        Ok(())
    }

    /// Restore temporary mission selections after returning to idle Setup.
    /// Retain the current application/session allocator and all consumed content
    /// IDs; a saved input snapshot cannot rewind a completed match identity.
    pub fn restore_setup_inputs(&mut self, snapshot: &Self) -> Result<(), String> {
        if self.view != View::Setup || self.app.screen() != Screen::Setup {
            return Err("Return to Setup before restoring previous selections.".to_owned());
        }
        let mut application = self.app.clone();
        application
            .replace_draft(snapshot.app.draft().clone())
            .string_err()?;
        let mut next = snapshot.clone();
        next.app = application;
        next.view = View::Setup;
        next.next_content_id = self.next_content_id.max(snapshot.next_content_id);
        *self = next;
        Ok(())
    }

    /// Restore the complete Home frontend after an automatic demonstration,
    /// preserving both application IDs and consumed imported-content IDs.
    pub fn restore_frontend_snapshot(&mut self, snapshot: &Self) -> Result<(), String> {
        if self.view != View::Setup || snapshot.view != View::Home {
            return Err("Return to Setup before restoring the Home frontend.".to_owned());
        }
        let mut app = self.app.clone();
        app.restore_frontend_snapshot(&snapshot.app).string_err()?;
        let mut next = snapshot.clone();
        next.app = app;
        next.next_content_id = self.next_content_id.max(snapshot.next_content_id);
        *self = next;
        Ok(())
    }

    pub fn hotseat(&mut self) -> Result<(), AppError> {
        if self.view != View::Play {
            return Err(AppError::InvalidTransition {
                screen: self.app.screen(),
                operation: "shell local hotseat",
            });
        }
        self.app.activate_home(HomeAction::LocalHotseat)?;
        self.view = View::Setup;
        let seed_text = self.seed_text.clone();
        let _ = self.edit_seed(&seed_text);
        Ok(())
    }

    /// Freeze only after the runtime caller has validated and prepared the draft.
    pub fn start_match(&mut self, accepted: ValidationAcceptance) -> Result<FrozenSession, String> {
        if self.view != View::Setup {
            return Err("Open local hotseat setup to start a match.".to_owned());
        }
        // Invalid seed text must not silently start with the last accepted seed.
        self.edit_seed(&self.seed_text.clone())?;
        let session = self.app.start_match(accepted).string_err()?.clone();
        self.view = View::Match;
        Ok(session)
    }

    #[cfg(test)]
    pub fn finish_match(&mut self, id: SessionId, result: MatchResult) -> Result<(), AppError> {
        self.app.finish_match(id, result)?;
        self.view = View::Results;
        Ok(())
    }

    pub fn finish_round(
        &mut self,
        id: SessionId,
        result: MatchResult,
        outcome: w2_app::round_series::RoundOutcome,
    ) -> Result<(), AppError> {
        self.app.finish_round(id, result, outcome)?;
        self.view = View::Results;
        Ok(())
    }

    pub fn finish_round_observed(
        &mut self,
        id: SessionId,
        result: MatchResult,
        outcome: w2_app::round_series::RoundOutcome,
        observation: w2_app::round_series::TerminalRoundObservation<'_>,
    ) -> Result<(), AppError> {
        self.app
            .finish_round_observed(id, result, outcome, observation)?;
        self.view = View::Results;
        Ok(())
    }

    pub fn finish_round_report(
        &mut self,
        id: SessionId,
        result: MatchResult,
        outcome: w2_app::round_series::RoundOutcome,
        observation: w2_app::round_series::TerminalRoundObservation<'_>,
        report: Option<&w2_app::round_series::results::RoundReport>,
    ) -> Result<(), AppError> {
        self.app
            .finish_round_report(id, result, outcome, observation, report)?;
        self.view = View::Results;
        Ok(())
    }

    /// Atomic round continuation; failed validation keeps Results and history.
    pub fn continue_round(
        &mut self,
        choice: RematchSeed,
        accepted: ValidationAcceptance,
    ) -> Result<FrozenSession, AppError> {
        if self.view != View::Results {
            return Err(AppError::InvalidTransition {
                screen: self.app.screen(),
                operation: "shell continue round",
            });
        }
        let session = self.app.continue_round(choice, accepted)?.clone();
        self.seed_text = session.seed().value.to_string();
        self.view = View::Match;
        Ok(session)
    }

    /// Inspect retained scene resources without starting or freezing a match.
    pub fn open_scene_preview(&mut self) -> Result<(), AppError> {
        if self.view != View::Setup {
            return Err(AppError::InvalidTransition {
                screen: self.app.screen(),
                operation: "shell scene preview",
            });
        }
        self.view = View::ScenePreview;
        self.error = None;
        Ok(())
    }

    /// Invalid input preserves the last valid AppState seed and the entered text.
    pub fn edit_seed(&mut self, text: &str) -> Result<(), String> {
        if self.view != View::Setup {
            return Err("Open local hotseat setup to edit its seed.".to_owned());
        }
        self.seed_text = text.chars().take(32).collect();
        let seed = if self.seed_text.trim().is_empty() {
            None
        } else {
            match self.seed_text.trim().parse::<u32>() {
                Ok(value) => Some(value),
                Err(_) => {
                    self.error = Some(SEED_ERROR.to_owned());
                    return Err(SEED_ERROR.to_owned());
                }
            }
        };
        let mut draft = self.app.draft().clone();
        draft.seed = seed;
        self.app.replace_draft(draft).string_err()?;
        self.error = None;
        Ok(())
    }

    pub fn edit_notes(&mut self, text: &str) {
        if self.view == View::Setup {
            self.notes = text.chars().take(MAX_NOTE_CHARS).collect();
        }
    }

    pub fn open_editor(&mut self, kind: EditorKind) -> Result<(), AppError> {
        match self.view {
            View::Setup => {
                self.app.open_editor(kind)?;
                self.view = View::Editor(kind);
            }
            View::Library => self.view = View::LibraryFeature(kind),
            _ => {
                return Err(AppError::InvalidTransition {
                    screen: self.app.screen(),
                    operation: "shell resource editor",
                });
            }
        }
        self.error = None;
        Ok(())
    }

    pub fn open_resource_viewer(&mut self) -> Result<(), AppError> {
        if self.view != View::Library {
            return Err(AppError::InvalidTransition {
                screen: self.app.screen(),
                operation: "shell resource viewer",
            });
        }
        self.view = View::ResourceViewer;
        self.error = None;
        Ok(())
    }

    pub fn back(&mut self) -> Result<(), AppError> {
        match self.view {
            View::Home => {
                return Err(AppError::InvalidTransition {
                    screen: Screen::Home,
                    operation: "shell back",
                });
            }
            View::Setup => {
                self.app.back()?;
                self.view = View::Play;
            }
            View::Multiplayer => {
                self.app.back()?;
                self.view = View::Home;
            }
            View::Editor(_) => {
                self.app.back()?;
                self.view = View::Setup;
            }
            View::LibraryFeature(_) => self.view = View::Library,
            View::ScenePreview => self.view = View::Setup,
            View::Match | View::Results => {
                self.app.back()?;
                self.view = View::Setup;
            }
            View::ResourceViewer => self.view = View::Library,
            View::Play | View::Library | View::Settings => self.view = View::Home,
        }
        self.error = if self.view == View::Setup
            && !self.seed_text.trim().is_empty()
            && self.seed_text.trim().parse::<u32>().is_err()
        {
            Some(SEED_ERROR.to_owned())
        } else {
            None
        };
        Ok(())
    }
}

pub fn editor_label(kind: EditorKind) -> &'static str {
    match kind {
        EditorKind::Teams => "Teams",
        EditorKind::Options => "Options schemes",
        EditorKind::Weapons => "Weapon schemes",
        EditorKind::Terrain => "Terrain",
        EditorKind::SoundBanks => "Sound banks",
    }
}
