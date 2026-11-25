mod occupants;

use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use occupants::{Occupants, PixelMask};
use std::cell::Cell;
use w2_sim::ai::*;
use w2_sim::ground_step::{GroundStep, ground_step};
use w2_sim::random::{GameRandom, GameRandomStream};
use w2_sim::terrain::{ClipRect, MaskLayout, MonoMask};
use w2_sim::worm_movement::MovementMatchServices;

#[derive(Clone, Copy, Default)]
struct FastBuildHasher;

#[derive(Default)]
struct FastHasher(u64);

impl std::hash::BuildHasher for FastBuildHasher {
    type Hasher = FastHasher;
    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        FastHasher(0)
    }
}

impl std::hash::Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut hash = self.0;
        let mut chunks = bytes.chunks_exact(4);
        for chunk in chunks.by_ref() {
            let word = u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            hash = (hash.rotate_left(5) ^ u64::from(word)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        for &byte in chunks.remainder() {
            hash = (hash.rotate_left(5) ^ u64::from(byte)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = hash;
    }
    #[inline]
    fn write_i32(&mut self, value: i32) {
        self.0 =
            (self.0.rotate_left(5) ^ u64::from(value as u32)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

struct OobHolder<'a> {
    left: i32,
    top: i32,
    clip: ClipRect,
    mask: PixelMask<'a>,
}

/// Flattened union of terrain and all non-error registry holders within the
/// terrain clip, plus any holders extending outside that clip. Built lazily
/// once per CPU visit only when every registry entry is valid and non-wrapping,
/// so error ordering and wrapping edge cases stay on the exact fallback path.
pub(in crate::hotseat_match::engine::ai) struct CombinedOccupancy<'a> {
    layout: MaskLayout,
    clip: ClipRect,
    stride: usize,
    rows: Vec<u8>,
    oob: Vec<OobHolder<'a>>,
}

impl<'a> CombinedOccupancy<'a> {
    fn from_parts(
        layout: MaskLayout,
        terrain_rows: &[u8],
        holders: &[(i32, i32, ClipRect, MonoMask<'a>)],
    ) -> Self {
        let clip = layout.clip();
        let stride = layout.stride();
        let mut rows = terrain_rows.to_vec();
        let mut oob = Vec::new();
        for &(left, top, hclip, hmask) in holders {
            let ix0 = hclip.left.max(clip.left);
            let ix1 = hclip.right.min(clip.right);
            let iy0 = hclip.top.max(clip.top);
            let iy1 = hclip.bottom.min(clip.bottom);
            if ix0 < ix1 && iy0 < iy1 {
                let hrows = hmask.rows();
                let hstride = hmask.layout().stride();
                for py in iy0..iy1 {
                    let hy = (py - top) as usize;
                    let dst_row = py as usize * stride;
                    let src_row = hy * hstride;
                    for px in ix0..ix1 {
                        let hx = (px - left) as usize;
                        if hrows[src_row + (hx >> 3)] & (1_u8 << (hx & 7)) != 0 {
                            rows[dst_row + (px as usize >> 3)] |= 1_u8 << (px & 7);
                        }
                    }
                }
            }
            if hclip.left < hclip.right
                && hclip.top < hclip.bottom
                && (hclip.left < clip.left
                    || hclip.right > clip.right
                    || hclip.top < clip.top
                    || hclip.bottom > clip.bottom)
            {
                oob.push(OobHolder {
                    left,
                    top,
                    clip: hclip,
                    mask: PixelMask::new(hmask),
                });
            }
        }
        Self {
            layout,
            clip,
            stride,
            rows,
            oob,
        }
    }

    #[inline]
    pub(in crate::hotseat_match::engine::ai) fn occupied(&self, x: i32, y: i32) -> bool {
        let clip = self.clip;
        if x >= clip.left && x < clip.right && y >= clip.top && y < clip.bottom {
            return self.rows[y as usize * self.stride + (x as usize >> 3)] & (1_u8 << (x & 7))
                != 0;
        }
        if self.oob.is_empty() {
            return false;
        }
        self.oob_occupied(x, y)
    }

    #[inline(never)]
    fn oob_occupied(&self, x: i32, y: i32) -> bool {
        self.oob.iter().any(|holder| {
            x >= holder.clip.left
                && x < holder.clip.right
                && y >= holder.clip.top
                && y < holder.clip.bottom
                && holder
                    .mask
                    .occupied(x.wrapping_sub(holder.left), y.wrapping_sub(holder.top))
        })
    }

    /// Exact nine-point `452f90` footprint test (`[-4, 0]` repeated, `[4, 0]`
    /// omitted), reading the three rows directly when strictly inside `clip`.
    #[inline]
    pub(in crate::hotseat_match::engine::ai) fn footprint_occupied(
        &self,
        [x, y]: [i32; 2],
    ) -> bool {
        let clip = self.clip;
        if x >= clip.left + 4 && x <= clip.right - 5 && y >= clip.top + 4 && y <= clip.bottom - 5 {
            let base_x = (x - 4) as usize;
            let byte = base_x >> 3;
            let shift = base_x & 7;
            let mask3 = 0x111_u16 << shift;
            let mask2 = 0x011_u16 << shift;
            let stride = self.stride;
            let rows = self.rows.as_slice();
            let r_top = (y - 4) as usize * stride + byte;
            let r_mid = y as usize * stride + byte;
            let r_bot = (y + 4) as usize * stride + byte;
            let w_top = u16::from_le_bytes([rows[r_top], rows[r_top + 1]]);
            let w_mid = u16::from_le_bytes([rows[r_mid], rows[r_mid + 1]]);
            let w_bot = u16::from_le_bytes([rows[r_bot], rows[r_bot + 1]]);
            return (((w_top | w_bot) & mask3) | (w_mid & mask2)) != 0;
        }
        if self.oob.is_empty()
            && (x < clip.left - 4 || x > clip.right + 3 || y < clip.top - 4 || y > clip.bottom + 3)
        {
            return false;
        }
        self.occupied(x.wrapping_sub(4), y.wrapping_sub(4))
            || self.occupied(x, y.wrapping_sub(4))
            || self.occupied(x.wrapping_add(4), y.wrapping_sub(4))
            || self.occupied(x.wrapping_sub(4), y)
            || self.occupied(x, y)
            || self.occupied(x.wrapping_sub(4), y.wrapping_add(4))
            || self.occupied(x, y.wrapping_add(4))
            || self.occupied(x.wrapping_add(4), y.wrapping_add(4))
    }

    fn as_mask(&self) -> Option<MonoMask<'_>> {
        MonoMask::new(self.layout, &self.rows).ok()
    }
}

pub(in crate::hotseat_match::engine) struct Inputs<'a> {
    pub configuration: &'a CheckedHotseatSetup,
    pub resources: &'a PreparedMatchResources,
    pub controls: &'a MatchControls,
    pub turn: &'a TurnState,
    pub entries: &'a ProjectilePool,
    pub graves: &'a [Option<w2_sim::hotseat_match::Grave>; 48],
    pub registry: &'a common_registry::CommonRegistry,
    pub sudden_death: &'a w2_sim::environment_rules::SuddenDeathRules,
    pub statistics: &'a crate::round_series::statistics::MatchStatistics,
    pub registry_counter: i32,
}

pub(in crate::hotseat_match::engine) struct World<'a, 'session> {
    pub services: &'a mut MovementMatchServices<'session, 48>,
    pub configuration: &'a CheckedHotseatSetup,
    pub resources: &'a PreparedMatchResources,
    pub controls: &'a MatchControls,
    pub turn: &'a TurnState,
    pub entries: &'a ProjectilePool,
    pub graves: &'a [Option<w2_sim::hotseat_match::Grave>; 48],
    pub registry: &'a common_registry::CommonRegistry,
    pub lower_limit: i32,
    pub clearance: i32,
    pub special_actions: bool,
    pub registry_counter: i32,
    pub slot: usize,
    pub focus: Option<[u8; 2]>,
    pub victims: Vec<CpuBlastVictim>,
    pub entities: Vec<CpuMovementEntity>,
    pub undefined_direct_aim: Cell<bool>,
    pub query_error: RefCell<Option<String>>,
    actor_position: GroundPosition,
    actor_word_7c: u32,
    terrain_mask: PixelMask<'a>,
    /// The registry holders `occupied_point` consults, in registry order.
    /// Nothing they read changes during one CPU visit; built on first use.
    occupants: std::cell::OnceCell<Result<Occupants<'a>, String>>,
    /// Flattened terrain + holder bitmask built lazily when every registry
    /// entry is valid and non-wrapping; `None` falls back to `occupied_point`.
    combined: std::cell::OnceCell<Option<CombinedOccupancy<'a>>>,
    /// `position_blocked` registries for the (at most two) category masks a
    /// visit queries, each with its retained per-position baselines.
    registries: [std::cell::OnceCell<CachedRegistry<'a>>; 2],
}

type CachedRegistry<'a> = (
    u32,
    Result<constraint_host::PositionRegistry<'a>, String>,
    constraint_host::RetainedBaselines,
    // Answered pixel-aligned (baseline, target) queries; errors are never retained.
    RefCell<std::collections::HashMap<[i32; 4], bool, FastBuildHasher>>,
);

impl<'a, 'session> World<'a, 'session> {
    pub fn new(
        services: &'a mut MovementMatchServices<'session, 48>,
        inputs: Inputs<'a>,
    ) -> Result<Self, String> {
        let Inputs {
            configuration,
            resources,
            controls,
            turn,
            entries,
            graves,
            registry,
            sudden_death,
            statistics,
            registry_counter,
        } = inputs;
        let (team, worm) = turn.active.ok_or("CPU work has no controller owner.")?;
        let slot = physical_slot((team, worm));
        let focus = statistics.cpu_focus(team, worm)?;
        let cpu = configuration
            .cpu
            .as_ref()
            .ok_or("CPU work has no checked Setup profile.")?;
        let actor = services.actor(slot).string_err()?;
        let actor_body = actor.words().body;
        let actor_position = actor_body.contact.landing.position;
        let actor_word_7c = actor_body.word_7c;
        let clearance = if let Some(value) = actor.tools().clearance_198 {
            value
        } else {
            w2_sim::mobility_tools::constraint::constructor_clearance_198(
                services.environment().force_y,
            )
            .string_err()?
        };
        let mut victims = Vec::new();
        let mut entities = Vec::new();
        for entry in registry.physical_entries() {
            match entry.entity {
                common_registry::RegistryEntity::Actor { slot: physical } => {
                    let physical = usize::from(physical);
                    let actor = services.actors()[physical]
                        .as_ref()
                        .ok_or("CPU registry lost a physical worm.")?;
                    let words = actor.words().body.contact.landing;
                    let owner = [words.entry.word_134 as u8, words.entry.word_138 as u8];
                    let health = actor
                        .health()
                        .ok_or("CPU worm query has no health binding.")?
                        .current;
                    let position = [words.position.x, words.position.y];
                    let is_current_actor = slot == physical;
                    victims.push(CpuBlastVictim {
                        owner,
                        position,
                        health,
                        death_value: i32::from(
                            configuration.roster.health[physical / 8][physical % 8],
                        ),
                        cpu_byte: cpu.team_bytes[physical / 8],
                        is_current_actor,
                    });
                    entities.push(CpuMovementEntity {
                        class: 9,
                        position,
                        health,
                        own_team: owner[0] == team,
                        is_current_actor,
                        query_7d6: false,
                        query_7d7: false,
                    });
                }
                common_registry::RegistryEntity::Projectile {
                    slot: physical,
                    order,
                } => {
                    let entry = entries[usize::from(physical)]
                        .as_ref()
                        .filter(|entry| entry.order == order)
                        .ok_or("CPU registry lost a physical projectile identity.")?;
                    let class = entry
                        .world
                        .map(|world| world.category())
                        .unwrap_or(if entry.mine.is_some() { 13 } else { 20 });
                    let (query_7d6, query_7d7) = entry.mine.map_or((false, false), |mine| {
                        (mine.dud != 0, mine.triggered != 0 || mine.arming_ms != 0)
                    });
                    entities.push(CpuMovementEntity {
                        class,
                        position: [entry.body.position.x, entry.body.position.y],
                        health: 0,
                        own_team: false,
                        is_current_actor: false,
                        query_7d6,
                        query_7d7,
                    });
                }
                common_registry::RegistryEntity::Grave {
                    slot: physical,
                    order: _,
                } => {
                    let grave = graves[usize::from(physical)]
                        .as_ref()
                        .ok_or("CPU registry lost a physical grave.")?;
                    entities.push(CpuMovementEntity {
                        class: 15,
                        position: [grave.body.position.x, grave.body.position.y],
                        health: 0,
                        own_team: false,
                        is_current_actor: false,
                        query_7d6: false,
                        query_7d7: false,
                    });
                }
            }
        }
        let lower_limit = services.environment().waterline;
        Ok(Self {
            services,
            configuration,
            resources,
            controls,
            turn,
            entries,
            graves,
            registry,
            lower_limit,
            clearance,
            special_actions: sudden_death.active || sudden_death.transition_delay != 0,
            registry_counter,
            slot,
            focus,
            victims,
            entities,
            undefined_direct_aim: Cell::new(false),
            query_error: RefCell::new(None),
            actor_position,
            actor_word_7c,
            terrain_mask: PixelMask::new(resources.terrain.mask()),
            occupants: std::cell::OnceCell::new(),
            combined: std::cell::OnceCell::new(),
            registries: Default::default(),
        })
    }

    pub fn actor_position(&self) -> [i32; 2] {
        [self.actor_position.x, self.actor_position.y]
    }

    pub fn terrain(&self) -> Result<CpuTerrain<'_>, String> {
        Ok(CpuTerrain {
            pixels: self.resources.terrain.mask(),
            lower_limit: u16::try_from(self.lower_limit)
                .map_err(|_| "CPU terrain lower limit is outside its checked normal domain.")?,
        })
    }

    pub fn blocked_from(
        &self,
        target: GroundPosition,
        baseline: Option<[i32; 2]>,
    ) -> Result<bool, String> {
        self.blocked_with_mask(target, baseline, None)
    }

    #[inline]
    fn escape_mask(&self) -> u32 {
        self.actor_word_7c & !0x4000
    }

    pub fn blocked_with_mask(
        &self,
        target: GroundPosition,
        baseline: Option<[i32; 2]>,
        categories: Option<u32>,
    ) -> Result<bool, String> {
        //The same position_blocked query; actors, entities and collision are
        //unchanged during a visit, so each mask's registry is built once.
        let mask = categories.unwrap_or(self.actor_word_7c);
        let current = baseline.map_or(self.actor_position, |[x, y]| GroundPosition { x, y });
        let cached = self
            .registries
            .iter()
            .find(|slot| slot.get().is_none_or(|(known, ..)| *known == mask))
            .map(|slot| {
                slot.get_or_init(|| {
                    let registry = constraint_host::PositionRegistry::build(
                        self.services,
                        self.resources,
                        self.configuration,
                        self.entries,
                        self.graves,
                        self.resources.terrain.mask().rows(),
                        self.slot,
                        mask,
                    );
                    (
                        mask,
                        registry,
                        RefCell::default(),
                        RefCell::new(std::collections::HashMap::with_capacity_and_hasher(
                            512,
                            FastBuildHasher,
                        )),
                    )
                })
            });
        match cached {
            Some((_, registry, baselines, answers)) => {
                // Contact translation shifts both coordinates right by 16 before
                // subtracting, so sub-pixel fractions at the same pixel share
                // identical baseline exclusions and contact answers.
                let current_px = [current.x >> 16, current.y >> 16];
                let target_px = [target.x >> 16, target.y >> 16];
                let key = [current_px[0], current_px[1], target_px[0], target_px[1]];
                if let Some(&blocked) = answers.borrow().get(&key) {
                    return Ok(blocked);
                }
                let aligned_current = GroundPosition::new(
                    current_px[0].wrapping_shl(16),
                    current_px[1].wrapping_shl(16),
                );
                let aligned_target = GroundPosition::new(
                    target_px[0].wrapping_shl(16),
                    target_px[1].wrapping_shl(16),
                );
                let blocked = registry.as_ref().map_err(Clone::clone)?.blocked(
                    aligned_current,
                    aligned_target,
                    Some(baselines),
                )?;
                answers.borrow_mut().insert(key, blocked);
                Ok(blocked)
            }
            None => constraint_host::position_blocked(
                self.services,
                self.resources,
                self.configuration,
                self.entries,
                self.graves,
                self.resources.terrain.mask().rows(),
                self.slot,
                constraint_host::PositionProbe {
                    target,
                    categories,
                    baseline: baseline.map(|[x, y]| GroundPosition { x, y }),
                },
            ),
        }
    }

    pub fn check_query(&self) -> Result<(), String> {
        self.query_error
            .borrow()
            .as_ref()
            .map_or(Ok(()), |error| Err(error.clone()))
    }

    pub fn radial(
        &self,
        hit: [i32; 2],
        radius: i32,
        power: i32,
        skip_current: bool,
        own_position: Option<[i32; 2]>,
        profile: CpuProfile,
    ) -> CpuDamageScore {
        cpu_blast_score(
            self.victims.iter().copied().map(|mut victim| {
                if victim.is_current_actor
                    && let Some(position) = own_position
                {
                    victim.position = position;
                }
                victim
            }),
            CpuBlastInput {
                own_team: (self.slot / 8 + 1) as u8,
                focus: self.focus,
                profile,
                hit,
                radius,
                power,
                lower_limit: self.lower_limit,
                skip_current,
            },
        )
    }

    pub fn choose_from(
        &self,
        candidates: &[NavigationCandidate],
        origin: [i32; 2],
        target: [i32; 2],
        flags: u8,
    ) -> Result<Option<usize>, String> {
        let terrain = self.terrain()?;
        Ok(select_cpu_candidate(
            candidates,
            origin,
            target,
            flags,
            |candidate| {
                cpu_movement_score(
                    self.entities.iter().copied(),
                    terrain,
                    CpuMovementInput {
                        origin,
                        candidate: candidate.position,
                    },
                )
            },
        ))
    }

    pub(in crate::hotseat_match::engine::ai) fn combined_occupancy(
        &self,
    ) -> Option<&CombinedOccupancy<'a>> {
        self.combined
            .get_or_init(|| self.build_combined_occupancy())
            .as_ref()
    }

    fn build_combined_occupancy(&self) -> Option<CombinedOccupancy<'a>> {
        let resources: &'a PreparedMatchResources = self.resources;
        let terrain = resources.terrain.mask();
        let layout = terrain.layout();
        if terrain.rows().len() > 4 * 1024 * 1024 {
            return None;
        }
        let mask = self.actor_word_7c & !0x40000;
        let mut holders = Vec::new();
        for entry in self.registry.physical_entries() {
            let (position, holder, enabled, class) = match entry.entity {
                common_registry::RegistryEntity::Actor { slot } => {
                    if usize::from(slot) == self.slot {
                        continue;
                    }
                    let actor = self.services.actor(usize::from(slot)).ok()?;
                    let body = actor.words().body;
                    (
                        body.contact.landing.position,
                        &resources.worm,
                        body.word_84 != 0,
                        body.contact.landing.entry.word_78,
                    )
                }
                common_registry::RegistryEntity::Projectile { slot, order } => {
                    let entry = self.entries[usize::from(slot)]
                        .as_ref()
                        .filter(|entry| entry.order == order)?;
                    let class = entry
                        .world
                        .map(|world| u32::from(world.category()))
                        .unwrap_or(if entry.mine.is_some() { 13 } else { 20 });
                    let bit = 1_u32.checked_shl(class)?;
                    if mask & bit == 0 {
                        continue;
                    }
                    let selector = if let Some(world) = entry.world {
                        world.footprint_selector()
                    } else if entry.strike_payload {
                        self.configuration.weapons[entry.weapon]
                            .strike?
                            .payload
                            .visual()
                            .footprint_selector
                    } else {
                        3
                    };
                    if entry.flame.is_some()
                        || entry.fire_spark.is_some()
                        || entry.dragon_ball.is_some()
                        || entry.strike_carrier.is_some()
                    {
                        return None;
                    }
                    let holder = resources.projectile_footprint(selector).ok()?;
                    (
                        entry.body.position,
                        holder,
                        entry.body.enabled && !entry.body.removed,
                        class,
                    )
                }
                common_registry::RegistryEntity::Grave { .. } => {
                    if mask & (1 << 15) != 0 {
                        return None;
                    }
                    continue;
                }
            };
            if !enabled {
                continue;
            }
            let bit = 1_u32.checked_shl(class)?;
            if mask & bit == 0 {
                continue;
            }
            let left = (position.x >> 16).wrapping_add(holder.offset.0);
            let top = (position.y >> 16).wrapping_add(holder.offset.1);
            let hmask = holder.mask();
            let local = hmask.layout().clip();
            let hclip = ClipRect {
                left: local.left.checked_add(left)?,
                top: local.top.checked_add(top)?,
                right: local.right.checked_add(left)?,
                bottom: local.bottom.checked_add(top)?,
            };
            holders.push((left, top, hclip, hmask));
        }
        Some(CombinedOccupancy::from_parts(
            layout,
            terrain.rows(),
            &holders,
        ))
    }

    ///The same logical holder projection used by the normal physical registry,
    ///borrowed at a pixel. The current actor is excluded from the CPU's image;
    ///no terrain or entity storage is painted or retained by this query.
    fn occupied_point(&self, x: i32, y: i32) -> Result<bool, String> {
        if self.terrain_mask.occupied(x, y) {
            return Ok(true);
        }
        let occupants = self
            .occupants
            .get_or_init(|| self.occupants())
            .as_ref()
            .map_err(Clone::clone)?;
        occupants.occupied(x, y)
    }

    pub fn occupied(&self, x: i32, y: i32) -> bool {
        if let Some(combined) = self.combined_occupancy() {
            return combined.occupied(x, y);
        }
        if self.query_error.borrow().is_some() {
            return false;
        }
        match self.occupied_point(x, y) {
            Ok(value) => value,
            Err(error) => {
                *self.query_error.borrow_mut() = Some(error);
                false
            }
        }
    }

    ///45a440's direct44fdf0 holder query has no current-overlap exclusion.
    ///The actor itself is still excluded by its physical identity.
    pub fn footprint_blocked(&self, position: [i32; 2]) -> Result<bool, String> {
        let holder = &self.resources.worm;
        let left = (position[0] >> 16).wrapping_add(holder.offset.0);
        let top = (position[1] >> 16).wrapping_add(holder.offset.1);
        if let Some(combined) = self.combined_occupancy()
            && combined.oob.is_empty()
            && let Some(target) = combined.as_mask()
        {
            let footprint = holder.mask();
            if let Ok(stamp) = w2_sim::overlap::MonoStamp::new(
                footprint,
                i32::from(footprint.layout().width()),
                i32::from(footprint.layout().height()),
                0,
                0,
            ) {
                return Ok(w2_sim::overlap::nonzero_overlap(&target, &stamp, left, top));
            }
        }
        for y in 0..i32::from(holder.mask().layout().height()) {
            for x in 0..i32::from(holder.mask().layout().width()) {
                if holder.mask().get(x, y) != 0
                    && self.occupied_point(left.wrapping_add(x), top.wrapping_add(y))?
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

impl CpuNavigationWorld for World<'_, '_> {
    type Error = String;
    fn ground(
        &self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, String> {
        ground_probe(self, position, delta, limit, None, Some(self.escape_mask()))
    }
    fn blocked(&self, position: GroundPosition) -> Result<bool, String> {
        //Use the same FC/F8 projection as the admitted normal7d5 consumer.
        //Terrain-only would omit real registered actors and world holders.
        self.blocked_with_mask(position, None, Some(self.escape_mask()))
    }
    fn escape_blocked(&self, position: GroundPosition) -> Result<bool, String> {
        self.blocked(position)
    }
    fn escape_ground(
        &self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, String> {
        self.ground(position, delta, limit)
    }
    fn hazard_near(&self, position: GroundPosition, range: i32) -> bool {
        self.entities.iter().any(|entry| {
            entry.class == 13
                && !entry.query_7d6
                && ((position.x.wrapping_sub(entry.position[0]) >> 16)
                    .wrapping_abs()
                    .wrapping_add(
                        (position.y.wrapping_sub(entry.position[1]) >> 16).wrapping_abs(),
                    )
                    <= range)
        })
    }
    fn coefficients(&self, angle: i32) -> Result<[i32; 2], String> {
        //The same two checked coefficients consumed by actual prepared jumps.
        match angle {
            0x2aaa => Ok([32771, 56753]),
            0x38e3 => Ok([11383, 64539]),
            _ => Err("CPU navigation requested an unrecovered jump angle.".into()),
        }
    }
    fn gravity(&self) -> i32 {
        self.services.environment().force_y
    }
    fn lower_limit(&self) -> i32 {
        self.lower_limit
    }
    fn fall_search_limit(&self) -> i32 {
        self.clearance
    }
}

fn ground_probe(
    world: &World<'_, '_>,
    position: GroundPosition,
    delta: i32,
    limit: i32,
    baseline: Option<[i32; 2]>,
    categories: Option<u32>,
) -> Result<GroundStep, String> {
    let mut failure = None;
    let result = ground_step(position, delta, limit, |x, y| {
        if failure.is_some() {
            return false;
        }
        match world.blocked_with_mask(GroundPosition { x, y }, baseline, categories) {
            Ok(value) => value,
            Err(error) => {
                failure = Some(error);
                false
            }
        }
    })
    .string_err()?;
    failure.map_or(Ok(result), Err)
}

pub(in crate::hotseat_match::engine::ai) struct NavigationProbe<'a, 'b, 's> {
    pub world: &'a World<'b, 's>,
    pub origin: [i32; 2],
}
impl CpuNavigationWorld for NavigationProbe<'_, '_, '_> {
    type Error = String;
    fn ground(&self, p: GroundPosition, d: i32, l: i32) -> Result<GroundStep, String> {
        ground_probe(
            self.world,
            p,
            d,
            l,
            Some(self.origin),
            Some(self.world.escape_mask()),
        )
    }
    fn blocked(&self, p: GroundPosition) -> Result<bool, String> {
        self.world
            .blocked_with_mask(p, Some(self.origin), Some(self.world.escape_mask()))
    }
    fn escape_ground(&self, p: GroundPosition, d: i32, l: i32) -> Result<GroundStep, String> {
        self.ground(p, d, l)
    }
    fn escape_blocked(&self, p: GroundPosition) -> Result<bool, String> {
        self.blocked(p)
    }
    fn hazard_near(&self, p: GroundPosition, r: i32) -> bool {
        self.world.hazard_near(p, r)
    }
    fn coefficients(&self, a: i32) -> Result<[i32; 2], String> {
        self.world.coefficients(a)
    }
    fn gravity(&self) -> i32 {
        self.world.gravity()
    }
    fn lower_limit(&self) -> i32 {
        self.world.lower_limit()
    }
    fn fall_search_limit(&self) -> i32 {
        self.world.fall_search_limit()
    }
}

impl CpuTaskWorld for World<'_, '_> {
    fn context(&self) -> Option<CpuTaskContext> {
        let actor = self.services.actors().get(self.slot)?.as_ref()?;
        let owner = self.turn.active?;
        if self.controls.inventory_active_worms[self.slot / 8] == 0 {
            return None;
        }
        let position = actor.words().body.contact.landing.position;
        Some(CpuTaskContext {
            actor: CpuTaskActor {
                worm: owner.1,
                position: [position.x, position.y],
                facing: actor.words().body.contact.word_1a0 as i32,
                observation: CpuActorObservation {
                    mode: actor.words().body.contact.landing.entry.word_8c,
                    angle: self.controls.shooting[self.slot].aim,
                    power: self.controls.shooting[self.slot].charge,
                    //CPU readers requery TEAM7d4 word4, not actor168. A
                    //TEAM412 may precede a refused actor selection principal.
                    selected_physical: self.controls.inventory_team_weapons[self.slot / 8],
                },
            },
            //424's synchronous414 and settled415 keep TEAM84 equal to
            //controller4a0 at this ordinary pre-work observation. PhaseActive
            //alone does not mean414 is clear while a shot is still in flight.
            blocked: self.turn.controls_ended,
            planning: self.controls.inventory_team_planning[self.slot / 8],
            pending_debit: self.controls.ammo_pending[self.slot],
            special_actions: self.special_actions,
            water_rise: self.configuration.water_rise_pixels,
            artillery: self
                .services
                .control_context(self.slot)
                .ok()?
                .input_gate_9d3a
                != 0,
        })
    }
    fn inventory(&self) -> [i32; 49] {
        let mut words = [0; 49];
        for (index, weapon) in self.configuration.weapons.iter().enumerate() {
            words[weapon.id.index()] = self.controls.ammunition[index][self.slot / 8];
        }
        words
    }
    fn weapon_weights(&self) -> [i32; 49] {
        core::array::from_fn(|physical| {
            self.configuration
                .cpu
                .as_ref()
                .and_then(|cpu| cpu.descriptor(physical as u8))
                .and_then(|d| d.word(0x1d8))
                .unwrap_or(0)
        })
    }
    fn fuse_selectable(&self, physical: u32) -> bool {
        self.configuration
            .weapons
            .iter()
            .position(|weapon| weapon.id.value() == physical)
            .is_some_and(|index| {
                super::super::super::controls::fuse::selectable(self.configuration, index)
            })
    }
    fn can_occupy(&self, position: [i32; 2]) -> Result<bool, String> {
        self.blocked_from(GroundPosition::new(position[0], position[1]), None)
            .map(|blocked| !blocked)
    }
    fn unsafe_registry(&self) -> bool {
        self.entities.iter().any(|entry| {
            !entry.is_current_actor
                && ((entry.class == 9 && entry.health == 0)
                    || (entry.class == 13 && entry.query_7d7)
                    || entry.class == 20)
        })
    }
    fn nearest(&self, position: [i32; 2], mask: u32) -> Option<i32> {
        self.entities
            .iter()
            .filter(|entry| {
                1_u32
                    .checked_shl(u32::from(entry.class))
                    .is_some_and(|bit| mask & bit != 0)
            })
            .map(|entry| {
                position[0]
                    .wrapping_sub(entry.position[0])
                    .wrapping_abs()
                    .wrapping_add(position[1].wrapping_sub(entry.position[1]).wrapping_abs())
            })
            .min()
    }
    fn nearby_worm_above(&self, position: [i32; 2]) -> bool {
        self.victims.iter().any(|victim| {
            !victim.is_current_actor
                && position[0].wrapping_sub(victim.position[0]).wrapping_abs() <= 0xa0000
                && position[1] > victim.position[1]
                && position[1].wrapping_sub(victim.position[1]) <= 0x110000
        })
    }
    fn choose_movement(
        &self,
        candidates: &[NavigationCandidate],
        target: [i32; 2],
        flags: u8,
    ) -> Option<usize> {
        match self.choose_from(candidates, self.actor_position(), target, flags) {
            Ok(value) => value,
            Err(error) => {
                *self.query_error.borrow_mut() = Some(error);
                None
            }
        }
    }
    fn safety_pair(&self, pixels: [i32; 2]) -> [i32; 2] {
        match self.terrain() {
            Ok(terrain) => [
                terrain.safety(pixels.map(|v| v as i16), -1),
                terrain.safety(pixels.map(|v| v as i16), 1),
            ],
            Err(error) => {
                *self.query_error.borrow_mut() = Some(error);
                [0; 2]
            }
        }
    }
    fn shared_random_draw(&mut self) -> u32 {
        self.services
            .with_random(|random| {
                Ok::<_, core::convert::Infallible>(random.next_u32(GameRandomStream::State1138))
            })
            .expect("infallible same-stream CPU draw")
    }
    fn teleport(&self, random: &mut GameRandom) -> Result<Option<[i32; 2]>, String> {
        evaluate::teleport(self, random)
    }
    fn evaluate(
        &self,
        physical: u8,
        profile: CpuProfile,
        seed: u32,
        random: &mut GameRandom,
        navigation: &mut CpuNavigation,
    ) -> Result<Option<CpuPlan>, String> {
        evaluate::weapon(self, physical, profile, seed, random, navigation)
    }
}

#[cfg(test)]
mod combined_occupancy_tests {
    use super::*;

    const FOOTPRINT_OFFSETS: [[i32; 2]; 9] = [
        [-4, -4],
        [0, -4],
        [4, -4],
        [-4, 0],
        [0, 0],
        [-4, 0],
        [-4, 4],
        [0, 4],
        [4, 4],
    ];

    #[test]
    fn footprint_occupied_matches_nine_point_oracle_for_every_shift_clip_and_oob_holder() {
        let full = MaskLayout::aligned(27, 20).unwrap();
        let clipped = full
            .with_clip(ClipRect {
                left: 2,
                top: 2,
                right: 25,
                bottom: 18,
            })
            .unwrap();
        let holder_layout = MaskLayout::packed(5, 5).unwrap();
        let mut holder_rows = [0_u8; 5];
        holder_rows[0] = 0b00001;
        holder_rows[2] = 0b00100;
        holder_rows[4] = 0b10000;
        let holder_mask = MonoMask::new(holder_layout, &holder_rows).unwrap();
        let holder_placements = [
            // Strictly inside terrain.
            (10_i32, 8_i32),
            // Partially above y = 0 (out-of-bounds holder path).
            (12_i32, -2_i32),
        ];

        for layout in [full, clipped] {
            let mut terrain_rows = vec![0_u8; layout.storage_bytes()];
            // Sprinkle single bits across all 8 bit alignments and edges.
            for (px, py) in [(0, 0), (3, 4), (7, 5), (8, 9), (15, 11), (24, 17), (26, 19)] {
                terrain_rows[py * layout.stride() + (px >> 3)] |= 1_u8 << (px & 7);
            }
            let terrain_mask = MonoMask::new(layout, &terrain_rows).unwrap();
            let holders: Vec<_> = holder_placements
                .iter()
                .map(|&(left, top)| {
                    let local = holder_layout.clip();
                    (
                        left,
                        top,
                        ClipRect {
                            left: local.left + left,
                            top: local.top + top,
                            right: local.right + left,
                            bottom: local.bottom + top,
                        },
                        holder_mask,
                    )
                })
                .collect();
            let combined = CombinedOccupancy::from_parts(layout, &terrain_rows, &holders);
            let oracle = |x: i32, y: i32| {
                terrain_mask.get(x, y) != 0
                    || holders
                        .iter()
                        .any(|&(left, top, _, mask)| mask.get(x - left, y - top) != 0)
            };

            for y in -7..=25 {
                for x in -7..=32 {
                    assert_eq!(combined.occupied(x, y), oracle(x, y), "pixel ({x}, {y})");
                    let expected_fp = FOOTPRINT_OFFSETS
                        .iter()
                        .any(|&[dx, dy]| oracle(x + dx, y + dy));
                    assert_eq!(
                        combined.footprint_occupied([x, y]),
                        expected_fp,
                        "footprint ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn footprint_occupied_preserves_unqueried_right_middle_offset() {
        let layout = MaskLayout::aligned(24, 20).unwrap();
        let mut rows = vec![0_u8; layout.storage_bytes()];
        // Set ONLY pixel (16, 10) = [x + 4, y] relative to center (12, 10).
        rows[10 * layout.stride() + (16 >> 3)] |= 1_u8 << (16 & 7);
        let combined = CombinedOccupancy::from_parts(layout, &rows, &[]);
        assert!(combined.occupied(16, 10));
        assert!(!combined.footprint_occupied([12, 10]));
        // Every true footprint offset around (12, 10) must trigger.
        for [dx, dy] in [
            [-4, -4],
            [0, -4],
            [4, -4],
            [-4, 0],
            [0, 0],
            [-4, 4],
            [0, 4],
            [4, 4],
        ] {
            let mut single = vec![0_u8; layout.storage_bytes()];
            let px = (12 + dx) as usize;
            let py = (10 + dy) as usize;
            single[py * layout.stride() + (px >> 3)] |= 1_u8 << (px & 7);
            let occ = CombinedOccupancy::from_parts(layout, &single, &[]);
            assert!(
                occ.footprint_occupied([12, 10]),
                "missed offset [{dx}, {dy}]"
            );
        }
    }
}
