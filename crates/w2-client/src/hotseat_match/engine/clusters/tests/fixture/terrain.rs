//! Owned normal resource profile with complete world planes and theme inputs.
//! Reuses the published synthetic archive writer rather than another backend.
use w2_formats::landscape::LandscapeRecord;

fn indexed(width: u16, height: u16, palette: &[u8], rows: &[u8]) -> Vec<u8> {
    let mut bytes = b"IMG\x1a\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&0x8008_u16.to_le_bytes());
    bytes.extend_from_slice(&((palette.len() / 3) as u16).to_le_bytes());
    bytes.extend_from_slice(palette);
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(rows);
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    bytes
}

pub(crate) fn upgrade_resources(files: &mut Vec<(&'static str, Vec<u8>)>) {
    let land = files
        .iter_mut()
        .find(|(path, _)| *path == "Data/land.dat")
        .unwrap();
    let source = LandscapeRecord::parse(&land.1).unwrap();
    let prefix = 28 + source.first_records.len() + source.second_records.len();
    let mut palette = source.images[0]
        .palette
        .as_ref()
        .unwrap()
        .rgb_triplets
        .to_vec();
    // Keep the retained landscape colour and register two explicit owned theme
    // colours for compact source indices2/3.
    palette.extend_from_slice(&[31, 63, 95, 201, 133, 70]);
    let mut bytes = land.1[..prefix].to_vec();
    let mut cursor = prefix;
    for ordinal in 0..4 {
        let length =
            u32::from_le_bytes(land.1[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
        if ordinal == 2 {
            bytes.extend_from_slice(&crate::terrain_editor::fixture::image(
                1920,
                696,
                false,
                &vec![0; 240 * 696],
            ));
        } else {
            bytes.extend_from_slice(&land.1[cursor..cursor + length]);
        }
        cursor += length;
    }
    for name in ["Data/Level/Cluster52", "Data/Water/Cluster52"] {
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name.as_bytes());
    }
    let length = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&length.to_le_bytes());
    land.1 = bytes;
    let soil = indexed(256, 256, &palette, &vec![2; 256 * 256]);
    let grass = indexed(256, 256, &palette, &vec![3; 256 * 256]);
    //Composition may already supply checked theme/scene records. Never add
    //duplicate asset paths whose later filesystem write would shadow that art.
    if !files
        .iter()
        .any(|(path, _)| *path == "Data/Level/Cluster52/Level.dir")
    {
        files.push((
            "Data/Level/Cluster52/Level.dir",
            crate::terrain_editor::fixture::archive(&[
                ("soil.img".to_owned(), soil),
                ("grass.img".to_owned(), grass),
            ]),
        ));
    }
    if !files
        .iter()
        .any(|(path, _)| *path == "Data/Water/Cluster52/Water.dir")
    {
        files.push((
            "Data/Water/Cluster52/Water.dir",
            crate::hotseat_match::tests::common_scene::water_archive(),
        ));
    }
}
