//! Borrowed concrete adapter over the SAME common actor, contact, terrain,
//! RNG and journal owners. This wrapper retains no match state.
use super::super::melee_host::NormalMeleeContext;
use core::ops::{Deref, DerefMut};

pub(in crate::hotseat_match::engine) struct NormalTerrainToolContext<'a, 'session> {
    pub common: NormalMeleeContext<'a, 'session>,
}
impl<'a, 'session> NormalTerrainToolContext<'a, 'session> {
    pub fn new(common: NormalMeleeContext<'a, 'session>) -> Self {
        Self { common }
    }
}
impl<'a, 'session> Deref for NormalTerrainToolContext<'a, 'session> {
    type Target = NormalMeleeContext<'a, 'session>;
    fn deref(&self) -> &Self::Target {
        &self.common
    }
}
impl DerefMut for NormalTerrainToolContext<'_, '_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.common
    }
}
mod adapter;
