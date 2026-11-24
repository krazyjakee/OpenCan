use super::{CPU_ACTIVE_TRAILS, CPU_NAVIGATION_CANDIDATES, CPU_PATH_BYTES, CPU_VISITED_POINTS};
use crate::fixed_word::fixed_mul;
use crate::ground_step::{GroundPosition, GroundStep, GroundStepStatus};

/// Services borrowed from the current match for original406b70's speculative
/// path query. Implementations never commit the tested positions to an actor.
pub trait CpuNavigationWorld {
    type Error;
    fn ground(
        &self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, Self::Error>;
    fn blocked(&self, position: GroundPosition) -> Result<bool, Self::Error>;
    ///456140 uses the same class14 exclusion as the main456090 query.
    fn escape_blocked(&self, position: GroundPosition) -> Result<bool, Self::Error> {
        self.blocked(position)
    }
    fn escape_ground(
        &self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, Self::Error> {
        self.ground(position, delta, limit)
    }
    /// Original class0d with false7d6, within the supplied Manhattan range.
    fn hazard_near(&self, position: GroundPosition, range: i32) -> bool;
    fn coefficients(&self, angle: i32) -> Result<[i32; 2], Self::Error>;
    fn gravity(&self) -> i32;
    fn lower_limit(&self) -> i32;
    fn fall_search_limit(&self) -> i32;
}

struct EscapeWorld<'a, W>(&'a W);
impl<W: CpuNavigationWorld> CpuNavigationWorld for EscapeWorld<'_, W> {
    type Error = W::Error;
    fn blocked(&self, p: GroundPosition) -> Result<bool, W::Error> {
        self.0.escape_blocked(p)
    }
    fn ground(&self, p: GroundPosition, d: i32, l: i32) -> Result<GroundStep, W::Error> {
        self.0.escape_ground(p, d, l)
    }
    fn hazard_near(&self, p: GroundPosition, r: i32) -> bool {
        self.0.hazard_near(p, r)
    }
    fn coefficients(&self, a: i32) -> Result<[i32; 2], W::Error> {
        self.0.coefficients(a)
    }
    fn gravity(&self) -> i32 {
        self.0.gravity()
    }
    fn lower_limit(&self) -> i32 {
        self.0.lower_limit()
    }
    fn fall_search_limit(&self) -> i32 {
        self.0.fall_search_limit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cell::Cell;

    struct ArtilleryWorld {
        contacts: Cell<usize>,
    }
    impl CpuNavigationWorld for ArtilleryWorld {
        type Error = ();
        fn ground(&self, _: GroundPosition, _: i32, _: i32) -> Result<GroundStep, ()> {
            panic!("Artillery must bypass both directional searches");
        }
        fn blocked(&self, position: GroundPosition) -> Result<bool, ()> {
            self.contacts.set(self.contacts.get() + 1);
            Ok(position.y >= 31 << 16)
        }
        fn hazard_near(&self, _: GroundPosition, range: i32) -> bool {
            assert_eq!(range, 56);
            false
        }
        fn coefficients(&self, _: i32) -> Result<[i32; 2], ()> {
            panic!("Artillery must not query a speculative jump");
        }
        fn gravity(&self) -> i32 {
            0x3d70
        }
        fn lower_limit(&self) -> i32 {
            32
        }
        fn fall_search_limit(&self) -> i32 {
            8
        }
    }

    #[test]
    fn artillery_retains_only_the_real_origin_without_walk_or_jump_search() {
        let world = ArtilleryWorld {
            contacts: Cell::new(0),
        };
        let mut navigation = CpuNavigation::default();
        let position = GroundPosition::new(8 << 16, 30 << 16);
        assert!(!navigation.search(&world, 0x66, position, 1, true).unwrap());
        assert_eq!(world.contacts.get(), 0);
        assert!(navigation.search(&world, 0x67, position, 1, true).unwrap());
        assert_eq!(world.contacts.get(), 1);
        assert_eq!(navigation.candidates().len(), 1);
        let candidate = navigation.candidates()[0];
        assert_eq!(candidate.position, [8, 30]);
        assert_eq!(navigation.paths(), &[8, 0, 30, 0, 0]);
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NavigationPoint {
    pub position: [i16; 2],
    pub action: i8,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NavigationCandidate {
    pub position: [i16; 2],
    pub path_offset: usize,
}

/// Original path-query result capacities. This is bounded search scratch; it
/// does not retain another terrain, actor, health table, stock or random owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CpuNavigation {
    candidates: [NavigationCandidate; CPU_NAVIGATION_CANDIDATES],
    candidate_count: usize,
    escape_candidates: [NavigationCandidate; CPU_NAVIGATION_CANDIDATES],
    escape_count: usize,
    paths: [u8; CPU_PATH_BYTES],
    path_bytes: usize,
    //A fall can stage one outgoing record after the256th active trail node.
    //The recursive admission then stops at>=256 before consuming that node.
    trail: [NavigationPoint; CPU_ACTIVE_TRAILS + 1],
    trail_count: usize,
    visited: [[i16; 2]; CPU_VISITED_POINTS],
    visited_count: usize,
    candidate_visits: i32,
    hazard_visits: i32,
    turn_bound: i32,
    turn_visits: i32,
    hazard_at_origin: bool,
}

impl Default for CpuNavigation {
    fn default() -> Self {
        Self {
            candidates: [NavigationCandidate::default(); CPU_NAVIGATION_CANDIDATES],
            candidate_count: 0,
            escape_candidates: [NavigationCandidate::default(); CPU_NAVIGATION_CANDIDATES],
            escape_count: 0,
            paths: [0; CPU_PATH_BYTES],
            path_bytes: 0,
            trail: [NavigationPoint::default(); CPU_ACTIVE_TRAILS + 1],
            trail_count: 0,
            visited: [[0; 2]; CPU_VISITED_POINTS],
            visited_count: 0,
            candidate_visits: 0,
            hazard_visits: 0,
            turn_bound: 0,
            turn_visits: 0,
            hazard_at_origin: false,
        }
    }
}

impl CpuNavigation {
    pub fn candidates(&self) -> &[NavigationCandidate] {
        &self.candidates[..self.candidate_count]
    }

    ///Original2498 is a separate candidate list from the planning2094 list.
    pub fn escape_candidates(&self) -> &[NavigationCandidate] {
        &self.escape_candidates[..self.escape_count]
    }

    ///Offsets in candidate records and followers address this same buffer.
    pub fn paths(&self) -> &[u8] {
        &self.paths[..self.path_bytes]
    }

    ///Only retained query outputs affect subsequent visits. Recursive scratch
    ///is reset at each query and is never consulted by the path follower.
    pub fn canonical_words(&self, emit: &mut impl FnMut(u32)) {
        for candidates in [self.candidates(), self.escape_candidates()] {
            emit(candidates.len() as u32);
            for candidate in candidates {
                emit(candidate.position[0] as u32);
                emit(candidate.position[1] as u32);
                emit(candidate.path_offset as u32);
            }
        }
        emit(self.paths().len() as u32);
        for &byte in self.paths() {
            emit(u32::from(byte));
        }
    }

    /// Actual query7d5 admission: mode65/67 and a real contact one pixel below.
    /// Artillery keeps the original-position candidate and performs no walks.
    pub fn search<W: CpuNavigationWorld>(
        &mut self,
        world: &W,
        mode: u32,
        position: GroundPosition,
        facing: i32,
        artillery: bool,
    ) -> Result<bool, W::Error> {
        self.path_bytes = 0;
        self.escape_count = 0;
        self.query(world, mode, position, facing, artillery)
    }

    ///456140 appends escape paths after the existing planning bytes, while
    ///returning a fresh candidate list. The former chosen path stays retained.
    pub fn search_append<W: CpuNavigationWorld>(
        &mut self,
        world: &W,
        mode: u32,
        position: GroundPosition,
        facing: i32,
        artillery: bool,
    ) -> Result<bool, W::Error> {
        let planning = self.candidates;
        let count = self.candidate_count;
        let result = self.query(&EscapeWorld(world), mode, position, facing, artillery);
        self.escape_candidates = self.candidates;
        self.escape_count = self.candidate_count;
        self.candidates = planning;
        self.candidate_count = count;
        result
    }

    fn query<W: CpuNavigationWorld>(
        &mut self,
        world: &W,
        mode: u32,
        position: GroundPosition,
        facing: i32,
        artillery: bool,
    ) -> Result<bool, W::Error> {
        self.candidate_count = 0;
        self.trail_count = 0;
        self.visited_count = 0;
        self.candidate_visits = 0;
        self.hazard_visits = 0;
        self.turn_bound = 0;
        self.turn_visits = 0;
        self.hazard_at_origin = false;
        if !matches!(mode, 0x65 | 0x67)
            || !world.blocked(GroundPosition {
                y: position.y.wrapping_add(0x10000),
                ..position
            })?
        {
            return Ok(false);
        }
        self.save_candidate(position);
        self.hazard_at_origin = world.hazard_near(position, 56);
        if !artillery {
            self.walk(world, position, facing)?;
            self.walk(world, position, facing.wrapping_neg())?;
        }
        Ok(true)
    }

    fn pixel(position: GroundPosition) -> [i16; 2] {
        [(position.x >> 16) as i16, (position.y >> 16) as i16]
    }

    ///405fc0 compresses equal commands only while within16 Manhattan pixels
    ///of the last retained point, then appends the explicit zero terminator.
    fn save_candidate(&mut self, position: GroundPosition) {
        if self.candidate_count == CPU_NAVIGATION_CANDIDATES {
            return;
        }
        let mut bytes = [0_u8; 1024];
        let mut length = 0;
        let mut previous_kept: Option<NavigationPoint> = None;
        for (index, point) in self.trail[..self.trail_count].iter().copied().enumerate() {
            if 1024 - length < 16 {
                return;
            }
            let distance = previous_kept.map_or(0, |last| {
                (i32::from(point.position[0]) - i32::from(last.position[0])).abs()
                    + (i32::from(point.position[1]) - i32::from(last.position[1])).abs()
            });
            if index != 0 && point.action == self.trail[index - 1].action && distance < 16 {
                continue;
            }
            Self::encode_point(&mut bytes[length..length + 5], point);
            length += 5;
            previous_kept = Some(point);
        }
        let end = NavigationPoint {
            position: Self::pixel(position),
            action: 0,
        };
        Self::encode_point(&mut bytes[length..length + 5], end);
        length += 5;
        if self.path_bytes + length > self.paths.len() {
            self.path_bytes = self.paths.len();
            return;
        }
        let offset = self.path_bytes;
        self.paths[offset..offset + length].copy_from_slice(&bytes[..length]);
        self.path_bytes += length;
        self.candidates[self.candidate_count] = NavigationCandidate {
            position: end.position,
            path_offset: offset,
        };
        self.candidate_count += 1;
    }

    fn encode_point(bytes: &mut [u8], point: NavigationPoint) {
        bytes[..2].copy_from_slice(&point.position[0].to_le_bytes());
        bytes[2..4].copy_from_slice(&point.position[1].to_le_bytes());
        bytes[4] = point.action as u8;
    }

    fn push(&mut self, position: GroundPosition, action: i32) {
        self.trail[self.trail_count] = NavigationPoint {
            position: Self::pixel(position),
            action: action as i8,
        };
        self.trail_count += 1;
    }

    fn walk<W: CpuNavigationWorld>(
        &mut self,
        world: &W,
        mut position: GroundPosition,
        direction: i32,
    ) -> Result<(), W::Error> {
        self.turn_visits = 0;
        if self.candidate_count == CPU_NAVIGATION_CANDIDATES
            || self.path_bytes == CPU_PATH_BYTES
            || (position.y >> 16) >= world.lower_limit() - 16
            || !world.blocked(GroundPosition {
                y: position.y.wrapping_add(0x10000),
                ..position
            })?
            || self.visited_count == CPU_VISITED_POINTS
            || self.trail_count >= CPU_ACTIVE_TRAILS
        {
            return Ok(());
        }
        //The original entry compares its stored signed shorts against these
        //full incoming words. Do not silently replace that with a pixel match.
        if i16::try_from(position.x).is_ok()
            && i16::try_from(position.y).is_ok()
            && self.visited[..self.visited_count]
                .iter()
                .any(|&[x, y]| i32::from(x) == position.x && i32::from(y) == position.y)
        {
            return Ok(());
        }
        self.candidate_visits += 1;
        if self.candidate_visits == 16 {
            self.candidate_visits = 0;
            self.save_candidate(position);
        }
        self.visited[self.visited_count] = Self::pixel(position);
        self.visited_count += 1;
        self.push(position, direction);
        let step = world.ground(position, direction.wrapping_shl(16), 8)?;
        position = step.position;
        match step.status {
            GroundStepStatus::Unsupported => {
                let mut fall = 0;
                while fall < world.fall_search_limit() {
                    let next = fall + 1;
                    let candidate = GroundPosition {
                        y: position.y.wrapping_add(next.wrapping_shl(16)),
                        ..position
                    };
                    if world.blocked(candidate)? {
                        break;
                    }
                    fall = next;
                    self.hazard_visits += 1;
                    if self.hazard_visits == 4 {
                        self.hazard_visits = 0;
                        if self.hazard(world, candidate) {
                            fall = world.fall_search_limit();
                        }
                    }
                }
                if fall < world.fall_search_limit()
                    && !self.visited[..self.visited_count].iter().any(|&[x, y]| {
                        i32::from(x) == position.x >> 16
                            && i32::from(y) - (position.y >> 16) == fall
                    })
                {
                    self.push(position, 4);
                    let landing = GroundPosition {
                        y: position.y.wrapping_add(fall.wrapping_shl(16)),
                        ..position
                    };
                    self.turn_bound = 0;
                    self.walk(world, landing, direction)?;
                    self.turn_bound = 0;
                    self.walk(world, landing, direction.wrapping_neg())?;
                    self.trail_count -= 1;
                }
                self.turn_bound = 0;
            }
            GroundStepStatus::Blocked => self.turn_bound = 16,
            GroundStepStatus::Supported => {
                self.turn_bound = 0;
                self.hazard_visits += 1;
                if self.hazard_visits == 4 {
                    self.hazard_visits = 0;
                    if self.hazard(world, position) {
                        self.turn_bound = 8;
                    }
                }
                if self.turn_bound == 0 {
                    self.walk(world, position, direction)?;
                }
            }
        }
        self.trail_count -= 1;
        if self.turn_bound == 0 {
            return Ok(());
        }
        self.turn_visits += 1;
        if self.turn_visits < self.turn_bound || !self.jump_clearance(world, position)? {
            return Ok(());
        }
        for (angle, jump_direction, action) in [
            (0x2aaa, direction, direction.wrapping_mul(2)),
            (0x38e3, direction, direction.wrapping_mul(3)),
            (0x2aaa, direction.wrapping_neg(), direction.wrapping_mul(-2)),
            (0x38e3, direction.wrapping_neg(), direction.wrapping_mul(-3)),
        ] {
            self.push(position, action);
            self.turn_bound = 0;
            self.turn_visits = 0;
            let [cosine, sine] = world.coefficients(angle)?;
            let velocity = [
                fixed_mul(0x48000, cosine).wrapping_mul(jump_direction),
                fixed_mul(0x48000, sine).wrapping_neg(),
            ];
            self.jump(world, position, velocity, jump_direction)?;
            self.turn_bound = 0;
            self.trail_count -= 1;
        }
        self.turn_visits = 0;
        Ok(())
    }

    fn hazard<W: CpuNavigationWorld>(&mut self, world: &W, position: GroundPosition) -> bool {
        let near = world.hazard_near(position, 56);
        if !near {
            self.hazard_at_origin = false;
        }
        near && !self.hazard_at_origin
    }

    fn jump_clearance<W: CpuNavigationWorld>(
        &self,
        world: &W,
        position: GroundPosition,
    ) -> Result<bool, W::Error> {
        for direction in [-0x10000, 0x10000] {
            let mut probe = position;
            for _ in 0..3 {
                let result = world.ground(probe, direction, 8)?;
                if result.status != GroundStepStatus::Supported
                    || result.position.y.wrapping_sub(position.y).wrapping_abs() > 0x40000
                {
                    return Ok(false);
                }
                probe = result.position;
            }
        }
        Ok(true)
    }

    fn jump<W: CpuNavigationWorld>(
        &mut self,
        world: &W,
        origin: GroundPosition,
        velocity: [i32; 2],
        direction: i32,
    ) -> Result<(), W::Error> {
        let mut previous = origin;
        for tick in 1_i32..64 {
            let elapsed = tick << 16;
            let acceleration = fixed_mul(
                world.gravity(),
                fixed_mul(elapsed, elapsed.wrapping_add(0x10000)),
            ) / 2;
            let mut position = GroundPosition {
                x: origin.x.wrapping_add(fixed_mul(velocity[0], elapsed)),
                y: origin
                    .y
                    .wrapping_add(fixed_mul(velocity[1], elapsed))
                    .wrapping_add(acceleration),
            };
            let delta_y = position.y.wrapping_sub(previous.y);
            if (position.x >> 16 != previous.x >> 16 || position.y >> 16 != previous.y >> 16)
                && world.blocked(position)?
            {
                return Ok(());
            }
            previous = position;
            if delta_y < 0x10000 {
                continue;
            }
            if delta_y >= 0x80000 {
                return Ok(());
            }
            if !world.blocked(GroundPosition {
                y: position.y.wrapping_add(0x20000),
                ..position
            })? {
                continue;
            }
            while !world.blocked(GroundPosition {
                y: position.y.wrapping_add(0x10000),
                ..position
            })? {
                position.y = position.y.wrapping_add(0x10000);
            }
            if self.visited[..self.visited_count].contains(&Self::pixel(position))
                || self.hazard(world, position)
                || !self.jump_clearance(world, position)?
            {
                return Ok(());
            }
            self.walk(world, position, direction)?;
            self.walk(world, position, direction.wrapping_neg())?;
            return Ok(());
        }
        Ok(())
    }
}
