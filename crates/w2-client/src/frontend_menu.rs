//! Original frontend menu artwork, read as data and never executed.
//!
//! The data-only bundle contains selected RT_BITMAP DIBs and the optional
//! original default WEP data. It also works after removing the original EXE.

mod cd;
mod credits;
pub(crate) mod dib;
mod editor_icons;
pub(crate) mod image_lists;
mod multiplayer_art;
mod names;
pub(crate) mod pe;
pub(crate) use pe::BitmapResources;
mod results;
mod startup;
mod storage;
mod templates;
mod terrain_colours;
mod text;
mod units;
mod video;
pub use names::RandomNames;
pub use startup::decode_label as decode_startup_label;
pub use templates::{DialogFont, DialogTemplate};
pub use units::ReadoutUnits;
pub use video::PREVIEW_IDS;
pub mod document;
pub mod help;
pub mod languages;

use crate::StringErr;
pub(crate) use storage::load;

/// Preserve the existing2MiB allowance and add only exact optional Results,
/// controller-icon and multiplayer wire envelopes; no generic import margin.
pub const MAX_BUNDLE_BYTES: usize = 2 * 1024 * 1024
    + 32 * 1024 // Complete64KiB caption/hint text replaces the old32KiB selection.
    + STATISTICS_WIRE_BYTES
    + MISSION_FAILURE_WIRE_BYTES
    + MISSION_FACES_WIRE_BYTES
    + results::MAX_WIRE_BYTES
    + editor_icons::MAX_WIRE_BYTES
    + multiplayer_art::MAX_WIRE_BYTES
    + multiplayer_art::CLICK_WIRE_BYTES;
/// Captured frontend516088 cycle, consumed by207 Play/Repeat samples.
pub const SAMPLE_IDS: [u16; 4] = [2132, 2134, 2135, 2136];
pub const MAX_SAMPLE_BYTES: usize = 64 * 1024;
const SAMPLE_RECORD: u16 = 0x8000;
pub const BUNDLE_NAME: &str = "frontend-menu-2057.w2ui";
pub const DATA_BUNDLE_PATH: &str = "Data/Frontend/frontend-menu-2057.w2ui";
const MAGIC: &[u8; 8] = b"W2MENU\x01\0";
const STATISTICS_RECORD: u16 = 0x7ff3;
//Pinned231/2057:40-byte DIB,256 RGBQUADs,632-byte rows*360.
const STATISTICS_DIB_BYTES: usize = 228_584;
const STATISTICS_WIRE_BYTES: usize = 6 + STATISTICS_DIB_BYTES;
const MISSION_FAILURE_RECORD: u16 = 0x7ff2;
//Pinned290/2057:366x317 indexed DIB,256 RGBQUADs,368-byte padded rows.
const MISSION_FAILURE_DIB_BYTES: usize = 117_720;
const MISSION_FAILURE_WIRE_BYTES: usize = 6 + MISSION_FAILURE_DIB_BYTES;
const MISSION_FACES_RECORD: u16 = 0x7ff1;
//Pinned238/239: each70x88,8-bit BI_RGB,256RGBQUADs+72-byte padded rows.
const MISSION_FACE_DIB_BYTES: usize = 7400;
const MISSION_FACES_WIRE_BYTES: usize = 6 + 2 * (6 + MISSION_FACE_DIB_BYTES);

/// Observed English (2057) bitmap profile. Unknown layouts need their own
/// evidence; IDs alone are not enough to admit another reference variant.
const BASE_IMAGE_COUNT: usize = 16;
const IMAGES: [(u16, u16, u16); 22] = [
    (227, 638, 454),
    (333, 630, 360),
    (211, 124, 88),
    (218, 124, 88),
    (217, 100, 114),
    (216, 100, 114),
    (212, 80, 132),
    (219, 80, 132),
    (270, 121, 57),
    (271, 121, 57),
    (272, 121, 62),
    (273, 121, 62),
    (334, 100, 120),
    (335, 100, 120),
    (323, 24, 24),
    (324, 24, 24),
    (248, 630, 360),
    (235, 70, 88),
    (236, 70, 88),
    (237, 70, 88),
    (451, 80, 25),
    (452, 80, 25),
];

