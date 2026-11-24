//! Borrowed prepared-terrain pixel-overlap services for movement commands.
//!
//! This explicit profile composes the checked nonzero pixel predicate and the
//! original ground search. An optional view of the other registry bodies
//! (worms, mines, crates, oil drums) adds the original `0x44ff60` category
//! mask and `0x450140` current-overlap exclusion for those bodies; the terrain
//! itself keeps its existing unconditional predicate. It does not reproduce
//! the original mutable registry cache lifecycle.

use crate::ground_step::{GroundPosition, GroundStep, GroundStepError, ground_step};
use crate::motion_step::MotionVelocity;
use crate::overlap::{MonoStamp, StampError, nonzero_overlap};
use crate::terrain::MonoMask;
use core::fmt;

/// Bound on other registry bodies one visit consults (import policy).
pub const MAX_MOVEMENT_OBSTACLES: usize = 160;

/// Which retained owner a registry body belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleOwner {
    /// Another worm in the same movement session, by physical slot.
    Worm(usize),
    /// A match-owned world body (mine, crate, oil drum) by caller key.
    World(usize),
}

/// One other registry body as a worm's sweep or acceptance sees it.
#[derive(Clone, Copy, Debug)]
pub struct MovementObstacle<'a> {
    pub owner: ObstacleOwner,
    /// Registry category (`+0x78`, read through virtual `+0x50`).
    pub category: u8,
    /// Nonzero `+0x84`.
    pub enabled: bool,
    pub position: GroundPosition,
    pub velocity: MotionVelocity,
    /// Worm mode (`+0x8c`); zero for world bodies.
    pub mode: u32,
    /// `+0x94` and `+0xbc`, read by the contacted-side responses.
    pub mass_94: i32,
    pub tangent_bc: i32,
    /// Is this a mine, whose slot 10 (`452300`) answers with `414330`.
    pub mine: bool,
    pub holder: MonoMask<'a>,
    /// Additive pixel placement of the holder origin, like the footprint's.
    pub offset: (i32, i32),
}

/// A first contact in original category order: obstacles of each selected
/// category in slot order, the terrain at its own category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementContact {
    Terrain,
    Obstacle(usize),
}

/// Fixed-capacity obstacle storage for one visit (no allocation).
pub struct MovementObstacleBuffer<'a> {
    items: [MovementObstacle<'a>; MAX_MOVEMENT_OBSTACLES],
    len: usize,
}

impl<'a> MovementObstacleBuffer<'a> {
    /// `filler` only occupies unused storage and is never consulted.
    pub fn new(filler: MonoMask<'a>) -> Self {
        let empty = MovementObstacle {
            owner: ObstacleOwner::World(0),
            category: 0,
            enabled: false,
            position: GroundPosition { x: 0, y: 0 },
            velocity: MotionVelocity { x: 0, y: 0 },
            mode: 0,
            mass_94: 0,
            tangent_bc: 0,
            mine: false,
            holder: filler,
            offset: (0, 0),
        };
        Self {
            items: [empty; MAX_MOVEMENT_OBSTACLES],
            len: 0,
        }
    }

    /// Returns false, keeping earlier entries, when capacity is exhausted.
    pub fn push(&mut self, obstacle: MovementObstacle<'a>) -> bool {
        let Some(item) = self.items.get_mut(self.len) else {
            return false;
        };
        *item = obstacle;
        self.len += 1;
        true
    }

    pub fn as_slice(&self) -> &[MovementObstacle<'a>] {
        &self.items[..self.len]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MovementTerrain<'a> {
    terrain: MonoMask<'a>,
    footprint: MonoMask<'a>,
    offset_x: i32,
    offset_y: i32,
    obstacles: &'a [MovementObstacle<'a>],
    /// The moving worm's category mask (`+0x7c`) for obstacle queries.
    obstacle_mask: u32,
    /// The moving worm's current position for the `450140` exclusion.
    baseline: GroundPosition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovementTerrainError {
    Footprint(StampError),
    Ground(GroundStepError),
}

impl fmt::Display for MovementTerrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Footprint(error) => write!(f, "movement terrain footprint: {error}"),
            Self::Ground(error) => write!(f, "movement terrain search: {error}"),
        }
    }
}
impl core::error::Error for MovementTerrainError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Footprint(error) => Some(error),
            Self::Ground(error) => Some(error),
        }
    }
}

