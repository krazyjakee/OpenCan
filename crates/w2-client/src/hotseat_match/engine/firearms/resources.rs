//! Thirteen4496e0 lookup facts, captured once under the exact53 binding grant.
//! Original artwork remains external. The parent resource owner performs all
//! reads/admission and builds its existing synthetic resource fixtures.
use w2_sim::firearms::FirearmId;

pub(in crate::hotseat_match) const SPRITES: [(u32, &str); 13] = [
    (0x17a, r"data\spr\wuzilnk.spr"),
    (0x17d, r"data\spr\wuzi.spr"),
    (0x180, r"data\spr\wuzif.spr"),
    (0x186, r"data\spr\wshglnk.spr"),
    (0x189, r"data\spr\wshotg.spr"),
    (0x18c, r"data\spr\wshotp.spr"),
    (0x18f, r"data\spr\wshotf.spr"),
    (0x195, r"data\spr\whgnlnk.spr"),
    (0x198, r"data\spr\whandg.spr"),
    (0x19b, r"data\spr\whandf.spr"),
    (0x1a1, r"data\spr\wmgnlnk.spr"),
    (0x1a4, r"data\spr\wmini.spr"),
    (0x1a7, r"data\spr\wminif.spr"),
];

pub(in crate::hotseat_match) fn sprite_bindings(id: FirearmId) -> &'static [(u32, &'static str)] {
    match id {
        FirearmId::Uzi => &SPRITES[..3],
        FirearmId::Shotgun => &SPRITES[3..7],
        FirearmId::Handgun => &SPRITES[7..10],
        FirearmId::Minigun => &SPRITES[10..],
    }
}
