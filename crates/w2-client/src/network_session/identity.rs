use super::*;
use crate::hotseat_match::{
    MatchMenuScope, NormalHotseatRuntime, PreparedHotseatStart, SNAPSHOT_VERSION,
};
use sha2::{Digest, Sha256};
use w2_net::{
    AssetIdentity, CameraPolicy, Controller, PeerId, RulesIdentity, SessionConfig, SessionId,
};

/// Bump for every incompatible deterministic gameplay/command admission change.
pub const NORMAL_NETWORK_RULES_VERSION: u32 = 23;

pub struct OfferParameters {
    pub session: SessionId,
    pub host: PeerId,
    pub revision: u64,
    pub peers: Vec<PeerId>,
    pub teams: Vec<Controller>,
    pub input_delay: u8,
    /// The lobby's frozen Victories Required target (#33).
    pub victories: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalMatchIdentity {
    pub rules: RulesIdentity,
    pub assets: Vec<AssetIdentity>,
    pub initial_state: [u8; 32],
    pub seed: u32,
    pub cpu_skills: Vec<Option<u8>>,
}
pub struct PreparedNetworkMatch {
    runtime: NormalHotseatRuntime,
    identity: LocalMatchIdentity,
}
impl PreparedNetworkMatch {
    /// The checked normal factory's resources, team order, CPU and settings
    /// remain authoritative. Only the trusted modern session/menu scope changes
    /// before constructing the runtime or recording its initial identity.
    pub fn prepare(mut start: PreparedHotseatStart) -> Result<Self, NetworkError> {
        if start.configuration.match_menu_scope == MatchMenuScope::Mission {
            return Err(NetworkError::Configuration(
                "Mission configuration is not a multiplayer session.".into(),
            ));
        }
        start.configuration.match_menu_scope = MatchMenuScope::Network;
        let mut runtime = NormalHotseatRuntime::new(start).map_err(NetworkError::Configuration)?;
        runtime.network_bind_view();
        let header = runtime
            .core()
            .replay_header()
            .map_err(NetworkError::Configuration)?;
        let mut ai = Sha256::new();
        for word in w2_sim::ai::CpuSearchPolicy.identity_words() {
            ai.update(word.to_le_bytes());
        }
        let identity = LocalMatchIdentity {
            rules: RulesIdentity {
                protocol: w2_net::PROTOCOL_VERSION,
                rules: NORMAL_NETWORK_RULES_VERSION,
                snapshot: SNAPSHOT_VERSION,
                command_codec: w2_replay::FORMAT_VERSION,
                ai: ai.finalize().into(),
            },
            assets: vec![AssetIdentity::from_bytes(1, &header.resources)],
            initial_state: Sha256::digest(
                runtime
                    .canonical_projection()
                    .map_err(NetworkError::Configuration)?
                    .payload,
            )
            .into(),
            seed: header.seed,
            cpu_skills: runtime.network_cpu_skills(),
        };
        Ok(Self { runtime, identity })
    }
    pub fn identity(&self) -> &LocalMatchIdentity {
        &self.identity
    }
    pub fn offer(&self, parameters: OfferParameters) -> Result<SessionConfig, NetworkError> {
        let OfferParameters {
            session,
            host,
            revision,
            peers,
            teams,
            input_delay,
            victories,
        } = parameters;
        let config = SessionConfig {
            session,
            host,
            revision,
            seed: self.identity.seed,
            tick_rate: w2_replay::TICK_RATE,
            input_delay,
            camera: CameraPolicy::Unrestricted,
            victories,
            rules: self.identity.rules,
            initial_state: self.identity.initial_state,
            peers,
            teams,
            assets: self.identity.assets.clone(),
        };
        self.check(&config)?;
        Ok(config)
    }
    fn check(&self, config: &SessionConfig) -> Result<(), NetworkError> {
        config.check_local(
            self.identity.rules,
            &self.identity.assets,
            self.identity.initial_state,
        )?;
        if config.seed != self.identity.seed
            || config.teams.len() != self.identity.cpu_skills.len()
            || config
                .teams
                .iter()
                .zip(&self.identity.cpu_skills)
                .any(|(controller, skill)| match (controller, skill) {
                    (Controller::Human(_), None) => false,
                    (Controller::Cpu { skill: a }, Some(b)) => a != b,
                    _ => true,
                })
        {
            return Err(NetworkError::Configuration(
                "Session controllers, CPU skills or seed differ from the checked normal Setup."
                    .into(),
            ));
        }
        Ok(())
    }
    pub fn join(self, config: SessionConfig, local: PeerId) -> Result<NetworkMatch, NetworkError> {
        self.check(&config)?;
        let coordinator = w2_net::Coordinator::new(config, local)?;
        NetworkMatch::from_prepared(self.runtime, self.identity, coordinator)
    }
    /// A spectator's read-only replica (#143): it follows the host's ordered
    /// ticks from the start and never commands a team.
    pub fn observe(
        self,
        config: SessionConfig,
        local: PeerId,
    ) -> Result<NetworkMatch, NetworkError> {
        self.check(&config)?;
        let coordinator = w2_net::Coordinator::observe(config, local)?;
        NetworkMatch::from_prepared(self.runtime, self.identity, coordinator)
    }
    /// A disconnected or desynchronized replica rebuilds the running match
    /// from its own fresh local preparation plus the host's agreed history.
    pub fn recover(
        self,
        config: SessionConfig,
        local: PeerId,
        snapshot: &w2_net::RecoverySnapshot,
    ) -> Result<NetworkMatch, NetworkError> {
        self.check(&config)?;
        NetworkMatch::recover(self.runtime, self.identity, config, local, snapshot)
    }
}
