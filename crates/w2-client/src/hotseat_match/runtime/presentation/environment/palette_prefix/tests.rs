use super::*;
use crate::hotseat_match::runtime::synthetic_font_style_bytes;

fn archive(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    crate::terrain_editor::fixture::archive(entries)
}

///Extend source-only synthetic Gfx inputs before the actual normal factory.
///Preserve every existing file/byte; append only missing original registrations.
pub(in crate::hotseat_match) fn install(bytes: &mut Vec<u8>) {
    let directory = Directory::parse(bytes).unwrap();
    let mut entries: Vec<_> = directory
        .entries()
        .iter()
        .map(|entry| (entry.name.to_owned(), entry.data.to_vec()))
        .collect();
    for name in FONT_ORDER {
        if !entries
            .iter()
            .any(|(path, _)| path.eq_ignore_ascii_case(name))
        {
            entries.push((
                name.to_owned(),
                synthetic_font_style_bytes(&[[13, 42, 91]], &[1]),
            ));
        }
    }
    for (name, color) in [(r"data\spr\cdrom.spr", 7), (r"data\spr\phone.spr", 8)] {
        if !entries
            .iter()
            .any(|(path, _)| path.eq_ignore_ascii_case(name))
        {
            entries.push((
                name.to_owned(),
                super::super::assets::tests::sprite(true, color),
            ));
        }
    }
    *bytes = archive(&entries);
}
