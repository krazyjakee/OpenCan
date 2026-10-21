//! Resource admission helpers shared by Start's existing family loaders.
use super::PreparedMatchResources;

impl PreparedMatchResources {
    /// Loaded resources are immutable for the match. Repeated families may
    /// share an ID; a fully cached binding set needs no archive read or decode.
    pub(super) fn contains_bindings(&self, bindings: &[(u32, &str)]) -> bool {
        bindings.iter().all(|(resource, _)| {
            self.sprites
                .iter()
                .any(|sprite| sprite.resource == *resource)
        })
    }
}
