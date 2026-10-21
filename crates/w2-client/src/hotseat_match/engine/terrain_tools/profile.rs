use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::terrain_tools::{TerrainToolId, TerrainToolProfile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct PreparedTerrainTool {
    pub behavior: TerrainToolProfile,
    pub actions: i32,
    pub retreat_ms: i32,
    ///Descriptor48 gates the common fallback scan; it is NOT actor168.
    pub fallback_selection_word: u8,
}

///Use the actual GAME override widths and retain initializer-only fields as
///initializer facts. Descriptor50 has no WEP override;58 is signed milliseconds.
pub(in crate::hotseat_match) fn profile(
    settings: &GameWeaponSettings,
    raw: u32,
) -> Result<PreparedTerrainTool, String> {
    let tool = TerrainToolId::from_raw(raw).ok_or("The physical ID is not a terrain tool.")?;
    let id = GameWeaponId::new(raw).map_err(|_| "The terrain tool has no checked descriptor.")?;
    let value = |offset, initialized: i32| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: raw as u8,
                offset,
            })
            .map(|word| word as i32)
            .unwrap_or(initialized)
    };
    let mut behavior = TerrainToolProfile::initialized(tool);
    if let TerrainToolProfile::BlowTorch(dig) | TerrainToolProfile::PneumaticDrill(dig) =
        &mut behavior
    {
        dig.damage = value(0x6c, dig.damage);
        dig.strength = value(0x70, dig.strength);
        dig.angle_degrees = value(0x74, dig.angle_degrees);
        dig.duration_ms = value(0x78, dig.duration_ms);
    }
    if settings
        .value(WeaponSettingTarget::Delay {
            selector: raw as u8,
        })
        .is_none()
    {
        return Err(format!(
            "{} is missing its initial inventory delay setting.",
            tool.label()
        ));
    }
    let kind = settings.discriminators(id);
    let behavior = behavior.checked([kind[0], kind[1]]).map_err(|error| {
        format!(
            "{} has an unsupported terrain-tool setting: {error:?}.",
            tool.label()
        )
    })?;
    let selection = value(0x48, if tool == TerrainToolId::Girder { 0 } else { 1 });
    let fallback_selection_word = u8::try_from(selection)
        .map_err(|_| "The terrain-tool selection word is not an unsigned byte.")?;
    Ok(PreparedTerrainTool {
        behavior,
        actions: tool.initial_actions(),
        retreat_ms: value(0x58, -1),
        fallback_selection_word,
    })
}