#[derive(Debug)]
pub struct MenuImage {
    pub id: u16,
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
}

#[derive(Debug)]
pub struct MenuAssets {
    /// Optional external CD208 title catalogue; titles never name music files.
    pub cd_titles: Option<Vec<String>>,
    pub images: Vec<MenuImage>,
    pub credits_background: Option<MenuImage>,
    pub statistics_background: Option<MenuImage>,
    ///Optional original2144 failure backdrop290, retained in the data-only cache.
    pub mission_failure_background: Option<MenuImage>,
    ///Optional original Setup149 single-human Missions button faces238/239.
    pub mission_start_faces: Option<[MenuImage; 2]>,
    /// Optional complete external Results250/262/265 illustration group.
    pub results_illustrations: Option<Vec<MenuImage>>,
    /// Optional complete external multiplayer panel/button/strip group.
    pub multiplayer_art: Option<Vec<MenuImage>>,
    /// Original selected RT_GROUP_ICON faces, separate from bitmap IDs.
    pub editor_icons: Option<Vec<MenuImage>>,
    /// Optional complete six-image dialog195 group, separate from the base artwork.
    pub video_previews: Option<Vec<MenuImage>>,
    pub terrain_reserved_code: Option<String>,
    /// External chooser swatches keyed by case-folded resource directory.
    pub terrain_colours: std::collections::BTreeMap<String, [u8; 3]>,
    /// Optional external DAT298/2057, retained for the original mission passwords.
    pub startup_labels: Option<std::sync::Arc<[u8]>>,
    pub random_names: Option<RandomNames>,
    /// Optional original DAT/133 data; never compiled into the application.
    pub weapon_defaults: Option<Vec<u8>>,
    /// Original encoded WAVE resources, kept external and decoded by the
    /// existing platform audio service. One source/cache owner for art + data.
    pub samples: std::collections::BTreeMap<u16, std::sync::Arc<[u8]>>,
    /// Selected resource strings loaded by captured4306fc/43015d. Original
    /// text stays external; missing strings retain the existing Rust labels.
    pub strings: Option<std::collections::BTreeMap<u16, String>>,
    pub readout_units: Option<ReadoutUnits>,
    pub templates: Option<std::collections::BTreeMap<u16, DialogTemplate>>,
}

