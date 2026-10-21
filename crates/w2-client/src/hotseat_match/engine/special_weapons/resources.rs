//! Checked4496e0 Gfx registrations; separate44d990 theme registrations.
//! Every selected Gfx row has flags0. The copied main/secondary initializers
//! and404130 conversion select these IDs, not a filename-based alias.

const MING_GFX: &[(u32, &str)] = &[
    (223, r"data\spr\wvaslnk.spr"),
    (495, r"data\spr\vase.spr"),
    (496, r"data\spr\vasebit1.spr"),
    (497, r"data\spr\vasebit2.spr"),
    (498, r"data\spr\vasebit3.spr"),
    //629 is the accepted57 hexhaust registration, reused by the primary.
    (629, r"data\spr\hexhaust.spr"),
    (630, r"data\spr\wexhaust.spr"),
];
const MAGIC_GFX: &[(u32, &str)] = &[(472, r"data\spr\bullet.spr")];

pub(in crate::hotseat_match) const WATER_SPRITES: &[(u32, &str)] = &[
    (0x222, "bullet.spr"),
    (0x237, "vase.spr"),
    (0x238, "vasebit1.spr"),
    (0x239, "vasebit2.spr"),
    (0x23a, "vasebit3.spr"),
];

pub(in crate::hotseat_match) fn sprite_bindings(physical: u32) -> &'static [(u32, &'static str)] {
    match physical {
        38 => MING_GFX,
        48 => MAGIC_GFX,
        _ => &[],
    }
}

pub(in crate::hotseat_match) fn water_sprite_bindings(
    physical: u32,
) -> &'static [(u32, &'static str)] {
    match physical {
        38 => &WATER_SPRITES[1..],
        48 => &WATER_SPRITES[..1],
        _ => &[],
    }
}
