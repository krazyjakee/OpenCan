pub(crate) fn sprite(count: u16, flags: u16, width: i16, height: i16) -> Vec<u8> {
    let mut bytes = b"SPR\x1a\0\0\0\0Synthetic\0".to_vec();
    bytes.extend_from_slice(&0xc008_u16.to_le_bytes());
    bytes.extend_from_slice(&80_u16.to_le_bytes());
    for entry in 0..80_u8 {
        bytes.extend_from_slice(&[entry + 1, 20, 30]);
    }
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    for word in [0_u32, 0, u32::from(count), 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    for field in [flags, 2, 2, count] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    for index in 0..count {
        bytes.extend_from_slice(&u32::from(index).to_le_bytes());
        for coordinate in [0_i16, 0, width, height] {
            bytes.extend_from_slice(&coordinate.to_le_bytes());
        }
    }
    bytes.extend((0..count).map(|index| index as u8 + 1));
    bytes.extend_from_slice(&[0x80, 0]);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}
