//! Checked five-record frontend library adapter. No alternate parser or worker.
use super::*;
use crate::StringErr;
use sha2::{Digest, Sha256};
use w2_formats::legacy_terrain::{LegacyTerrainRecord, StartTerrainLibrary, TerrainGraphic};
use w2_terrain::{Mode, TerrainKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartTerrainIntent {
    pub shape_seed: u32,
    pub kind: TerrainKind,
    pub decoration_seed: u32,
    pub roughness: [u8; 2],
    pub object_amount: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartTerrainGraphic {
    /// Actual 160 × 58 thumbnail, never expanded into a dummy terrain mask.
    Thumbnail(Arc<MonoImage>),
    /// Actual immutable 1920 × 696 Grafitti input.
    Drawing(Arc<MonoImage>),
}

#[derive(Debug)]
pub struct StartTerrainChoice {
    /// First serialized narrow string; no lossy decoding changes its identity.
    pub raw_label: Arc<[u8]>,
    /// Retained +18/+4 modes. Secondary +18 semantics are not invented.
    pub raw_modes: [u8; 2],
    pub intent: StartTerrainIntent,
    /// Exact ASCII catalogue identity, resolved within the selected source.
    pub selection: ThemeSelection,
    pub graphic: StartTerrainGraphic,
    pub preview: ResourcePreview,
}

#[derive(Debug)]
struct CatalogueEntry {
    name: Vec<u8>,
    directory: String,
}
#[derive(Debug)]
struct Catalogues {
    themes: Vec<CatalogueEntry>,
    waters: Vec<CatalogueEntry>,
}

fn exact_directory(entries: &[CatalogueEntry], name: &[u8]) -> Result<String, String> {
    if name.is_empty() || name.len() > 254 || !name.is_ascii() || name.contains(&0) {
        return Err("Starting terrain requires a bounded ASCII catalogue name.".to_owned());
    }
    // The sole recovered frontend spelling compatibility rule (447976).
    let name = if name == b"Manhatan" {
        b"Manhattan".as_slice()
    } else {
        name
    };
    let mut matches = entries.iter().filter(|entry| entry.name.as_slice() == name);
    let directory = matches
        .next()
        .ok_or("Starting terrain's exact catalogue name is unavailable.")?;
    if matches.next().is_some() {
        return Err("Starting terrain's catalogue name is ambiguous.".to_owned());
    }
    Ok(directory.directory.clone())
}

fn catalogues(
    source: &w2_assets::NativeDirectory,
    checkpoint: &mut impl FnMut() -> Result<(), String>,
) -> Result<Catalogues, String> {
    use w2_assets::theme_catalog::{ThemeCatalog, ThemeKind};
    checkpoint()?;
    // Reuse the accepted supplied-resource manifest. Keys come from that
    // explicit catalogue, never from arbitrary directory basenames. This is
    // the supported exact ASCII profile, not a port of the locale comparator.
    let catalog = ThemeCatalog::from_directory(source).string_err()?;
    let mut result = Catalogues {
        themes: Vec::new(),
        waters: Vec::new(),
    };
    for variant in catalog.variants() {
        checkpoint()?;
        let Some(archive) = &variant.archive.found else {
            continue;
        };
        if archive.bytes > crate::source::SHELL_READ_BYTES as u64 {
            continue;
        }
        let directory = archive
            .path
            .rsplit_once('/')
            .ok_or("Catalogue archive has no containing directory.")?
            .0
            .to_owned();
        let entries = match variant.kind {
            ThemeKind::Level => &mut result.themes,
            ThemeKind::Water => &mut result.waters,
        };
        entries.push(CatalogueEntry {
            name: variant.name.as_bytes().to_vec(),
            directory: directory.clone(),
        });
        // Exact recorded frontend keys for the accepted supplied catalogue.
        // These are explicit resource identities, not a guessed general locale
        // comparator or a default theme for an unknown name. Mission LEVs use
        // the same receiver as the five-record library (447976/447209).
        let frontend_name = match (variant.kind, variant.name) {
            (ThemeKind::Level, "CHEESE") => Some(b"Cheese".as_slice()),
            (ThemeKind::Level, "MANHATTAN") => Some(b"Manhattan".as_slice()),
            (ThemeKind::Level, "HELL") => Some(b"Hell".as_slice()),
            (ThemeKind::Level, "MEDIEVAL") => Some(b"Medieval".as_slice()),
            (ThemeKind::Level, "SPORTS") => Some(b"Sports".as_slice()),
            (ThemeKind::Level, "CONSTRUCTION") => Some(b"Construction".as_slice()),
            (ThemeKind::Level, "PIRATE") => Some(b"Pirate".as_slice()),
            (ThemeKind::Level, "SNOW") => Some(b"Snow".as_slice()),
            (ThemeKind::Level, "TIME") => Some(b"Time".as_slice()),
            (ThemeKind::Level, "GULF") => Some(b"Gulf".as_slice()),
            (ThemeKind::Water, "Yellow") => Some(b"yellow".as_slice()),
            _ => None,
        };
        if let Some(name) = frontend_name {
            entries.push(CatalogueEntry {
                name: name.to_vec(),
                directory,
            });
        }
    }
    checkpoint()?;
    Ok(result)
}

fn generation_intent(record: &LegacyTerrainRecord<'_>) -> Result<StartTerrainIntent, String> {
    // 447209's exact pushes bind wire +1c,+20,+28,+24,+08 to these slots.
    let [shape_seed, decoration_seed, rough_a, rough_b, amount] = record.generator_words;
    let amount = amount as i32;
    if !(0..=100).contains(&amount) {
        return Err(
            "Starting terrain object amount is outside the supported 0–100 range.".to_owned(),
        );
    }
    Ok(StartTerrainIntent {
        shape_seed,
        decoration_seed,
        kind: if record.modes[1] == 2 {
            TerrainKind::Cavern
        } else {
            TerrainKind::Open
        },
        roughness: [
            (rough_a as i32).clamp(0, 100) as u8,
            (rough_b as i32).clamp(0, 100) as u8,
        ],
        object_amount: amount as u8,
    })
}

fn frontend_mono(
    width: u16,
    height: u16,
    packed: &[u8],
    checkpoint: &mut impl FnMut() -> Result<(), String>,
) -> Result<MonoImage, String> {
    let expected = usize::from(width).div_ceil(8) * usize::from(height);
    if !matches!((width, height), (160, 58) | (1920, 696)) || packed.len() != expected {
        return Err("Frontend terrain graphic has invalid dimensions or rows.".to_owned());
    }
    let mut rows = Vec::with_capacity(expected);
    for row in packed.chunks_exact(usize::from(width) / 8) {
        checkpoint()?;
        // 40f700's table520130, used by40f7a6, reverses eight bits only.
        rows.extend(row.iter().map(|byte| byte.reverse_bits()));
    }
    checkpoint()?;
    MonoImage::new(width, height, rows).string_err()
}

/// The actual mission loader restores the same terrain receiver and invokes
/// 447209. Reuse its accepted names, words and mono conversion directly; a
/// compact thumbnail is never stretched into a substitute collision mask.
pub fn mission_generation_request(
    source: &w2_assets::NativeDirectory,
    landscape: &w2_formats::mission_lev::MissionLev,
    owner_revision: u64,
    border_scalar: u32,
    checkpoint: &mut impl FnMut() -> Result<(), String>,
) -> Result<GenerationJobRequest, String> {
    checkpoint()?;
    let record = landscape.record();
    let catalogues = catalogues(source, checkpoint)?;
    let selection = ThemeSelection {
        theme_path: exact_directory(&catalogues.themes, record.names[3])?,
        water_path: exact_directory(&catalogues.waters, record.names[4])?,
    };
    codec::validate_selection(&selection)?;
    let intent = generation_intent(&record)?;
    let (mode, drawing) = match record.graphic {
        TerrainGraphic::SeededThumbnail(_) => (Mode::Generate, None),
        TerrainGraphic::EmbeddedMask {
            width,
            height,
            packed,
        } => (
            Mode::Grafitti,
            Some(Arc::new(frontend_mono(width, height, packed, checkpoint)?)),
        ),
    };
    let generation = Request {
        mode,
        math_profile: super::accepted_math_profile()?,
        shape_seed: Request::shape_code(intent.shape_seed, intent.kind),
        decoration_seed: intent.decoration_seed,
        object_amount: intent.object_amount,
        roughness: intent.roughness,
        border_scalar,
    };
    generation.validate().string_err()?;
    checkpoint()?;
    Ok(GenerationJobRequest {
        owner_revision,
        generation,
        selection,
        drawing,
    })
}

pub(super) fn prepare_library(
    source: &w2_assets::NativeDirectory,
    request: TerrainImportRequest,
    bytes: &[u8],
    checkpoint: &mut impl FnMut() -> Result<(), String>,
) -> Result<PreparedTerrainImport, String> {
    let parsed = StartTerrainLibrary::parse(bytes).string_err()?;
    checkpoint()?;
    let catalogues = catalogues(source, checkpoint)?;
    prepare_records(request, bytes, parsed, &catalogues, checkpoint)
}

fn prepare_records(
    request: TerrainImportRequest,
    bytes: &[u8],
    parsed: StartTerrainLibrary<'_>,
    catalogues: &Catalogues,
    checkpoint: &mut impl FnMut() -> Result<(), String>,
) -> Result<PreparedTerrainImport, String> {
    let mut choices = Vec::with_capacity(5);
    let mut retained_bytes = 0usize;
    for record in &parsed.records {
        checkpoint()?;
        let selection = ThemeSelection {
            theme_path: exact_directory(&catalogues.themes, record.names[3])?,
            water_path: exact_directory(&catalogues.waters, record.names[4])?,
        };
        codec::validate_selection(&selection)?;
        let intent = generation_intent(record)?;
        let graphic = match &record.graphic {
            TerrainGraphic::SeededThumbnail(thumbnail) => StartTerrainGraphic::Thumbnail(Arc::new(
                frontend_mono(160, 58, &thumbnail.decode(), checkpoint)?,
            )),
            TerrainGraphic::EmbeddedMask {
                width,
                height,
                packed,
            } => StartTerrainGraphic::Drawing(Arc::new(frontend_mono(
                *width, *height, packed, checkpoint,
            )?)),
        };
        let mono = match &graphic {
            StartTerrainGraphic::Thumbnail(image) | StartTerrainGraphic::Drawing(image) => image,
        };
        // Five genuine embedded drawings may be retained. Bound their RGBA
        // previews together before the shared renderer allocates each one.
        let preview_bytes = usize::from(mono.width)
            .checked_mul(usize::from(mono.height))
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or("Starting terrain preview size overflows.")?;
        retained_bytes = retained_bytes
            .checked_add(preview_bytes)
            .and_then(|bytes| bytes.checked_add(mono.rows.len()))
            .ok_or("Starting terrain library size overflows.")?;
        if retained_bytes > 32 * 1024 * 1024 {
            return Err("Starting terrain library exceeds its retained image limit.".to_owned());
        }
        let preview = prepare_chooser_preview(mono, &mut *checkpoint)?;
        choices.push(StartTerrainChoice {
            raw_label: Arc::from(record.names[0]),
            raw_modes: record.modes,
            intent,
            selection,
            graphic,
            preview,
        });
    }
    let choices: [StartTerrainChoice; 5] = choices
        .try_into()
        .map_err(|_| "Starting terrain library must contain exactly five choices.".to_owned())?;
    let mut digest = Sha256::new();
    digest.update(b"w2-start-library-v1\0");
    digest.update(crate::resource_identity::DECODER_REVISION.to_le_bytes());
    digest.update(w2_terrain::GENERATOR_REVISION.to_le_bytes());
    digest.update(CHOOSER_PRESENTATION);
    digest.update(bytes);
    // Resolved catalogue identity is part of the retained result identity too.
    for choice in &choices {
        for path in [&choice.selection.theme_path, &choice.selection.water_path] {
            digest.update((path.len() as u32).to_le_bytes());
            digest.update(path.as_bytes());
        }
    }
    checkpoint()?;
    Ok(PreparedTerrainImport {
        owner_revision: request.owner_revision,
        payload: TerrainImportPayload::StartLibrary(Arc::new(choices)),
        identity: digest.finalize().into(),
    })
}
