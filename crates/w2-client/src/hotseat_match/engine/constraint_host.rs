//! Common40a940/44ff30 FC placement authority borrowed by60/61.
//! ConstraintWorld/kernel binding is owned by mobility_tools::constraint_host.
use super::{CheckedHotseatSetup, PreparedMatchResources, terrain_changes::TerrainChanges};
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::{
    contact_registry::{
        PreparedContacts, RegistryActor, RegistryBody, first_contact_with_exclusions,
    },
    ground_step::GroundPosition,
    overlap::{MonoStamp, nonzero_overlap},
    worm_movement::MovementMatchServices,
};

#[derive(Clone, Copy)]
enum Shape {
    Worm,
    Projectile(u32),
    Terrain,
}

///Fresh44ff30 baseline/query over the SAME current actors/entities and staged
///terrain. This is a temporary borrowed query projection, never another pool.
///Current overlaps are excluded by the accepted450140/44ff60 implementation;
///a clear target commits CC/D0 and clearsF4 through the actual prepared actor.
#[allow(clippy::too_many_arguments)]
pub(super) fn position_fc(
    services: &mut MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    projectiles: &ProjectilePool,
    graves: &[Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    changes: &TerrainChanges,
    slot: usize,
    target: GroundPosition,
) -> Result<bool, String> {
    let stage = changes.stage(resources)?;
    if position_blocked(
        services,
        resources,
        configuration,
        projectiles,
        graves,
        &stage.collision,
        slot,
        target,
    )? {
        return Ok(false);
    }
    services
        .commit_registry_position(slot, target)
        .string_err()?;
    Ok(true)
}

///A read-only originalFC trial may have a speculative current position.
///Only the query baseline changes; no live actor, velocity or F4 is written.
#[derive(Clone, Copy)]
pub(super) struct PositionProbe {
    pub baseline: Option<GroundPosition>,
    pub categories: Option<u32>,
    pub target: GroundPosition,
}
impl From<GroundPosition> for PositionProbe {
    fn from(target: GroundPosition) -> Self {
        Self {
            baseline: None,
            categories: None,
            target,
        }
    }
}

///The same44ff30 baseline/exclusion query without a position commit. Callers
///supply the current staged collision, including earlier synchronous stamps.
#[allow(clippy::too_many_arguments)]
pub(super) fn position_blocked(
    services: &MovementMatchServices<'_, MATCH_WORMS>,
    resources: &PreparedMatchResources,
    configuration: &CheckedHotseatSetup,
    projectiles: &ProjectilePool,
    graves: &[Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
    collision: &[u8],
    slot: usize,
    probe: impl Into<PositionProbe>,
) -> Result<bool, String> {
    let probe = probe.into();
    let actor = services.actor(slot).string_err()?;
    let body = actor.words().body;
    let mask = probe.categories.unwrap_or(body.word_7c);
    let current = probe.baseline.unwrap_or(body.contact.landing.position);
    PositionRegistry::build(
        services,
        resources,
        configuration,
        projectiles,
        graves,
        collision,
        slot,
        mask,
    )?
    .blocked(current, probe.target, None)
}

/// A registry body's holder image and its offset.
type Holder<'r> = (w2_sim::terrain::MonoMask<'r>, (i32, i32));

/// Exclusion flags retained per baseline position for one registry.
pub(super) type RetainedBaselines = std::cell::RefCell<Vec<(GroundPosition, Vec<bool>)>>;

///One mask's `position_blocked` registry over unchanged actors, entities and
///collision: the bodies, holders and category buckets of every query. Each
///query still prepares (or reuses) the exact baseline for its position.
pub(super) struct PositionRegistry<'r> {
    slot: usize,
    mask: u32,
    bodies: Vec<RegistryBody>,
    /// Each body's holder and offset, or the error its first comparison
    /// raises: resolved once instead of per comparison.
    holders: Vec<Result<Holder<'r>, String>>,
    buckets: [Vec<Option<usize>>; 32],
    stamp: MonoStamp<'r>,
}

