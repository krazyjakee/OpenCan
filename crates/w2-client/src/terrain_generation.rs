//! Host adapter for explicit deterministic terrain requests.
//! Resource reads and checked codecs belong here; the generator has no host
//! capabilities and never receives an upcoming match's random streams.

use crate::preview::ResourcePreview;
use std::sync::Arc;
use w2_assets::AssetSource;
use w2_terrain::{Inputs, MonoImage, Output, Request};

mod adoption;
mod bitmap;
mod chooser;
mod codec;
mod palette;
mod start_library;
mod theme;
use crate::StringErr;
pub use adoption::{PreparedTerrainAdoption, TerrainAdoptionRequest, prepare_adoption};
pub(crate) use chooser::{CHOOSER_PRESENTATION, prepare_chooser_preview};
pub use codec::{encode_landscape, encode_mono_img, import_bytes};
pub use start_library::mission_generation_request;
pub use start_library::{StartTerrainChoice, StartTerrainGraphic};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeSelection {
    /// Relative containing directory of Level.dir, literally retained in LND.
    pub theme_path: String,
    /// Relative containing directory of Water.dir; generation does not read it.
    pub water_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenerationJobRequest {
    /// Editor/setup revision which owns this result; independent of worker ID.
    pub owner_revision: u64,
    pub generation: Request,
    pub selection: ThemeSelection,
    /// Immutable full-size LSB-first input only for Grafitti.
    pub drawing: Option<Arc<MonoImage>>,
}

#[derive(Debug)]
pub struct PreparedGeneration {
    pub owner_revision: u64,
    pub request: GenerationJobRequest,
    pub output: Arc<Output>,
    /// Complete checked LND only for Generate/Grafitti. No intermediate file.
    pub landscape: Option<Arc<[u8]>>,
    /// Color LND, diagnostic mono Preview, or two-colour chooser Thumbnail.
    pub preview: ResourcePreview,
    /// Digest includes actual resource bytes, explicit settings, and revisions.
    pub identity: [u8; 32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainImportKind {
    Landscape,
    MonoImg,
    MonoBmp,
    StartLibrary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainImportRequest {
    pub owner_revision: u64,
    pub path: String,
    pub kind: TerrainImportKind,
}

#[derive(Debug)]
pub struct PreparedTerrainImport {
    pub owner_revision: u64,
    pub payload: TerrainImportPayload,
    pub identity: [u8; 32],
}

#[derive(Debug)]
pub enum TerrainImportPayload {
    Drawing(Box<PreparedTerrainDrawing>),
    StartLibrary(Arc<[StartTerrainChoice; 5]>),
}

#[derive(Debug)]
pub struct PreparedTerrainDrawing {
    pub drawing: Arc<MonoImage>,
    /// Original validated LND is retained unchanged when importing landscape.
    pub landscape: Option<Arc<[u8]>>,
    pub border_scalar: Option<u32>,
    pub names: Option<ThemeSelection>,
    pub preview: ResourcePreview,
}

/// The digest of a theme's checked `Level.dir`, exactly as generation
/// reads it; peers compare it before rebuilding shared terrain.
pub fn theme_identity(source: &dyn AssetSource, theme_path: &str) -> Result<[u8; 32], String> {
    theme::load_theme(source, theme_path, &mut || Ok(())).map(|(_, digest)| digest)
}

/// A theme's 256 × 256 tiled land texture as RGBA; index zero stays clear.
pub fn theme_land_texture(source: &dyn AssetSource, theme_path: &str) -> Result<Vec<u8>, String> {
    theme::land_texture(source, theme_path)
}

/// The normal UI selects only the accepted recovered arithmetic profile.
/// No host floating-point default is allowed to choose a different pipeline.
pub fn accepted_math_profile() -> Result<w2_terrain::MathProfile, String> {
    // Selected Landgen startup: 413360 -> 409b30 -> 40bb50 requests abstract
    // 0x10000 under0x30000; 40f400 maps that to native precision bits0x0200.
    // The integer core implements this profile without inspecting host FPU state.
    Ok(w2_terrain::MathProfile::Significand53)
}

/// Heavy work is called from SourceWorker, never from the window callback.
/// Checkpoints cover reads, decode, generation stages and output preparation.
pub fn prepare_generation(
    source: &dyn AssetSource,
    request: GenerationJobRequest,
    mut checkpoint: impl FnMut() -> Result<(), String>,
) -> Result<PreparedGeneration, String> {
    use sha2::{Digest, Sha256};
    use w2_terrain::Mode;
    request.generation.validate().string_err()?;
    codec::validate_selection(&request.selection)?;
    checkpoint()?;
    let (theme, resource_digest) = match request.generation.mode {
        Mode::Generate | Mode::Grafitti => {
            let (theme, digest) =
                theme::load_theme(source, &request.selection.theme_path, &mut checkpoint)?;
            (Some(theme), digest)
        }
        Mode::Preview | Mode::Thumbnail => (None, [0; 32]),
    };
    let mut cancellation = None;
    let result = w2_terrain::generate(
        request.generation,
        Inputs {
            theme: theme.as_ref(),
            drawing: request.drawing.as_deref(),
        },
        || {
            checkpoint().map_err(|error| {
                cancellation = Some(error);
                w2_terrain::Error::Cancelled
            })
        },
    );
    let output =
        Arc::new(result.map_err(|error| cancellation.unwrap_or_else(|| error.to_string()))?);
    checkpoint()?;
    let landscape = if output.color.is_some() {
        Some(Arc::<[u8]>::from(encode_landscape(
            &output,
            &request.selection,
        )?))
    } else {
        None
    };
    let preview_bytes = match &landscape {
        Some(bytes) => bytes.to_vec(),
        None => encode_mono_img(&output.masks[0])?,
    };
    checkpoint()?;
    let preview = if request.generation.mode == Mode::Thumbnail {
        prepare_chooser_preview(&output.masks[0], &mut checkpoint)?
    } else {
        crate::preview::decode_preview(&preview_bytes, None, 0).string_err()?
    };
    let mut digest = Sha256::new();
    digest.update(b"w2-generated-terrain-v1\0");
    digest.update(w2_terrain::GENERATOR_REVISION.to_le_bytes());
    digest.update(crate::resource_identity::DECODER_REVISION.to_le_bytes());
    if request.generation.mode == Mode::Thumbnail {
        digest.update(CHOOSER_PRESENTATION);
    }
    digest.update(resource_digest);
    // Exact retained output and explicit intent identify the job; no paths-only cache key.
    digest.update(codec::request_identity_bytes(&request));
    digest.update(&preview_bytes);
    checkpoint()?;
    Ok(PreparedGeneration {
        owner_revision: request.owner_revision,
        request,
        output,
        landscape,
        preview,
        identity: digest.finalize().into(),
    })
}

pub fn prepare_import(
    source: &w2_assets::NativeDirectory,
    request: TerrainImportRequest,
    mut checkpoint: impl FnMut() -> Result<(), String>,
) -> Result<PreparedTerrainImport, String> {
    checkpoint()?;
    let asset = source.read(&request.path).string_err()?;
    if asset.bytes.len() > crate::source::SHELL_READ_BYTES {
        return Err("Terrain import exceeds the bounded resource limit.".to_owned());
    }
    checkpoint()?;
    if request.kind == TerrainImportKind::StartLibrary {
        return start_library::prepare_library(source, request, &asset.bytes, &mut checkpoint);
    }
    let result = import_bytes(request, &asset.bytes, &mut checkpoint)?;
    checkpoint()?;
    Ok(result)
}
