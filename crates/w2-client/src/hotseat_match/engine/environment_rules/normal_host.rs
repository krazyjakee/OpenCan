//! The ordinary MatchCore transaction's environmental receiver.
//! This borrows the live staged terrain and health owners. Registry water and
//! wind queries read MovementMatchServices directly rather than cached copies.
use super::super::{
    PreparedMatchResources, request_journal::MatchRequestJournal,
    terrain_changes::LazyStagedTerrain,
};
use super::reduce_registered_energy_419;
use crate::StringErr;
use w2_sim::{
    environment_rules::{EnvelopeOutput, WaterBounds},
    worm_movement::MovementMatchServices,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct EnvironmentController {
    ///3f7 clears30b8, independently of the shared action-pending word278.
    pub inactivity: u32,
    pub left_fixed: i32,
    pub top_fixed: i32,
    pub lower_fixed: i32,
    pub removal_y: i32,
    pub selection_mode: u8,
}
impl EnvironmentController {
    pub fn new(raw_landscape_scalar: u32, selection_mode: u8) -> Self {
        //4403e0 tests the full scalar against ZERO, not mode2 or a label.
        let edge = if raw_landscape_scalar == 0 {
            -2046 << 16
        } else {
            2 << 16
        };
        Self {
            inactivity: 0,
            left_fixed: edge,
            top_fixed: edge,
            lower_fixed: 856 << 16,
            removal_y: 896,
            selection_mode,
        }
    }
    pub const fn words(self) -> [u32; 6] {
        [
            self.inactivity,
            self.left_fixed as u32,
            self.top_fixed as u32,
            self.lower_fixed as u32,
            self.removal_y as u32,
            self.selection_mode as u32,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvironmentNotice {
    SuddenDeath,
}

pub(in crate::hotseat_match::engine) struct NormalEnvironmentHost<'a> {
    pub root_hud: Option<&'a mut super::super::root_hud::RootHud>,
    pub registered_teams: usize,
    pub controller: &'a mut EnvironmentController,
    ///The existing placed/registry activity owner holds the sole shared278.
    pub action_pending: &'a mut u32,
    pub resources: &'a PreparedMatchResources,
    pub terrain: &'a mut LazyStagedTerrain,
    pub terrain_changed: &'a mut bool,
    pub journal: &'a mut MatchRequestJournal,
    pub effects: &'a mut Vec<[u32; 5]>,
    pub notices: &'a mut Vec<EnvironmentNotice>,
    pub envelope_output: &'a mut Option<EnvelopeOutput>,
}

impl NormalEnvironmentHost<'_> {
    pub(super) fn set_shared_action_pending(&mut self, value: u32) -> Result<(), String> {
        *self.action_pending = value;
        Ok(())
    }
}
impl NormalEnvironmentHost<'_> {
    pub(super) fn environment_world_bounds(&self) -> WaterBounds {
        WaterBounds {
            left_fixed: self.controller.left_fixed,
            top_fixed: self.controller.top_fixed,
        }
    }
    pub(super) fn lower_terrain_water_row(
        &mut self,
        _: &mut MovementMatchServices<'_, 48>,
        y: i32,
    ) -> Result<(), String> {
        *self.terrain_changed |= super::terrain::clear_water_row(
            self.resources,
            self.terrain.materialize_mut(self.resources),
            y,
        )?;
        Ok(())
    }
    pub(super) fn publish_environment_lower_bound(
        &mut self,
        lower: i32,
        removal: i32,
    ) -> Result<(), String> {
        self.controller.lower_fixed = lower;
        self.controller.removal_y = removal;
        Ok(())
    }
    pub(super) fn retain_environment_envelope(
        &mut self,
        output: EnvelopeOutput,
    ) -> Result<(), String> {
        *self.envelope_output = Some(output);
        Ok(())
    }
}
impl NormalEnvironmentHost<'_> {
    pub(super) fn registered_team_count(&self) -> u32 {
        self.registered_teams as u32
    }
    pub(super) fn announce_sudden_death(
        &mut self,
        services: &mut MovementMatchServices<'_, 48>,
    ) -> Result<(), String> {
        if self.effects.len() == 64 || self.notices.len() == 64 {
            return Err("Environmental notice budget exceeded; the tick was not committed.".into());
        }
        self.effects.push([0x3e, 8, 0x10000, 0x10000, 0]);
        self.notices.push(EnvironmentNotice::SuddenDeath);
        if let Some(root) = self.root_hud.as_deref_mut() {
            root.emit_variant(
                services,
                &self.resources.root_captions,
                crate::hotseat_match::resources::root_captions::CaptionKind::SuddenDeath,
                0x17,
                &[],
            )?;
        }
        Ok(())
    }
    pub(super) fn forward_energy_reduction_419(
        &mut self,
        services: &mut MovementMatchServices<'_, 48>,
    ) -> Result<(), String> {
        reduce_registered_energy_419(services, self.journal)
    }
    pub(super) fn selection_mode(&self) -> u8 {
        self.controller.selection_mode
    }
    pub(super) fn set_selection_mode(&mut self, value: u8) -> Result<(), String> {
        self.controller.selection_mode = value;
        Ok(())
    }
    pub(super) fn refresh_environment_roster(
        &mut self,
        services: &mut MovementMatchServices<'_, 48>,
    ) -> Result<(), String> {
        //MatchCore constructs its roster from these very health cells at the
        //controller visit. Flush every notification before that observation;
        //there is no retained second health aggregate to invalidate.
        self.journal.flush(services).string_err()
    }
}
