//! One projection for the shared constructor, preserving actual57/59 types.
use super::*;
use w2_sim::hotseat_match::BallisticBody;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct StrikeVisual {
    pub footprint_selector: u32,
    pub sprite: u32,
    pub sprite_kind: u32,
    pub extra_sprite: u32,
    pub trail_lifetime_percent: i32,
    pub trail: ClusterTrailProfile,
}

impl StrikePayload {
    ///Actual checked embedded80 physics/blast profile, consumed by the same
    ///normal constructor and event code that owns other registered bodies.
    pub fn projectile(self) -> ClusterProjectileSettings {
        match self {
            Self::Ordinary(p) => p.projectile,
            Self::Special(p) => p.projectile,
            Self::Sheep(p) => ClusterProjectileSettings {
                ballistic: p.ballistic,
                body_mode: p.body_mode,
                blast_power: p.blast_power,
                blast_variation_percent: p.blast_variation_percent,
                impulse_percent: p.impulse_percent,
                blast_y_offset_percent: p.blast_y_offset_percent,
                remote: RemoteSelector::None,
                homing: None,
            },
        }
    }

    pub fn contact_state(self) -> Option<ProjectileContactState> {
        match self {
            Self::Ordinary(p) => p.contact,
            Self::Sheep(p) => Some(p.contact),
            Self::Special(p) => Some(p.contact),
        }
    }

    ///No placement/allocation/audio/journal operation is hidden here. ROOT
    ///executes those existing synchronous stages around this numeric body.
    pub fn initialize_body(self, packet: [u32; 11], friction_byte: u8) -> BallisticBody {
        if let Self::Sheep(p) = self {
            return p.initialize_body(packet, friction_byte);
        }
        let p = self.projectile();
        let mut body =
            BallisticBody::new_with_mode(packet, p.ballistic, friction_byte, p.body_mode);
        body.contact = self.contact_state();
        body
    }

    ///Visual words for the same checked descriptor, without a second sprite
    ///registry. The special59 public profile owns physics/contact; these
    ///additional rendering words come from its exact cached42cde0 record.
    pub fn visual(self) -> StrikeVisual {
        match self {
            Self::Ordinary(p) => StrikeVisual {
                footprint_selector: p.footprint_selector,
                sprite: p.sprite,
                sprite_kind: p.sprite_kind,
                extra_sprite: p.extra_sprite,
                trail_lifetime_percent: p.trail_lifetime_percent,
                trail: p.trail,
            },
            Self::Sheep(p) => StrikeVisual {
                footprint_selector: p.footprint_selector,
                sprite: p.sprite,
                sprite_kind: 1,
                extra_sprite: 629,
                trail_lifetime_percent: 100,
                trail: p.trail,
            },
            Self::Special(p) => {
                let mb = p.id == w2_sim::special_weapons::SpecialId::MbBomb;
                StrikeVisual {
                    footprint_selector: p.body_key,
                    sprite: if mb { 507 } else { 473 },
                    sprite_kind: if mb { 5 } else { 2 },
                    extra_sprite: if mb { 631 } else { 629 },
                    trail_lifetime_percent: if mb { 20 } else { 100 },
                    trail: ClusterTrailProfile {
                        dry_rate: if mb { 5 } else { 0 },
                        wet_rate: if mb { 200 } else { 0 },
                    },
                }
            }
        }
    }

    pub fn fire(self) -> Option<w2_sim::fire_hazards::PetrolFire> {
        match self {
            Self::Ordinary(p) => p.fire,
            _ => None,
        }
    }
}
