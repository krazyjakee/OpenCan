use super::*;
use crate::StringErr;
use crate::hotseat_match::engine::ProjectilePool;
use std::cell::Cell;
use w2_sim::ai::*;
use w2_sim::ground_step::{GroundStep, ground_step};
use w2_sim::random::{GameRandom, GameRandomStream};
use w2_sim::terrain::MonoMask;
use w2_sim::worm_movement::MovementMatchServices;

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
    terrain_mask: PixelMask<'a>,
    /// The registry holders `occupied_point` consults, in registry order.
    /// Nothing they read changes during one CPU visit; built on first use.
    occupants: std::cell::OnceCell<Result<Occupants<'a>, String>>,
    /// `position_blocked` registries for the (at most two) category masks a
    /// visit queries, each with its retained per-position baselines.
    registries: [std::cell::OnceCell<CachedRegistry<'a>>; 2],
}

type CachedRegistry<'a> = (
    u32,
    Result<constraint_host::PositionRegistry<'a>, String>,
    constraint_host::RetainedBaselines,
    // Answered (baseline, target) queries; errors are never retained.
    RefCell<std::collections::HashMap<[i32; 4], bool>>,
);

/// One registry entry of the pixel query: a holder to test, or the error
/// the original scan raises when it reaches that entry.
enum Occupant<'a> {
    Holder {
        left: i32,
        top: i32,
        /// The holder's clip, translated to match pixels: `get` is zero
        /// outside it, so the inline test only skips calls answering zero.
        clip: Option<w2_sim::terrain::ClipRect>,
        mask: PixelMask<'a>,
    },
    Error(String),
}

/// A borrowed, already validated mask. Keep its addressing fields beside the
/// row bytes so the ballistic inner loop need not call the general accessor.
#[derive(Clone, Copy)]
struct PixelMask<'a> {
    rows: &'a [u8],
    stride: usize,
    clip: w2_sim::terrain::ClipRect,
}

impl<'a> PixelMask<'a> {
    fn new(mask: MonoMask<'a>) -> Self {
        Self {
            rows: mask.rows(),
            stride: mask.layout().stride(),
            clip: mask.layout().clip(),
        }
    }

    #[inline]
    fn occupied(&self, x: i32, y: i32) -> bool {
        let clip = self.clip;
        if x < clip.left || x >= clip.right || y < clip.top || y >= clip.bottom {
            return false;
        }
        // MonoMask validated both storage and clip. These nonnegative pixel
        // coordinates therefore address an existing row and logical byte.
        self.rows[y as usize * self.stride + (x as usize >> 3)] & (1 << (x & 7)) != 0
    }
}

impl Occupant<'_> {
    fn occupied(&self, x: i32, y: i32) -> Result<bool, String> {
        match self {
            Self::Holder {
                left,
                top,
                clip,
                mask,
            } => Ok(clip.is_none_or(|clip| {
                x >= clip.left && x < clip.right && y >= clip.top && y < clip.bottom
            }) && mask.occupied(x.wrapping_sub(*left), y.wrapping_sub(*top))),
            Self::Error(error) => Err(error.clone()),
        }
    }
}

struct PixelBands {
    first: i32,
    rows: Vec<Vec<usize>>,
}

struct Occupants<'a> {
    entries: Vec<Occupant<'a>>,
    bands: Option<PixelBands>,
}

impl<'a> Occupants<'a> {
    fn new(entries: Vec<Occupant<'a>>) -> Self {
        let mut range: Option<(i32, i32)> = None;
        for entry in &entries {
            let Occupant::Holder {
                clip: Some(clip), ..
            } = entry
            else {
                // Preserve the original first-hit/error order and wrapping
                // coordinate behavior through the complete scan.
                return Self {
                    entries,
                    bands: None,
                };
            };
            if clip.left < clip.right && clip.top < clip.bottom {
                let low = clip.top >> 5;
                let high = (clip.bottom - 1) >> 5;
                range = Some(range.map_or((low, high), |(a, b)| (a.min(low), b.max(high))));
            }
        }
        let (first, last) = range.unwrap_or((0, -1));
        let count = (last - first + 1) as usize;
        if count > 4096 {
            // This bounds only optional index storage, never actors or queries.
            return Self {
                entries,
                bands: None,
            };
        }
        let mut rows = vec![Vec::new(); count];
        for (index, entry) in entries.iter().enumerate() {
            if let Occupant::Holder {
                clip: Some(clip), ..
            } = entry
                && clip.left < clip.right
                && clip.top < clip.bottom
            {
                for band in (clip.top >> 5)..=((clip.bottom - 1) >> 5) {
                    rows[(band - first) as usize].push(index);
                }
            }
        }
        Self {
            entries,
            bands: Some(PixelBands { first, rows }),
        }
    }

