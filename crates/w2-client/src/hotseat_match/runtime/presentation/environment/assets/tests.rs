use super::*;
use crate::test_support::file_mut;

fn image(rgb: [u8; 3]) -> Vec<u8> {
    image_with_width(rgb, 1)
}

fn gradient_image(rgb: [u8; 3]) -> Vec<u8> {
    //The captured graphics54 recipient addresses gradient source rows at
    //base +y*8. Supply that real source class in normal renderer fixtures.
    image_with_width(rgb, 8)
}

fn image_with_width(rgb: [u8; 3], width: u16) -> Vec<u8> {
    let mut bytes = b"IMG\x1a\0\0\0\0Scene\0".to_vec();
    for word in [0x8008_u16, 1] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&rgb);
    for word in [width, 2] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(bytes.len() + usize::from(width) * 2, 1);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

pub(in crate::hotseat_match) fn sprite(ordinary: bool, color: u8) -> Vec<u8> {
    let mut bytes = b"SPR\x1a\0\0\0\0Scene\0".to_vec();
    let count = if ordinary { 80_u16 } else { 2_u16 };
    for word in [0x8008_u16, count] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for _ in 0..count {
        bytes.extend_from_slice(&[color, 31, 63]);
    }
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    for word in [0_u16, 4, 2, 1] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    for word in [0_i16, 0, 4, 2] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&[1; 8]);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

///Remove unused synthetic colour reservations, preserving all visible frames.
///Fixtures adding ThemePacked32 Water records after `install_synthetic_scene_art`
///reuse this so every group2 registration fits the original 32-slot range.
pub(in crate::hotseat_match) fn retain_visible_water_colours(bytes: &mut [u8]) {
    use w2_formats::{
        palette::CompactIndexRemap, sprite_decode::SpriteDecoder, sprite_frame::decode_frame,
    };
    let (palette_offset, palette, used) = {
        let Ok(envelope) = SpriteEnvelope::parse_with_profile(bytes, SpriteProfile::ThemePacked32)
        else {
            return;
        };
        let layout =
            SpriteLayout::parse_with_profile(&envelope, SpriteProfile::ThemePacked32).unwrap();
        let aggregate = layout.aggregate();
        assert!(
            aggregate.frame_count <= 256,
            "bounded synthetic water frames"
        );
        if aggregate.frame_count == 0 {
            return;
        }
        let slots: Vec<_> = (1_u8..=32).collect();
        let remap = CompactIndexRemap::new(&slots).unwrap();
        let mut decoder = SpriteDecoder::new(&layout, remap).unwrap();
        let multiplier = if aggregate.fields[0] & 2 != 0 {
            u32::from(aggregate.frame_count) * 2 - 1
        } else {
            u32::from(aggregate.frame_count)
        };
        let mut used = [false; 33];
        for ordinal in 0..u32::from(aggregate.frame_count) {
            let phase = (ordinal * 65536).div_ceil(multiplier);
            let selected = w2_formats::sprite_select::select_frame(&layout, phase).unwrap();
            if selected.width <= 0 || selected.height <= 0 {
                continue;
            }
            for &index in decode_frame(&mut decoder, phase).unwrap().bytes {
                used[usize::from(index)] = true;
            }
        }
        (
            envelope.opaque_tail_offset - 32 * 3,
            envelope.palette_triplets.to_vec(),
            used,
        )
    };
    let Some(first) = (1..=32).find(|&index| used[index]) else {
        return;
    };
    let retained = &palette[(first - 1) * 3..first * 3];
    //The common synthetic profile has six visible colours but declares32.
    //Reusing a visible source RGB for UNUSED entries leaves every decoded
    //pixel/phase/metadata unchanged and leaves room for actual scene inputs.
    for (index, &visible) in used.iter().enumerate().skip(1) {
        if !visible {
            let offset = palette_offset + (index - 1) * 3;
            bytes[offset..offset + 3].copy_from_slice(retained);
        }
    }
}

///Extend only the owned synthetic Cluster52 archives used by actual normal
///environment fixtures. Existing soil/grass and all visible pixels stay intact.
pub(in crate::hotseat_match) fn install_synthetic_scene_art(
    files: &mut [(&'static str, Vec<u8>)],
    color: u8,
) {
    let additions = [
        (
            "Data/Level/Cluster52/Level.dir",
            vec![
                ("gradient.img", gradient_image([color, 11, 12])),
                ("back.spr", sprite(false, color)),
                ("debris.spr", sprite(true, color)),
            ],
        ),
        (
            "Data/Water/Cluster52/Water.dir",
            vec![
                (r"layer\layer.spr", sprite(false, color)),
                ("fill.img", image([13, 14, color])),
                ("bubble1.spr", sprite(true, color + 1)),
                ("bubble2.spr", sprite(true, color + 2)),
                ("bubble3.spr", sprite(true, color + 3)),
                ("bubble4.spr", sprite(true, color + 4)),
            ],
        ),
    ];
    for (path, added) in additions {
        let bytes = file_mut(files, path);
        let directory = Directory::parse(bytes).unwrap();
        let mut entries: Vec<_> = directory
            .entries()
            .iter()
            .filter(|entry| {
                !added
                    .iter()
                    .any(|(name, _)| entry.name.eq_ignore_ascii_case(name))
            })
            .map(|entry| (entry.name.to_owned(), entry.data.to_vec()))
            .collect();
        if path == "Data/Water/Cluster52/Water.dir" {
            for (_, bytes) in &mut entries {
                retain_visible_water_colours(bytes);
            }
        }
        entries.extend(
            added
                .into_iter()
                .map(|(name, bytes)| (name.to_owned(), bytes)),
        );
        *bytes = crate::terrain_editor::fixture::archive(&entries);
    }
    let gfx = file_mut(files, "Data/Gfx/Gfx.dir");
    super::super::palette_prefix::tests::install(gfx);
}
