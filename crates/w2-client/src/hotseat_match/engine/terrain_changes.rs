//! One ordered timeline of the actual shared blast and4171e0 mask operations.
use super::{MatchBlast, PreparedMatchResources, homing::StagedTerrain, melee::MeleeMask};
use crate::StringErr;
use core::cell::{Ref, RefCell};
use w2_sim::fire_hazards::FireMaskTier;

///Every stamp owner (melee principal, flame contact, Blowtorch/Drill, Girder)
///records at most one mask per visit. Owners are worms or live tasks, so the
///bound allows two visits per worm, pool slot and scene child in one tick.
const MAX_TERRAIN_STAMPS: usize = 2
    * (w2_sim::hotseat_match::MATCH_WORMS
        + super::MAX_PROJECTILE_POOL
        + super::environment_rules::SceneTasks::CAPACITY);

#[derive(Clone, Copy, Debug)]
pub(super) enum TerrainMask {
    Melee(MeleeMask),
    Fire(FireMaskTier),
    Tool(w2_sim::terrain_tools::DigMask),
    Girder(
        super::terrain_tools::GirderPlane,
        w2_sim::terrain_tools::GirderVariant,
    ),
}
#[derive(Clone, Copy, Debug)]
struct Stamp {
    before_blast: usize,
    mask: TerrainMask,
    pixel: [i32; 2],
}
/// Zero-copy read-only view of the current collision mask rows.
/// Borrows `resources.terrain.mask().rows()` directly when no terrain changes
/// have been recorded, and borrows the cached `StagedTerrain::collision` otherwise.
pub(super) enum CollisionView<'a> {
    Borrowed(&'a [u8]),
    Staged(Ref<'a, StagedTerrain>),
}

impl core::ops::Deref for CollisionView<'_> {
    type Target = [u8];
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Borrowed(rows) => rows,
            Self::Staged(stage) => &stage.collision,
        }
    }
}

/// Borrowed-or-materialized staged terrain for transactional stages that read
/// collision rows on every tick and only mutate terrain on blasts, stamps, or water rise.
#[derive(Clone, Default)]
pub(super) struct LazyStagedTerrain {
    staged: Option<StagedTerrain>,
}

impl LazyStagedTerrain {
    pub fn from_changes(
        resources: &PreparedMatchResources,
        changes: &TerrainChanges,
    ) -> Result<Self, String> {
        let staged = if changes.changed() {
            Some(changes.stage(resources)?)
        } else {
            None
        };
        Ok(Self { staged })
    }

    pub fn collision<'a>(&'a self, resources: &'a PreparedMatchResources) -> &'a [u8] {
        match &self.staged {
            Some(stage) => &stage.collision,
            None => resources.terrain.mask().rows(),
        }
    }

    pub fn materialize_mut(&mut self, resources: &PreparedMatchResources) -> &mut StagedTerrain {
        self.staged.get_or_insert_with(|| base(resources))
    }

    pub fn refresh_from(
        &mut self,
        resources: &PreparedMatchResources,
        changes: &TerrainChanges,
    ) -> Result<(), String> {
        *self = Self::from_changes(resources, changes)?;
        Ok(())
    }

    pub fn into_staged(self) -> Option<StagedTerrain> {
        self.staged
    }
}