    fn occupied(&self, x: i32, y: i32) -> Result<bool, String> {
        if let Some(bands) = &self.bands {
            let band = (y >> 5) - bands.first;
            if let Some(indices) = usize::try_from(band)
                .ok()
                .and_then(|band| bands.rows.get(band))
            {
                for &index in indices {
                    if self.entries[index].occupied(x, y)? {
                        return Ok(true);
                    }
                }
            }
            return Ok(false);
        }
        self.scan(x, y)
    }

    fn scan(&self, x: i32, y: i32) -> Result<bool, String> {
        for entry in &self.entries {
            if entry.occupied(x, y)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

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
            terrain_mask: PixelMask::new(resources.terrain.mask()),
            occupants: std::cell::OnceCell::new(),
            registries: Default::default(),
        })
    }

    pub fn actor_position(&self) -> [i32; 2] {
        let p = self.services.actors()[self.slot]
            .as_ref()
            .expect("checked CPU actor")
            .words()
            .body
            .contact
            .landing
            .position;
        [p.x, p.y]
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

    fn escape_mask(&self) -> Result<u32, String> {
        Ok(self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .word_7c
            & !0x4000)
    }

    pub fn blocked_with_mask(
        &self,
        target: GroundPosition,
        baseline: Option<[i32; 2]>,
        categories: Option<u32>,
    ) -> Result<bool, String> {
        //The same position_blocked query; actors, entities and collision are
        //unchanged during a visit, so each mask's registry is built once.
        let actor = self.services.actor(self.slot).string_err()?;
        let body = actor.words().body;
        let mask = categories.unwrap_or(body.word_7c);
        let current = baseline.map_or(body.contact.landing.position, |[x, y]| GroundPosition {
            x,
            y,
        });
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
                    (mask, registry, RefCell::new(Vec::new()), RefCell::default())
                })
            });
        match cached {
            Some((_, registry, baselines, answers)) => {
                let key = [current.x, current.y, target.x, target.y];
                if let Some(&blocked) = answers.borrow().get(&key) {
                    return Ok(blocked);
                }
                let blocked = registry.as_ref().map_err(Clone::clone)?.blocked(
                    current,
                    target,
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

    ///The same logical holder projection used by the normal physical registry,
    ///borrowed at a pixel. The current actor is excluded from the CPU's image;
    ///no terrain or entity storage is painted or retained by this query. An
    ///entry the original scan would fail on ends the list with its error.
    fn occupants(&self) -> Result<Occupants<'a>, String> {
        let resources: &'a PreparedMatchResources = self.resources;
        let mut occupants = Vec::new();
        let mask = self
            .services
            .actor(self.slot)
            .string_err()?
            .words()
            .body
            .word_7c
            & !0x40000;
        let fail = |occupants: &mut Vec<Occupant<'a>>, error: String| {
            occupants.push(Occupant::Error(error));
        };
        for entry in self.registry.physical_entries() {
            let (position, holder, enabled, class) = match entry.entity {
                common_registry::RegistryEntity::Actor { slot } => {
                    if usize::from(slot) == self.slot {
                        continue;
                    }
                    let actor = match self.services.actor(usize::from(slot)) {
                        Ok(actor) => actor,
                        Err(error) => {
                            fail(&mut occupants, error.to_string());
                            break;
                        }
                    };
                    let body = actor.words().body;
                    (
                        body.contact.landing.position,
                        &resources.worm,
                        body.word_84 != 0,
                        body.contact.landing.entry.word_78,
                    )
                }
                common_registry::RegistryEntity::Projectile { slot, order } => {
                    let Some(entry) = self.entries[usize::from(slot)]
                        .as_ref()
                        .filter(|entry| entry.order == order)
                    else {
                        fail(
                            &mut occupants,
                            "CPU pixel query lost a projectile identity.".into(),
                        );
                        break;
                    };
                    let class = entry
                        .world
                        .map(|world| u32::from(world.category()))
                        .unwrap_or(if entry.mine.is_some() { 13 } else { 20 });
                    let Some(bit) = 1_u32.checked_shl(class) else {
                        fail(&mut occupants, "CPU registry class is invalid.".into());
                        break;
                    };
                    if mask & bit == 0 {
                        continue;
                    }
                    let selector = if let Some(world) = entry.world {
                        world.footprint_selector()
                    } else if entry.strike_payload {
                        match self.configuration.weapons[entry.weapon].strike {
                            Some(strike) => strike.payload.visual().footprint_selector,
                            None => {
                                fail(
                                    &mut occupants,
                                    "CPU strike holder has no checked profile.".into(),
                                );
                                break;
                            }
                        }
                    } else {
                        3
                    };
                    if entry.flame.is_some()
                        || entry.fire_spark.is_some()
                        || entry.dragon_ball.is_some()
                        || entry.strike_carrier.is_some()
                    {
                        fail(
                            &mut occupants,
                            "CPU pixel query requires the selected specialized physical holder."
                                .into(),
                        );
                        break;
                    }
                    let holder = match resources.projectile_footprint(selector) {
                        Ok(holder) => holder,
                        Err(error) => {
                            fail(&mut occupants, error);
                            break;
                        }
                    };
                    (
                        entry.body.position,
                        holder,
                        entry.body.enabled && !entry.body.removed,
                        class,
                    )
                }
                common_registry::RegistryEntity::Grave { .. } => {
                    if mask & (1 << 15) != 0 {
                        fail(
                            &mut occupants,
                            "CPU pixel query requires the selected grave holder.".into(),
                        );
                        break;
                    }
                    continue;
                }
            };
            if !enabled {
                continue;
            }
            let Some(bit) = 1_u32.checked_shl(class) else {
                fail(&mut occupants, "CPU pixel class is invalid.".into());
                break;
            };
            if mask & bit == 0 {
                continue;
            }
            let left = (position.x >> 16).wrapping_add(holder.offset.0);
            let top = (position.y >> 16).wrapping_add(holder.offset.1);
            let mask = holder.mask();
            let local = mask.layout().clip();
            //A translated clip that would wrap keeps the plain get instead.
            let clip = match (
                local.left.checked_add(left),
                local.right.checked_add(left),
                local.top.checked_add(top),
                local.bottom.checked_add(top),
            ) {
                (Some(left), Some(right), Some(top), Some(bottom)) => {
                    Some(w2_sim::terrain::ClipRect {
                        left,
                        top,
                        right,
                        bottom,
                    })
                }
                _ => None,
            };
            occupants.push(Occupant::Holder {
                left,
                top,
                clip,
                mask: PixelMask::new(mask),
            });
        }
        Ok(Occupants::new(occupants))
    }

    pub fn occupied(&self, x: i32, y: i32) -> bool {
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
        ground_probe(
            self,
            position,
            delta,
            limit,
            None,
            Some(self.escape_mask()?),
        )
    }
    fn blocked(&self, position: GroundPosition) -> Result<bool, String> {
        //Use the same FC/F8 projection as the admitted normal7d5 consumer.
        //Terrain-only would omit real registered actors and world holders.
        self.blocked_with_mask(position, None, Some(self.escape_mask()?))
    }
    fn escape_blocked(&self, position: GroundPosition) -> Result<bool, String> {
        self.blocked_with_mask(position, None, Some(self.escape_mask()?))
    }
    fn escape_ground(
        &self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, String> {
        ground_probe(
            self,
            position,
            delta,
            limit,
            None,
            Some(self.escape_mask()?),
        )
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
            Some(self.world.escape_mask()?),
        )
    }
    fn blocked(&self, p: GroundPosition) -> Result<bool, String> {
        self.world
            .blocked_with_mask(p, Some(self.origin), Some(self.world.escape_mask()?))
    }
    fn escape_ground(&self, p: GroundPosition, d: i32, l: i32) -> Result<GroundStep, String> {
        ground_probe(
            self.world,
            p,
            d,
            l,
            Some(self.origin),
            Some(self.world.escape_mask()?),
        )
    }
    fn escape_blocked(&self, p: GroundPosition) -> Result<bool, String> {
        self.world
            .blocked_with_mask(p, Some(self.origin), Some(self.world.escape_mask()?))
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
