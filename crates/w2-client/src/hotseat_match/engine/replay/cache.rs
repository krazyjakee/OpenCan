//! Recording-owned derived identities. No authority is omitted from a payload.
use super::*;
use std::cell::RefCell;

pub(in crate::hotseat_match) struct ProjectionCache(RefCell<Cached>);
struct Cached {
    configuration: CheckedHotseatSetup,
    acceptance: w2_app::ValidationAcceptance,
    world: Vec<u32>,
    header: w2_replay::Header,
    terrain: Option<(u64, [u8; 32])>,
    payload_bytes: usize,
    #[cfg(test)]
    identity_builds: u64,
    #[cfg(test)]
    terrain_builds: u64,
}
impl ProjectionCache {
    pub(in crate::hotseat_match) fn new(core: &MatchCore) -> Result<Self, String> {
        Ok(Self(RefCell::new(Cached {
            configuration: core.configuration.clone(),
            acceptance: core.acceptance,
            world: core.world.configuration_words(),
            header: core.replay_header()?,
            terrain: None,
            payload_bytes: 0,
            #[cfg(test)]
            identity_builds: 1,
            #[cfg(test)]
            terrain_builds: 0,
        })))
    }

    pub(in crate::hotseat_match) fn payload_capacity(&self) -> usize {
        self.0.borrow().payload_bytes
    }
    pub(in crate::hotseat_match) fn remember_payload(&self, bytes: usize) {
        self.0.borrow_mut().payload_bytes = bytes;
    }
    pub(in crate::hotseat_match) fn inputs(
        &self,
        core: &MatchCore,
    ) -> Result<(w2_replay::Header, Option<[u8; 32]>), String> {
        let mut cached = self.0.borrow_mut();
        let world = core.world.configuration_words();
        if cached.configuration != core.configuration
            || cached.acceptance != core.acceptance
            || cached.world != world
        {
            cached.header = core.replay_header()?;
            #[cfg(test)]
            {
                cached.identity_builds += 1;
            }
            cached.configuration = core.configuration.clone();
            cached.acceptance = core.acceptance;
            cached.world = world;
        }
        // NormalHotseatRuntime exposes its core immutably. Resource/source
        // replacement creates a new recording/cache; configuration edits are
        // checked above. The two successful engine terrain commits advance
        // this derived revision, including constructor/strike terrain edits.
        let digest = if let Some(surface) = &core.resources.cluster_terrain {
            if cached
                .terrain
                .as_ref()
                .is_none_or(|(revision, _)| *revision != core.terrain_cache_revision)
            {
                #[cfg(test)]
                {
                    cached.terrain_builds += 1;
                }
                cached.terrain = Some((
                    core.terrain_cache_revision,
                    Sha256::digest(&surface.indexed).into(),
                ));
            }
            cached.terrain.map(|(_, digest)| digest)
        } else {
            cached.terrain = None;
            None
        };
        Ok((cached.header, digest))
    }
}