///The staged result of replaying a timeline prefix: the exact blasts applied
///and the number of stamps consumed, against one base resource owner.
struct StagedPrefix {
    base: usize,
    blasts: Vec<MatchBlast>,
    stamps: usize,
    terrain: StagedTerrain,
}
#[derive(Default)]
pub(super) struct TerrainChanges {
    blasts: Vec<MatchBlast>,
    stamps: Vec<Stamp>,
    ///Per-transaction scratch: the base planes are only replaced at commit,
    ///after the last stage of this timeline.
    staged: RefCell<Option<StagedPrefix>>,
}
impl core::ops::Deref for TerrainChanges {
    type Target = Vec<MatchBlast>;
    fn deref(&self) -> &Self::Target {
        &self.blasts
    }
}
impl core::ops::DerefMut for TerrainChanges {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.blasts
    }
}
impl TerrainChanges {
    fn record_stamp(&mut self, mask: TerrainMask, pixel: [i32; 2]) -> Result<(), String> {
        if self.stamps.len() == MAX_TERRAIN_STAMPS {
            return Err("The accepted tick exceeds its bounded terrain stamp budget.".to_owned());
        }
        self.stamps.push(Stamp {
            before_blast: self.blasts.len(),
            mask,
            pixel,
        });
        Ok(())
    }
    pub fn stamp(&mut self, mask: MeleeMask, pixel: [i32; 2]) -> Result<(), String> {
        self.record_stamp(TerrainMask::Melee(mask), pixel)
    }
    pub fn fire_stamp(&mut self, tier: FireMaskTier, pixel: [i32; 2]) -> Result<(), String> {
        self.record_stamp(TerrainMask::Fire(tier), pixel)
    }
    pub fn tool_stamp(
        &mut self,
        kind: w2_sim::terrain_tools::DigMask,
        pixel: [i32; 2],
    ) -> Result<(), String> {
        self.record_stamp(TerrainMask::Tool(kind), pixel)
    }
    pub fn girder_plane(
        &mut self,
        plane: super::terrain_tools::GirderPlane,
        placement: w2_sim::terrain_tools::GirderPlacement,
    ) -> Result<(), String> {
        self.record_stamp(
            TerrainMask::Girder(plane, placement.variant),
            placement.pixel,
        )
    }
    pub fn changed(&self) -> bool {
        !self.blasts.is_empty() || !self.stamps.is_empty()
    }
    pub fn into_blasts(self) -> Vec<MatchBlast> {
        self.blasts
    }
    pub fn collision<'a>(
        &'a self,
        resources: &'a PreparedMatchResources,
    ) -> Result<CollisionView<'a>, String> {
        if !self.changed() {
            return Ok(CollisionView::Borrowed(resources.terrain.mask().rows()));
        }
        Ok(CollisionView::Staged(self.staged(resources)?))
    }
    ///An owned copy of the staged terrain, for callers that keep or mutate it.
    pub fn stage(&self, resources: &PreparedMatchResources) -> Result<StagedTerrain, String> {
        if self.blasts.is_empty() && self.stamps.is_empty() {
            return Ok(base(resources));
        }
        Ok(self.staged(resources)?.clone())
    }
    ///The staged terrain, replaying only operations appended since the last
    ///stage. Holding the borrow excludes appends, so it stays current.
    pub fn staged(
        &self,
        resources: &PreparedMatchResources,
    ) -> Result<Ref<'_, StagedTerrain>, String> {
        let current = self.staged.borrow().as_ref().is_some_and(|prefix| {
            prefix.base == address(resources)
                && prefix.blasts == self.blasts
                && prefix.stamps == self.stamps.len()
        });
        if !current {
            let mut cache = self.staged.borrow_mut();
            let prefix = cache
                .take()
                .filter(|prefix| self.extends(prefix, resources));
            *cache = Some(self.replay(resources, prefix)?);
        }
        Ok(Ref::map(self.staged.borrow(), |prefix| {
            &prefix
                .as_ref()
                .expect("staged terrain was just installed")
                .terrain
        }))
    }
    ///Whether replaying the whole timeline passes exactly through `prefix`:
    ///its blasts lead the current list, every recorded stamp was consumed and
    ///no newer stamp precedes an already applied blast.
    fn extends(&self, prefix: &StagedPrefix, resources: &PreparedMatchResources) -> bool {
        prefix.base == address(resources)
            && self.blasts.starts_with(&prefix.blasts)
            && self.stamps.len() >= prefix.stamps
            && self
                .stamps
                .get(prefix.stamps)
                .is_none_or(|stamp| stamp.before_blast >= prefix.blasts.len())
    }
    ///Continues the ordered replay from `prefix` (or the base planes). A stamp
    ///left unconsumed by a stale index makes the result non-resumable.
    fn replay(
        &self,
        resources: &PreparedMatchResources,
        prefix: Option<StagedPrefix>,
    ) -> Result<StagedPrefix, String> {
        let (mut surface, start, mut next) = match prefix {
            Some(prefix) => (prefix.terrain, prefix.blasts.len(), prefix.stamps),
            None => (base(resources), 0, 0),
        };
        for index in start..=self.blasts.len() {
            while let Some(stamp) = self
                .stamps
                .get(next)
                .filter(|stamp| stamp.before_blast == index)
            {
                surface.stamp(resources, stamp.mask, stamp.pixel)?;
                next += 1;
            }
            if let Some(blast) = self.blasts.get(index) {
                surface.apply(resources, blast.position, blast.power)?;
            }
        }
        Ok(StagedPrefix {
            base: address(resources),
            blasts: self.blasts.clone(),
            //Only a fully consumed stamp list can be resumed.
            stamps: if next == self.stamps.len() {
                next
            } else {
                usize::MAX
            },
            terrain: surface,
        })
    }
}

