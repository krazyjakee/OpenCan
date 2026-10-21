use super::*;
use crate::StringErr;
use sha2::{Digest, Sha256};
use w2_formats::{
    image::{ImageDepth, ImageRecord},
    landscape::LandscapeRecord,
};
use w2_terrain::{HEIGHT, WIDTH};

pub(super) fn validate_selection(selection: &ThemeSelection) -> Result<(), String> {
    for path in [&selection.theme_path, &selection.water_path] {
        w2_assets::AssetPath::parse(path).string_err()?;
        if path.len() > 255 {
            return Err("Terrain resource names exceed the LND metadata limit.".to_owned());
        }
    }
    Ok(())
}

fn image(
    width: u16,
    height: u16,
    depth: u16,
    palette: Option<&[[u8; 3]]>,
    rows: &[u8],
) -> Result<Vec<u8>, String> {
    let mut bytes = b"IMG\x1a\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&depth.to_le_bytes());
    if let Some(palette) = palette {
        if palette.len() > 255 {
            return Err("Terrain palette exceeds 255 colors.".to_owned());
        }
        bytes.extend_from_slice(&(palette.len() as u16).to_le_bytes());
        for rgb in palette {
            bytes.extend_from_slice(rgb);
        }
    }
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(rows);
    let len = u32::try_from(bytes.len()).map_err(|_| "Terrain image is too large.".to_owned())?;
    bytes[4..8].copy_from_slice(&len.to_le_bytes());
    ImageRecord::parse(&bytes).string_err()?;
    Ok(bytes)
}

pub fn encode_mono_img(mono: &MonoImage) -> Result<Vec<u8>, String> {
    let expected = usize::from(mono.width).div_ceil(8) * usize::from(mono.height);
    if mono.width == 0
        || mono.height == 0
        || expected > w2_terrain::MAX_IMAGE_BYTES
        || mono.rows.len() != expected
    {
        return Err("Terrain mono image has invalid dimensions or rows.".to_owned());
    }
    image(mono.width, mono.height, 1, None, &mono.rows)
}

