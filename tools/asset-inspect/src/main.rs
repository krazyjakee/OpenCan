use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::ExitCode;
use w2_assets::AssetSource;

#[derive(Default)]
struct Inspection {
    entry: Option<String>,
    summary: bool,
    check_images: bool,
    frames: bool,
    profile: Option<ImportProfile>,
    known_mission_crc: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImportProfile {
    MissionDat,
    MissionLev,
    Start,
    MonoBmp,
}

fn inspect_import(bytes: &[u8], profile: ImportProfile, known_crc: bool) -> std::io::Result<()> {
    use w2_formats::legacy_terrain::{LegacyTerrainRecord, StartTerrainLibrary, TerrainGraphic};
    let terrain = |record: LegacyTerrainRecord<'_>| {
        match record.graphic {
            TerrainGraphic::EmbeddedMask {
                width,
                height,
                packed,
            } => println!(
                "Legacy terrain: modes {:?}, embedded {width} × {height} mask, {} packed bytes",
                record.modes,
                packed.len()
            ),
            TerrainGraphic::SeededThumbnail(thumbnail) => {
                let decoded = thumbnail.decode();
                println!(
                    "Legacy terrain: modes {:?}, seeded 160 × 58 thumbnail, {} encoded / {} decoded bytes",
                    record.modes,
                    thumbnail.raw_bytes().len(),
                    decoded.len()
                );
            }
        }
        println!(
            "Generator words retained: {}; narrow strings retained: {}",
            record.generator_words.len(),
            record.names.len()
        );
    };
    match profile {
        ImportProfile::MissionDat => {
            let descriptor = w2_formats::mission_descriptor::MissionDescriptor::parse(bytes)
                .map_err(std::io::Error::other)?;
            println!(
                "Mission DAT: {} checked fields; frontend three-byte decimal conversion; {} source bytes",
                descriptor.values().len(),
                descriptor.raw_bytes().len()
            );
            for (name, value) in w2_formats::mission_descriptor::FIELD_NAMES
                .iter()
                .zip(descriptor.values())
            {
                println!("{name}={value}");
            }
        }
        ImportProfile::MissionLev => {
            use w2_formats::mission_lev::{CrcPolicy, MissionLev};
            let policy = if known_crc {
                CrcPolicy::KnownOriginalMissions
            } else {
                CrcPolicy::Strict
            };
            let mission =
                MissionLev::parse_with_policy(bytes, policy).map_err(std::io::Error::other)?;
            println!(
                "Mission LEV: {} decoded bytes; integrity {:?}",
                mission.payload().len(),
                mission.integrity()
            );
            terrain(mission.record());
        }
        ImportProfile::Start => {
            let library = StartTerrainLibrary::parse(bytes).map_err(std::io::Error::other)?;
            println!("Start terrain library: {} records", library.records.len());
            for record in library.records {
                terrain(record);
            }
        }
        ImportProfile::MonoBmp => {
            let bitmap =
                w2_formats::mono_bitmap::MonoBitmap::parse(bytes).map_err(std::io::Error::other)?;
            println!(
                "Mono BMP: {} × {}, top-down {}, {} bytes per aligned row",
                bitmap.width, bitmap.height, bitmap.top_down, bitmap.row_stride
            );
        }
    }
    Ok(())
}

fn inspect_image(bytes: &[u8]) -> std::io::Result<()> {
    let image = w2_formats::image::ImageRecord::parse(bytes).map_err(std::io::Error::other)?;
    println!(
        "IMG structure: {} × {}, depth {:?}, {} bytes per packed row",
        image.width, image.height, image.depth, image.row_bytes
    );
    println!(
        "Embedded name: {} bytes; palette: {:?}; packed payload: {} bytes",
        image.name.len(),
        image.palette.as_ref().map(|palette| palette.len()),
        image.rows.len()
    );
    println!(
        "Stored indices and raw RGB entries are separate; display orientation and transparency remain unverified."
    );
    Ok(())
}