impl MenuAssets {
    pub fn from_bundle(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BUNDLE_BYTES || bytes.get(..8) != Some(MAGIC.as_slice()) {
            return Err("Unsupported or oversized original menu artwork bundle.".to_owned());
        }
        let mut cursor = 8;
        let mut images = Vec::with_capacity(IMAGES.len());
        for (index, (expected_id, width, height)) in IMAGES.into_iter().enumerate() {
            // Existing menu-only data imports remain usable. The setup group
            // is either completely present or absent, never partially admitted.
            if index == BASE_IMAGE_COUNT && cursor == bytes.len() {
                break;
            }
            let id = word(bytes, cursor)?;
            let length = dword(bytes, cursor + 2)? as usize;
            cursor += 6;
            if id != expected_id {
                return Err(
                    "Original menu artwork has missing, duplicate or unordered images.".to_owned(),
                );
            }
            let dib = region(bytes, cursor, length)?;
            images.push(decode_dib(id, width, height, dib)?);
            cursor += length;
        }
        let weapon_defaults = if cursor < bytes.len()
            && images.len() == IMAGES.len()
            && word(bytes, cursor)? == 133
        {
            let length = dword(bytes, cursor + 2)? as usize;
            let defaults = region(bytes, cursor + 6, length)?;
            w2_formats::schemes::WeaponScheme::parse(defaults).string_err()?;
            cursor += 6 + length;
            Some(defaults.to_vec())
        } else {
            None
        };
        let mut samples = std::collections::BTreeMap::new();
        if cursor < bytes.len()
            && images.len() == IMAGES.len()
            && word(bytes, cursor)? == (SAMPLE_RECORD | SAMPLE_IDS[0])
        {
            for id in SAMPLE_IDS {
                if word(bytes, cursor)? != (SAMPLE_RECORD | id) {
                    return Err("Original frontend samples are incomplete or unordered.".to_owned());
                }
                let length = dword(bytes, cursor + 2)? as usize;
                let sample = region(bytes, cursor + 6, length)?;
                check_sample(sample)?;
                samples.insert(id, std::sync::Arc::from(sample));
                cursor += 6 + length;
            }
        }
        let strings = if cursor < bytes.len()
            && images.len() == IMAGES.len()
            && word(bytes, cursor)? == text::RECORD
        {
            let length = dword(bytes, cursor + 2)? as usize;
            let strings = text::decode(region(bytes, cursor + 6, length)?)?;
            cursor += 6 + length;
            Some(strings)
        } else {
            None
        };
        let readout_units = if cursor < bytes.len()
            && images.len() == IMAGES.len()
            && word(bytes, cursor)? == units::RECORD
        {
            let length = dword(bytes, cursor + 2)? as usize;
            let units = units::decode(region(bytes, cursor + 6, length)?)?;
            cursor += 6 + length;
            Some(units)
        } else {
            None
        };
        let templates = if cursor < bytes.len()
            && images.len() == IMAGES.len()
            && word(bytes, cursor)? == templates::RECORD
        {
            let length = dword(bytes, cursor + 2)? as usize;
            let templates = templates::decode(region(bytes, cursor + 6, length)?)?;
            cursor += 6 + length;
            Some(templates)
        } else {
            None
        };
        let credits_background = if cursor < bytes.len()
            && images.len() == IMAGES.len()
            && word(bytes, cursor)? == credits::RECORD
        {
            let length = dword(bytes, cursor + 2)? as usize;
            let image = decode_dib(249, 630, 360, region(bytes, cursor + 6, length)?)?;
            cursor += 6 + length;
            Some(image)
        } else {
            None
        };
        let mut startup_labels = None;
        let terrain_reserved_code = if cursor < bytes.len()
            && images.len() == IMAGES.len()
            && word(bytes, cursor)? == startup::RECORD
        {
            let length = dword(bytes, cursor + 2)? as usize;
            let raw = region(bytes, cursor + 6, length)?;
            let code = startup::reserved_code(raw)?;
            startup_labels = Some(std::sync::Arc::from(raw));
            cursor += 6 + length;
            Some(code)
        } else {
            None
        };
        let random_names = if cursor < bytes.len()
            && images.len() == IMAGES.len()
            && word(bytes, cursor)? == names::RECORD
        {
            let length = dword(bytes, cursor + 2)? as usize;
            let names = RandomNames::parse(region(bytes, cursor + 6, length)?)?;
            cursor += 6 + length;
            Some(names)
        } else {
            None
        };
        let cd_titles = if images.len() == IMAGES.len() {
            cd::decode(bytes, &mut cursor)?
        } else {
            None
        };
        let editor_icons = if images.len() == IMAGES.len() {
            editor_icons::decode(bytes, &mut cursor)?
        } else {
            None
        };
        let results_illustrations = if images.len() == IMAGES.len() {
            results::decode(bytes, &mut cursor)?
        } else {
            None
        };
        let multiplayer_art = if images.len() == IMAGES.len() {
            multiplayer_art::decode(bytes, &mut cursor)?
        } else {
            None
        };
        if images.len() == IMAGES.len()
            && let Some(click) = multiplayer_art::decode_click(bytes, &mut cursor)?
        {
            samples.insert(multiplayer_art::CLICK, click);
        }
        let video_previews = if images.len() == IMAGES.len() {
            video::decode(bytes, &mut cursor)?
        } else {
            None
        };
        let statistics_background =
            if cursor < bytes.len() && word(bytes, cursor)? == STATISTICS_RECORD {
                let length = dword(bytes, cursor + 2)? as usize;
                let image = decode_statistics_background(region(bytes, cursor + 6, length)?)?;
                cursor += 6 + length;
                Some(image)
            } else {
                None
            };
        let mission_failure_background =
            if cursor < bytes.len() && word(bytes, cursor)? == MISSION_FAILURE_RECORD {
                let length = dword(bytes, cursor + 2)? as usize;
                let image = decode_mission_failure_background(region(bytes, cursor + 6, length)?)?;
                cursor += 6 + length;
                Some(image)
            } else {
                None
            };
        let mission_start_faces =
            if cursor < bytes.len() && word(bytes, cursor)? == MISSION_FACES_RECORD {
                let length = dword(bytes, cursor + 2)? as usize;
                let faces = decode_mission_start_faces(region(bytes, cursor + 6, length)?)?;
                cursor += 6 + length;
                Some(faces)
            } else {
                None
            };
        if cursor != bytes.len() {
            return Err("Unexpected trailing original menu artwork data.".to_owned());
        }
        Ok(Self {
            cd_titles,
            images,
            credits_background,
            statistics_background,
            mission_failure_background,
            mission_start_faces,
            results_illustrations,
            multiplayer_art,
            editor_icons,
            video_previews,
            terrain_reserved_code,
            terrain_colours: Default::default(),
            startup_labels,
            random_names,
            weapon_defaults,
            samples,
            strings,
            readout_units,
            templates,
        })
    }

