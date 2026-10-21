//! Small test-owned encoders. They deliberately permit malformed declarations;
//! production readers alone decide whether the resulting bytes are accepted.

pub(super) fn put32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

pub(super) fn length(bytes: &mut [u8]) {
    let size = u32::try_from(bytes.len()).unwrap();
    put32(bytes, 4, size);
}

pub(super) struct Archive {
    pub bytes: Vec<u8>,
    pub index: usize,
    pub nodes: Vec<usize>,
}

pub(super) fn archive(entries: &[(&str, &[u8])]) -> Archive {
    use w2_formats::archive::{BUCKETS, name_bucket};
    let mut bytes = b"DIR\x1a\0\0\0\0\0\0\0\0".to_vec();
    let mut positions = Vec::new();
    for (_, payload) in entries {
        positions.push(bytes.len());
        bytes.extend_from_slice(payload);
    }
    let index = bytes.len();
    bytes.resize(index + 4 + BUCKETS * 4, 0);
    put32(&mut bytes, index, 10);
    let mut heads = [0_u32; BUCKETS];
    let mut nodes = Vec::new();
    for ((name, payload), position) in entries.iter().zip(positions) {
        let relative = bytes.len() - index;
        nodes.push(bytes.len());
        let bucket = name_bucket(name);
        for word in [heads[bucket], position as u32, payload.len() as u32] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        heads[bucket] = relative as u32;
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        while !(bytes.len() - index).is_multiple_of(4) {
            bytes.push(0xa5);
        }
    }
    for (bucket, head) in heads.into_iter().enumerate() {
        put32(&mut bytes, index + 4 + bucket * 4, head);
    }
    length(&mut bytes);
    put32(&mut bytes, 8, index as u32);
    Archive {
        bytes,
        index,
        nodes,
    }
}

pub(super) fn image(
    name: &[u8],
    depth: u16,
    width: u16,
    height: u16,
    palette: Option<&[[u8; 3]]>,
    rows: &[u8],
) -> Vec<u8> {
    let mut bytes = b"IMG\x1a\0\0\0\0".to_vec();
    bytes.extend_from_slice(name);
    bytes.push(0);
    bytes.extend_from_slice(&depth.to_le_bytes());
    if let Some(palette) = palette {
        bytes.extend_from_slice(&(palette.len() as u16).to_le_bytes());
        for rgb in palette {
            bytes.extend_from_slice(rgb);
        }
    }
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(rows);
    length(&mut bytes);
    bytes
}

pub(super) struct Landscape {
    pub bytes: Vec<u8>,
    pub counts: [usize; 2],
    pub images: [usize; 4],
    pub names: [usize; 2],
}

pub(super) fn landscape() -> Landscape {
    let mut bytes = b"LND\x1a\0\0\0\0".to_vec();
    for word in [1920_u32, 696, 0x8000_0001] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let counts = [bytes.len(), bytes.len() + 12];
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&[0xa5; 8]);
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    let mut images = [0; 4];
    for (ordinal, offset) in images.iter_mut().enumerate() {
        *offset = bytes.len();
        let record = if ordinal == 0 {
            image(b"", 0x8008, 2, 1, Some(&[[5, 7, 11]]), &[0, 1])
        } else {
            image(b"", 1, 9, 1, None, &[1 << ordinal, 1])
        };
        bytes.extend_from_slice(&record);
    }
    let mut names = [0; 2];
    for (offset, name) in names.iter_mut().zip([
        b"Data/Level/Synthetic".as_slice(),
        b"Data/Water/Synthetic".as_slice(),
    ]) {
        *offset = bytes.len();
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name);
    }
    length(&mut bytes);
    Landscape {
        bytes,
        counts,
        images,
        names,
    }
}

pub(super) fn sprite(groups: &[[u32; 3]], blob: &[u8]) -> Vec<u8> {
    let mut bytes = b"SPR\x1a\0\0\0\0Synthetic\0".to_vec();
    bytes.extend_from_slice(&0xc008_u16.to_le_bytes());
    bytes.extend_from_slice(&80_u16.to_le_bytes());
    bytes.extend_from_slice(&[0x42; 240]);
    bytes.extend_from_slice(&(groups.len() as u16).to_le_bytes());
    for group in groups {
        for word in group {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    //No frames: this corpus exercises owned packed groups independently of
    //the separately checked frame-selector and presentation consumers.
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(blob);
    length(&mut bytes);
    bytes
}