fn inspect_sprite(bytes: &[u8], show_frames: bool) -> std::io::Result<()> {
    // Marker selects an established reader; a failed compressed profile must
    // not silently become a different format interpretation.
    let name_end = bytes.get(8..).and_then(|tail| {
        tail.iter()
            .take(w2_formats::sprite::MAX_SPRITE_NAME_BYTES + 1)
            .position(|byte| *byte == 0)
    });
    let marker = name_end
        .and_then(|end| bytes.get(9 + end..11 + end))
        .map(|raw| u16::from_le_bytes([raw[0], raw[1]]));
    if marker == Some(w2_formats::theme_sprite::SUPPORTED_THEME_SPRITE_MARKER) {
        let sprite = w2_formats::theme_sprite::PlainThemeSprite::parse(bytes)
            .map_err(std::io::Error::other)?;
        println!(
            "SPR plain metadata: marker 0x{:04x}, palette {}, aggregate {:?}, {} stored pixel bytes",
            sprite.marker(),
            sprite.palette().entry_count,
            sprite.aggregate(),
            sprite.blob().len()
        );
        if show_frames {
            for (index, frame) in sprite.frames().enumerate() {
                let record = frame.record();
                print_frame(
                    index,
                    record.word,
                    record.left,
                    record.top,
                    record.right,
                    record.bottom,
                );
            }
        }
    } else {
        let envelope =
            w2_formats::sprite::SpriteEnvelope::parse(bytes).map_err(std::io::Error::other)?;
        let layout = w2_formats::sprite_layout::SpriteLayout::parse(&envelope)
            .map_err(std::io::Error::other)?;
        println!(
            "SPR metadata: marker 0x{:04x}, palette {}, auxiliary {}, aggregate {:?}, blob offset {}, {} stored bytes",
            envelope.marker,
            envelope.palette_entry_count,
            layout.auxiliary_count(),
            layout.aggregate(),
            layout.blob_offset(),
            layout.blob().len()
        );
        if show_frames {
            for (index, record) in layout.frames().enumerate() {
                print_frame(
                    index,
                    record.word,
                    record.left,
                    record.top,
                    record.right,
                    record.bottom,
                );
            }
        }
    }
    println!(
        "Frame rectangles retain signed origins; animation phase and world placement belong to the caller."
    );
    Ok(())
}

fn print_frame(index: usize, word: u32, left: i16, top: i16, right: i16, bottom: i16) {
    println!(
        "Frame {index}: word=0x{word:08x} origin=({left},{top}) rectangle=({left},{top},{right},{bottom}) extent={}x{}",
        i32::from(right) - i32::from(left),
        i32::from(bottom) - i32::from(top)
    );
}

fn inspect_themes(root: PathBuf, selected: Option<String>) -> std::io::Result<()> {
    use w2_assets::theme_catalog::{ThemeCatalog, ThemeKind};
    let source = w2_assets::NativeDirectory::open(&root).map_err(std::io::Error::other)?;
    let catalog = ThemeCatalog::from_directory(&source).map_err(std::io::Error::other)?;
    println!("Asset root: {}", root.display());
    if let Some(selected) = selected {
        let (kind, name) = selected.split_once(':').ok_or_else(|| {
            std::io::Error::other("--theme requires level:<name> or water:<name>")
        })?;
        let kind = match kind {
            "level" => ThemeKind::Level,
            "water" => ThemeKind::Water,
            _ => {
                return Err(std::io::Error::other(
                    "--theme requires level:<name> or water:<name>",
                ));
            }
        };
        let variant = catalog
            .variant(kind, name)
            .ok_or_else(|| std::io::Error::other(format!("Unknown theme variant: {selected}")))?;
        println!(
            "Theme {:?}/{}: archive {:?}, sidecar {:?}",
            kind,
            variant.name,
            variant.archive.status(),
            variant.sidecar.status()
        );
        let archive = catalog
            .load_archive(&source, kind, name)
            .map_err(std::io::Error::other)?;
        println!(
            "Resolved archive: {}; missing roles: {:?}",
            archive.info().path,
            archive.missing_required_roles()
        );
        for entry in archive.entries() {
            println!(
                "{}\toffset={}\tbytes={}\trole={:?}\tmetadata={:?}\tdiagnostics={:?}",
                entry.name,
                entry.offset,
                entry.length,
                entry.role,
                entry.metadata,
                entry.diagnostics
            );
        }
        // Missing/opaque sidecars are explicit catalogue status, not invented
        // coefficients and not a reason to hide usable archive diagnostics.
    } else {
        for variant in catalog.variants() {
            println!(
                "Theme {:?}/{}: archive {:?}, sidecar {:?}",
                variant.kind,
                variant.name,
                variant.archive.status(),
                variant.sidecar.status()
            );
        }
        for extra in catalog.extras() {
            println!(
                "Unassigned theme file: {} ({} bytes)",
                extra.path, extra.bytes
            );
        }
    }
    Ok(())
}

