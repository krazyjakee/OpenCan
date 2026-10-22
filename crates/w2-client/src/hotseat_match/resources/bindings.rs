//! Immutable selected-weapon sprite registrations and profile conversions.

use super::*;

pub(in crate::hotseat_match) fn cluster_sprite_bindings(
    physical: u32,
) -> &'static [(u32, &'static str)] {
    match physical {
        6 => &CLUSTER_SPRITES[..3],
        8 => &CLUSTER_SPRITES[3..6],
        7 | 33 => &CLUSTER_SPRITES[6..],
        _ => &[],
    }
}

pub(in crate::hotseat_match) fn placed_sprite_bindings(
    physical: u32,
) -> &'static [(u32, &'static str)] {
    match physical {
        17 => DYNAMITE_GFX_SPRITES,
        18 => MINE_GFX_SPRITES,
        34 => HOLY_GFX_SPRITES,
        _ => &[],
    }
}

pub(in crate::hotseat_match) fn placed_water_sprite_bindings(
    physical: u32,
) -> &'static [(u32, &'static str)] {
    match physical {
        17 => &PLACED_WATER_SPRITES[3..],
        18 => &PLACED_WATER_SPRITES[..2],
        34 => &PLACED_WATER_SPRITES[2..3],
        _ => &[],
    }
}

/// Selected404130 cases from the retained complete body and switch tables.
/// Keep caller resource flags; a Water record is never a Gfx byte alias.
pub(in crate::hotseat_match) fn placed_static_resource(resource: u32) -> Result<u32, String> {
    let selected = match resource & 0xffff {
        0x1d5 => 0x21f,
        0x1d6 => 0x220,
        0x1e3 => 0x22b,
        0x1ee => 0x236,
        other => {
            return Err(format!(
                "The placed static resource conversion {other:#x} is unsupported."
            ));
        }
    };
    Ok((resource & 0xffff0000) | selected)
}

pub(in crate::hotseat_match) fn sprite_profile(resource: u32) -> w2_formats::sprite::SpriteProfile {
    if ANIMAL_WATER_SPRITES
        .iter()
        .chain(PLACED_WATER_SPRITES)
        .chain(super::common_scene::WATER_SPRITES)
        .chain(super::common_scene::BODY_ART_WATER_SPRITES)
        .chain(super::super::engine::special_weapons::resources::WATER_SPRITES)
        .chain(super::super::engine::air_strikes::resources::WATER_SPRITES)
        .chain(super::super::engine::world_objects::WATER_SPRITES)
        .any(|&(id, _)| id == resource)
    {
        w2_formats::sprite::SpriteProfile::ThemePacked32
    } else {
        w2_formats::sprite::SpriteProfile::Packed80
    }
}

/// Selected404130 cases, preserving the caller's high resource flags. The
/// complete body plus its referenced switch tables bind these five mode4
/// sprites to their static counterparts; unrelated cases remain diagnostic.
pub(in crate::hotseat_match) fn animal_static_resource(resource: u32) -> Result<u32, String> {
    let selected = match resource & 0xffff {
        456 => 0x216,
        458 => 0x217,
        459 => 0x218,
        460 => 0x219,
        461 => 0x21a,
        other => {
            return Err(format!(
                "The animal static resource conversion {other:#x} is unsupported."
            ));
        }
    };
    Ok((resource & 0xffff0000) | selected)
}

pub(in crate::hotseat_match) fn mobility_sprite_bindings(
    physical: u32,
) -> &'static [(u32, &'static str)] {
    match physical {
        30 => &MOBILITY_SPRITES[4..5],
        31 => &MOBILITY_SPRITES[5..],
        32 => &MOBILITY_SPRITES[..4],
        _ => &[],
    }
}

///Exact recovered registrations shared by normal Start and owned sourcefixtures.
///Existing17/wroll is retained by ordinary movement preparation.
pub(in crate::hotseat_match) fn ninja_rope_sprite_bindings() -> &'static [(u32, &'static str)] {
    ROPE_AIM_SPRITES
}

///402c90 reads the stored palette count; the pinned registered blob25b has
///16 triplets. Keep the existing80 profile for supported synthetic/modded
///records. Only this known resource admits16, with the same full envelope
///checks; other counts/resources retain their original strict diagnostics.
pub(in crate::hotseat_match) fn sprite_profile_for_bytes(
    resource: u32,
    bytes: &[u8],
) -> w2_formats::sprite::SpriteProfile {
    use w2_formats::sprite::{SpriteEnvelope, SpriteProfile};
    //Only the three common selected-Water registrations use this ordinary
    //reader contract. Their bytes were fully checked before installation;
    //pose and atlas must reuse that same class rather than force packed32.
    if sprite_profile(resource) == SpriteProfile::ThemePacked32
        && let Ok(profile) = super::common_scene::ordinary_water_profile(bytes)
    {
        return profile;
    }
    if resource == 0x25b
        && SpriteEnvelope::parse_with_profile(bytes, SpriteProfile::Packed16).is_ok()
    {
        SpriteProfile::Packed16
    } else {
        sprite_profile(resource)
    }
}
