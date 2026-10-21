//! The host's Setup as one transferable, credential-free payload.
//!
//! Every peer — the host included — rebuilds a fresh Shell from this payload in
//! one fixed import order, so content identities, checked setup and the match
//! identity agree byte for byte. It carries user team/scheme/GAME bytes and
//! choices only. Original landscape and sprite files stay local and are named
//! by path plus SHA-256; a peer whose files differ is refused, never sent art.
//! An editor terrain travels as its rebuild recipe (`terrain.rs`).
use super::terrain::{TerrainRecipe, USER_TERRAIN_PATH};
use crate::StringErr;
use crate::hotseat_match::{MatchResourceSelection, PreparedHotseatStart, SupportedMatchOptions};
use crate::shell::{Destination, Shell};
use sha2::{Digest, Sha256};
use w2_assets::AssetSource;
use w2_net::lobby::MAX_SETUP_BYTES;

const MAGIC: [u8; 4] = *b"W2SU";
/// Version 2 adds the custom-terrain recipe.
const VERSION: u16 = 2;
const MAX_PATH_BYTES: usize = 260;

/// A local original file named by path and verified by content hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetRef {
    pub path: String,
    pub sha256: [u8; 32],
}

impl AssetRef {
    pub(super) fn local(source: &dyn AssetSource, path: &str) -> Result<Self, String> {
        let data = source
            .read(path)
            .map_err(|error| format!("{path} could not be read: {error}"))?;
        Ok(Self {
            path: path.to_owned(),
            sha256: Sha256::digest(&data.bytes).into(),
        })
    }

