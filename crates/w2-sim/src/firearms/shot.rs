use super::spread::{aim_direction, rotated_direction};
use super::{
    FirearmCandidate, FirearmProfile, FirearmRay, contact_distance, spread_phase, terrain_distance,
};
use crate::fixed_word::fixed_mul;
use crate::ground_step::GroundPosition;
use crate::motion_step::MotionVelocity;
use crate::random::GameRandomStream;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirearmShot {
    shooter: usize,
    origin: GroundPosition,
    aim: i32,
    facing: i32,
    ordinal: i32,
    total: i32,
}

impl FirearmShot {
    pub fn checked(
        shooter: usize,
        origin: GroundPosition,
        aim: i32,
        facing: i32,
        ordinal: i32,
        total: i32,
    ) -> Option<Self> {
        ((0..=0x10000).contains(&aim)
            && matches!(facing, -1 | 1)
            && (1..=255).contains(&total)
            && (1..=total).contains(&ordinal))
        .then_some(Self {
            shooter,
            origin,
            aim,
            facing,
            ordinal,
            total,
        })
    }

    pub const fn shooter(self) -> usize {
        self.shooter
    }
    pub const fn ordinal(self) -> i32 {
        self.ordinal
    }
    pub const fn total(self) -> i32 {
        self.total
    }
}

/// Exact4218c0 area request after the terrain3fd delivery. The common receiver
/// retains its426 latch, excluded modes, impulse, health and notice/voice cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirearmContact {
    pub position: GroundPosition,
    pub half_extent: i32,
    pub damage: i32,
    pub impulse: MotionVelocity,
}

