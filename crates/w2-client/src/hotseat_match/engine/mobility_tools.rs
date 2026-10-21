//! Mobility tools consumed by the normal MatchCore actor/control owner.
//!
//! Family behavior and the concrete borrowed normal adapter stay together in
//! these children. The normal MatchCore lends its existing shared owners.

use w2_formats::game_weapon_dispatch::GameWeaponId;
use w2_formats::game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget};
use w2_sim::mobility_tools::MobilityId;

mod action;
mod attached_tools;
mod bindings;
mod constraint_host;
mod installed;
mod normal_world;
pub(in crate::hotseat_match) use action::{MobilityAction, MobilityPhase};
pub(super) use attached_tools::{
    AttachedToolEnvironment, AttachedUseSource, normal_attached_foreign_tool,
};
pub(super) use bindings::{
    MobilityAux, MobilityCoefficient, MobilityFireGate, NormalMobilityEntry,
};
pub(super) use constraint_host::{
    BorrowedConstraintHost, ConstraintRegistry, borrowed_constraint_length,
    borrowed_constraint_release, normal_attach_c8, normal_release_constraint, normal_update_d4,
    normal_value_d0,
};
pub(in crate::hotseat_match) use installed::hud_hint;
pub(super) use installed::{route_input, running_settings};
pub(super) use normal_world::MobilityForeign;
pub(super) use normal_world::{
    NormalMobilityContext, normal_actor_control, normal_aim_input, normal_attached_teleport,
    normal_attached_use, normal_bungee_edge, normal_detach, normal_fire, normal_hang_control,
    normal_parachute_control, normal_parachute_fast_fall,
};

/// Exact checked descriptor inputs. No spring constant, wind coefficient or
/// target-validity rule is inferred from the tool's label or another family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct MobilitySettings {
    pub id: MobilityId,
    /// Actual descriptor48 GAME unsigned-byte override, not availability proof.
    pub selection_word: u32,
    /// Actual descriptor58 signed-byte milliseconds, including negative words.
    pub retreat_ms: i32,
    pub initial_delay: u32,
    /// Only Parachute has a recovered6c override. Common7a entry scales this
    /// byte by65536/100 through virtualAC into the actual bodyA4 wind scale.
    pub parameter_6c: u32,
}

pub(in crate::hotseat_match) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<MobilitySettings, String> {
    let tool = MobilityId::from_raw(id.value())
        .ok_or("The physical weapon is not Bungee, Parachute or Teleport.")?;
    let dispatch = settings.discriminators(id);
    let [kind, subkind] = tool.factory_kind();
    if dispatch[0] != kind || dispatch[1] != subkind {
        return Err(format!(
            "{} has an unsupported factory discriminator.",
            tool.label()
        ));
    }
    let required = |offset| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: id.value() as u8,
                offset,
            })
            .ok_or_else(|| {
                format!(
                    "{} is missing its recovered setting {offset:#x}.",
                    tool.label()
                )
            })
    };
    let parameter_6c = if tool == MobilityId::Parachute {
        required(0x6c)?
    } else {
        //42cde0 clears the complete descriptor block; neither ordinary Bungee
        //nor Teleport subsequently writes6c in the recovered constructor/map.
        0
    };
    Ok(MobilitySettings {
        id: tool,
        selection_word: required(0x48)?,
        retreat_ms: required(0x58)? as i32,
        initial_delay: settings
            .value(WeaponSettingTarget::Delay {
                selector: id.value() as u8,
            })
            .ok_or_else(|| format!("{} is missing its recovered initial delay.", tool.label()))?,
        parameter_6c,
    })
}
