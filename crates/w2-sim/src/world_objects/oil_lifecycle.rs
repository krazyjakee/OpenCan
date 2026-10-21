//!40ae80 retained oil-drum suffix. No mine proximity, fuse or dud rule is
//!borrowed merely because both objects can have explosive consequences.
use crate::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OilDrumState {
    pub mode: u32,
    ///Raw134 wet/damage guard, not a synonym for body118 or mode8c.
    pub word_134: u32,
    pub damage: i32,
    pub threshold: i32,
    pub water_phase: i32,
}
impl Default for OilDrumState {
    fn default() -> Self {
        Self {
            mode: 0,
            word_134: 0,
            damage: 0,
            threshold: 50,
            water_phase: 0,
        }
    }
}
impl OilDrumState {
    ///426 keeps the complete signed wrapping accumulation. Only kind1 needs
    ///the threshold; other kinds request breakup immediately. The caller
    ///dispatches its actual common mode setter when this returns true.
    pub fn direct_hit(&mut self, kind: u32, amount: i32) -> bool {
        if self.word_134 != 0 {
            return false;
        }
        if kind != 1 {
            return true;
        }
        self.damage = self.damage.wrapping_add(amount);
        self.damage >= self.threshold
    }
    ///3fd first clears incoming payloadword5, then the common receiver adds
    ///body118/impulse. This predicate observes its resulting full118 word.
    pub const fn after_blast(self, body_damage: i32) -> bool {
        self.word_134 == 0 && body_damage != 0
    }
    pub const fn canonical_words(self) -> [u32; 5] {
        [
            self.mode,
            self.word_134,
            self.damage as u32,
            self.threshold as u32,
            self.water_phase as u32,
        ]
    }
}

pub trait OilDrumUpdateHost {
    type Error;
    fn position(&self) -> GroundPosition;
    fn wet_f4(&mut self) -> Result<bool, Self::Error>;
    fn physically_active_f0(&mut self) -> Result<bool, Self::Error>;
    fn refresh_rank_and_activity(&mut self, position: GroundPosition) -> Result<(), Self::Error>;
    fn draw_113c(&mut self) -> u32;
    fn water_effect(&mut self, position: GroundPosition, count: u32) -> Result<(), Self::Error>;
    fn set_query_mask(&mut self, mask: u32) -> Result<(), Self::Error>;
    fn breakup(&mut self, state: &mut OilDrumState) -> Result<(), Self::Error>;
    fn remove(&mut self) -> Result<(), Self::Error>;
}

///Runs after the one common physical prefix. Preserve BOTH virtualF4 reads:
///the original marks134 on the first read, before its later guarded mask write.
pub fn advance_oil_drum<H: OilDrumUpdateHost>(
    state: &mut OilDrumState,
    removal_y: i32,
    host: &mut H,
) -> Result<(), H::Error> {
    let saved = host.position();
    if host.wet_f4()? {
        state.word_134 = 1;
    }
    if host.physically_active_f0()? {
        host.refresh_rank_and_activity(saved)?;
    }
    if host.wet_f4()? {
        state.water_phase = state.water_phase.wrapping_add(0x4000);
        while state.water_phase >= 65536 {
            state.water_phase = state.water_phase.wrapping_sub(65536);
            let count = ((host.draw_113c() & 0x30000) >> 16) + 1;
            host.water_effect(saved, count)?;
        }
        if state.word_134 == 0 {
            host.set_query_mask(0x400000)?;
            state.word_134 = 1;
        }
    }
    if saved.y >> 16 >= removal_y {
        return host.remove();
    }
    if state.mode != 0 {
        host.breakup(state)?;
        host.remove()?;
    }
    Ok(())
}