fn address(resources: &PreparedMatchResources) -> usize {
    core::ptr::from_ref(resources) as usize
}

fn base(resources: &PreparedMatchResources) -> StagedTerrain {
    StagedTerrain {
        collision: resources.terrain.mask().rows().to_vec(),
        cluster: resources.cluster_terrain.clone(),
    }
}

impl StagedTerrain {
    ///4171e0: primary401b17, then holder+4 ring402044. Unlike high-power
    ///417040 this has NO4021bd extra/material clear. Never derive either mono
    ///plane from the indexed image or erase a square instead of the raw mask.
    pub fn stamp(
        &mut self,
        resources: &PreparedMatchResources,
        mask: TerrainMask,
        pixel: [i32; 2],
    ) -> Result<(), String> {
        let (primary, ring) = match mask {
            TerrainMask::Melee(kind) => (resources.melee_mask(kind)?, resources.melee_ring(kind)?),
            TerrainMask::Fire(kind) => (resources.fire_mask(kind)?, resources.fire_ring(kind)?),
            TerrainMask::Tool(kind) => (resources.tool_mask(kind)?, resources.tool_ring(kind)?),
            TerrainMask::Girder(plane, variant) => {
                return super::terrain_tools::apply_girder_plane(
                    resources, self, plane, variant, pixel,
                );
            }
        };
        let layout = resources.terrain.mask().layout();
        let clip = layout.clip();
        let cluster = self
            .cluster
            .as_mut()
            .ok_or("The selected terrain stamp requires retained indexed/material/theme planes.")?;
        let material = cluster.material.mask();
        if material.layout().width() != layout.width()
            || material.layout().height() != layout.height()
            || cluster.indexed_stride < usize::from(layout.width())
            || cluster.indexed.len() != cluster.indexed_stride * usize::from(layout.height())
        {
            return Err("The selected terrain stamp planes have incompatible extents.".to_owned());
        }
        let mut collision =
            w2_sim::terrain::MonoMaskMut::new(layout, &mut self.collision).string_err()?;
        let source = primary.mask();
        for y in 0..i32::from(source.layout().height()) {
            for x in 0..i32::from(source.layout().width()) {
                if source.get(x, y) == 0 {
                    continue;
                }
                let px = pixel[0].wrapping_add(primary.offset.0).wrapping_add(x);
                let py = pixel[1].wrapping_add(primary.offset.1).wrapping_add(y);
                if px < clip.left || py < clip.top || px >= clip.right || py >= clip.bottom {
                    continue;
                }
                let index = py as usize * cluster.indexed_stride + px as usize;
                if material.get(px, py) != 0 {
                    cluster.indexed[index] =
                        cluster.soil[((py as usize & 255) << 8) + (px as usize & 255)];
                } else if collision.get(px, py) != 0 {
                    cluster.indexed[index] = 0;
                }
                collision.set(px, py, 0);
            }
        }
        let source = ring.mask();
        for y in 0..i32::from(source.layout().height()) {
            for x in 0..i32::from(source.layout().width()) {
                if source.get(x, y) == 0 {
                    continue;
                }
                let px = pixel[0].wrapping_add(ring.offset.0).wrapping_add(x);
                let py = pixel[1].wrapping_add(ring.offset.1).wrapping_add(y);
                if px < clip.left || py < clip.top || px >= clip.right || py >= clip.bottom {
                    continue;
                }
                if collision.get(px, py) != 0 {
                    cluster.indexed[py as usize * cluster.indexed_stride + px as usize] =
                        cluster.grass;
                }
            }
        }
        Ok(())
    }
}

///417590 directly delegates terrain38c0 virtual44(X,Y), with no material or
///water substitution. Uses the SAME current staged collision after prior hits.
pub(super) fn sample_417590(
    resources: &PreparedMatchResources,
    collision: &[u8],
    pixel: [i32; 2],
) -> Result<bool, String> {
    let mask = w2_sim::terrain::MonoMask::new(resources.terrain.mask().layout(), collision)
        .string_err()?;
    Ok(mask.get(pixel[0], pixel[1]) != 0)
}
///Complete4175b0 is XOR EAX,EAX; RET8. It is intentionally not a sample of
///the material plane or waterline; those actual callers own their separate Y gate.
pub(super) fn sample_4175b0(
    _resources: &PreparedMatchResources,
    _collision: &[u8],
    _pixel: [i32; 2],
) -> Result<bool, String> {
    Ok(false)
}
