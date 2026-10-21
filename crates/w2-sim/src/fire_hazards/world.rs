//! Borrowed services of the common live registry and terrain/actor owner.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FireCandidate {
    pub key: usize,
    pub category: u32,
    pub position: GroundPosition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FireHit {
    pub position: GroundPosition,
    pub impulse: MotionVelocity,
    pub damage: i32,
}

impl FireHit {
    pub const KIND: u32 = 1;
    pub const CATEGORY_MASK: u32 = 0x800600;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FireParticle {
    pub words: [i32; 7],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FireEffect {
    pub position: GroundPosition,
    ///45c000 queue arguments in source order. The common audio consumer owns
    /// their interpretation/admission; these are not sprite resource numbers.
    pub words: [u32; 5],
}

impl FireEffect {
    pub const fn burst(position: GroundPosition) -> Self {
        Self {
            position,
            words: [0x1b, 5, 0x10000, 0x10000, 0],
        }
    }
    pub const fn retirement(position: GroundPosition) -> Self {
        Self {
            position,
            words: [0x17, 1, 0x10000, 0x10000, 0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FireBlast {
    pub position: GroundPosition,
    pub effect_word: u32,
    pub impulse_percent: i32,
    pub power: i32,
    pub flags: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FireMaskTier {
    Strong,
    Medium,
    Weak,
    Faint,
}

impl FireMaskTier {
    pub const fn atlas_crop(self) -> [u16; 4] {
        match self {
            Self::Strong => [224, 0, 230, 6],
            Self::Medium => [224, 8, 229, 13],
            Self::Weak => [224, 16, 228, 20],
            Self::Faint => [224, 24, 227, 27],
        }
    }
    pub const fn atlas_origin(self) -> [i32; 2] {
        match self {
            Self::Strong => [227, 3],
            Self::Medium => [226, 10],
            Self::Weak => [226, 18],
            Self::Faint => [225, 25],
        }
    }
}

/// No family movement/damage/lifetime delegate is hidden behind this boundary.
/// All callbacks borrow the existing staged normal owner at the current live
/// visit. A contact or blast completes synchronously before the next draw.
pub trait FireWorld {
    type Error;
    fn random(&mut self, stream: GameRandomStream) -> u32;
    fn gravity(&self) -> i32;
    fn wind(&self) -> i32;
    ///417590 sample, used for support, sweep and child placement.
    fn ground_solid(&mut self, x: i32, y: i32) -> Result<bool, Self::Error>;
    ///4175b0 returns zero in the pinned original. The common selected host
    /// retains that constant result; water retirement uses retirement_line.
    fn retirement_solid(&mut self, x: i32, y: i32) -> Result<bool, Self::Error>;
    fn retirement_line(&self) -> i32;
    fn frame_counter(&self) -> i32;
    fn live_flames(&self) -> i32;
    fn candidate_count(&self) -> usize;
    fn candidate(&self, index: usize) -> Option<FireCandidate>;
    /// `current` keeps synchronous ignition/blast reentry connected to this
    /// live flame even while its registry slot is borrowed by the outer visit.
    fn contact(
        &mut self,
        current: &mut FlameState,
        key: usize,
        hit: FireHit,
    ) -> Result<(), Self::Error>;
    /// Actual successful insertion calls FlameState::construct NOW using the
    /// SAME random stream, then increments shared count/serial. False models
    /// allocation refusal without constructor draws. Children join live order.
    fn construct(&mut self, seed: FlameSeed) -> Result<bool, Self::Error>;
    fn blast(
        &mut self,
        current: Option<&mut FlameState>,
        blast: FireBlast,
    ) -> Result<(), Self::Error>;
    ///4171e0 with the selected prepared mask and integer world anchor. Apply
    /// immediately to the shared planes; never substitute a circular crater.
    fn stamp(&mut self, tier: FireMaskTier, x: i32, y: i32) -> Result<(), Self::Error>;
    fn activity(&mut self);
    ///45c3d0 attempts a retained FireSparkState in the SAME common registry if
    /// shared live-spark count<24. Never suppress this membership for reduced
    /// effects: each subsequent3ed consumes two shared30c8 draws. Only the
    /// eventual draw submission is optional. Constructor itself draws no RNG.
    fn particle(&mut self, particle: FireParticle);
    ///45c470 calls410ca0 directly, bypassing45c3d0's24-spark admission test.
    ///The normal owner overrides this to use the SAME allocator/live count
    ///without that helper quota; allocation refusal still retains the draw.
    ///The default preserves compatibility with borrowed fire-only fixtures.
    fn ring_particle(&mut self, particle: FireParticle) {
        self.particle(particle);
    }
    fn effect(&mut self, effect: FireEffect);
    fn position_notice(&mut self, source: u32, position: GroundPosition);
}
