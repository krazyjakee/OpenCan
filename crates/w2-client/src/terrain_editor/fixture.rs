//! Entirely synthetic files shared by the editor's normal-client acceptance.
use super::*;

pub(crate) fn image(width: u16, height: u16, indexed: bool, rows: &[u8]) -> Vec<u8> {
    let mut bytes = b"IMG\x1a\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&(if indexed { 0x8008u16 } else { 1u16 }).to_le_bytes());
    if indexed {
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&[10, 20, 30]);
    }
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(rows);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

pub(crate) fn landscape() -> Arc<[u8]> {
    let mut bytes = b"LND\x1a\0\0\0\0".to_vec();
    for word in [WIDTH as u32, HEIGHT as u32, 0, 2, 800, 150, 860, 150, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let mut drawing = vec![0; MASK_BYTES];
    drawing[240 * 200..].fill(255);
    let mut color = vec![0; WIDTH * HEIGHT];
    color[WIDTH * 200..].fill(1);
    bytes.extend_from_slice(&image(WIDTH as u16, HEIGHT as u16, true, &color));
    bytes.extend_from_slice(&image(WIDTH as u16, HEIGHT as u16, false, &drawing));
    bytes.extend_from_slice(&image(
        WIDTH as u16,
        HEIGHT as u16,
        false,
        &vec![0; MASK_BYTES],
    ));
    bytes.extend_from_slice(&image(240, 87, false, &vec![0; 30 * 87]));
    for name in ["Data/Level/Synthetic", "Data/Water/Synthetic"] {
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name.as_bytes());
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    Arc::from(bytes)
}

/// Five native frontend records. The deliberately different archived thumbnail
/// proves that selecting a seed must generate full terrain, not enlarge a thumb.
pub(crate) fn start_library(embedded_slot: Option<usize>) -> Vec<u8> {
    let mut bytes = 0x154u16.to_le_bytes().to_vec();
    bytes.extend_from_slice(&0u32.to_le_bytes());
    for slot in 0..5 {
        bytes.extend_from_slice(&[0, 1]);
        for word in [slot as u32 * 2, 14235 + slot as u32, 39, 96, 0] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for name in [
            format!("Synthetic terrain {}", slot + 1),
            String::new(),
            String::new(),
        ] {
            bytes.push(name.len() as u8);
            bytes.extend_from_slice(name.as_bytes());
        }
        let embedded = embedded_slot == Some(slot);
        bytes.push(u8::from(embedded));
        for name in ["CHEESE", "Purple"] {
            bytes.push(name.len() as u8);
            bytes.extend_from_slice(name.as_bytes());
        }
        if embedded {
            bytes.extend_from_slice(&1920u16.to_le_bytes());
            bytes.extend_from_slice(&696u16.to_le_bytes());
            let mut rows = vec![0; MASK_BYTES];
            rows[240 * 100] = 0x40;
            rows[240 * 200..].fill(255);
            bytes.extend_from_slice(&rows);
        } else {
            let mut runs = Vec::new();
            let mut remaining = w2_formats::legacy_terrain::THUMBNAIL_BYTES;
            while remaining != 0 {
                let count = remaining.min(127);
                runs.extend_from_slice(&[0x80 | count as u8, 0x55]);
                remaining -= count;
            }
            bytes.extend_from_slice(&(8 + runs.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&(runs.len() as u32).to_le_bytes());
            bytes.extend_from_slice(
                &(w2_formats::legacy_terrain::THUMBNAIL_BYTES as u32).to_le_bytes(),
            );
            bytes.extend_from_slice(&runs);
        }
    }
    let length = bytes.len() as u32;
    bytes[2..6].copy_from_slice(&length.to_le_bytes());
    bytes
}

pub(crate) fn theme() -> Vec<u8> {
    let mut entries = vec![
        (
            "text.img".to_owned(),
            image(256, 256, true, &vec![1; 256 * 256]),
        ),
        (
            "soil.img".to_owned(),
            image(256, 256, true, &vec![1; 256 * 256]),
        ),
        ("grass.img".to_owned(), image(129, 1, true, &[1; 129])),
        ("bridge-l.img".to_owned(), image(64, 8, true, &[1; 512])),
        ("bridge.img".to_owned(), image(64, 8, true, &[1; 512])),
        ("bridge-r.img".to_owned(), image(64, 8, true, &[1; 512])),
    ];
    // The supported maximum of 32 synthetic names needs no legacy terminator.
    // Object amount is zero in these consumer tests.
    let mut index = String::new();
    for number in 0..32 {
        let name = format!("object{number}");
        index.push_str(&name);
        index.push('\n');
        entries.push((format!("{name}.inf"), b"1 0 0 0 0 0".to_vec()));
        entries.push((format!("{name}.img"), image(1, 1, true, &[1])));
    }
    entries.push(("index.txt".to_owned(), index.into_bytes()));
    archive(&entries)
}

pub(crate) fn archive<N: AsRef<str>>(entries: &[(N, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = b"DIR\x1a\0\0\0\0\0\0\0\0".to_vec();
    let mut offsets = Vec::new();
    for (_, data) in entries {
        offsets.push(bytes.len());
        bytes.extend_from_slice(data);
    }
    let base = bytes.len();
    bytes.resize(base + 4 + w2_formats::archive::BUCKETS * 4, 0);
    bytes[base..base + 4].copy_from_slice(&10u32.to_le_bytes());
    for ((name, data), offset) in entries.iter().zip(offsets) {
        let name = name.as_ref();
        let head = base + 4 + w2_formats::archive::name_bucket(name) * 4;
        let previous = u32::from_le_bytes(bytes[head..head + 4].try_into().unwrap());
        let record = (bytes.len() - base) as u32;
        bytes[head..head + 4].copy_from_slice(&record.to_le_bytes());
        for word in [previous, offset as u32, data.len() as u32] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        // DIR node offsets and padding are relative to the index base, which
        // may itself be unaligned after arbitrary synthetic payload lengths.
        while !(bytes.len() - base).is_multiple_of(4) {
            bytes.push(0);
        }
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes[8..12].copy_from_slice(&(base as u32).to_le_bytes());
    bytes
}