impl<'r> PositionRegistry<'r> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build(
        services: &MovementMatchServices<'_, MATCH_WORMS>,
        resources: &'r PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
        projectiles: &ProjectilePool,
        graves: &[Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
        collision: &'r [u8],
        slot: usize,
        mask: u32,
    ) -> Result<Self, String> {
        Self::build_actors(
            services.actors(),
            resources,
            configuration,
            projectiles,
            graves,
            collision,
            slot,
            mask,
        )
    }

    ///The clicked-target owner borrows the same committed actors without a
    ///mutable movement service or a speculative movement tick.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_actors(
        actors: &[Option<w2_sim::worm_movement::PreparedControl>; MATCH_WORMS],
        resources: &'r PreparedMatchResources,
        configuration: &CheckedHotseatSetup,
        projectiles: &ProjectilePool,
        graves: &[Option<w2_sim::hotseat_match::Grave>; MATCH_WORMS],
        collision: &'r [u8],
        slot: usize,
        mask: u32,
    ) -> Result<Self, String> {
        let mut bodies = Vec::new();
        let mut shapes = Vec::new();
        let mut buckets: [Vec<Option<usize>>; 32] = core::array::from_fn(|_| Vec::new());
        let mut add = |id: u32,
                       category: u32,
                       position: GroundPosition,
                       enabled: bool,
                       shape: Shape|
         -> Result<(), String> {
            if category >= 32 {
                return Err("FC encountered an invalid physical category.".into());
            }
            if mask & (1u32 << category) == 0 {
                return Ok(());
            }
            let index = bodies.len();
            bodies.push(RegistryBody {
                id,
                position,
                enabled,
            });
            shapes.push(shape);
            buckets[category as usize].push(Some(index));
            Ok(())
        };
        for (key, actor) in actors.iter().enumerate() {
            if let Some(actor) = actor {
                let words = actor.words().body;
                add(
                    key as u32,
                    words.contact.landing.entry.word_78,
                    words.contact.landing.position,
                    words.word_84 != 0,
                    Shape::Worm,
                )?;
            }
        }
        for (key, entry) in projectiles.iter().enumerate() {
            let Some(entry) = entry else { continue };
            //This exact425870 task is registered NonPhysical. It supplies no FC
            //holder, position or weapon profile through its inactive body storage.
            if entry.common_debris.is_some() {
                continue;
            }
            //These class-specific holders have not been admitted to ordinary FC.
            //An unselected category is irrelevant; a selected one stays explicit,
            //rather than being silently replaced with the seven-by-five holder.
            let specialized = if entry.flame.is_some() {
                Some(w2_sim::fire_hazards::FLAME_CATEGORY)
            } else if entry.fire_spark.is_some() {
                Some(w2_sim::fire_hazards::FIRE_SPARK_CATEGORY)
            } else if entry.dragon_ball.is_some() || entry.strike_carrier.is_some() {
                Some(20)
            } else {
                None
            };
            if let Some(category) = specialized {
                if mask & (1u32 << category) != 0 {
                    return Err(format!(
                        "FC requires the registered holder for physical category {category}."
                    ));
                }
                continue;
            }
            let category = entry
                .world
                .map(|world| u32::from(world.category()))
                .unwrap_or(if entry.mine.is_some() { 13 } else { 20 });
            let selector = if let Some(world) = entry.world {
                world.footprint_selector()
            } else if entry.strike_payload {
                configuration.weapons[entry.weapon]
                    .strike
                    .ok_or("FC has no checked strike payload holder profile.")?
                    .payload
                    .visual()
                    .footprint_selector
            } else {
                3
            };
            add(
                super::projectile_key(key) as u32,
                category,
                entry.body.position,
                entry.body.enabled && !entry.body.removed,
                Shape::Projectile(selector),
            )?;
        }
        for (key, grave) in graves.iter().enumerate() {
            if grave.is_some() && mask & (1 << 15) != 0 {
                return Err(format!(
                    "FC requires the registered grave holder at physical slot {key}."
                ));
            }
        }
        add(
            super::TERRAIN_KEY as u32,
            18,
            GroundPosition { x: 0, y: 0 },
            true,
            Shape::Terrain,
        )?;
        let terrain = w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(), collision)
            .string_err()?;
        let footprint = resources.worm.mask();
        let stamp = MonoStamp::new(
            footprint,
            i32::from(footprint.layout().width()),
            i32::from(footprint.layout().height()),
            resources.worm.offset.0.wrapping_neg(),
            resources.worm.offset.1.wrapping_neg(),
        )
        .string_err()?;
        let holders = shapes
            .into_iter()
            .map(|shape| match shape {
                Shape::Worm => Ok((resources.worm.mask(), resources.worm.offset)),
                Shape::Projectile(selector) => resources
                    .projectile_footprint(selector)
                    .map(|holder| (holder.mask(), holder.offset)),
                Shape::Terrain => Ok((terrain, (0, 0))),
            })
            .collect();
        Ok(Self {
            slot,
            mask,
            bodies,
            holders,
            buckets,
            stamp,
        })
    }

    fn overlap(&self, index: usize, dx: i32, dy: i32) -> Result<bool, String> {
        let (destination, offset) = self.holders[index].clone()?;
        Ok(nonzero_overlap(
            &destination,
            &self.stamp,
            dx.wrapping_neg().wrapping_sub(offset.0),
            dy.wrapping_neg().wrapping_sub(offset.1),
        ))
    }

    ///One query from `current`. `baselines` optionally retains each
    ///position's exclusion flags; a retained baseline is exactly the one a
    ///fresh pass over these same records produces.
    pub(super) fn blocked(
        &self,
        current: GroundPosition,
        target: GroundPosition,
        baselines: Option<&RetainedBaselines>,
    ) -> Result<bool, String> {
        let overlap = |index: usize, dx: i32, dy: i32| self.overlap(index, dx, dy);
        let buckets = core::array::from_fn(|category| self.buckets[category].as_slice());
        let actor = RegistryActor {
            id: self.slot as u32,
            current_position: current,
            categories: self.mask,
        };
        //A retained baseline came from a validated prepare over these same
        //records, so the shared scan answers exactly as that snapshot would.
        if self.mask != 0
            && let Some(baselines) = baselines
            && let Some((_, flags)) = baselines
                .borrow()
                .iter()
                .find(|(position, _)| *position == current)
        {
            return Ok(first_contact_with_exclusions(
                actor.id,
                &self.bodies,
                &self.buckets,
                flags,
                target,
                self.mask,
                overlap,
            )
            .string_err()?
            .is_some());
        }
        let flags = vec![false; self.bodies.len()];
        let prepared = PreparedContacts::prepare_for_query(
            actor,
            &self.bodies,
            &buckets,
            &flags,
            self.mask,
            overlap,
        )
        .string_err()?;
        if let Some(baselines) = baselines
            && self.mask != 0
        {
            baselines
                .borrow_mut()
                .push((current, prepared.exclusion_flags().to_vec()));
        }
        Ok(prepared
            .first_contact(target, self.mask, overlap)
            .string_err()?
            .is_some())
    }
}
