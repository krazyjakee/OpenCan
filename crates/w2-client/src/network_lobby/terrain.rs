//! Custom terrain without asset transfer.
//!
//! An editor terrain applied to Setup exists only as generated LND bytes
//! under the synthetic name [`USER_TERRAIN_PATH`]. The LND holds
//! theme-textured colour, which is original-derived, so it is never sent.
//! Instead the host shares the recipe that made it: the editor's numeric
//! settings, the theme and water directory names, the generator revision,
//! the host's theme identity and, for a drawn terrain, the user's own
//! 1920×696 monochrome drawing. Each peer rebuilds the LND from its own theme
//! data with the same deterministic generator, and must reproduce the host's
//! SHA-256 exactly before it can become ready. Collision, placements and
//! appearance are then identical on every peer.
//!
//! Only names inside the selected game-data folder are read (checked
//! relative asset paths), so a recipe cannot reach arbitrary files. Nothing
//! is written to a library or Setup.
use super::setup::AssetRef;
use crate::terrain_editor::{MASK_BYTES, TerrainDocument, TerrainSettings};
use crate::terrain_generation::{
    GenerationJobRequest, ThemeSelection, accepted_math_profile, prepare_generation, theme_identity,
};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use w2_assets::AssetSource;
use w2_terrain::{Mode, MonoImage, TerrainKind};

/// The synthetic Setup name of an applied editor terrain.
pub const USER_TERRAIN_PATH: &str = "UserTerrain/Selected.lnd";
const MAX_NAME_BYTES: usize = 255;

/// How to rebuild the host's editor terrain from local theme data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainRecipe {
    pub generator: u32,
    pub settings: TerrainSettings,
    /// The host's `Level.dir` identity for `settings.theme`.
    pub theme: [u8; 32],
    /// The user's drawing (exactly 1920×696 bits) when it is the input.
    pub drawing: Option<Vec<u8>>,
}

impl TerrainRecipe {
    /// The recipe of an applied document. It must rebuild the document's own
    /// LND: a complete landscape imported from a file cannot be rebuilt, so
    /// it is refused with a readable reason.
    pub fn for_document(
        source: &dyn AssetSource,
        document: &TerrainDocument,
    ) -> Result<(Self, AssetRef), String> {
        let settings = document.settings().clone();
        settings.validate()?;
        let recipe = Self {
            generator: w2_terrain::GENERATOR_REVISION,
            theme: theme_identity(source, &settings.theme)?,
            drawing: settings.use_drawing.then(|| document.drawing().to_vec()),
            settings,
        };
        let landscape = AssetRef {
            path: USER_TERRAIN_PATH.to_owned(),
            sha256: Sha256::digest(document.landscape().as_ref()).into(),
        };
        let rebuilt = recipe.rebuild(source)?;
        if Sha256::digest(rebuilt.as_ref()).as_slice() != landscape.sha256 {
            return Err(
                "This terrain was imported as a finished landscape, so other computers cannot \
                 rebuild it. Generate or draw it in the terrain editor to share it."
                    .into(),
            );
        }
        Ok((recipe, landscape))
    }

    fn request(&self) -> Result<GenerationJobRequest, String> {
        let mode = if self.drawing.is_some() {
            Mode::Grafitti
        } else {
            Mode::Generate
        };
        Ok(GenerationJobRequest {
            owner_revision: 0,
            generation: self.settings.request(mode, accepted_math_profile()?),
            selection: ThemeSelection {
                theme_path: self.settings.theme.clone(),
                water_path: self.settings.water.clone(),
            },
            drawing: self.drawing.as_ref().map(|rows| {
                Arc::new(MonoImage {
                    width: w2_terrain::WIDTH as u16,
                    height: w2_terrain::HEIGHT as u16,
                    rows: rows.clone(),
                })
            }),
        })
    }

    /// Rebuild the LND here, from this computer's theme data.
    pub fn rebuild(&self, source: &dyn AssetSource) -> Result<Arc<[u8]>, String> {
        if self.generator != w2_terrain::GENERATOR_REVISION {
            return Err(format!(
                "The host's terrain generator (revision {}) differs from this game's ({}).",
                self.generator,
                w2_terrain::GENERATOR_REVISION
            ));
        }
        let local = theme_identity(source, &self.settings.theme)
            .map_err(|error| format!("The host's terrain theme is missing here: {error}"))?;
        if local != self.theme {
            return Err(format!(
                "Your terrain theme {} differs from the host's. Both players need the same game \
                 data; original files are never transferred.",
                self.settings.theme
            ));
        }
        let key = self.digest();
        if let Some((cached, bytes)) = &*CACHE.lock().unwrap_or_else(|error| error.into_inner())
            && *cached == key
        {
            return Ok(Arc::clone(bytes));
        }
        let prepared = prepare_generation(source, self.request()?, || Ok(()))?;
        let bytes = prepared
            .landscape
            .ok_or("The terrain generator returned no landscape.")?;
        *CACHE.lock().unwrap_or_else(|error| error.into_inner()) = Some((key, Arc::clone(&bytes)));
        Ok(bytes)
    }