impl<'a> MovementTerrain<'a> {
    /// Borrow already checked masks. Offsets are explicit ADDITIVE pixel
    /// placements: source origin is `(position >> 16).wrapping_add(offset)`.
    /// A subtracted hotspot (4,9) therefore uses offsets (-4,-9). No placement,
    /// terrain field, footprint, spawn or off-image contact default is inferred.
    pub const fn new(
        terrain: MonoMask<'a>,
        footprint: MonoMask<'a>,
        offset_x: i32,
        offset_y: i32,
    ) -> Self {
        Self {
            terrain,
            footprint,
            offset_x,
            offset_y,
            obstacles: &[],
            obstacle_mask: 0,
            baseline: GroundPosition { x: 0, y: 0 },
        }
    }

    /// The same terrain with the other registry bodies one worm can contact.
    /// `mask` is that worm's `+0x7c`; `baseline` its current position, whose
    /// overlapping bodies are excluded as `450140` does.
    pub const fn with_obstacles(
        self,
        obstacles: &'a [MovementObstacle<'a>],
        mask: u32,
        baseline: GroundPosition,
    ) -> Self {
        Self {
            obstacles,
            obstacle_mask: mask,
            baseline,
            ..self
        }
    }

    /// Move the `450140` baseline to the worm's new current position, as the
    /// original cache does when the position key changes.
    pub const fn with_baseline(self, baseline: GroundPosition) -> Self {
        Self { baseline, ..self }
    }

    pub const fn obstacles(&self) -> &'a [MovementObstacle<'a>] {
        self.obstacles
    }

    pub const fn terrain(&self) -> MonoMask<'a> {
        self.terrain
    }
    pub const fn footprint(&self) -> MonoMask<'a> {
        self.footprint
    }
    pub const fn offset_x(&self) -> i32 {
        self.offset_x
    }
    pub const fn offset_y(&self) -> i32 {
        self.offset_y
    }

    /// Arithmetic shift each signed16.16 coordinate BEFORE adding pixel offsets.
    /// A contact requires a nonzero logical pixel in both masks; their clips
    /// and zero-outside getters apply, and storage padding remains invisible.
    pub fn contact(&self, position: GroundPosition) -> Result<bool, MovementTerrainError> {
        let stamp = self.stamp()?;
        Ok(self.contact_with_stamp(&stamp, position)
            || self
                .obstacle_at(&stamp, position, None, &|_| true)
                .is_some())
    }

    /// The terrain alone, without any obstacle view.
    pub fn terrain_contact(&self, position: GroundPosition) -> Result<bool, MovementTerrainError> {
        let stamp = self.stamp()?;
        Ok(self.contact_with_stamp(&stamp, position))
    }

    /// First contact in category order. The terrain sits at
    /// `terrain_category` and is consulted only when `terrain_enabled`
    /// (the caller's own mask bit and terrain exclusion).
    pub fn first_contact(
        &self,
        position: GroundPosition,
        terrain_category: u8,
        terrain_enabled: bool,
    ) -> Result<Option<MovementContact>, MovementTerrainError> {
        self.first_contact_admitting(position, terrain_category, terrain_enabled, |_| true)
    }

    /// As [`Self::first_contact`], consulting only obstacles `admit` accepts.
    pub fn first_contact_admitting(
        &self,
        position: GroundPosition,
        terrain_category: u8,
        terrain_enabled: bool,
        admit: impl Fn(usize) -> bool,
    ) -> Result<Option<MovementContact>, MovementTerrainError> {
        let stamp = self.stamp()?;
        for category in 0..32_u8 {
            if !self.obstacles.is_empty()
                && (self.obstacle_mask & (1_u32 << category)) != 0
                && let Some(index) = self.obstacle_at(&stamp, position, Some(category), &admit)
            {
                return Ok(Some(MovementContact::Obstacle(index)));
            }
            if category == terrain_category
                && terrain_enabled
                && self.contact_with_stamp(&stamp, position)
            {
                return Ok(Some(MovementContact::Terrain));
            }
        }
        Ok(None)
    }

    /// The first enabled, selected, non-baseline obstacle overlapping at
    /// `position`, optionally restricted to one category.
    fn obstacle_at(
        &self,
        stamp: &MonoStamp<'_>,
        position: GroundPosition,
        category: Option<u8>,
        admit: &dyn Fn(usize) -> bool,
    ) -> Option<usize> {
        self.obstacles
            .iter()
            .enumerate()
            .position(|(index, obstacle)| {
                admit(index)
                    && obstacle.enabled
                    && category.is_none_or(|category| obstacle.category == category)
                    && obstacle.category < 32
                    && self.obstacle_mask & (1_u32 << obstacle.category) != 0
                    && !self.obstacle_overlap(stamp, obstacle, self.baseline)
                    && self.obstacle_overlap(stamp, obstacle, position)
            })
    }

    fn obstacle_overlap(
        &self,
        stamp: &MonoStamp<'_>,
        obstacle: &MovementObstacle<'_>,
        position: GroundPosition,
    ) -> bool {
        let anchor_x = (position.x >> 16)
            .wrapping_add(self.offset_x)
            .wrapping_sub((obstacle.position.x >> 16).wrapping_add(obstacle.offset.0));
        let anchor_y = (position.y >> 16)
            .wrapping_add(self.offset_y)
            .wrapping_sub((obstacle.position.y >> 16).wrapping_add(obstacle.offset.1));
        // Disjoint extents cannot share a nonzero pixel; skip the pixel scan.
        let holder = obstacle.holder.layout();
        let footprint = self.footprint.layout();
        let disjoint = |anchor: i32, own: u16, other: u16| {
            i64::from(anchor) >= i64::from(other) || i64::from(anchor) + i64::from(own) <= 0
        };
        if disjoint(anchor_x, footprint.width(), holder.width())
            || disjoint(anchor_y, footprint.height(), holder.height())
        {
            return false;
        }
        nonzero_overlap(&obstacle.holder, stamp, anchor_x, anchor_y)
    }

    /// Explicit prepared-profile acceptance, without an original +0xfc commit,
    /// registry mutation or baseline-current-overlap exclusion claim.
    pub fn accept_position(&self, position: GroundPosition) -> Result<bool, MovementTerrainError> {
        self.contact(position).map(|contact| !contact)
    }

    /// Run the actual bounded ground search against this immutable profile.
    /// Footprint work validation runs once BEFORE all contact reads. Thereafter
    /// the predicate is infallible, so an overlap validation error cannot be
    /// replaced with a false answer and followed by speculative search reads.
    /// Search-limit failures retain the existing ground_step error contract.
    pub fn ground(
        &self,
        position: GroundPosition,
        delta_x: i32,
        search_limit: i32,
    ) -> Result<GroundStep, MovementTerrainError> {
        let stamp = self.stamp()?;
        ground_step(position, delta_x, search_limit, |x, y| {
            let point = GroundPosition { x, y };
            self.contact_with_stamp(&stamp, point)
                || self.obstacle_at(&stamp, point, None, &|_| true).is_some()
        })
        .map_err(MovementTerrainError::Ground)
    }

    fn stamp(&self) -> Result<MonoStamp<'a>, MovementTerrainError> {
        let layout = self.footprint.layout();
        MonoStamp::new(
            self.footprint,
            i32::from(layout.width()),
            i32::from(layout.height()),
            0,
            0,
        )
        .map_err(MovementTerrainError::Footprint)
    }

    fn contact_with_stamp(&self, stamp: &MonoStamp<'_>, position: GroundPosition) -> bool {
        nonzero_overlap(
            &self.terrain,
            stamp,
            (position.x >> 16).wrapping_add(self.offset_x),
            (position.y >> 16).wrapping_add(self.offset_y),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground_step::{GroundStepStatus, MAX_SEARCH_LIMIT};
    use crate::terrain::{ClipRect, MaskLayout};
    use crate::test_support::pixel_mask as pixel;
    const ONE: i32 = 0x10000;

    fn obstacle(x: i32, category: u8) -> MovementObstacle<'static> {
        MovementObstacle {
            owner: ObstacleOwner::Worm(usize::from(category)),
            category,
            enabled: true,
            position: GroundPosition { x: x * ONE, y: 0 },
            velocity: MotionVelocity { x: 0, y: 0 },
            mode: 0x65,
            mass_94: ONE,
            tangent_bc: ONE,
            mine: false,
            holder: pixel(),
            offset: (0, 0),
        }
    }

    fn empty() -> MonoMask<'static> {
        MonoMask::new(MaskLayout::packed(8, 1).unwrap(), &[0]).unwrap()
    }

    #[test]
    fn obstacles_block_only_when_enabled_selected_and_not_overlapping_the_baseline() {
        let bodies = [obstacle(5, 9)];
        let base = MovementTerrain::new(empty(), pixel(), 0, 0);
        let at = GroundPosition { x: 5 * ONE, y: 0 };
        let away = GroundPosition { x: 0, y: 0 };
        assert_eq!(base.contact(at), Ok(false));
        let view = base.with_obstacles(&bodies, 1 << 9, away);
        assert_eq!(view.contact(at), Ok(true));
        assert_eq!(view.terrain_contact(at), Ok(false));
        assert_eq!(view.accept_position(at), Ok(false));
        assert_eq!(view.with_baseline(at).contact(at), Ok(false));
        assert_eq!(
            base.with_obstacles(&bodies, 1 << 10, away).contact(at),
            Ok(false)
        );
        let disabled = [MovementObstacle {
            enabled: false,
            ..obstacle(5, 9)
        }];
        assert_eq!(
            base.with_obstacles(&disabled, 1 << 9, away).contact(at),
            Ok(false)
        );
        let unknown = [obstacle(5, 40)];
        assert_eq!(
            base.with_obstacles(&unknown, u32::MAX, away).contact(at),
            Ok(false)
        );
    }

    #[test]
    fn first_contact_orders_categories_then_slots_with_terrain_at_its_category() {
        let solid = MonoMask::new(MaskLayout::packed(8, 1).unwrap(), &[0xff]).unwrap();
        let bodies = [
            obstacle(3, 23),
            obstacle(3, 9),
            obstacle(3, 9),
            obstacle(4, 14),
        ];
        let view = MovementTerrain::new(solid, pixel(), 0, 0).with_obstacles(
            &bodies,
            u32::MAX,
            GroundPosition { x: 7 * ONE, y: ONE },
        );
        let at = GroundPosition { x: 3 * ONE, y: 0 };
        assert_eq!(
            view.first_contact(at, 18, true),
            Ok(Some(MovementContact::Obstacle(1)))
        );
        assert_eq!(
            view.first_contact_admitting(at, 18, true, |index| index != 1),
            Ok(Some(MovementContact::Obstacle(2)))
        );
        // Terrain (18) precedes oil drums (23) but follows worms (9).
        assert_eq!(
            view.first_contact_admitting(at, 18, true, |index| index == 0),
            Ok(Some(MovementContact::Terrain))
        );
        assert_eq!(
            view.first_contact_admitting(at, 18, false, |index| index == 0),
            Ok(Some(MovementContact::Obstacle(0)))
        );
        assert_eq!(
            view.first_contact_admitting(at, 18, false, |_| false),
            Ok(None)
        );
    }

    #[test]
    fn ground_search_stands_on_an_obstacle_like_terrain() {
        let tall = MonoMask::new(MaskLayout::packed(1, 4).unwrap(), &[1, 1, 1, 1]).unwrap();
        let body = MovementObstacle {
            position: GroundPosition { x: 0, y: 10 * ONE },
            holder: tall,
            ..obstacle(0, 9)
        };
        let bodies = [body];
        let open = MovementTerrain::new(empty(), pixel(), 0, 0);
        let view = open.with_obstacles(&bodies, 1 << 9, GroundPosition { x: 40 * ONE, y: 0 });
        let start = GroundPosition { x: 0, y: 5 * ONE };
        let blocked = view.ground(start, 0, 8).unwrap();
        let free = open.ground(start, 0, 8).unwrap();
        assert_ne!(blocked, free);
        assert!(view.contact(GroundPosition { x: 0, y: 12 * ONE }).unwrap());
    }

    #[test]
    fn flat_support_preserves_fractional_y_and_borrowed_masks() {
        let rows = [0, 0, 0, 0, 0xff, 0xff];
        let mask = MonoMask::new(MaskLayout::packed(8, 6).unwrap(), &rows).unwrap();
        let terrain = MovementTerrain::new(mask, pixel(), 0, 0);
        let position = GroundPosition::new(2 * ONE, 3 * ONE + 0x4567);
        let expected = GroundPosition::new(3 * ONE + 0x1234, position.y);
        assert_eq!(
            terrain.ground(position, ONE + 0x1234, 8),
            Ok(GroundStep {
                position: expected,
                status: GroundStepStatus::Supported
            })
        );
        assert_eq!(terrain.contact(expected), Ok(false));
        assert_eq!(terrain.accept_position(expected), Ok(true));
        assert_eq!(
            terrain.contact(GroundPosition {
                y: expected.y + ONE,
                ..expected
            }),
            Ok(true)
        );
        assert_eq!(
            terrain.accept_position(GroundPosition {
                y: expected.y + ONE,
                ..expected
            }),
            Ok(false)
        );
        assert_eq!(terrain.terrain().rows(), &rows);
        assert_eq!(terrain.footprint().rows(), &[1]);
        assert_eq!(terrain.terrain().layout(), mask.layout());
        assert_eq!((terrain.offset_x(), terrain.offset_y()), (0, 0));
    }

    #[test]
    fn ascending_descending_slope_and_narrow_ledge_use_actual_search_outcomes() {
        let rows = [0, 0, 0x20, 0x30, 0x38, 0x3c];
        let terrain = MovementTerrain::new(
            MonoMask::new(MaskLayout::packed(8, 6).unwrap(), &rows).unwrap(),
            pixel(),
            0,
            0,
        );
        assert_eq!(
            terrain.ground(GroundPosition::new(3 * ONE, 3 * ONE), ONE, 8),
            Ok(GroundStep {
                position: GroundPosition::new(4 * ONE, 2 * ONE),
                status: GroundStepStatus::Supported
            })
        );
        assert_eq!(
            terrain.ground(GroundPosition::new(4 * ONE, 2 * ONE), -ONE, 8),
            Ok(GroundStep {
                position: GroundPosition::new(3 * ONE, 3 * ONE),
                status: GroundStepStatus::Supported
            })
        );
        let ledge_rows = [0, 0, 0, 0, 4, 0];
        let ledge = MovementTerrain::new(
            MonoMask::new(MaskLayout::packed(8, 6).unwrap(), &ledge_rows).unwrap(),
            pixel(),
            0,
            0,
        );
        let position = GroundPosition::new(2 * ONE, 3 * ONE);
        assert_eq!(
            ledge.ground(position, 0, 2),
            Ok(GroundStep {
                position,
                status: GroundStepStatus::Supported
            })
        );
        assert_eq!(
            ledge.ground(position, ONE, 2),
            Ok(GroundStep {
                position: GroundPosition::new(3 * ONE, position.y),
                status: GroundStepStatus::Unsupported
            })
        );
        assert_eq!(
            ledge.ground(position, 6 * ONE, 2),
            Ok(GroundStep {
                position: GroundPosition::new(8 * ONE, position.y),
                status: GroundStepStatus::Unsupported
            })
        );
        let wall_rows = [0x40; 6];
        let wall = MovementTerrain::new(
            MonoMask::new(MaskLayout::packed(8, 6).unwrap(), &wall_rows).unwrap(),
            pixel(),
            0,
            0,
        );
        assert_eq!(
            wall.ground(GroundPosition::new(5 * ONE, 3 * ONE), ONE, 2),
            Ok(GroundStep {
                position: GroundPosition::new(5 * ONE, 3 * ONE),
                status: GroundStepStatus::Blocked
            })
        );
    }

    #[test]
    fn arithmetic_negative_fraction_and_explicit_additive_offsets_do_not_normalize_pose() {
        let rows = [3];
        let mask = MonoMask::new(MaskLayout::packed(2, 1).unwrap(), &rows).unwrap();
        let position = GroundPosition { x: -1, y: 0 };
        assert_eq!(
            MovementTerrain::new(mask, pixel(), 0, 0).contact(position),
            Ok(false)
        );
        assert_eq!(
            MovementTerrain::new(mask, pixel(), 1, 0).contact(position),
            Ok(true)
        );
        assert_eq!(
            MovementTerrain::new(mask, pixel(), -1, 0).contact(GroundPosition { x: 2 * ONE, y: 0 }),
            Ok(true)
        );
        assert_eq!(
            MovementTerrain::new(mask, pixel(), 0, 1).contact(GroundPosition { x: 0, y: -1 }),
            Ok(true)
        );
        assert_eq!(
            MovementTerrain::new(mask, pixel(), i32::MAX, 0)
                .contact(GroundPosition { x: ONE, y: 0 }),
            Ok(false)
        );
        assert_eq!(mask.rows(), &rows);
    }

    #[test]
    fn source_target_clips_and_padding_are_checked_logical_pixel_views() {
        let rows = [0, 0xfe, 0xff, 0xff];
        let mask = MonoMask::new(MaskLayout::aligned(9, 1).unwrap(), &rows).unwrap();
        let padding_only = MovementTerrain::new(mask, mask, 0, 0);
        assert_eq!(
            padding_only.contact(GroundPosition { x: 0, y: 0 }),
            Ok(false)
        );
        assert_eq!(padding_only.terrain().rows(), &rows);
        let tail_rows = [0, 1, 0xff, 0xff];
        let tail = MovementTerrain::new(
            MonoMask::new(mask.layout(), &tail_rows).unwrap(),
            pixel(),
            0,
            0,
        );
        assert_eq!(tail.contact(GroundPosition { x: 8 * ONE, y: 0 }), Ok(true));
        assert_eq!(tail.contact(GroundPosition { x: 9 * ONE, y: 0 }), Ok(false));
        let target_rows = [0xff];
        let target = MonoMask::new(
            MaskLayout::packed(4, 1)
                .unwrap()
                .with_clip(ClipRect {
                    left: 2,
                    top: 0,
                    right: 3,
                    bottom: 1,
                })
                .unwrap(),
            &target_rows,
        )
        .unwrap();
        let source_rows = [3];
        let source = MonoMask::new(
            MaskLayout::packed(2, 1)
                .unwrap()
                .with_clip(ClipRect {
                    left: 1,
                    top: 0,
                    right: 2,
                    bottom: 1,
                })
                .unwrap(),
            &source_rows,
        )
        .unwrap();
        let terrain = MovementTerrain::new(target, source, 0, 0);
        assert_eq!(terrain.contact(GroundPosition { x: 0, y: 0 }), Ok(false));
        assert_eq!(terrain.contact(GroundPosition { x: ONE, y: 0 }), Ok(true));
        assert_eq!(
            terrain.contact(GroundPosition { x: 2 * ONE, y: 0 }),
            Ok(false)
        );
        assert_eq!(terrain.terrain().rows(), &target_rows);
        assert_eq!(terrain.footprint().rows(), &source_rows);
    }

    #[test]
    fn work_and_search_errors_propagate_and_zero_limits_retain_original_ground_contract() {
        let rows = [0; 129 * 1024];
        let oversized = MonoMask::new(MaskLayout::packed(1025, 1024).unwrap(), &rows).unwrap();
        let terrain = MovementTerrain::new(pixel(), oversized, 0, 0);
        let position = GroundPosition { x: 0, y: 0 };
        let error = MovementTerrainError::Footprint(StampError::TooManyPixels);
        assert_eq!(terrain.contact(position), Err(error));
        assert_eq!(terrain.accept_position(position), Err(error));
        assert_eq!(terrain.ground(position, 0, 8), Err(error));
        let clear_rows = [0];
        let clear = MovementTerrain::new(
            MonoMask::new(MaskLayout::packed(1, 1).unwrap(), &clear_rows).unwrap(),
            pixel(),
            0,
            0,
        );
        assert_eq!(
            clear.ground(position, 0, MAX_SEARCH_LIMIT + 1),
            Err(MovementTerrainError::Ground(
                GroundStepError::SearchLimitExceeded {
                    requested: MAX_SEARCH_LIMIT + 1,
                    maximum: MAX_SEARCH_LIMIT
                }
            ))
        );
        for limit in [0, -1, i32::MIN] {
            assert_eq!(
                clear.ground(position, ONE, limit),
                Ok(GroundStep {
                    position: GroundPosition { x: ONE, y: 0 },
                    status: GroundStepStatus::Unsupported
                })
            );
            let blocked = MovementTerrain::new(pixel(), pixel(), 0, 0);
            assert_eq!(
                blocked.ground(position, 0, limit),
                Ok(GroundStep {
                    position,
                    status: GroundStepStatus::Blocked
                })
            );
        }
        assert_eq!(
            clear.ground(GroundPosition { x: i32::MAX, y: 17 }, 1, MAX_SEARCH_LIMIT),
            Ok(GroundStep {
                position: GroundPosition { x: i32::MIN, y: 17 },
                status: GroundStepStatus::Unsupported
            })
        );
        assert_eq!(oversized.rows(), &rows);
        assert_eq!(clear.terrain().rows(), &clear_rows);
    }
}
