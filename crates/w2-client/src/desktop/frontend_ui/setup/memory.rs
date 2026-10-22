//! The battle setup remembered between launches: the teams in the roster,
//! worms per team, wins needed, the chosen option and weapon schemes (with
//! any rule edits) and the generated landscape.
//!
//! The original Setup forgets these when the program closes. Here they are
//! saved automatically whenever they change on either Setup frontend, to a
//! small record in the user settings folder (never the game-data folder),
//! and restored the first time Setup opens after a launch. Schemes are kept
//! as their bytes, so an edited scheme returns as "Custom" and a game file
//! returns under its own name.
use super::*;
use crate::preview_preferences::settings_file::{TextFile, TextRecord};
use crate::terrain_editor::TerrainSettings;
use w2_formats::option_rules::ImportedOptions;
use w2_terrain::TerrainKind;

const PREFIX: &str = "opencan-play-setup\nversion=1\n";
const MAX_BYTES: usize = 32 * 1024;
const RECORD: TextRecord = TextRecord {
    file_name: "play-setup-v1.conf",
    magic: "opencan-play-setup",
    max_bytes: MAX_BYTES,
    label: "Battle setup",
    noun: "record",
};
/// Option schemes are at most 4 KiB; weapon schemes are 5,344 bytes.
const MAX_SCHEME_BYTES: usize = 8 * 1024;

/// A chosen scheme: its bytes, and the game file they came from unless
/// they were edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct SavedScheme {
    pub file: Option<String>,
    pub bytes: Vec<u8>,
}

/// A generated landscape: its generator settings and type preference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct SavedTerrain {
    pub settings: TerrainSettings,
    pub preference: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct PlaySetup {
    /// Team-library identities, in slot order.
    pub teams: Vec<u64>,
    pub worms: [u8; 6],
    pub wins: u8,
    pub options: Option<SavedScheme>,
    pub weapons: Option<SavedScheme>,
    pub terrain: Option<SavedTerrain>,
}

impl PlaySetup {
    fn scheme_mut(&mut self, kind: SchemeKind) -> &mut Option<SavedScheme> {
        match kind {
            SchemeKind::Options => &mut self.options,
            SchemeKind::Weapons => &mut self.weapons,
        }
    }
}

#[derive(Debug, Clone)]
pub(in crate::desktop) struct PlaySetupStore {
    file: TextFile,
}

impl PlaySetupStore {
    pub fn new(directory: PathBuf) -> Result<Self, String> {
        TextFile::new(directory, &RECORD).map(|file| Self { file })
    }

    pub fn directory(&self) -> &Path {
        self.file.directory()
    }

    /// Missing storage is `None`; a malformed record is refused intact.
    pub fn load(&self) -> Result<Option<PlaySetup>, String> {
        self.file.load()?.map(|bytes| decode(&bytes)).transpose()
    }

    pub fn save(&self, setup: &PlaySetup) -> Result<(), String> {
        self.file.save(&encode(setup)?)
    }
}

/// What Setup remembers between launches, and its progress this run.
#[derive(Default)]
pub(in crate::desktop) struct PlayMemory {
    store: Option<PlaySetupStore>,
    /// Loaded at launch; applied once Setup's first team choice settles.
    pending: Option<PlaySetup>,
    /// Restoring is over (or there was nothing to restore): changes save.
    ready: bool,
    /// A remembered landscape still to regenerate.
    terrain: Option<SavedTerrain>,
    /// What the record holds now.
    saved: Option<PlaySetup>,
    /// Schemes applied in the Workshop, selected when Setup next opens.
    workshop: [Option<Vec<u8>>; 2],
}

fn scheme_index(kind: SchemeKind) -> usize {
    match kind {
        SchemeKind::Options => 0,
        SchemeKind::Weapons => 1,
    }
}

