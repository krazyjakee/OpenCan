const GREEN: [u8; 4] = [4, 100, 30, 255];

fn image(width: u16, height: u16, indexed: bool, rows: &[u8]) -> Vec<u8> {
    let mut bytes = b"IMG\x1a\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&(if indexed { 0x8008_u16 } else { 1_u16 }).to_le_bytes());
    if indexed {
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&GREEN[..3]);
    }
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(rows);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

pub(crate) fn landscape(mismatched_color: bool, scalar: u32) -> Vec<u8> {
    let mut bytes = b"LND\x1a\0\0\0\0".to_vec();
    bytes.extend_from_slice(&1920_u32.to_le_bytes());
    bytes.extend_from_slice(&696_u32.to_le_bytes());
    bytes.extend_from_slice(&scalar.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u32.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    if mismatched_color {
        bytes.extend_from_slice(&image(1, 1, true, &[1]));
    } else {
        bytes.extend_from_slice(&image(1920, 696, true, &vec![1; 1920 * 696]));
    }
    let mut rows = vec![0; 240 * 696];
    rows[0] = 1;
    bytes.extend_from_slice(&image(1920, 696, false, &rows));
    bytes.extend_from_slice(&image(1, 1, false, &[0]));
    bytes.extend_from_slice(&image(1, 1, false, &[0]));
    for name in [b"Theme".as_slice(), b"Water".as_slice()] {
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name);
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

pub(crate) fn supported_walk_landscape() -> Vec<u8> {
    let mut bytes = landscape(false, 0);
    let offset = {
        let land = w2_formats::landscape::LandscapeRecord::parse(&bytes).unwrap();
        land.images[1].rows.as_ptr() as usize - bytes.as_ptr() as usize
    };
    bytes[offset..offset + 240 * 696].fill(0);
    bytes[offset + 240 * 200..offset + 240 * 696].fill(0xff);
    bytes
}
