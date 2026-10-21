use super::GroundPosition;
use crate::fixed_word::fixed_mul;

/// Original descriptor6c/70/74/78/7c/c0. Spacing is intentionally raw:433150's
/// zero-sprite branch does not shift its index*spacing term to16.16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarrierProfile {
    pub sprite: u32,
    pub count: i32,
    pub spacing: i32,
    pub horizontal_percent: i32,
    pub constructor_cue: u32,
    pub fixed_radius: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarrierState {
    pub phase: u32,
    pub entered: bool,
    pub position: GroundPosition,
    pub radius: i32,
    pub remaining: i32,
    pub parent: [u32; 11],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarrierVisit {
    Retain,
    Retire,
}

/// All methods run on the same ordered match visit. emit_payload must finish
/// allocation, placement and synchronous constructor effects before returning;
/// allocation refusal is Ok(()), not a request to retry this ordinal later.
pub trait CarrierHost {
    type Error;
    fn emit_payload(
        &mut self,
        parent: [u32; 11],
        position: GroundPosition,
        horizontal_percent: i32,
    ) -> Result<(), Self::Error>;
    fn cue(
        &mut self,
        effect: u32,
        kind: u32,
        scale: u32,
        frequency: u32,
        trailing: u32,
    ) -> Result<(), Self::Error>;
    fn focus(&mut self, kind: u32, position: GroundPosition) -> Result<(), Self::Error>;
    fn activity(&mut self) -> Result<(), Self::Error>;
}

impl CarrierState {
    pub fn new(profile: CarrierProfile, parent: [u32; 11]) -> Self {
        let floor = (profile.spacing.wrapping_mul(4) / 3).wrapping_shl(16);
        let radius = if profile.fixed_radius {
            floor
        } else {
            let y = parent[7] as i32;
            let integral_y = y & !0xffff;
            let divisor = if integral_y < 232 << 16 {
                100
            } else if integral_y < 464 << 16 {
                145
            } else {
                180
            };
            let speed = profile.horizontal_percent.wrapping_shl(16) / divisor;
            fixed_mul(y.wrapping_add(208 << 16), speed).max(floor)
        };
        Self {
            phase: 0,
            entered: false,
            position: GroundPosition::new(
                (parent[6] as i32).wrapping_sub((parent[4] as i32).wrapping_shl(10)),
                -208 << 16,
            ),
            radius,
            remaining: profile.count,
            parent,
        }
    }

    /// Call once after actual registration. A zero-sprite carrier emits all
    /// payload attempts immediately and retires, including count<=0. The
    /// constructor's activity mark occurs BEFORE these synchronous attempts.
    pub fn construct<H: CarrierHost>(
        &mut self,
        profile: CarrierProfile,
        host: &mut H,
    ) -> Result<CarrierVisit, H::Error> {
        if profile.constructor_cue != 0 {
            host.cue(profile.constructor_cue, 5, 0x10000, 0x10000, 0)?;
        }
        host.activity()?;
        if profile.sprite != 0 {
            return Ok(CarrierVisit::Retain);
        }
        let half = profile.count.wrapping_mul(profile.spacing) / 2;
        let mut index = 0_i32;
        while index < self.remaining {
            self.position.x = (self.parent[6] as i32)
                .wrapping_add(index.wrapping_mul(profile.spacing))
                .wrapping_sub(half);
            index = index.wrapping_add(1);
            host.emit_payload(self.parent, self.position, profile.horizontal_percent)?;
        }
        Ok(CarrierVisit::Retire)
    }

    /// Exactly one3ea task visit. No elapsed-time accumulator, render-rate
    /// multiplier or RNG. The final movement/phase/activity tail still runs
    /// on the retirement visit, before the match removes this task.
    pub fn advance<H: CarrierHost>(
        &mut self,
        profile: CarrierProfile,
        host: &mut H,
    ) -> Result<CarrierVisit, H::Error> {
        if !self.entered {
            let distance = self
                .position
                .x
                .wrapping_sub(self.parent[6] as i32)
                .wrapping_abs();
            if distance <= self.radius {
                self.entered = true;
            }
            host.focus(7, self.position)?;
        }
        let direction = self.parent[4] as i32;
        let mut visit = CarrierVisit::Retain;
        if self.entered {
            if self.remaining > 0 {
                host.emit_payload(self.parent, self.position, profile.horizontal_percent)?;
                self.remaining = self.remaining.wrapping_sub(1);
            } else if (direction < 0 && self.position.x < -1024 << 16)
                || (direction > 0 && self.position.x > 2944 << 16)
            {
                visit = CarrierVisit::Retire;
            }
        }
        self.position.x = self
            .position
            .x
            .wrapping_add(direction.wrapping_mul(profile.spacing));
        self.phase = self.phase.wrapping_add(0x4000);
        host.activity()?;
        Ok(visit)
    }

    /// Original3eb45ce80 six-word draw. Consumers may suppress presentation,
    /// but must retain this order/resource/phase without changing task visits.
    pub const fn draw_words(&self, profile: CarrierProfile) -> [u32; 6] {
        [
            0x40000,
            self.position.x as u32,
            self.position.y as u32,
            0,
            profile.sprite
                | if (self.parent[4] as i32) > 0 {
                    0x40000
                } else {
                    0
                },
            self.phase,
        ]
    }

    /// Fixed canonical order for the existing match encoder; no host handles.
    pub const fn canonical_words(&self) -> [u32; 17] {
        [
            self.phase,
            self.entered as u32,
            self.position.x as u32,
            self.position.y as u32,
            self.radius as u32,
            self.remaining as u32,
            self.parent[0],
            self.parent[1],
            self.parent[2],
            self.parent[3],
            self.parent[4],
            self.parent[5],
            self.parent[6],
            self.parent[7],
            self.parent[8],
            self.parent[9],
            self.parent[10],
        ]
    }
}
