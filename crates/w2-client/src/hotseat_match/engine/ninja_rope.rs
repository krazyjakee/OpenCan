//! Ordinary rope family adapter. All mutable authority is borrowed from the
//! normal match transaction; this child retains only rope-specific actor words.

use w2_formats::{
    game_weapon_dispatch::GameWeaponId,
    game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget},
    option_projection::OptionProjection,
};

mod bindings;
mod normal;
pub(in crate::hotseat_match) mod presentation;
mod state;
pub(in crate::hotseat_match::engine) use bindings::RopeAux;
pub(in crate::hotseat_match::engine) use normal::{
    NormalAttachedWorld, NormalRopeContext, normal_aim, normal_aim_input, normal_attach_c8,
    normal_attached_fire, normal_deploy_current_class2, normal_detach, normal_fire,
    normal_hang_control, normal_prefix, normal_principal, normal_release_constraint,
    normal_rope_attached_fire, normal_update_d4, normal_value_d0,
};
pub(in crate::hotseat_match) use state::RopeState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct RopeSettings {
    pub retirement_ms: i32,
    pub repeat_setting: i8,
}

///GAME42cde0 reads only stock/delay/crate fields and signed descriptor58 for
///physical29. The repeat setting is a separate signed context byte, consumed
///by421f70, not a new editable descriptor/length/tension default.
pub(in crate::hotseat_match) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
    options: &OptionProjection,
) -> Result<RopeSettings, String> {
    if id.value() != w2_sim::ninja_rope::PHYSICAL_ID
        || settings.discriminators(id) != w2_sim::ninja_rope::DISCRIMINATORS
    {
        return Err("The selected descriptor is not an ordinary Ninja Rope.".to_owned());
    }
    let retirement_ms = settings
        .value(WeaponSettingTarget::Descriptor {
            selector: 29,
            offset: 0x58,
        })
        .ok_or("The rope is missing its GAME retirement setting.")? as i32;
    //The existing checked OPT13 projection produces GAMEc36, copied to9d1e.
    let repeat_setting = options.w13_raw() as i8;
    Ok(RopeSettings {
        retirement_ms,
        repeat_setting,
    })
}