    /// Rebuild and check against the host's landscape identity.
    pub fn rebuild_checked(
        &self,
        source: &dyn AssetSource,
        landscape: &AssetRef,
    ) -> Result<Arc<[u8]>, String> {
        let bytes = self.rebuild(source)?;
        if landscape.path != USER_TERRAIN_PATH
            || Sha256::digest(bytes.as_ref()).as_slice() != landscape.sha256
        {
            return Err(
                "This computer rebuilt the host's terrain differently, so the match cannot \
                 start. Check that both players use the same game data."
                    .into(),
            );
        }
        Ok(bytes)
    }

    pub fn digest(&self) -> [u8; 32] {
        let mut out = Vec::new();
        self.encode(&mut out);
        Sha256::digest(&out).into()
    }

    pub(super) fn encode(&self, w: &mut Vec<u8>) {
        let s = &self.settings;
        w.extend_from_slice(&self.generator.to_le_bytes());
        w.extend_from_slice(&s.shape_seed.to_le_bytes());
        w.push(match s.kind {
            TerrainKind::Open => 0,
            TerrainKind::Cavern => 1,
        });
        w.extend_from_slice(&s.decoration_seed.to_le_bytes());
        w.push(s.object_amount);
        w.extend_from_slice(&s.roughness);
        w.extend_from_slice(&s.border_scalar.to_le_bytes());
        for name in [&s.theme, &s.water] {
            w.push(name.len().min(MAX_NAME_BYTES) as u8);
            w.extend_from_slice(&name.as_bytes()[..name.len().min(MAX_NAME_BYTES)]);
        }
        w.extend_from_slice(&self.theme);
        match &self.drawing {
            None => w.push(0),
            Some(rows) => {
                w.push(1);
                w.extend_from_slice(rows);
            }
        }
    }

    /// Decode with every field bounded; names must be checked relative
    /// asset paths and a drawing exactly one 1920×696 mask.
    pub(super) fn decode(
        take: &mut dyn FnMut(usize) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let malformed = || "The host sent a malformed terrain.".to_owned();
        let word = |bytes: Vec<u8>| -> Result<u32, String> {
            Ok(u32::from_le_bytes(
                bytes.try_into().map_err(|_| malformed())?,
            ))
        };
        let generator = word(take(4)?)?;
        let shape_seed = word(take(4)?)?;
        let kind = match take(1)?[0] {
            0 => TerrainKind::Open,
            1 => TerrainKind::Cavern,
            _ => return Err(malformed()),
        };
        let decoration_seed = word(take(4)?)?;
        let object_amount = take(1)?[0];
        let roughness: [u8; 2] = take(2)?.try_into().map_err(|_| malformed())?;
        let border_scalar = word(take(4)?)?;
        let mut names = Vec::new();
        for _ in 0..2 {
            let length = usize::from(take(1)?[0]);
            let name = String::from_utf8(take(length)?).map_err(|_| malformed())?;
            names.push(name);
        }
        let theme: [u8; 32] = take(32)?.try_into().map_err(|_| malformed())?;
        let drawing = match take(1)?[0] {
            0 => None,
            1 => Some(take(MASK_BYTES)?),
            _ => return Err(malformed()),
        };
        let water = names.pop().ok_or_else(malformed)?;
        let theme_name = names.pop().ok_or_else(malformed)?;
        let settings = TerrainSettings {
            shape_seed,
            kind,
            decoration_seed,
            object_amount,
            roughness,
            border_scalar,
            use_drawing: drawing.is_some(),
            theme: theme_name,
            water,
        };
        // Bounded amounts and checked relative names, or nothing is read.
        settings
            .validate()
            .map_err(|error| format!("{} {error}", malformed()))?;
        Ok(Self {
            generator,
            settings,
            theme,
            drawing,
        })
    }
}

/// The last rebuilt terrain, keyed by recipe digest: a joiner checks it
/// before readiness and reuses it to start and rematch. A new recipe
/// replaces it.
static CACHE: Mutex<Option<Rebuilt>> = Mutex::new(None);

/// A recipe digest and the landscape it rebuilt.
type Rebuilt = ([u8; 32], Arc<[u8]>);