    fn validate_samples(&self, checkpoint: &impl Fn() -> Result<(), String>) -> Result<(), String> {
        for bytes in self.samples.values() {
            checkpoint()?;
            check_sample(bytes)?;
            {
                let input = w2_platform::audio::AudioInput::new(
                    std::io::Cursor::new(bytes.clone()),
                    bytes.len() as u64,
                    w2_platform::audio::AudioFormat::Wav,
                )
                .string_err()?;
                let _ = w2_platform::audio::validate_cue_input(
                    w2_platform::audio_settings::AudioChannel::Effects,
                    input,
                )
                .map_err(|error| {
                    format!("Original frontend sample could not be decoded: {error}")
                })?;
            }
        }
        checkpoint()
    }

    /// Select frontend data without loading imports, code or an original process.
    pub fn bundle_from_pe(bytes: &[u8]) -> Result<Vec<u8>, String> {
        let resources = pe::BitmapResources::parse(bytes)?;
        let mut bundle = MAGIC.to_vec();
        for (id, _, _) in IMAGES {
            let dib = resources.bitmap(id, 2057)?;
            let length = u32::try_from(dib.len()).map_err(|_| "Menu bitmap is too large.")?;
            if bundle.len() + 6 + dib.len() > MAX_BUNDLE_BYTES {
                return Err("Original menu artwork exceeds its import bound.".to_owned());
            }
            bundle.extend_from_slice(&id.to_le_bytes());
            bundle.extend_from_slice(&length.to_le_bytes());
            bundle.extend_from_slice(dib);
        }
        if let Some(defaults) = resources.weapon_defaults()? {
            w2_formats::schemes::WeaponScheme::parse(defaults).string_err()?;
            if bundle.len() + 6 + defaults.len() > MAX_BUNDLE_BYTES {
                return Err("Original frontend data exceeds its import bound.".to_owned());
            }
            bundle.extend_from_slice(&133_u16.to_le_bytes());
            bundle.extend_from_slice(&(defaults.len() as u32).to_le_bytes());
            bundle.extend_from_slice(defaults);
        }
        let mut samples = Vec::with_capacity(SAMPLE_IDS.len());
        for id in SAMPLE_IDS {
            samples.push((id, resources.waveform(id)?));
        }
        if samples.iter().any(|(_, sample)| sample.is_some()) {
            for (id, sample) in samples {
                let sample = sample.ok_or("Original frontend sample cycle is incomplete.")?;
                check_sample(sample)?;
                if bundle.len() + 6 + sample.len() > MAX_BUNDLE_BYTES {
                    return Err(
                        "Original frontend resources exceed the bounded data import.".to_owned(),
                    );
                }
                bundle.extend_from_slice(&(SAMPLE_RECORD | id).to_le_bytes());
                bundle.extend_from_slice(&(sample.len() as u32).to_le_bytes());
                bundle.extend_from_slice(sample);
            }
        }
        text::append(&resources, &mut bundle)?;
        if let Some(bytes) = resources.readout_units()? {
            units::decode(bytes)?;
            if bundle.len() + 6 + bytes.len() > MAX_BUNDLE_BYTES {
                return Err("Original frontend resources exceed the bounded import.".to_owned());
            }
            bundle.extend_from_slice(&units::RECORD.to_le_bytes());
            bundle.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            bundle.extend_from_slice(bytes);
        }
        templates::append(&resources, &mut bundle)?;
        credits::append(&resources, &mut bundle)?;
        startup::append(&resources, &mut bundle)?;
        names::append(&resources, &mut bundle)?;
        cd::append(&resources, &mut bundle)?;
        editor_icons::append(&resources, &mut bundle)?;
        results::append(&resources, &mut bundle)?;
        multiplayer_art::append(&resources, &mut bundle)?;
        multiplayer_art::append_click(&resources, &mut bundle)?;
        video::append(&resources, &mut bundle)?;
        if let Some(dib) = resources.optional_bitmap(231, 2057)? {
            decode_statistics_background(dib)?;
            if bundle
                .len()
                .checked_add(STATISTICS_WIRE_BYTES)
                .is_none_or(|length| length > MAX_BUNDLE_BYTES)
            {
                return Err("Original statistics background exceeds the bounded import.".to_owned());
            }
            bundle.extend_from_slice(&STATISTICS_RECORD.to_le_bytes());
            bundle.extend_from_slice(&(dib.len() as u32).to_le_bytes());
            bundle.extend_from_slice(dib);
        }
        if let Some(dib) = resources.optional_bitmap(290, 2057)? {
            decode_mission_failure_background(dib)?;
            if bundle
                .len()
                .checked_add(MISSION_FAILURE_WIRE_BYTES)
                .is_none_or(|length| length > MAX_BUNDLE_BYTES)
            {
                return Err(
                    "Original mission failure background exceeds the bounded import.".to_owned(),
                );
            }
            bundle.extend_from_slice(&MISSION_FAILURE_RECORD.to_le_bytes());
            bundle.extend_from_slice(&(dib.len() as u32).to_le_bytes());
            bundle.extend_from_slice(dib);
        }
        let faces = [
            resources.optional_bitmap(238, 2057)?,
            resources.optional_bitmap(239, 2057)?,
        ];
        if faces.iter().any(Option::is_some) {
            let mut payload = Vec::with_capacity(MISSION_FACES_WIRE_BYTES - 6);
            for (id, dib) in [238_u16, 239].into_iter().zip(faces) {
                let dib = dib.ok_or("Original Missions button face group is incomplete.")?;
                if dib.len() != MISSION_FACE_DIB_BYTES {
                    return Err(
                        "Original Missions button face has an unsupported indexed profile."
                            .to_owned(),
                    );
                }
                payload.extend_from_slice(&id.to_le_bytes());
                payload.extend_from_slice(
                    &u32::try_from(dib.len())
                        .map_err(|_| "Missions button face is too large.")?
                        .to_le_bytes(),
                );
                payload.extend_from_slice(dib);
            }
            decode_mission_start_faces(&payload)?;
            if bundle
                .len()
                .checked_add(MISSION_FACES_WIRE_BYTES)
                .is_none_or(|size| size > MAX_BUNDLE_BYTES)
            {
                return Err("Original Missions button faces exceed the bounded import.".to_owned());
            }
            bundle.extend_from_slice(&MISSION_FACES_RECORD.to_le_bytes());
            bundle.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            bundle.extend_from_slice(&payload);
        }
        Ok(bundle)
    }
}

