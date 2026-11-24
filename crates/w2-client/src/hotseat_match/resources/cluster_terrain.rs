//! Mutable indexed/material planes paired with the existing collision owner.
//! The palette is a private source-colour context; it never recolours sprites
//! or infers an opaque index from the collision plane.
use super::*;
use crate::StringErr;
use std::sync::Arc;
use w2_formats::image::{ImageDepth, ImageRecord};
use w2_formats::palette::CompactIndexRemap;
use w2_formats::palette_registry::PaletteRegistry;
use w2_sim::terrain::MonoMaskMut;

#[derive(Clone)]
pub(in crate::hotseat_match) struct ClusterTerrain {
    pub material: MatchFootprint,
    pub indexed: Vec<u8>,
    pub indexed_stride: usize,
    pub soil: Arc<[u8; 65536]>,
    pub grass: u8,
    pub colors: [[u8; 3]; 256],
    pub theme_digest: [u8; 32],
}

impl ClusterTerrain {
    pub(super) fn prepare(
        source: &dyn AssetSource,
        landscape: &[u8],
    ) -> Result<(Self, PaletteRegistry), String> {
        let terrain = TerrainSource::parse(landscape).string_err()?;
        Self::prepare_from_source(source, &terrain, &mut archives::Archives::default())
    }

    pub(super) fn prepare_from_source(
        source: &dyn AssetSource,
        terrain: &TerrainSource<'_>,
        archives: &mut archives::Archives,
    ) -> Result<(Self, PaletteRegistry), String> {
        let record = terrain.landscape();
        let indexed = &record.images[0];
        let material = &record.images[2];
        let layout = terrain.mask().layout();
        if indexed.depth != ImageDepth::Indexed8
            || material.depth != ImageDepth::Mono1
            || [indexed.width, indexed.height] != [layout.width(), layout.height()]
            || [material.width, material.height] != [layout.width(), layout.height()]
        {
            return Err(
                "Cluster terrain requires matching indexed, collision and material planes."
                    .to_owned(),
            );
        }
        let path = terrain.archive_paths().string_err()?.level;
        let asset = source.read(path.as_str()).string_err()?;
        if asset.bytes.len() > SHELL_READ_BYTES {
            return Err(
                "Cluster terrain theme exceeds the supported resource byte limit.".to_owned(),
            );
        }
        let checked = archives.parse(&asset)?;
        let directory = checked.view();
        let soil = ImageRecord::parse(
            directory
                .get("soil.img")
                .ok_or("Cluster theme is missing soil.img.")?
                .data,
        )
        .string_err()?;
        let grass = ImageRecord::parse(
            directory
                .get("grass.img")
                .ok_or("Cluster theme is missing grass.img.")?
                .data,
        )
        .string_err()?;
        if soil.depth != ImageDepth::Indexed8
            || [soil.width, soil.height] != [256, 256]
            || grass.depth != ImageDepth::Indexed8
            || grass.width <= 128
        {
            return Err(
                "Cluster terrain requires a 256 × 256 indexed soil tile and grass sample (128, 0)."
                    .to_owned(),
            );
        }
        let mut palette = PaletteRegistry::new(1, 255).string_err()?;
        let indexed = decode_indices(indexed, &mut palette)?;
        let soil = decode_indices(&soil, &mut palette)?.into_boxed_slice();
        let soil: Box<[u8; 65536]> = soil
            .try_into()
            .map_err(|_| "Cluster soil dimensions changed.".to_owned())?;
        let grass_map = palette_map(&grass, &mut palette)?;
        let grass = remap_index(
            grass
                .index_at(128, 0)
                .ok_or("Cluster grass sample is unavailable.")?,
            grass_map.as_deref(),
            &palette,
        )?;
        let mut colors = [[0; 3]; 256];
        for &slot in palette.used_slots() {
            let rgb = palette
                .slot_rgb(slot)
                .ok_or("Cluster palette slot is unavailable.")?;
            colors[usize::from(slot)] = [rgb[0] as u8, rgb[1] as u8, rgb[2] as u8];
        }
        let mut rows = vec![0; layout.storage_bytes()];
        MonoMaskMut::import_packed_rows(layout, material.rows, &mut rows).string_err()?;
        Ok((
            Self {
                material: MatchFootprint {
                    layout,
                    rows,
                    offset: (0, 0),
                },
                indexed,
                indexed_stride: usize::from(layout.width()),
                soil: Arc::from(soil),
                grass,
                colors,
                theme_digest: Sha256::digest(&asset.bytes).into(),
            },
            palette,
        ))
    }

    pub(in crate::hotseat_match) fn rgba(&self) -> Vec<u8> {
        self.indexed
            .iter()
            .flat_map(|index| {
                let [r, g, b] = self.colors[usize::from(*index)];
                [r, g, b, if *index == 0 { 0 } else { 255 }]
            })
            .collect()
    }
}

fn palette_map(
    image: &ImageRecord<'_>,
    palette: &mut PaletteRegistry,
) -> Result<Option<Vec<u8>>, String> {
    image
        .palette
        .as_ref()
        .map(|source| {
            source
                .rgb_triplets
                .as_chunks::<3>()
                .0
                .iter()
                .map(|rgb| {
                    palette
                        .register(rgb.map(u16::from))
                        .ok_or("Cluster terrain exceeds 255 source colours.".to_owned())
                })
                .collect()
        })
        .transpose()
}

fn remap_index(index: u8, map: Option<&[u8]>, palette: &PaletteRegistry) -> Result<u8, String> {
    if index == 0 {
        return Ok(0);
    }
    match map {
        Some(map) => map
            .get(usize::from(index) - 1)
            .copied()
            .ok_or("Cluster image has an invalid compact palette index.".to_owned()),
        None if palette.slot_rgb(index).is_some() => Ok(index),
        None => Err("Cluster image refers to an unavailable palette slot.".to_owned()),
    }
}

fn decode_indices(
    image: &ImageRecord<'_>,
    palette: &mut PaletteRegistry,
) -> Result<Vec<u8>, String> {
    let map = palette_map(image, palette)?;
    if let Some(map) = map {
        let mut rows = image.rows.to_vec();
        CompactIndexRemap::new(&map)
            .string_err()?
            .remap_in_place(&mut rows)
            .string_err()?;
        Ok(rows)
    } else {
        image
            .rows
            .iter()
            .map(|index| remap_index(*index, None, palette))
            .collect()
    }
}
