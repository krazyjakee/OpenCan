//! Supported original-data match construction and its normal desktop consumer.

pub mod common_audio;
mod configuration;
mod controls;
mod engine;
mod factory;
mod preparation;
mod preparation_reads;
mod resources;
mod runtime;
mod start;
pub use preparation::{MatchPreparationCache, PreparationJob};
mod start_order;
pub(crate) use engine::environment_rules::{
    EnvelopeAudioHost, EnvironmentLoop, synchronize_crowd_audio, synchronize_envelope_audio,
};
pub use factory::NormalHotseatFactory;
pub use resources::{MatchFootprint, MatchResourceSelection, PreparedMatchResources};
pub(crate) use runtime::ActionReplayAnchor;
pub use runtime::{
    AcceptedMatchAction, AcceptedMatchCommand, NormalHotseatRuntime, ReplayDivergence,
    ReplayReport, replay_headlessly,
};
pub use start::PreparedHotseatStart;
pub use start_order::StartOrderRequest;

pub use configuration::{
    CheckedHotseatSetup, MatchMenuScope, MatchTeam, MatchWeapon, SecondaryWeapon,
    SupportedMatchOptions,
};
pub use controls::actor_draw::ActorStatus;
pub use controls::{MatchAction, MatchCommand, MatchControls, MatchTargetRequest};
pub use engine::{
    CanonicalProjection, EnvironmentNotice, MatchCore, MatchProjectile, MatchTickReceipt,
    SNAPSHOT_VERSION, is_audio_entity_key,
};

#[cfg(test)]
pub(crate) mod tests;

/// Write these exact relative files into one private NativeDirectory fixture.
/// Normal choices are worms[1,1], first team1, gravity100, fuse3, seed123;
/// select team records[0,1,-1,-1,-1,-1]. All bytes are synthetic and owned.
#[cfg(test)]
pub(crate) fn synthetic_hotseat_files() -> Vec<(&'static str, Vec<u8>)> {
    tests::files()
}

/// Same owned files, with nonzero recovery metadata for real terminal matches.
#[cfg(test)]
pub(crate) fn synthetic_playable_hotseat_files() -> Vec<(&'static str, Vec<u8>)> {
    tests::playable_files()
}

/// The option scheme those files carry: the preview rules, secret weapons off.
#[cfg(test)]
pub(crate) fn synthetic_preview_options(health: u16) -> w2_formats::option_rules::ImportedOptions {
    tests::preview_options(health)
}

///Checked Setup projection of the same family eligibility used by Start.
///It grants no inventory and performs no external read or match mutation.
pub(crate) fn strike_environment_availability(
    settings: &w2_formats::game_weapon_settings::GameWeaponSettings,
    physical: u32,
    raw_lnd_scalar: u32,
) -> Result<bool, String> {
    let id = w2_formats::game_weapon_dispatch::GameWeaponId::new(physical)
        .map_err(|_| "The strike identity is unavailable.")?;
    let profile = engine::air_strikes::prepare(settings, id)?;
    Ok(w2_sim::air_strikes::environment_allows(
        raw_lnd_scalar,
        profile.descriptor_4c,
    ))
}
