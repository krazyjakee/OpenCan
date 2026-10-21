//! Checked external common art shared by the central synthetic normal fixtures.

pub(super) const GRAVE_SPRITES: &[(u32, &str)] = &[
    (0x23f, r"data\spr\crossr1.spr"),
    (0x240, r"data\spr\crossb1.spr"),
    (0x241, r"data\spr\crossg1.spr"),
    (0x242, r"data\spr\crossy1.spr"),
    (0x243, r"data\spr\crossp1.spr"),
    (0x244, r"data\spr\crossc1.spr"),
    (0x245, r"data\spr\crossr2.spr"),
    (0x246, r"data\spr\crossb2.spr"),
    (0x247, r"data\spr\crossg2.spr"),
    (0x248, r"data\spr\crossy2.spr"),
    (0x249, r"data\spr\crossp2.spr"),
    (0x24a, r"data\spr\crossc2.spr"),
    (0x24b, r"data\spr\crossr3.spr"),
    (0x24c, r"data\spr\crossb3.spr"),
    (0x24d, r"data\spr\crossg3.spr"),
    (0x24e, r"data\spr\crossy3.spr"),
    (0x24f, r"data\spr\crossp3.spr"),
    (0x250, r"data\spr\crossc3.spr"),
];

pub(in crate::hotseat_match) fn water_archive() -> Vec<u8> {
    let mut sprite = crate::walk_preview::tests::sprite(6, 2, 1, 1);
    let tail = w2_formats::sprite::SpriteEnvelope::parse(&sprite)
        .unwrap()
        .opaque_tail_offset;
    // Actual checked provider metadata for11. Existing prefix still owns phase.
    sprite[tail + 14..tail + 18].copy_from_slice(&(6_u32 << 16).to_le_bytes());
    sprite[tail + 18..tail + 20].copy_from_slice(&0_u16.to_le_bytes());
    // Selected Water uses ThemePacked32; Gfx's Packed80 is a distinct record.
    let palette = tail - 80 * 3;
    sprite[palette - 2..palette].copy_from_slice(&32_u16.to_le_bytes());
    sprite.drain(palette + 32 * 3..tail);
    let length = sprite.len() as u32;
    sprite[4..8].copy_from_slice(&length.to_le_bytes());
    let entries: Vec<_> = crate::hotseat_match::resources::common_scene::WATER_SPRITES
        .iter()
        .chain(crate::hotseat_match::resources::common_scene::BUBBLE_SPRITES)
        .map(|&(_, name)| (name, sprite.as_slice()))
        .collect();
    super::archive(&entries)
}