impl DesktopShell {
    /// Load the remembered setup at launch; it is applied when Setup opens.
    pub(in crate::desktop) fn configure_play_setup(
        &mut self,
        directory: Result<Option<PathBuf>, String>,
    ) {
        let loaded = directory.and_then(|directory| {
            let Some(directory) = directory else {
                return Ok(None);
            };
            let store = PlaySetupStore::new(directory)?;
            self.user_storage_allowed(store.directory())?;
            let loaded = store.load();
            self.menu_panel.setup.memory.store = Some(store);
            loaded
        });
        match loaded {
            Ok(setup) => {
                self.menu_panel.setup.memory.saved = setup.clone();
                self.menu_panel.setup.memory.pending = setup;
            }
            Err(error) => {
                self.menu_panel.setup.message =
                    format!("Your last battle setup was not loaded: {error}")
            }
        }
    }

    /// Every Setup frame, either frontend: restore the remembered setup once
    /// Setup's own defaults are in place, select Workshop schemes, then save
    /// whatever changed.
    pub(in crate::desktop) fn maintain_play_setup(&mut self) {
        if self.shell.view() != View::Setup || self.worker.busy() {
            return;
        }
        if !self.menu_panel.setup.memory.ready {
            if !self.setup_teams_settled() {
                return;
            }
            self.menu_panel.setup.memory.ready = true;
            if let Some(setup) = self.menu_panel.setup.memory.pending.take() {
                self.restore_play_setup(&setup);
            }
        }
        for kind in [SchemeKind::Options, SchemeKind::Weapons] {
            if let Some(bytes) = self.menu_panel.setup.memory.workshop[scheme_index(kind)].take()
                && let Err(error) = self.select_saved_scheme(kind, None, &bytes)
            {
                self.menu_panel.setup.message =
                    format!("The Workshop scheme could not be selected: {error}");
            }
        }
        if self.menu_panel.setup.memory.terrain.is_some() && self.setup_terrain_memory_idle() {
            let terrain = self
                .menu_panel
                .setup
                .memory
                .terrain
                .take()
                .expect("checked");
            // A landscape chosen meanwhile wins over the remembered one.
            if self.setup_terrain_memory().is_none() {
                match self.restore_setup_terrain(terrain.settings, terrain.preference) {
                    Ok(()) => self.modern_setup_terrain_started(),
                    Err(error) => {
                        self.menu_panel.setup.message =
                            format!("Your last landscape could not be prepared: {error}")
                    }
                }
            }
        }
        self.remember_play_setup();
    }

    /// Save the setup if it changed since the last save. A failed save is
    /// reported once and tried again at the next change.
    pub(in crate::desktop) fn remember_play_setup(&mut self) {
        let memory = &self.menu_panel.setup.memory;
        if !memory.ready || memory.store.is_none() || self.shell.view() != View::Setup {
            return;
        }
        let setup = self.play_setup_snapshot();
        if self.menu_panel.setup.memory.saved.as_ref() == Some(&setup) {
            return;
        }
        if let Err(error) = self.write_play_setup(&setup) {
            self.menu_panel.setup.message =
                format!("Setup applies for this run; not saved: {error}");
        }
        self.menu_panel.setup.memory.saved = Some(setup);
    }

    fn write_play_setup(&self, setup: &PlaySetup) -> Result<(), String> {
        let store = self
            .menu_panel
            .setup
            .memory
            .store
            .as_ref()
            .ok_or("user storage is unavailable")?;
        self.user_storage_allowed(store.directory())?;
        store.save(setup)
    }