fn inspect(path: PathBuf, inspection: Inspection) -> std::io::Result<()> {
    // Inspect stable filesystem node types before open: opening a FIFO for
    // reading can otherwise wait for a writer before any byte limit applies.
    // Explicit file paths may still resolve through a symlink to a regular file.
    if !std::fs::metadata(&path)?.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Resource {} must be a regular file", path.display()),
        ));
    }
    let mut file = File::open(&path)?;
    let length = file.metadata()?.len();
    let mut prefix = Vec::with_capacity(32);
    (&mut file).take(32).read_to_end(&mut prefix)?;
    inspect_resource(&path.to_string_lossy(), length, &prefix, inspection, || {
        let maximum = w2_formats::archive::MAX_ARCHIVE_BYTES as u64;
        file.seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::new();
        (&mut file).take(maximum + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > maximum {
            return Err(std::io::Error::other(
                "Resource grew beyond the inspection limit",
            ));
        }
        Ok(bytes)
    })
}

fn inspect_from_root(root: PathBuf, path: PathBuf, inspection: Inspection) -> std::io::Result<()> {
    let relative = path.to_str().ok_or_else(|| {
        std::io::Error::other("Relative asset filename must use the supported ASCII path profile")
    })?;
    let source = w2_assets::NativeDirectory::open(&root).map_err(std::io::Error::other)?;
    let data = source.read(relative).map_err(std::io::Error::other)?;
    println!("Asset root: {}", root.display());
    println!("Resolved asset: {}", data.info.path);
    let label = root.join(&data.info.path);
    let prefix = data.bytes[..data.bytes.len().min(32)].to_vec();
    inspect_resource(
        &label.to_string_lossy(),
        data.info.bytes,
        &prefix,
        inspection,
        || Ok(data.bytes),
    )
}