    fn verify(&self, source: &dyn AssetSource, what: &str) -> Result<(), String> {
        let local = Self::local(source, &self.path)
            .map_err(|error| format!("The host's {what} is missing here: {error}"))?;
        if local.sha256 != self.sha256 {
            return Err(format!(
                "Your {what} ({}) differs from the host's. Both players need the same game data; \
                 original files are never transferred.",
                self.path
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkSetup {
    /// Six worm counts, first team, gravity percent, fuse seconds.
    pub choices: [u8; 9],
    pub selectors: [i32; 6],
    pub teams: Option<Vec<u8>>,
    pub options: Option<Vec<u8>>,
    pub weapons: Option<Vec<u8>>,
    /// Applied GAME bytes (friction and starting inventories), if any.
    pub game: Option<Vec<u8>>,
    pub seed: u32,
    /// An explicit Setup seed, rather than one the host resolved.
    pub seed_explicit: bool,
    pub landscape: AssetRef,
    pub sprites: AssetRef,
    /// How to rebuild an editor terrain locally; the LND is never sent.
    pub terrain: Option<TerrainRecipe>,
}

impl NetworkSetup {
    /// Capture the host's applied Setup. `resolved_seed` is used when the
    /// draft asks the caller to resolve one; `terrain` is the applied editor
    /// terrain when Setup uses one ([`USER_TERRAIN_PATH`]).
    pub fn from_host_with_terrain(
        shell: &Shell,
        game: Option<&[u8]>,
        choices: SupportedMatchOptions,
        resources: &MatchResourceSelection,
        source: &dyn AssetSource,
        resolved_seed: u32,
        terrain: Option<&crate::terrain_editor::TerrainDocument>,
    ) -> Result<Self, String> {
        let (terrain, landscape) = if resources.landscape_path == USER_TERRAIN_PATH {
            let document = terrain.ok_or("Apply a terrain in the terrain editor first.")?;
            let (recipe, landscape) = TerrainRecipe::for_document(source, document)?;
            (Some(recipe), landscape)
        } else {
            (None, AssetRef::local(source, &resources.landscape_path)?)
        };
        let draft_seed = shell.app().draft().seed;
        let setup = Self {
            choices: {
                let w = choices.worms_per_team;
                [
                    w[0],
                    w[1],
                    w[2],
                    w[3],
                    w[4],
                    w[5],
                    choices.first_team,
                    choices.gravity_percent,
                    choices.fuse_seconds,
                ]
            },
            selectors: shell.team_selectors(),
            teams: shell
                .imported_teams()
                .map(|teams| teams.raw_bytes().to_vec()),
            options: shell
                .imported_options()
                .map(|options| options.raw_bytes().to_vec()),
            weapons: shell
                .imported_weapons()
                .map(|weapons| weapons.raw_bytes().to_vec()),
            game: game.map(<[u8]>::to_vec),
            seed: draft_seed.unwrap_or(resolved_seed),
            seed_explicit: draft_seed.is_some(),
            landscape,
            sprites: AssetRef::local(source, &resources.sprite_archive_path)?,
            terrain,
        };
        setup.encode()?;
        Ok(setup)
    }

    /// Display names of the selected teams, in slot order.
    pub fn team_names(&self) -> Vec<String> {
        let Some(teams) = self
            .teams
            .as_deref()
            .and_then(|bytes| crate::team_import::TeamImport::from_bytes(bytes).ok())
        else {
            return Vec::new();
        };
        let pool = teams.pool();
        self.selectors
            .iter()
            .filter_map(|index| usize::try_from(*index).ok())
            .map(|index| {
                pool.record(index)
                    .ok()
                    .and_then(|record| record.team_name().ok())
                    .map(|name| name.iter().map(|byte| char::from(*byte)).collect())
                    .unwrap_or_else(|| format!("Team {}", index + 1))
            })
            .collect()
    }

    pub fn match_options(&self) -> SupportedMatchOptions {
        let [a, b, c, d, e, f, first_team, gravity_percent, fuse_seconds] = self.choices;
        SupportedMatchOptions {
            worms_per_team: [a, b, c, d, e, f],
            first_team,
            gravity_percent,
            fuse_seconds,
        }
    }

    pub fn resources(&self) -> MatchResourceSelection {
        MatchResourceSelection {
            landscape_path: self.landscape.path.clone(),
            sprite_archive_path: self.sprites.path.clone(),
        }
    }

    /// Session-only Shell in the fixed import order. Local libraries are
    /// never read or written.
    pub fn prepare_shell(&self) -> Result<Shell, String> {
        let mut shell = Shell::default();
        shell.enter(Destination::Play).string_err()?;
        shell.hotseat().string_err()?;
        if let Some(bytes) = &self.game {
            shell.import_game_choices(bytes)?;
        }
        if let Some(bytes) = &self.teams {
            shell.import_teams(
                crate::team_import::TeamImport::from_bytes(bytes)?,
                self.selectors,
            )?;
        } else if self.selectors != [-1; 6] {
            return Err("The host's Setup selects teams without a team pool.".into());
        }
        if let Some(bytes) = &self.options {
            shell.import_options(
                w2_formats::option_rules::ImportedOptions::parse(bytes).string_err()?,
            )?;
        }
        if let Some(bytes) = &self.weapons {
            shell.import_weapons(bytes)?;
        }
        if self.seed_explicit {
            shell.edit_seed(&self.seed.to_string())?;
        }
        Ok(shell)
    }

    /// Verify the local original files, then prepare the checked normal start
    /// exactly as every other peer does.
    pub fn prepare_start(&self, source: &dyn AssetSource) -> Result<PreparedHotseatStart, String> {
        if let Some(recipe) = &self.terrain {
            let landscape = recipe.rebuild_checked(source, &self.landscape)?;
            self.sprites.verify(source, "sprite archive")?;
            let shell = self.prepare_shell()?;
            return PreparedHotseatStart::prepare_with_landscape(
                &shell,
                shell.app().draft(),
                source,
                &self.resources(),
                self.match_options(),
                self.seed,
                &landscape,
            );
        }
        self.landscape.verify(source, "landscape")?;
        self.sprites.verify(source, "sprite archive")?;
        let shell = self.prepare_shell()?;
        PreparedHotseatStart::prepare(
            &shell,
            shell.app().draft(),
            source,
            &self.resources(),
            self.match_options(),
            self.seed,
        )
    }

    pub fn digest(&self) -> Result<[u8; 32], String> {
        Ok(Sha256::digest(self.encode()?).into())
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let mut w = Vec::with_capacity(1024);
        w.extend_from_slice(&MAGIC);
        w.extend_from_slice(&VERSION.to_le_bytes());
        w.extend_from_slice(&self.choices);
        for selector in self.selectors {
            w.extend_from_slice(&selector.to_le_bytes());
        }
        w.extend_from_slice(&self.seed.to_le_bytes());
        w.push(u8::from(self.seed_explicit));
        for asset in [&self.landscape, &self.sprites] {
            if asset.path.is_empty() || asset.path.len() > MAX_PATH_BYTES {
                return Err("Setup asset path is empty or too long.".into());
            }
            w2_assets::AssetPath::parse(&asset.path).string_err()?;
            w.extend_from_slice(&(asset.path.len() as u16).to_le_bytes());
            w.extend_from_slice(asset.path.as_bytes());
            w.extend_from_slice(&asset.sha256);
        }
        for blob in [&self.teams, &self.options, &self.weapons, &self.game] {
            match blob {
                None => w.push(0),
                Some(bytes) => {
                    w.push(1);
                    w.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                    w.extend_from_slice(bytes);
                }
            }
        }
        match &self.terrain {
            None => w.push(0),
            Some(recipe) => {
                w.push(1);
                recipe.encode(&mut w);
            }
        }
        if w.len() > MAX_SETUP_BYTES {
            return Err("The Setup is too large to share.".into());
        }
        Ok(w)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_SETUP_BYTES {
            return Err(malformed());
        }
        let mut r = Reader { bytes, at: 0 };
        if r.take(4)? != MAGIC || r.take(2)? != VERSION.to_le_bytes() {
            return Err("The host's Setup format is from a different game version.".into());
        }
        let choices: [u8; 9] = r.array()?;
        let mut selectors = [0; 6];
        for selector in &mut selectors {
            *selector = i32::from_le_bytes(r.array()?);
        }
        let seed = u32::from_le_bytes(r.array()?);
        let seed_explicit = match r.array::<1>()?[0] {
            0 => false,
            1 => true,
            _ => return Err(malformed()),
        };
        let landscape = r.asset()?;
        let sprites = r.asset()?;
        let teams = r.blob()?;
        let options = r.blob()?;
        let weapons = r.blob()?;
        let game = r.blob()?;
        let terrain = match r.array::<1>()?[0] {
            0 => None,
            1 => Some(TerrainRecipe::decode(&mut |size| {
                r.take(size).map(<[u8]>::to_vec)
            })?),
            _ => return Err(malformed()),
        };
        if r.at != bytes.len() || terrain.is_some() != (landscape.path == USER_TERRAIN_PATH) {
            return Err(malformed());
        }
        Ok(Self {
            choices,
            selectors,
            teams,
            options,
            weapons,
            game,
            seed,
            seed_explicit,
            landscape,
            sprites,
            terrain,
        })
    }
}

fn malformed() -> String {
    "The host sent a malformed Setup.".to_owned()
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(size).ok_or_else(malformed)?;
        let slice = self.bytes.get(self.at..end).ok_or_else(malformed)?;
        self.at = end;
        Ok(slice)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        self.take(N)?.try_into().map_err(|_| malformed())
    }
    fn asset(&mut self) -> Result<AssetRef, String> {
        let length = usize::from(u16::from_le_bytes(self.array()?));
        if length == 0 || length > MAX_PATH_BYTES {
            return Err(malformed());
        }
        let path = std::str::from_utf8(self.take(length)?)
            .map_err(|_| malformed())?
            .to_owned();
        w2_assets::AssetPath::parse(&path).map_err(|_| malformed())?;
        Ok(AssetRef {
            path,
            sha256: self.array()?,
        })
    }
    fn blob(&mut self) -> Result<Option<Vec<u8>>, String> {
        match self.array::<1>()?[0] {
            0 => Ok(None),
            1 => {
                let length = u32::from_le_bytes(self.array()?) as usize;
                Ok(Some(self.take(length)?.to_vec()))
            }
            _ => Err(malformed()),
        }
    }
}
