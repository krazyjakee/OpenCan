//! Deterministic command boundary for recovered gameplay.
//!
//! Tick indices describe command ordering in the reconstruction, not the
//! original game's counter width or cadence. Recovered random leaves accept
//! explicit state.

#![no_std]

pub mod cluster_weapons;
pub mod homing_weapons;
pub mod hotseat_match;

pub mod ai;
pub mod angular_motion;
pub mod body_contact;
pub mod borders;
pub mod cheat_codes;
pub mod contact_registry;
pub mod control_reconcile;
pub mod dry_motion_update;
pub mod fixed_word;
pub mod ground_angle;
pub mod ground_step;
pub mod holder_overlap;
pub mod launch_motion;
pub mod launch_record;
pub mod motion_forces;
pub mod motion_registry_step;
pub mod motion_step;
pub mod motion_tail;
pub mod movement_common;
pub mod movement_contact;
pub mod movement_entry;
pub mod movement_idle;
pub mod moving_contact;
pub mod overlap;
pub mod provider_phase;
pub mod random;
pub mod raster;
pub mod session_encoding;
pub mod terrain;
pub mod walk;
pub mod water_motion;
pub mod world_objects;
pub mod worm_contact;
pub mod worm_damage;
pub mod worm_landing;
pub mod worm_movement;
pub mod worm_state_entry;

#[cfg(test)]
pub(crate) mod test_support;

/// An application-owned simulation step index, independent of presentation time.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct TickIndex(pub u64);

impl TickIndex {
    /// Reject exhausted command indices rather than silently reordering them.
    pub const fn checked_next(self) -> Option<Self> {
        match self.0.checked_add(1) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
}

/// A caller-supplied command assigned to an explicit authoritative step.
///
/// The payload stays generic until the original game's controls are recovered.
/// No wall-clock reading, input polling or scheduling occurs in this crate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TickCommand<C> {
    pub tick: TickIndex,
    pub command: C,
}

#[cfg(test)]
mod tests {
    use super::TickIndex;

    #[test]
    fn refuses_to_wrap_command_order_at_index_limit() {
        assert_eq!(TickIndex(u64::MAX).checked_next(), None);
        assert_eq!(
            TickIndex(u64::MAX - 1).checked_next(),
            Some(TickIndex(u64::MAX))
        );
    }
}

pub mod firearms;

pub mod melee;

pub mod animal_weapons;
pub mod common_effects;
pub mod fire_hazards;

pub mod air_strikes;

pub mod terrain_tools;

pub mod environment_rules;
pub mod special_weapons;

pub mod placed_explosives;

pub mod ninja_rope;

pub mod mobility_tools;
