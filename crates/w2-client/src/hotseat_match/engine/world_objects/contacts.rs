//! Borrowed registry projection for the ONE common physical sweep. These
//! records last only for that visit; changed velocities return to the same
//! physical slots, qualified by appearance so a synchronous replacement wins.
use super::super::PreparedMatchResources;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::{
    ground_step::GroundPosition,
    hotseat_match::{BallisticBody, ContactBody},
    motion_step::MotionVelocity,
    overlap::{MonoStamp, nonzero_overlap},
};

/// The same registered world bodies as obstacles for worm registry contacts:
/// crates and oil drums by their holder, mines by the projectile holder.
/// Keys are physical pool slots; positions are the bodies' current state.
pub(in crate::hotseat_match::engine) fn worm_obstacles<'r>(
    entries: &ProjectilePool,
    resources: &'r PreparedMatchResources,
) -> Result<Vec<w2_sim::worm_movement::MovementObstacle<'r>>, String> {
    let mut obstacles = Vec::new();
    for (slot, entry) in entries.iter().enumerate() {
        let Some(entry) = entry.as_ref() else {
            continue;
        };
        let (category, selector, mine) = if let Some(world) = entry.world {
            (world.category(), world.footprint_selector(), false)
        } else if entry.mine.is_some() {
            (13, 3, true)
        } else {
            continue;
        };
        let holder = resources.projectile_footprint(selector)?;
        obstacles.push(w2_sim::worm_movement::MovementObstacle {
            owner: w2_sim::worm_movement::ObstacleOwner::World(slot),
            category,
            enabled: entry.body.enabled && !entry.body.removed,
            position: entry.body.position,
            velocity: entry.body.velocity,
            mode: 0,
            mass_94: entry.body.impulse_scale,
            tangent_bc: entry.body.motion.contact_bc,
            mine,
            holder: holder.mask(),
            offset: holder.offset,
        });
    }
    Ok(obstacles)
}

struct WorldContact {
    slot: usize,
    appearance: u64,
    category: u8,
    selector: u32,
    position: GroundPosition,
    velocity: MotionVelocity,
    enabled: bool,
    excluded: bool,
    changed: bool,
}
pub(in crate::hotseat_match::engine) struct WorldContactView {
    bodies: Vec<WorldContact>,
    selector: u32,
}
impl WorldContactView {
    pub fn empty() -> Self {
        Self {
            bodies: Vec::new(),
            selector: 3,
        }
    }
    pub fn new(entries: &ProjectilePool, source: usize, selector: u32) -> Self {
        let bodies = entries
            .iter()
            .enumerate()
            .filter_map(|(slot, entry)| {
                let entry = entry.as_ref()?;
                let (category, holder) = if let Some(world) = entry.world {
                    (world.category(), world.footprint_selector())
                } else if entry.mine.is_some() {
                    (13, 3)
                } else {
                    return None;
                };
                (slot != source).then_some(WorldContact {
                    slot,
                    appearance: entry.order,
                    category,
                    selector: holder,
                    position: entry.body.position,
                    velocity: entry.body.velocity,
                    enabled: entry.body.enabled && !entry.body.removed,
                    excluded: false,
                    changed: false,
                })
            })
            .collect();
        Self { bodies, selector }
    }
    fn overlaps(
        resources: &PreparedMatchResources,
        selector: u32,
        position: GroundPosition,
        target: &WorldContact,
    ) -> Result<bool, String> {
        let holder = resources.projectile_footprint(selector)?;
        let destination = resources.projectile_footprint(target.selector)?;
        let stamp = MonoStamp::new(
            holder.mask(),
            i32::from(holder.layout.width()),
            i32::from(holder.layout.height()),
            holder.offset.0.wrapping_neg(),
            holder.offset.1.wrapping_neg(),
        )
        .string_err()?;
        Ok(nonzero_overlap(
            &destination.mask(),
            &stamp,
            (position.x >> 16)
                .wrapping_sub((target.position.x >> 16).wrapping_add(destination.offset.0)),
            (position.y >> 16)
                .wrapping_sub((target.position.y >> 16).wrapping_add(destination.offset.1)),
        ))
    }
    pub fn prepare(
        &mut self,
        body: &BallisticBody,
        resources: &PreparedMatchResources,
    ) -> Result<(), String> {
        for target in &mut self.bodies {
            target.excluded =
                target.enabled && Self::overlaps(resources, self.selector, body.position, target)?;
        }
        Ok(())
    }
    pub fn query(
        &self,
        body: &BallisticBody,
        position: GroundPosition,
        resources: &PreparedMatchResources,
        ordinary: Option<ContactBody>,
    ) -> Result<Option<ContactBody>, String> {
        //MatchContacts<MATCH_WORMS> uses the actor capacity as its terrain placeholder. The shared
        //physical namespace appends real projectile bodies after the actors, so terrain must
        //keep the distinct key already used by the common FC projection.
        //Otherwise a terrain bounce would overwrite world slot0's velocity.
        let mut first = ordinary.map(|mut hit| {
            if hit.category == 18 {
                hit.slot = super::super::TERRAIN_KEY;
            }
            hit
        });
        for target in &self.bodies {
            if !target.enabled
                || target.excluded
                || body.collision_mask & (1u32 << target.category) == 0
            {
                continue;
            }
            if Self::overlaps(resources, self.selector, position, target)? {
                let hit = ContactBody {
                    slot: super::super::projectile_key(target.slot),
                    category: target.category,
                    velocity: target.velocity,
                };
                if first.is_none_or(|old| (hit.category, hit.slot) < (old.category, old.slot)) {
                    first = Some(hit);
                }
            }
        }
        Ok(first)
    }
    pub fn set_velocity(&mut self, slot: usize, velocity: MotionVelocity) {
        if let Some(target) = self
            .bodies
            .iter_mut()
            .find(|target| super::super::projectile_key(target.slot) == slot)
        {
            target.velocity = velocity;
            target.changed = true;
        }
    }
    pub fn commit_velocities(&self, entries: &mut ProjectilePool) {
        for target in &self.bodies {
            if target.changed
                && let Some(entry) = &mut entries[target.slot]
                && entry.order == target.appearance
            {
                entry.body.velocity = target.velocity;
            }
        }
    }
}