fn inspect_resource(
    label: &str,
    length: u64,
    prefix: &[u8],
    inspection: Inspection,
    load: impl FnOnce() -> std::io::Result<Vec<u8>>,
) -> std::io::Result<()> {
    println!("File: {label}");
    println!("Bytes: {length}");
    if let Some(profile) = inspection.profile {
        if inspection.known_mission_crc && profile != ImportProfile::MissionLev {
            return Err(std::io::Error::other(
                "--allow-known-mission-crc requires --profile mission-lev",
            ));
        }
        if inspection.entry.is_some()
            || inspection.frames
            || inspection.check_images
            || inspection.summary
        {
            return Err(std::io::Error::other(
                "--profile cannot combine with archive/frame inspection flags",
            ));
        }
        let maximum = match profile {
            ImportProfile::MissionDat => w2_formats::mission_descriptor::MAX_DESCRIPTOR_BYTES,
            ImportProfile::MissionLev => w2_formats::mission_lev::MAX_COMPRESSED_LEV_BYTES,
            ImportProfile::Start => 5 * w2_formats::legacy_terrain::MAX_TERRAIN_RECORD_BYTES + 6,
            ImportProfile::MonoBmp => w2_formats::mono_bitmap::MAX_BITMAP_BYTES,
        };
        if length > maximum as u64 {
            return Err(std::io::Error::other(
                "Resource exceeds selected import profile limit",
            ));
        }
        let bytes = load()?;
        return inspect_import(&bytes, profile, inspection.known_mission_crc);
    }
    if inspection.known_mission_crc {
        return Err(std::io::Error::other(
            "--allow-known-mission-crc requires --profile mission-lev",
        ));
    }
    let kind = w2_formats::identify(prefix);
    println!("Observed signature: {kind:?}");
    if kind != w2_formats::FileKind::Directory
        && (inspection.entry.is_some() || inspection.check_images)
    {
        return Err(std::io::Error::other(
            "--entry and --check-images require a DIR archive",
        ));
    }
    if inspection.frames
        && kind != w2_formats::FileKind::Sprite
        && !(kind == w2_formats::FileKind::Directory && inspection.entry.is_some())
    {
        return Err(std::io::Error::other(
            "--frames requires a SPR or --entry selecting a SPR",
        ));
    }
    if matches!(
        kind,
        w2_formats::FileKind::Image
            | w2_formats::FileKind::Directory
            | w2_formats::FileKind::Sprite
            | w2_formats::FileKind::Game
            | w2_formats::FileKind::Landscape
            | w2_formats::FileKind::Options
            | w2_formats::FileKind::Weapons
    ) {
        let maximum = w2_formats::archive::MAX_ARCHIVE_BYTES as u64;
        if length > maximum {
            return Err(std::io::Error::other(
                "Resource exceeds the 64 MiB inspection limit",
            ));
        }
        let bytes = load()?;
        match kind {
            w2_formats::FileKind::Image => {
                inspect_image(&bytes)?;
            }
            w2_formats::FileKind::Sprite => inspect_sprite(&bytes, inspection.frames)?,
            w2_formats::FileKind::Directory => {
                let archive =
                    w2_formats::archive::Directory::parse(&bytes).map_err(std::io::Error::other)?;
                let opaque = archive
                    .entries()
                    .iter()
                    .filter(|entry| entry.nested_length.is_none())
                    .count();
                println!(
                    "DIR index: {} entries, marker {}, index offset {}",
                    archive.entries().len(),
                    archive.index_marker,
                    archive.index_offset
                );
                println!(
                    "Unexplained payloads: {opaque}; unindexed payload bytes: {}",
                    archive.unindexed_payload_bytes
                );
                if let Some(name) = inspection.entry {
                    let entry = archive.get(&name).ok_or_else(|| {
                        std::io::Error::other(format!("Archive entry not found: {name}"))
                    })?;
                    println!("Selected entry: {} ({:?})", entry.name, entry.kind);
                    if inspection.frames && entry.kind != w2_formats::FileKind::Sprite {
                        return Err(std::io::Error::other(
                            "--frames requires a selected SPR resource",
                        ));
                    }
                    match entry.kind {
                        w2_formats::FileKind::Image => inspect_image(entry.data)?,
                        w2_formats::FileKind::Sprite => {
                            inspect_sprite(entry.data, inspection.frames)?
                        }
                        other => {
                            return Err(std::io::Error::other(format!(
                                "Selected entry is not a supported IMG/SPR resource: {other:?}"
                            )));
                        }
                    }
                } else if !inspection.summary {
                    for entry in archive.entries() {
                        println!(
                            "{}\toffset={}\tbytes={}\tkind={:?}\tnested_length={:?}",
                            entry.name,
                            entry.offset,
                            entry.data.len(),
                            entry.kind,
                            entry.nested_length
                        );
                    }
                }
                if inspection.check_images {
                    let mut checked = 0;
                    for entry in archive.entries() {
                        if entry.kind == w2_formats::FileKind::Image {
                            w2_formats::image::ImageRecord::parse(entry.data).map_err(|error| {
                                std::io::Error::other(format!("{}: {error}", entry.name))
                            })?;
                            checked += 1;
                        }
                    }
                    println!("Checked IMG records: {checked}; borrowed packed rows, no expansion");
                }
                println!(
                    "Archive inspection borrows stored payloads; no decoded caches are written."
                );
            }
            w2_formats::FileKind::Game => {
                let (record, suffix) =
                    w2_formats::game_config::GameConfigRecord::parse_prefix(&bytes)
                        .map_err(std::io::Error::other)?;
                println!(
                    "GAME header: {} bytes, layout tag 0x500; {} suffix bytes",
                    record.raw_bytes().len(),
                    suffix.len()
                );
                println!("Configuration fields remain opaque and are not validated match rules.");
            }
            w2_formats::FileKind::Landscape => {
                let landscape = w2_formats::landscape::LandscapeRecord::parse(&bytes)
                    .map_err(std::io::Error::other)?;
                println!(
                    "LND container: {} × {}, opaque array counts {}/{}",
                    landscape.width,
                    landscape.height,
                    landscape.first_count,
                    landscape.second_count
                );
                for (index, image) in landscape.images.iter().enumerate() {
                    println!(
                        "IMG {index}: {} × {}, {:?}, {} packed bytes, palette {:?}",
                        image.width,
                        image.height,
                        image.depth,
                        image.rows.len(),
                        image.palette.as_ref().map(|palette| palette.len())
                    );
                }
                println!(
                    "Terrain scalar: 0x{:08x}; visual IMG ordinal 0, mono collision ordinal 1",
                    landscape.opaque_scalar
                );
                for (index, name) in landscape.names.iter().enumerate() {
                    println!("Footer name {index}: {:?}", String::from_utf8_lossy(name));
                }
                println!(
                    "Placement arrays retain stored order; this command does not generate terrain or apply borders."
                );
            }
            w2_formats::FileKind::Options => {
                let options = w2_formats::schemes::OptionScheme::parse(&bytes)
                    .map_err(std::io::Error::other)?;
                println!(
                    "OPT opaque profile: {:?}, {} settings bytes",
                    options.profile(),
                    options.settings_bytes().len()
                );
                println!(
                    "No padding or conversion; versions, defaults and rule fields remain unverified."
                );
            }
            w2_formats::FileKind::Weapons => {
                let weapons = w2_formats::schemes::WeaponScheme::parse(&bytes)
                    .map_err(std::io::Error::other)?;
                println!(
                    "WEP container: {} bytes, {} records of {} bytes, {} prefix bytes",
                    weapons.raw_bytes().len(),
                    w2_formats::schemes::WEAPON_COUNT,
                    w2_formats::schemes::WEAPON_RECORD_BYTES,
                    weapons.guid_prefix().len()
                );
                println!(
                    "Record ordinals do not establish gameplay dispatch IDs; weapon fields remain opaque."
                );
            }
            _ => unreachable!(),
        }
    }
    println!("Signature identification does not establish a complete format schema.");
    Ok(())
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let mut path = None;
    let mut root = None;
    let mut inspection = Inspection::default();
    let mut themes = false;
    let mut theme = None;
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--asset-root") if root.is_none() => {
                let Some(directory) = arguments.next() else {
                    eprintln!("--asset-root requires a directory");
                    return ExitCode::from(2);
                };
                root = Some(PathBuf::from(directory));
            }
            Some("--entry") if inspection.entry.is_none() => {
                let Some(name) = arguments.next().and_then(|value| value.into_string().ok()) else {
                    eprintln!("--entry requires an archive entry name");
                    return ExitCode::from(2);
                };
                inspection.entry = Some(name);
            }
            Some("--frames") if !inspection.frames => inspection.frames = true,
            Some("--profile") if inspection.profile.is_none() => {
                inspection.profile =
                    match arguments.next().as_deref().and_then(|value| value.to_str()) {
                        Some("mission-dat") => Some(ImportProfile::MissionDat),
                        Some("mission-lev") => Some(ImportProfile::MissionLev),
                        Some("start") => Some(ImportProfile::Start),
                        Some("mono-bmp") => Some(ImportProfile::MonoBmp),
                        _ => {
                            eprintln!(
                                "--profile requires mission-dat, mission-lev, start or mono-bmp"
                            );
                            return ExitCode::from(2);
                        }
                    };
            }
            Some("--allow-known-mission-crc") if !inspection.known_mission_crc => {
                inspection.known_mission_crc = true
            }
            Some("--themes") if !themes => themes = true,
            Some("--theme") if theme.is_none() => {
                let Some(name) = arguments.next().and_then(|value| value.into_string().ok()) else {
                    eprintln!("--theme requires level:<name> or water:<name>");
                    return ExitCode::from(2);
                };
                theme = Some(name);
            }
            Some("--summary") if !inspection.summary => inspection.summary = true,
            Some("--check-images") if !inspection.check_images => inspection.check_images = true,
            _ if path.is_none() && !argument.to_string_lossy().starts_with("--") => {
                path = Some(PathBuf::from(argument));
            }
            _ => {
                eprintln!(
                    "Unknown or repeated inspection argument: {}",
                    argument.to_string_lossy()
                );
                return ExitCode::from(2);
            }
        }
    }
    let result = if themes || theme.is_some() {
        if (themes && theme.is_some())
            || path.is_some()
            || inspection.entry.is_some()
            || inspection.summary
            || inspection.check_images
            || inspection.frames
            || inspection.profile.is_some()
            || inspection.known_mission_crc
            || root.is_none()
        {
            eprintln!(
                "Theme inspection requires --asset-root, one of --themes/--theme, and no resource path or resource flags"
            );
            return ExitCode::from(2);
        }
        inspect_themes(root.unwrap(), theme)
    } else {
        let Some(path) = path else {
            eprintln!(
                "Usage: w2-asset-inspect [--asset-root <directory>] <resource-path> [--entry <name>] [--summary] [--check-images] [--frames]\n       w2-asset-inspect --asset-root <directory> [--themes | --theme <level:name|water:name>]\n       w2-asset-inspect <resource-path> --profile <mission-dat|mission-lev|start|mono-bmp> [--allow-known-mission-crc]"
            );
            return ExitCode::from(2);
        };
        match root {
            Some(root) => inspect_from_root(root, path, inspection),
            None => inspect(path, inspection),
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("asset-inspect: {error}");
            ExitCode::FAILURE
        }
    }
}
