//! Actual selected4496e0 registrations. Every retained row has flags0.
//! No original bytes or filename inferred from a display label live here.
use w2_sim::air_strikes::StrikeId;

pub(in crate::hotseat_match) const ACTOR_SPRITES: &[(u32, &str)] = &[
    (300, r"data\spr\wairlnk.spr"),
    (303, r"data\spr\wairtlk.spr"),
];

const AIR: &[(u32, &str)] = &[
    (500, r"data\spr\airjetg.spr"),
    (478, r"data\spr\airmisl.spr"),
    (629, r"data\spr\hexhaust.spr"),
];
const HOMING: &[(u32, &str)] = &[
    (499, r"data\spr\airjetb.spr"),
    (479, r"data\spr\hairmsl.spr"),
    (629, r"data\spr\hexhaust.spr"),
];
const NAPALM: &[(u32, &str)] = &[
    (501, r"data\spr\airjeto.spr"),
    (478, r"data\spr\airmisl.spr"),
    (629, r"data\spr\hexhaust.spr"),
];
const MAIL: &[(u32, &str)] = &[
    (502, r"data\spr\postbox.spr"),
    (480, r"data\spr\letter1.spr"),
    (629, r"data\spr\hexhaust.spr"),
];
const MB: &[(u32, &str)] = &[
    (507, r"data\spr\mbbomb.spr"),
    (631, r"data\spr\qexhaust.spr"),
];
const SHEEP: &[(u32, &str)] = &[
    (508, r"data\spr\shptruck.spr"),
    (509, r"data\spr\sheepfal.spr"),
    (629, r"data\spr\hexhaust.spr"),
];
const CARPET: &[(u32, &str)] = &[
    (510, r"data\spr\cpttruck.spr"),
    (512, r"data\spr\carpet2.spr"),
    (629, r"data\spr\hexhaust.spr"),
];
const DONKEY: &[(u32, &str)] = &[
    (473, r"data\spr\donkey.spr"),
    (629, r"data\spr\hexhaust.spr"),
];

///Actual44d990 group2 registrations, flags0 and empty filename prefix. These
///are loaded from the selected terrain's Water.dir, using ThemePacked32.
pub(in crate::hotseat_match) const WATER_SPRITES: &[(u32, &str)] = &[
    (547, "donkey.spr"),
    (550, "airmisl.spr"),
    (551, "hairmsl.spr"),
    (552, "letter1.spr"),
    (571, "mbbomb.spr"),
    (574, "sheepfal.spr"),
    (573, "carpet2.spr"),
];

pub(in crate::hotseat_match) fn static_sprite_bindings(
    id: StrikeId,
) -> &'static [(u32, &'static str)] {
    let index = match id {
        StrikeId::Donkey => 0,
        StrikeId::Air | StrikeId::Napalm => 1,
        StrikeId::Homing => 2,
        StrikeId::Mail => 3,
        StrikeId::Mb => 4,
        StrikeId::ConfusedSheep => 5,
        StrikeId::Carpet => 6,
    };
    &WATER_SPRITES[index..index + 1]
}

///Selected404130 table cases, recovered from the already retained complete
///body and classifier/jump tables. High resource flags remain untouched.
pub(in crate::hotseat_match) fn static_resource(resource: u32) -> Result<u32, String> {
    let selected = match resource & 0xffff {
        473 => 547,
        478 => 550,
        479 => 551,
        480 => 552,
        507 => 571,
        509 => 574,
        512 => 573,
        other => return Err(format!("Unsupported strike static resource {other:#x}.")),
    };
    Ok(resource & 0xffff0000 | selected)
}

///Selected carrier/payload resources, in addition to ACTOR_SPRITES and the
///accepted56 flame resources/crops for Napalm. All selected rows are proved;
///the common asset reader reports missing/corrupt actual resource bytes.
pub(in crate::hotseat_match) fn sprite_bindings(id: StrikeId) -> &'static [(u32, &'static str)] {
    match id {
        StrikeId::Air => AIR,
        StrikeId::Homing => HOMING,
        StrikeId::Napalm => NAPALM,
        StrikeId::Mail => MAIL,
        StrikeId::Mb => MB,
        StrikeId::ConfusedSheep => SHEEP,
        StrikeId::Carpet => CARPET,
        //Retained44 descriptor+a4 is0x1d9 =473, not469 (mineon).
        StrikeId::Donkey => DONKEY,
    }
}
