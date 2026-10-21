//! Complete bounded ordinary-scheme provenance. This reads the retained scheme;
//! it neither normalizes source words nor introduces another gameplay owner.
use w2_formats::{game_weapon_settings::GameWeaponSettings, weapon_projection::WeaponProjection};

///Normal checked admission consumes the same typed settings. A future new
///descriptor field must gain an explicit consumer instead of silently inheriting
///a generic family claim. This is coverage admission, not fidelity acceptance.
pub fn verify_settings(settings: &GameWeaponSettings) -> Result<(), String> {
    for setting in settings.settings() {
        if !targets::known(setting.target) {
            return Err(format!(
                "The selected WEP setting {:?} has no reviewed normal consumer; the complete scheme is retained.",
                setting.target
            ));
        }
    }
    Ok(())
}

///Consume the existing immutable frontend projection at normal Start. An added
///editable store with no GAME reader cannot disappear merely because the typed
///setting list omitted it. Known original Ming legacy cells remain explicit.
pub fn verify_projection(
    projection: &WeaponProjection,
    settings: &GameWeaponSettings,
) -> Result<(), String> {
    verify_settings(settings)?;
    for patch in projection
        .patches()
        .filter(|patch| patch.source_word().is_some())
    {
        if settings
            .settings()
            .any(|setting| setting.game_offset == patch.game_offset())
        {
            continue;
        }
        if patch.source_row() == 17 && matches!(patch.game_offset(), 0xc1c | 0xc1e | 0xc20 | 0xc21)
        {
            continue;
        }
        return Err(format!(
            "WEP row{} word{} has no reviewed ordinary consumer; the selected source is retained.",
            patch.source_row(),
            patch.source_word().expect("filtered source word")
        ));
    }
    Ok(())
}

mod targets;