/// Encode the observed writer framing in memory, then pass the checked reader.
/// No original artwork, executable or external temporary path is involved.
pub fn encode_landscape(output: &Output, selection: &ThemeSelection) -> Result<Vec<u8>, String> {
    validate_selection(selection)?;
    let color = output
        .color
        .as_ref()
        .ok_or("A mono preview cannot be adopted as a complete landscape.")?;
    if color.width as usize != WIDTH
        || color.height as usize != HEIGHT
        || color.pixels.len() != WIDTH * HEIGHT
        || output.palette.len() > 255
        || output
            .masks
            .iter()
            .any(|mask| mask.width as usize != WIDTH || mask.height as usize != HEIGHT)
        || output.reservations.width as usize != WIDTH / 8
        || output.reservations.height as usize != HEIGHT / 8
        || output.placements.len() > 32
        || output
            .placements
            .iter()
            .any(|p| p[0] >= WIDTH as u32 || p[1] >= HEIGHT as u32)
        || color
            .pixels
            .iter()
            .any(|index| usize::from(*index) > output.palette.len())
    {
        return Err(
            "Generated terrain has inconsistent dimensions, palette or placements.".to_owned(),
        );
    }
    let mut bytes = b"LND\x1a\0\0\0\0".to_vec();
    for word in [
        WIDTH as u32,
        HEIGHT as u32,
        output.scalar,
        output.placements.len() as u32,
    ] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for pair in &output.placements {
        for word in pair {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&image(
        color.width,
        color.height,
        0x8008,
        Some(&output.palette),
        &color.pixels,
    )?);
    for mask in [&output.masks[0], &output.masks[1], &output.reservations] {
        bytes.extend_from_slice(&encode_mono_img(mask)?);
    }
    for name in [&selection.theme_path, &selection.water_path] {
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name.as_bytes());
    }
    if bytes.len() > crate::source::SHELL_READ_BYTES {
        return Err("Generated landscape exceeds the bounded resource limit.".to_owned());
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    LandscapeRecord::parse(&bytes).string_err()?;
    Ok(bytes)
}

pub(super) fn request_identity_bytes(request: &GenerationJobRequest) -> Vec<u8> {
    let mut bytes = Vec::new();
    let r = request.generation;
    for word in [
        r.mode as u32,
        r.math_profile as u32,
        r.shape_seed,
        r.decoration_seed,
        u32::from(r.object_amount),
        u32::from(r.roughness[0]),
        u32::from(r.roughness[1]),
        r.border_scalar,
    ] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for name in [&request.selection.theme_path, &request.selection.water_path] {
        bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
    }
    match &request.drawing {
        Some(image) => {
            bytes.push(1);
            bytes.extend_from_slice(&image.width.to_le_bytes());
            bytes.extend_from_slice(&image.height.to_le_bytes());
            bytes.extend_from_slice(&Sha256::digest(&image.rows));
        }
        None => bytes.push(0),
    }
    bytes
}

/// Shared import adapter for original LND and user-created mono IMG/BMP.
/// Input bits are preserved, with BMP row and bit order converted explicitly.
pub fn import_bytes(
    request: TerrainImportRequest,
    bytes: &[u8],
    mut checkpoint: impl FnMut() -> Result<(), String>,
) -> Result<PreparedTerrainImport, String> {
    if bytes.len() > crate::source::SHELL_READ_BYTES {
        return Err("Terrain import exceeds the bounded resource limit.".to_owned());
    }
    checkpoint()?;
    let (drawing,landscape,border_scalar,names)=match request.kind {
        TerrainImportKind::Landscape=>{
            let parsed=LandscapeRecord::parse(bytes).map_err(|error|error.to_string())?;
            let terrain=crate::terrain_source::TerrainSource::parse(bytes).map_err(|error|error.to_string())?;
            let paths=terrain.archive_paths().map_err(|error|error.to_string())?;
            let mask=&parsed.images[1];
            if mask.depth!=ImageDepth::Mono1 {return Err("Landscape has no supported terrain mask.".to_owned());}
            let drawing=MonoImage::new(mask.width,mask.height,mask.rows.to_vec()).map_err(|error|error.to_string())?;
            let names=ThemeSelection {
                theme_path:paths.level.as_str().rsplit_once('/').ok_or("Terrain theme directory is unavailable.")?.0.to_owned(),
                water_path:paths.water.as_str().rsplit_once('/').ok_or("Terrain water directory is unavailable.")?.0.to_owned(),
            };
            validate_selection(&names)?;
            (drawing,Some(Arc::<[u8]>::from(bytes)),Some(parsed.opaque_scalar),Some(names))
        }
        TerrainImportKind::MonoImg=>{
            let parsed=ImageRecord::parse(bytes).map_err(|error|error.to_string())?;
            if parsed.depth!=ImageDepth::Mono1 {return Err("Grafitti import requires a monochrome IMG.".to_owned());}
            (MonoImage::new(parsed.width,parsed.height,parsed.rows.to_vec()).map_err(|error|error.to_string())?,None,None,None)
        }
        TerrainImportKind::MonoBmp=>{
            let mono=super::bitmap::import(bytes,&mut checkpoint)?;
            (mono,None,None,None)
        }
        TerrainImportKind::StartLibrary=>return Err("Start Library import requires the selected source's checked theme and water catalogues.".to_owned()),
    };
    if drawing.width as usize != WIDTH || drawing.height as usize != HEIGHT {
        return Err("Grafitti import requires a 1920 × 696 image.".to_owned());
    }
    checkpoint()?;
    let preview_bytes = if let Some(bytes) = &landscape {
        bytes.to_vec()
    } else {
        encode_mono_img(&drawing)?
    };
    let preview = crate::preview::decode_preview(&preview_bytes, None, 0).string_err()?;
    checkpoint()?;
    Ok(PreparedTerrainImport {
        owner_revision: request.owner_revision,
        payload: TerrainImportPayload::Drawing(Box::new(PreparedTerrainDrawing {
            drawing: Arc::new(drawing),
            landscape,
            border_scalar,
            names,
            preview,
        })),
        identity: Sha256::digest(bytes).into(),
    })
}