impl FirearmContact {
    pub const CATEGORY_MASK: u32 = 0x806600;
    pub const KIND: u32 = 3;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirearmImpact {
    pub shooter: usize,
    /// Terrain3fd payload word0, not its crater strength.
    pub effect_word: u32,
    pub terrain_impulse_percent: i32,
    /// Terrain3fd payload word4 is the already varied damage.
    pub terrain_power: i32,
    pub contact: FirearmContact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirearmMiss {
    pub position: GroundPosition,
    /// Descriptor98 is also passed unchanged to45c470 on the miss path.
    pub effect_word: u32,
    pub strength: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FirearmShotReceipt {
    pub rays: u32,
    pub impacts: u32,
    pub last_distance: Option<i32>,
}

/// Borrow the actual normal staged match at its synchronous firing point.
/// Implementations do not retain a second actor, terrain or RNG owner.
pub trait FirearmWorld {
    type Error;
    fn draw(&mut self, stream: GameRandomStream) -> u32;
    fn varied_damage(&mut self, base: i32, percent: i32) -> i32;
    fn candidate_count(&self) -> usize;
    fn candidate(&self, index: usize) -> Option<FirearmCandidate>;
    fn terrain_solid(&mut self, x: i32, y: i32) -> Result<bool, Self::Error>;
    /// Mutate staged terrain first, then deliver ordered426 contacts NOW,
    /// including receiver draws, interruption and actor mode changes. The next
    /// ray and next physical actor must observe these changes immediately.
    /// The common terrain3fd path owns its113c cue draw, four draws per
    /// power/6 debris particle (even when detail skips allocation), and two
    /// rings of power/10+3 draws before those contacts. Do not also consume
    /// that hit-path presentation stream here or in the miss callback.
    fn impact(&mut self, impact: FirearmImpact) -> Result<(), Self::Error>;
    fn miss(&mut self, miss: FirearmMiss) -> Result<(), Self::Error>;
}

/// Original424090 ->424d90 ->424bb0. Common ammo424 acknowledgement and
/// shot-pose/sound/presentation prelude occur between trigger direction and
/// dispatch in423b70; the host supplies that prelude through `before_rays`.
pub fn fire_shot<W: FirearmWorld>(
    profile: FirearmProfile,
    shot: FirearmShot,
    world: &mut W,
    before_rays: impl FnOnce(&mut W) -> Result<(), W::Error>,
) -> Result<FirearmShotReceipt, W::Error> {
    let trigger = world.draw(GameRandomStream::State1138);
    let direction = aim_direction(
        shot.aim,
        shot.facing,
        profile.trigger_spread_degrees,
        trigger,
    );
    before_rays(world)?;
    let mut receipt = FirearmShotReceipt::default();
    for _ in 0..profile.rays {
        let spread = world.draw(GameRandomStream::State1138);
        let direction =
            rotated_direction(direction, spread_phase(profile.ray_spread_degrees, spread));
        // This draw precedes BOTH hit queries even when variation is zero.
        let damage = world.varied_damage(profile.damage, profile.damage_variation_percent);
        let ray = FirearmRay {
            origin: shot.origin,
            direction,
            range_pixels: profile.range_pixels,
            collision_mask: profile.collision_mask,
        };
        let candidate = contact_distance(
            ray,
            shot.shooter,
            (0..world.candidate_count()).filter_map(|i| world.candidate(i)),
        );
        let terrain = terrain_distance(ray, |x, y| world.terrain_solid(x, y))?;
        let distance = match (candidate, terrain) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        receipt.rays += 1;
        receipt.last_distance = distance;
        if let Some(distance) = distance {
            let position = GroundPosition {
                x: shot
                    .origin
                    .x
                    .wrapping_add(direction.x.wrapping_mul(distance)),
                y: shot
                    .origin
                    .y
                    .wrapping_add(direction.y.wrapping_mul(distance)),
            };
            // Two signed truncations, with wrapped products between them.
            // Original uses the current burst ordinal, not manual action count.
            let impulse = |component: i32| {
                let scaled = component.wrapping_mul(profile.impulse_percent) / 30;
                scaled.wrapping_mul(shot.ordinal) / shot.total
            };
            world.impact(FirearmImpact {
                shooter: shot.shooter,
                effect_word: profile.effect_word,
                terrain_impulse_percent: profile.impulse_percent,
                terrain_power: damage,
                contact: FirearmContact {
                    position,
                    half_extent: profile.damage.max(16).wrapping_shl(16),
                    damage,
                    impulse: MotionVelocity::new(impulse(direction.x), impulse(direction.y)),
                },
            })?;
            receipt.impacts += 1;
        } else {
            //424d2a/424d54 consume Y then X. The low16 draw is a fixed
            //coefficient; the shifted product extends the visual endpoint.
            let y = fixed_mul(
                direction.y,
                (world.draw(GameRandomStream::State1138) & 0xffff) as i32,
            )
            .wrapping_shl(4);
            let x = fixed_mul(
                direction.x,
                (world.draw(GameRandomStream::State1138) & 0xffff) as i32,
            )
            .wrapping_shl(4);
            //45c470's two presentation rings each draw113c once for
            //damage/10+3 particles. Reuse the accepted48 label contract.
            for _ in 0..(2 * (damage / 10 + 3)) {
                world.draw(GameRandomStream::State113c);
            }
            world.miss(FirearmMiss {
                effect_word: profile.effect_word,
                strength: damage,
                position: GroundPosition {
                    x: shot
                        .origin
                        .x
                        .wrapping_add(direction.x.wrapping_mul(profile.range_pixels))
                        .wrapping_add(x),
                    y: shot
                        .origin
                        .y
                        .wrapping_add(direction.y.wrapping_mul(profile.range_pixels))
                        .wrapping_add(y),
                },
            })?;
        }
    }
    Ok(receipt)
}

/// Original4218c0 with exclude-self/invulnerable flag0. The strict rectangle
/// admission and wrapped Manhattan falloff are distinct from blast_hit.
/// Impulse is delivered even when the resulting scalar damage is zero.
pub fn area_damage(contact: FirearmContact, candidate: FirearmCandidate) -> Option<i32> {
    if FirearmContact::CATEGORY_MASK & 1_u32.wrapping_shl(candidate.category & 31) == 0 {
        return None;
    }
    let x = contact
        .position
        .x
        .wrapping_sub(candidate.position.x)
        .wrapping_abs();
    let y = contact
        .position
        .y
        .wrapping_sub(candidate.position.y)
        .wrapping_abs();
    if x >= contact.half_extent || y >= contact.half_extent {
        return None;
    }
    let extent = contact.half_extent.wrapping_add(contact.half_extent) >> 16;
    let gap = (x.wrapping_add(y) >> 16).wrapping_sub(4);
    let gap = if gap < 4 { 0 } else { gap };
    Some(extent.wrapping_sub(gap).wrapping_mul(contact.damage) / extent)
}
