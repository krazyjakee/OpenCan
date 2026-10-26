use crate::*;
use alloc::vec::Vec;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PeerId(pub u32);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SessionId(pub [u8; 16]);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RulesIdentity {
    pub protocol: u16,
    pub rules: u32,
    pub snapshot: u32,
    pub command_codec: u16,
    /// Fixed deterministic AI algorithm/policy, never a local time budget.
    pub ai: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AssetIdentity {
    /// Application-assigned stable resource role, not a filesystem path.
    pub role: u16,
    pub bytes: u64,
    pub digest: [u8; 32],
}
impl AssetIdentity {
    pub fn from_bytes(role: u16, bytes: &[u8]) -> Self {
        Self {
            role,
            bytes: bytes.len() as u64,
            digest: Sha256::digest(bytes).into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Controller {
    Human(PeerId),
    Cpu { skill: u8 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CameraPolicy {
    /// Initial modern release: independent cameras; no visibility authority.
    Unrestricted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionConfig {
    pub session: SessionId,
    pub host: PeerId,
    pub revision: u64,
    pub seed: u32,
    pub tick_rate: u16,
    pub input_delay: u8,
    pub camera: CameraPolicy,
    /// Victories Required for the round series this match belongs to,
    /// [`MIN_VICTORIES`] to [`MAX_VICTORIES`]. Frozen with the offer; it is
    /// series policy for every peer's own Results, never simulation input.
    pub victories: u8,
    pub rules: RulesIdentity,
    /// Digest of the complete prepared normal runtime, including configuration,
    /// roster, seeds, checked resources and deterministic initial authority.
    pub initial_state: [u8; 32],
    /// Sorted stable connection identities. Unassigned peers are spectators.
    pub peers: Vec<PeerId>,
    /// In logical team order; no automatic CPU substitution on disconnection.
    pub teams: Vec<Controller>,
    /// Sorted unique resource roles with local content identity only.
    pub assets: Vec<AssetIdentity>,
}
impl SessionConfig {
    pub fn validate(&self) -> Result<(), Error> {
        if self.rules.protocol != PROTOCOL_VERSION {
            return Err(Error::Version);
        }
        if self.session.0 == [0; 16]
            || self.revision == 0
            || self.host.0 == 0
            || self.rules.rules == 0
            || self.rules.snapshot == 0
            || self.rules.command_codec == 0
            || self.tick_rate != 50
            || self.input_delay > MAX_INPUT_DELAY
            || !(MIN_VICTORIES..=MAX_VICTORIES).contains(&self.victories)
            || self.peers.is_empty()
            || self.peers.len() > MAX_PEERS
            || !(2..=MAX_TEAMS).contains(&self.teams.len())
            || self.assets.is_empty()
            || self.assets.len() > MAX_ASSETS
            || !self.peers.contains(&self.host)
            || self.peers.iter().any(|p| p.0 == 0)
            || self.peers.windows(2).any(|p| p[0] >= p[1])
            || self.assets.windows(2).any(|a| a[0].role >= a[1].role)
        {
            return Err(Error::InvalidConfig);
        }
        for team in &self.teams {
            match team {
                Controller::Human(peer) if self.peers.contains(peer) => {}
                Controller::Cpu { skill: 1..=100 } => {}
                _ => return Err(Error::InvalidConfig),
            }
        }
        Ok(())
    }
    pub fn fingerprint(&self) -> Result<[u8; 32], Error> {
        self.validate()?;
        Ok(Sha256::digest(crate::codec::encode_config(self)).into())
    }
    pub fn check_local(
        &self,
        rules: RulesIdentity,
        assets: &[AssetIdentity],
        initial: [u8; 32],
    ) -> Result<(), Error> {
        self.validate()?;
        if rules != self.rules {
            return Err(Error::RulesMismatch);
        }
        if assets != self.assets {
            return Err(Error::AssetsMismatch);
        }
        if initial != self.initial_state {
            return Err(Error::InitialStateMismatch);
        }
        Ok(())
    }
    pub fn players(&self) -> impl Iterator<Item = PeerId> + '_ {
        self.peers
            .iter()
            .copied()
            .filter(|peer| self.teams.contains(&Controller::Human(*peer)))
    }
    pub fn controls(&self, peer: PeerId, team: u8) -> bool {
        team.checked_sub(1)
            .and_then(|i| self.teams.get(usize::from(i)))
            == Some(&Controller::Human(peer))
    }
}