    /// Setup as it stands, in the record's terms.
    pub(in crate::desktop) fn play_setup_snapshot(&self) -> PlaySetup {
        let setup = &self.menu_panel.setup;
        let draft = self.shell.app().draft();
        let file = |selection: &Option<(ProfileId, String)>, current: Option<ProfileId>| {
            selection
                .as_ref()
                .filter(|(id, _)| Some(*id) == current)
                .map(|(_, path)| path.clone())
        };
        let terrain = match self.setup_terrain_memory() {
            Some(Some((settings, preference))) => Some(SavedTerrain {
                settings,
                preference,
            }),
            // Drawn or imported: nothing to regenerate next time.
            Some(None) => None,
            // Still the game's own landscape (or the remembered one is
            // being prepared): keep what was remembered.
            None => setup
                .memory
                .saved
                .as_ref()
                .and_then(|saved| saved.terrain.clone()),
        };
        // Without the library (Setup kept teams from elsewhere), keep the
        // remembered roster rather than forgetting it.
        let teams = if self.setup_team_library_loaded() {
            self.setup_team_ids()
        } else {
            setup
                .memory
                .saved
                .as_ref()
                .map(|saved| saved.teams.clone())
                .unwrap_or_default()
        };
        PlaySetup {
            teams,
            worms: self.hotseat_options.worms_per_team,
            wins: self.hotseat.victory_target.get(),
            options: self.shell.imported_options().map(|options| SavedScheme {
                file: file(&setup.options, draft.options),
                bytes: options.raw_bytes().to_vec(),
            }),
            weapons: self.shell.imported_weapons().map(|weapons| SavedScheme {
                file: file(&setup.weapons, draft.weapons),
                bytes: weapons.raw_bytes().to_vec(),
            }),
            terrain,
        }
    }

    fn restore_play_setup(&mut self, setup: &PlaySetup) {
        let mut problems = Vec::new();
        for (kind, scheme) in [
            (SchemeKind::Options, &setup.options),
            (SchemeKind::Weapons, &setup.weapons),
        ] {
            if let Some(scheme) = scheme
                && let Err(error) =
                    self.select_saved_scheme(kind, scheme.file.clone(), &scheme.bytes)
            {
                problems.push(error);
            }
        }
        if !setup.teams.is_empty() && self.setup_team_library_loaded() {
            match self.select_setup_team_ids(&setup.teams) {
                Ok(0) => problems.push("its teams are no longer in your library".to_owned()),
                Ok(_) => {}
                Err(error) => problems.push(error),
            }
        }
        let teams = self.shell.app().draft().teams.len();
        let maximum = [8, 6, 4, 3, 3][teams.clamp(2, 6) - 2];
        self.hotseat_options.worms_per_team = core::array::from_fn(|slot| {
            if slot >= teams {
                return 0;
            }
            let worms = match setup.worms[slot] {
                0 => setup.worms[0],
                worms => worms,
            };
            worms.clamp(1, maximum)
        });
        self.modern_set_victories(setup.wins);
        self.menu_panel.setup.memory.terrain = setup.terrain.clone();
        self.team_choices = self.shell.team_selectors();
        if !problems.is_empty() {
            self.menu_panel.setup.message = format!(
                "Part of your last battle setup was not restored: {}.",
                problems.join("; ")
            );
        }
    }

    /// Select scheme `bytes` for the next battle, under `file`'s name, or as
    /// "Custom" without one.
    fn select_saved_scheme(
        &mut self,
        kind: SchemeKind,
        file: Option<String>,
        bytes: &[u8],
    ) -> Result<(), String> {
        match kind {
            SchemeKind::Options => {
                let imported = ImportedOptions::parse(bytes).map_err(|error| error.to_string())?;
                self.shell.import_options(imported)?;
                let id = self.shell.app().draft().options;
                self.menu_panel.setup.options = id.zip(file.clone());
                if let Some(file) = file {
                    self.options_path = file;
                }
                self.options_summary = "Your last option scheme is selected.".to_owned();
            }
            SchemeKind::Weapons => {
                self.shell.import_weapons(bytes)?;
                let id = self.shell.app().draft().weapons;
                self.menu_panel.setup.weapons = id.zip(file.clone());
                if let Some(file) = file {
                    self.weapon_path = file;
                }
                self.weapon_editor = WeaponEditor::from_bytes(bytes).ok().map(Box::new);
                self.weapon_summary = "Your last weapon scheme is selected.".to_owned();
            }
        }
        Ok(())
    }

