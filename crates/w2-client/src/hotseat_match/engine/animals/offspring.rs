//! Salvation Army's original436db0 ->436bb0 producer.
//!
//! The parent blast is synchronous and precedes this call. All packets and
//! constructors use the existing fragment host, including allocation failures,
//! blocked constructors and same-visit live registration.

use w2_sim::cluster_weapons::{Fragmentation, RemoteSelector};
use w2_sim::homing_weapons::MortarChildren;
use w2_sim::hotseat_match::BallisticProfile;

/// These are secondary descriptor words, not another animal task. The child
/// uses ordinary mode3 physics/contact in the shared authoritative registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct AnimalOffspring {
    pub fragmentation: Fragmentation,
    pub ballistic: BallisticProfile,
    pub blast_power: i32,
    pub blast_variation_percent: i32,
    pub impulse_percent: i32,
    pub blast_y_offset_percent: i32,
    pub remote: RemoteSelector,
    /// +148 (kind1, angular phase) and the 404130 Water row shown when wet.
    pub sprite: u32,
    pub wet_sprite: u32,
    pub dry_trail_rate: i32,
    pub wet_trail_rate: i32,
}

impl AnimalOffspring {
    /// Fixed42cde0 Salvation descriptor35+114/11c..12c/130..1b8.
    /// No WEP row supplies overrides for this physical identity.
    pub const fn salvation_army() -> Self {
        Self {
            fragmentation: Fragmentation {
                children: MortarChildren {
                    count: 5,
                    power_percent: 35,
                    power_variation_percent: 50,
                    angle_degrees: 0,
                    spread_degrees: 60,
                },
            },
            ballistic: BallisticProfile {
                force_velocity_percent: 100,
                force_wind_percent: 0,
                force_random_percent: 0,
                force_gravity_percent: 100,
                bounce_percent: 1,
                friction_percent: 0,
                collision_mask: 0x845e00 | 0x400000,
                impact_detonation_mask: 0x845e00,
                primary_fuse_ms: 10000,
                secondary_fuse_ms: 1800,
                late_fuse_notice: false,
            },
            blast_power: 60,
            blast_variation_percent: 0,
            impulse_percent: 100,
            blast_y_offset_percent: 0,
            remote: RemoteSelector::None,
            //tamborin.spr; 629 (hexhaust) is its +150 trail sprite, not the body.
            sprite: 0x1e5,
            wet_sprite: 0x22d,
            dry_trail_rate: 0,
            wet_trail_rate: 50,
        }
    }
}