fn decode_mission_start_faces(bytes: &[u8]) -> Result<[MenuImage; 2], String> {
    if bytes.len() != MISSION_FACES_WIRE_BYTES - 6 {
        return Err(
            "Original Missions button faces have an unsupported group envelope.".to_owned(),
        );
    }
    let decode = |at: usize, id: u16| {
        if word(bytes, at)? != id || dword(bytes, at + 2)? as usize != MISSION_FACE_DIB_BYTES {
            return Err(
                "Original Missions button faces are incomplete, duplicate or reordered.".to_owned(),
            );
        }
        let dib = region(bytes, at + 6, MISSION_FACE_DIB_BYTES)?;
        if dword(dib, 8)? != 88 || !matches!(dword(dib, 32)?, 0 | 256) {
            return Err(
                "Original Missions button face has an unsupported indexed profile.".to_owned(),
            );
        }
        decode_dib(id, 70, 88, dib)
    };
    Ok([decode(0, 238)?, decode(6 + MISSION_FACE_DIB_BYTES, 239)?])
}

fn decode_mission_failure_background(bytes: &[u8]) -> Result<MenuImage, String> {
    if bytes.len() != MISSION_FAILURE_DIB_BYTES
        || word(bytes, 14)? != 8
        || !matches!(dword(bytes, 32)?, 0 | 256)
    {
        return Err(
            "Original mission failure background has an unsupported DIB envelope.".to_owned(),
        );
    }
    decode_dib(290, 366, 317, bytes)
}