    /// A scheme applied in the Workshop becomes the next battle's scheme
    /// ("Custom" on the Play screen), and is remembered at once.
    pub(in crate::desktop) fn choose_workshop_scheme(&mut self, kind: SchemeKind, bytes: Vec<u8>) {
        let memory = &mut self.menu_panel.setup.memory;
        memory.workshop[scheme_index(kind)] = Some(bytes.clone());
        if memory.store.is_none() {
            return;
        }
        let base = if memory.ready {
            memory.saved.clone()
        } else {
            memory.pending.clone()
        };
        let mut next = base.unwrap_or_else(|| PlaySetup {
            teams: Vec::new(),
            worms: self.hotseat_options.worms_per_team,
            wins: self.hotseat.victory_target.get(),
            options: None,
            weapons: None,
            terrain: None,
        });
        *next.scheme_mut(kind) = Some(SavedScheme { file: None, bytes });
        let result = self.write_play_setup(&next);
        let memory = &mut self.menu_panel.setup.memory;
        if memory.ready {
            memory.saved = Some(next);
        } else {
            memory.pending = Some(next);
        }
        if let Err(error) = result {
            self.data_message = format!("Selected for this run; not saved: {error}");
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    let invalid = || "Battle setup holds an invalid scheme.".to_owned();
    if !text.len().is_multiple_of(2) || text.len() > 2 * MAX_SCHEME_BYTES {
        return Err(invalid());
    }
    (0..text.len())
        .step_by(2)
        .map(|at| {
            text.get(at..at + 2)
                .filter(|pair| {
                    pair.bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
                })
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(invalid)
        })
        .collect()
}

fn checked_path(path: &str) -> Result<(), String> {
    if path.is_empty()
        || path.len() > 255
        || path.contains(['\n', '\r', ','])
        || w2_assets::AssetPath::parse(path).is_err()
    {
        return Err("Battle setup holds an invalid file name.".to_owned());
    }
    Ok(())
}

fn encode(setup: &PlaySetup) -> Result<Vec<u8>, String> {
    if setup.teams.len() > 6
        || setup.teams.contains(&0)
        || setup.worms.iter().any(|worms| *worms > 8)
        || w2_app::round_series::OriginalVictoryTarget::new(setup.wins).is_none()
    {
        return Err("Battle setup holds an invalid team choice.".to_owned());
    }
    let join = |values: &mut dyn Iterator<Item = String>| values.collect::<Vec<_>>().join(",");
    let mut text = format!(
        "{PREFIX}teams={}\nworms={}\nwins={}\n",
        join(&mut setup.teams.iter().map(u64::to_string)),
        join(&mut setup.worms.iter().map(u8::to_string)),
        setup.wins,
    );
    for (name, scheme) in [("options", &setup.options), ("weapons", &setup.weapons)] {
        let (file, bytes) = match scheme {
            Some(scheme) => {
                if scheme.bytes.is_empty() || scheme.bytes.len() > MAX_SCHEME_BYTES {
                    return Err("Battle setup holds an invalid scheme.".to_owned());
                }
                if let Some(file) = &scheme.file {
                    checked_path(file)?;
                }
                (scheme.file.as_deref().unwrap_or(""), hex(&scheme.bytes))
            }
            None => ("", String::new()),
        };
        text.push_str(&format!("{name}-file={file}\n{name}={bytes}\n"));
    }
    match &setup.terrain {
        Some(SavedTerrain {
            settings,
            preference,
        }) => {
            settings.validate()?;
            checked_path(&settings.theme)?;
            checked_path(&settings.water)?;
            if settings.use_drawing || preference.is_some_and(|value| value > 2) {
                return Err("Battle setup holds an invalid landscape.".to_owned());
            }
            text.push_str(&format!(
                "terrain={},{},{},{},{},{},{},{}\nterrain-theme={}\nterrain-water={}\n",
                settings.shape_seed,
                match settings.kind {
                    TerrainKind::Open => "open",
                    TerrainKind::Cavern => "cavern",
                },
                settings.decoration_seed,
                settings.object_amount,
                settings.roughness[0],
                settings.roughness[1],
                settings.border_scalar,
                preference.map_or_else(|| "-".to_owned(), |value| value.to_string()),
                settings.theme,
                settings.water,
            ));
        }
        None => text.push_str("terrain=\nterrain-theme=\nterrain-water=\n"),
    }
    if text.len() > MAX_BYTES {
        return Err("Battle setup exceeds its size limit.".to_owned());
    }
    Ok(text.into_bytes())
}

fn decode(bytes: &[u8]) -> Result<PlaySetup, String> {
    if bytes.len() > MAX_BYTES {
        return Err("Battle setup exceeds its size limit.".to_owned());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Battle setup is not UTF-8.")?;
    let fields = text
        .strip_prefix(PREFIX)
        .ok_or("Battle setup has an invalid version or record layout.")?;
    let mut values = fields.lines().map(|line| line.split_once('='));
    let mut field = |name: &str| -> Result<String, String> {
        match values.next() {
            Some(Some((key, value))) if key == name => Ok(value.to_owned()),
            _ => Err(format!("Battle setup lacks {name}.")),
        }
    };
    let invalid = |what: &str| format!("Battle setup holds an invalid {what}.");
    let list = |value: &str| -> Vec<String> {
        if value.is_empty() {
            Vec::new()
        } else {
            value.split(',').map(str::to_owned).collect()
        }
    };
    let teams = list(&field("teams")?)
        .iter()
        .map(|id| id.parse::<u64>().map_err(|_| invalid("team")))
        .collect::<Result<Vec<_>, _>>()?;
    let worms: [u8; 6] = list(&field("worms")?)
        .iter()
        .map(|count| count.parse::<u8>().map_err(|_| invalid("worm count")))
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| invalid("worm count"))?;
    let wins = field("wins")?.parse().map_err(|_| invalid("win count"))?;
    let mut scheme = |name: &str| -> Result<Option<SavedScheme>, String> {
        let file = field(&format!("{name}-file"))?;
        let bytes = unhex(&field(name)?)?;
        Ok((!bytes.is_empty()).then(|| SavedScheme {
            file: (!file.is_empty()).then_some(file),
            bytes,
        }))
    };
    let options = scheme("options")?;
    let weapons = scheme("weapons")?;
    let terrain = field("terrain")?;
    let theme = field("terrain-theme")?;
    let water = field("terrain-water")?;
    let terrain = if terrain.is_empty() {
        None
    } else {
        let parts = list(&terrain);
        let [
            shape,
            kind,
            decoration,
            amount,
            rough0,
            rough1,
            border,
            preference,
        ] = <[String; 8]>::try_from(parts).map_err(|_| invalid("landscape"))?;
        let number = |value: &str| value.parse::<u32>().map_err(|_| invalid("landscape"));
        let small = |value: &str| value.parse::<u8>().map_err(|_| invalid("landscape"));
        Some(SavedTerrain {
            settings: TerrainSettings {
                shape_seed: number(&shape)?,
                kind: match kind.as_str() {
                    "open" => TerrainKind::Open,
                    "cavern" => TerrainKind::Cavern,
                    _ => return Err(invalid("landscape")),
                },
                decoration_seed: number(&decoration)?,
                object_amount: small(&amount)?,
                roughness: [small(&rough0)?, small(&rough1)?],
                border_scalar: number(&border)?,
                use_drawing: false,
                theme,
                water,
            },
            preference: match preference.as_str() {
                "-" => None,
                value => Some(small(value)?),
            },
        })
    };
    let setup = PlaySetup {
        teams,
        worms,
        wins,
        options,
        weapons,
        terrain,
    };
    // Re-encoding rejects extra fields, whitespace and noncanonical numbers.
    if encode(&setup)? != bytes {
        return Err("Battle setup has a noncanonical record layout.".to_owned());
    }
    Ok(setup)
}

#[cfg(test)]
mod tests;
