//! Ordered actor7d5 points from406b70,405fc0,4064d0 and4062e0.
//! Borrowed collision/registry inputs, no RNG, actor mutation or second physics.
use crate::{
    fixed_word::fixed_mul,
    ground_step::{GroundPosition, GroundStep, GroundStepStatus},
    hotseat_match::phase_vector,
};
const ONE: i32 = 65536;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerrainPoint {
    pub x: i16,
    pub y: i16,
}
impl TerrainPoint {
    fn of(p: GroundPosition) -> Self {
        Self {
            x: (p.x >> 16) as i16,
            y: (p.y >> 16) as i16,
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Route {
    point: TerrainPoint,
    kind: i16,
}
///The original query's64 eight-byte entries and8192-byte route buffer. The
///route offsets are private traversal bookkeeping; the crate reads only XY.
pub struct CrateTerrainPoints {
    points: [TerrainPoint; 64],
    len: usize,
}
impl CrateTerrainPoints {
    pub fn points(&self) -> &[TerrainPoint] {
        &self.points[..self.len]
    }
}

pub trait CratePointHost {
    type Error;
    ///Actual40a910/44ff30 blocked query, including actor's current184 mask.
    fn blocked(&mut self, position: GroundPosition) -> Result<bool, Self::Error>;
    fn ground(
        &mut self,
        position: GroundPosition,
        delta: i32,
        limit: i32,
    ) -> Result<GroundStep, Self::Error>;
    ///4061e0: category13, query7d6 returnszero, distance<=56, live order.
    fn nearby_mine(&mut self, position: GroundPosition) -> Result<bool, Self::Error>;
}
struct Search<'a, H> {
    host: &'a mut H,
    waterline: i32,
    clearance: i32,
    force: i32,
    output: CrateTerrainPoints,
    used: usize,
    visited: [TerrainPoint; 4096],
    visited_len: usize,
    route: [Route; 257],
    depth: usize,
    sample: u32,
    mine_sample: u32,
    mine_gate: bool,
    pending: u32,
    progress: u32,
}
///Only65/67 and support one pixel below admit the query. All scratch arrays
///are initialized by406b70;4900a0 is OUTPUT storage, never an input literal.
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the existing public recovered receiver and its independently supplied arguments."
)]
pub fn crate_terrain_points<H: CratePointHost>(
    host: &mut H,
    position: GroundPosition,
    mode: u32,
    facing: i32,
    waterline: i32,
    clearance: i32,
    force: i32,
    input_gate: u8,
) -> Result<CrateTerrainPoints, H::Error> {
    let mut search = Search {
        host,
        waterline,
        clearance,
        force,
        output: CrateTerrainPoints {
            points: [TerrainPoint::default(); 64],
            len: 0,
        },
        used: 0,
        visited: [TerrainPoint::default(); 4096],
        visited_len: 0,
        route: [Route::default(); 257],
        depth: 0,
        sample: 0,
        mine_sample: 0,
        mine_gate: false,
        pending: 0,
        progress: 0,
    };
    if !matches!(mode, 0x65 | 0x67)
        || !search.host.blocked(GroundPosition {
            y: position.y.wrapping_add(ONE),
            ..position
        })?
    {
        return Ok(search.output);
    }
    search.emit(position);
    search.mine_gate = search.mine_near(position)?;
    if input_gate == 0 {
        search.walk(position, facing)?;
        search.walk(position, facing.wrapping_neg())?;
    }
    Ok(search.output)
}
impl<H: CratePointHost> Search<'_, H> {
    //405fc0: five bytes per retained route node plus endpoint. Equal-kind
    //nodes closer than16 Manhattan pixels are omitted from the encoded path.
    fn emit(&mut self, p: GroundPosition) -> bool {
        if self.output.len >= 64 {
            return false;
        }
        let mut bytes = 0usize;
        let mut previous: Option<Route> = None;
        for node in &self.route[..self.depth] {
            if 1024usize.saturating_sub(bytes) < 16 {
                return false;
            }
            let distance = previous.map_or(0, |old| {
                i32::from(node.point.x)
                    .wrapping_sub(i32::from(old.point.x))
                    .wrapping_abs()
                    .wrapping_add(
                        i32::from(node.point.y)
                            .wrapping_sub(i32::from(old.point.y))
                            .wrapping_abs(),
                    )
            });
            if previous.is_none_or(|old| old.kind != node.kind || distance >= 16) {
                bytes += 5;
                previous = Some(*node);
            }
        }
        bytes += 5;
        if self.used + bytes > 8192 {
            self.used = 8192;
            return false;
        }
        self.output.points[self.output.len] = TerrainPoint::of(p);
        self.output.len += 1;
        self.used += bytes;
        true
    }
    fn mine_near(&mut self, p: GroundPosition) -> Result<bool, H::Error> {
        if self.host.nearby_mine(p)? {
            Ok(!self.mine_gate)
        } else {
            self.mine_gate = false;
            Ok(false)
        }
    }
    fn stable(&mut self, p: GroundPosition) -> Result<bool, H::Error> {
        for delta in [-ONE, ONE] {
            let mut current = p;
            for _ in 0..3 {
                let next = self.host.ground(current, delta, 8)?;
                if next.status != GroundStepStatus::Supported
                    || next.position.y.wrapping_sub(p.y).wrapping_abs() > 4 * ONE
                {
                    return Ok(false);
                }
                current = next.position;
            }
        }
        Ok(true)
    }
    fn walk(&mut self, p: GroundPosition, direction: i32) -> Result<(), H::Error> {
        self.progress = 0;
        if self.output.len >= 64
            || self.used >= 8192
            || p.y >> 16 >= self.waterline.wrapping_sub(16)
            || !self.host.blocked(GroundPosition {
                y: p.y.wrapping_add(ONE),
                ..p
            })?
            || self.visited_len >= 4096
            || self.depth >= 256
        {
            return Ok(());
        }
        //40657f deliberately compares sign-extended pixel records to FULL
        //fixed input words here. Preserve this original asymmetry; other
        //duplicate checks below explicitly compare pixel coordinates.
        if self.visited[..self.visited_len]
            .iter()
            .any(|old| i32::from(old.x) == p.x && i32::from(old.y) == p.y)
        {
            return Ok(());
        }
        self.sample = self.sample.wrapping_add(1);
        if self.sample >= 16 {
            self.sample = 0;
            self.emit(p);
        }
        self.visited[self.visited_len] = TerrainPoint::of(p);
        self.visited_len += 1;
        self.route[self.depth] = Route {
            point: TerrainPoint::of(p),
            kind: direction as i16,
        };
        self.depth += 1;
        let step = self.host.ground(p, direction.wrapping_shl(16), 8)?;
        let next = step.position;
        match step.status {
            GroundStepStatus::Unsupported => {
                let mut descent = 0i32;
                while descent < self.clearance {
                    let trial = GroundPosition {
                        y: next
                            .y
                            .wrapping_add(descent.wrapping_add(1).wrapping_shl(16)),
                        ..next
                    };
                    if self.host.blocked(trial)? {
                        break;
                    }
                    descent = descent.wrapping_add(1);
                    self.mine_sample = self.mine_sample.wrapping_add(1);
                    if self.mine_sample >= 4 {
                        self.mine_sample = 0;
                        if self.mine_near(trial)? {
                            descent = self.clearance;
                        }
                    }
                }
                if descent < self.clearance {
                    let below = GroundPosition {
                        y: next.y.wrapping_add(descent.wrapping_shl(16)),
                        ..next
                    };
                    if !self.visited[..self.visited_len].contains(&TerrainPoint::of(below)) {
                        //The extra path node is at the ledge, not at the landing.
                        self.route[self.depth] = Route {
                            point: TerrainPoint::of(next),
                            kind: 4,
                        };
                        self.depth += 1;
                        self.pending = 0;
                        self.walk(below, direction)?;
                        self.pending = 0;
                        self.walk(below, direction.wrapping_neg())?;
                        self.depth -= 1;
                    }
                }
                self.pending = 0;
            }
            GroundStepStatus::Blocked => self.pending = 16,
            GroundStepStatus::Supported => {
                self.mine_sample = self.mine_sample.wrapping_add(1);
                self.pending = 0;
                let hazard = if self.mine_sample >= 4 {
                    self.mine_sample = 0;
                    self.mine_near(next)?
                } else {
                    false
                };
                if hazard {
                    self.pending = 8;
                } else {
                    self.walk(next, direction)?;
                }
            }
        }
        self.depth -= 1;
        if self.pending == 0 {
            return Ok(());
        }
        self.progress = self.progress.wrapping_add(1);
        if self.progress < self.pending || !self.stable(next)? {
            return Ok(());
        }
        //406895..406b5e: forward30/10-degree then reverse30/10-degree.
        //The final reverse route marker is -direction (not -3*direction).
        for (phase, marker, sign) in [
            (0x2aaa, direction.wrapping_mul(2), direction),
            (0x38e3, direction.wrapping_mul(3), direction),
            (0x2aaa, direction.wrapping_mul(-2), direction.wrapping_neg()),
            (0x38e3, direction.wrapping_neg(), direction.wrapping_neg()),
        ] {
            self.route[self.depth] = Route {
                point: TerrainPoint::of(next),
                kind: marker as i16,
            };
            self.depth += 1;
            self.pending = 0;
            self.progress = 0;
            let vector = phase_vector(phase);
            let vx = fixed_mul(vector.y.wrapping_neg(), 0x48000).wrapping_mul(sign);
            let vy = fixed_mul(vector.x, 0x48000).wrapping_neg();
            self.jump(next, vx, vy, sign)?;
            self.pending = 0;
            self.progress = 0;
            self.depth -= 1;
        }
        Ok(())
    }
    fn jump(
        &mut self,
        start: GroundPosition,
        vx: i32,
        vy: i32,
        direction: i32,
    ) -> Result<(), H::Error> {
        let mut old = start;
        for tick in 1i32..=64 {
            let time = tick << 16;
            let gravity = fixed_mul(self.force, fixed_mul(time, time.wrapping_add(ONE))) / 2;
            let mut next = GroundPosition {
                x: start.x.wrapping_add(fixed_mul(vx, time)),
                y: start
                    .y
                    .wrapping_add(gravity.wrapping_add(fixed_mul(vy, time))),
            };
            let descent = next.y.wrapping_sub(old.y);
            if (next.x >> 16 != old.x >> 16 || next.y >> 16 != old.y >> 16)
                && self.host.blocked(next)?
            {
                return Ok(());
            }
            old = next;
            if !(ONE..8 * ONE).contains(&descent)
                || !self.host.blocked(GroundPosition {
                    y: next.y.wrapping_add(2 * ONE),
                    ..next
                })?
            {
                continue;
            }
            while !self.host.blocked(GroundPosition {
                y: next.y.wrapping_add(ONE),
                ..next
            })? {
                next.y = next.y.wrapping_add(ONE);
            }
            if self.visited[..self.visited_len].contains(&TerrainPoint::of(next))
                || self.mine_near(next)?
                || !self.stable(next)?
            {
                return Ok(());
            }
            self.walk(next, direction)?;
            self.walk(next, direction.wrapping_neg())?;
            return Ok(());
        }
        Ok(())
    }
}