fn decode_statistics_background(bytes: &[u8]) -> Result<MenuImage, String> {
    if bytes.len() != STATISTICS_DIB_BYTES || word(bytes, 14)? != 8 {
        return Err("Original statistics background has an unsupported DIB envelope.".to_owned());
    }
    decode_dib(231, 630, 360, bytes)
}

fn check_sample(bytes: &[u8]) -> Result<(), String> {
    // Envelope only. The existing platform decoder validates actual WAV data
    // on the serialized source worker; no second WAV decoder is introduced.
    if bytes.len() < 12
        || bytes.len() > MAX_SAMPLE_BYTES
        || bytes.get(..4) != Some(b"RIFF")
        || bytes.get(8..12) != Some(b"WAVE")
        || u64::from(dword(bytes, 4)?) + 8 != bytes.len() as u64
    {
        return Err(
            "Original frontend sample has a corrupt or unsupported WAVE envelope.".to_owned(),
        );
    }
    Ok(())
}

fn region(bytes: &[u8], offset: usize, length: usize) -> Result<&[u8], String> {
    let end = offset
        .checked_add(length)
        .ok_or("Menu resource range overflows.")?;
    bytes
        .get(offset..end)
        .ok_or_else(|| "Truncated original menu resource.".to_owned())
}

fn word(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let data = region(bytes, offset, 2)?;
    Ok(u16::from_le_bytes([data[0], data[1]]))
}

fn dword(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let data = region(bytes, offset, 4)?;
    Ok(u32::from_le_bytes([data[0], data[1], data[2], data[3]]))
}

fn decode_dib(id: u16, width: u16, height: u16, dib: &[u8]) -> Result<MenuImage, String> {
    if dword(dib, 0)? != 40
        || dword(dib, 4)? != u32::from(width)
        || (dword(dib, 8)? as i32).unsigned_abs() != u32::from(height)
        || word(dib, 12)? != 1
        || word(dib, 14)? != 8
        || dword(dib, 16)? != 0
    {
        return Err(format!(
            "Menu bitmap {id} does not match its observed indexed DIB profile."
        ));
    }
    let palette_size = match dword(dib, 32)? {
        0 => 256,
        count @ 1..=256 => count as usize,
        _ => return Err("Menu bitmap palette exceeds 256 colors.".to_owned()),
    };
    let palette = region(dib, 40, palette_size * 4)?;
    let size = (usize::from(width), usize::from(height));
    let rows = region(dib, 40 + palette.len(), dib::stride(size.0, 8) * size.1)?;
    let top_down = (dword(dib, 8)? as i32) < 0;
    // These original buttons include their own opaque parchment backdrop.
    let rgba = dib::indexed_rgba(palette, rows, size, 8, top_down, None)
        .ok_or("Truncated original menu resource.")?;
    Ok(MenuImage {
        id,
        width,
        height,
        rgba,
    })
}
