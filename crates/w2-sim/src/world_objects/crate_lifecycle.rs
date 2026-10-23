//!458d40 lifecycle after the common physical visit. Collision, health and
//!registry membership remain the enclosing match transaction's services.
use super::CrateContents;
use crate::{ground_step::GroundPosition, hotseat_match::BallisticBody};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrateState {
    ///The four-word4580f0 input remains independent of moving body CC/D0.
    pub requested_position: GroundPosition,
    pub contents: CrateContents,
    pub mode: u32,
    pub word_134: u32,
    pub water_phase: i32,
    pub opening: i32,
    pub animation_phase: i32,
}
impl CrateState {
    ///458af0 -> virtualA0 ->40a770 writes raw bodyA0. This is the SAME
    ///motion force coefficient used by the physical prefix, not friction,
    ///impulse94 or an extra family velocity multiplication. The enclosing
    ///transaction stages the returned45c000 arguments before committing.
    pub fn enter_mode(&mut self, body: &mut BallisticBody, mode: u32) -> Option<[u32; 5]> {
        body.motion.force_a0 = match mode {
            0x64 => 0,
            0x65 => 0xe8f5,
            _ => 65536,
        };
        let cue = if mode == 0x64 {
            self.opening = 0;
            Some([0x23, 2, 65536, 65536, 0])
        } else {
            if (0x65..=0x68).contains(&mode) {
                self.animation_phase = 0;
            }
            None
        };
        self.mode = mode;
        cue
    }
    ///458d40/3fa at4590e5: only a crate still opening64 or descending65
    ///writes bodyB8 through virtual90, then enters68's full force. The
    ///returned flag reports a dropped parachute, never a mode-entry cue.
    pub fn release_parachute(&mut self, body: &mut BallisticBody) -> bool {
        if !matches!(self.mode, 0x64 | 0x65) {
            return false;
        }
        body.motion.contact_b8 = 0x3333;
        let _ = self.enter_mode(body, 0x68);
        true
    }
    ///The enclosing constructor must run458af0's mode-entry effects and the
    ///optional falling sound before registering the completed object.
    pub const fn initialized(
        position: GroundPosition,
        contents: CrateContents,
        forced: bool,
    ) -> Self {
        Self {
            requested_position: position,
            contents,
            mode: if position.y <= -100 * 65536 && !forced {
                0x65
            } else {
                0x64
            },
            word_134: 0,
            water_phase: 0,
            opening: 0,
            animation_phase: 0,
        }
    }
    pub const fn falling_sound(self, forced: bool) -> bool {
        self.requested_position.y <= -100 * 65536 && !forced
    }
    ///Original3ed changes a full signed word, not a normalized animation phase.
    pub fn advance_animation(&mut self) {
        let step = match self.mode {
            0x65 | 0x66 => 0x51e,
            0x68 => 0xa3d,
            _ => return,
        };
        self.animation_phase = self.animation_phase.wrapping_add(step);
    }
    ///The common registry encodes identity/body/order separately. Every
    ///retained family input and mutable lifecycle word participates here.
    pub const fn canonical_words(self) -> [u32; 9] {
        [
            self.requested_position.x as u32,
            self.requested_position.y as u32,
            self.contents.selector as u32,
            self.contents.quantity,
            self.mode,
            self.word_134,
            self.water_phase as u32,
            self.opening as u32,
            self.animation_phase as u32,
        ]
    }
}

///The normal implementation borrows the SAME physical registry and services.
///Mode-entry and breakup are actual458af0/458680 consumers, not callbacks
///permitted to approximate them with ordinary projectile fuse/blast behavior.
pub trait CrateUpdateHost {
    type Error;
    fn position(&self) -> GroundPosition;
    fn physically_active_f0(&mut self) -> Result<bool, Self::Error>;
    fn refresh_rank_and_activity(&mut self, position: GroundPosition) -> Result<(), Self::Error>;
    fn wet_f4(&mut self) -> Result<bool, Self::Error>;
    fn enter_mode(&mut self, state: &mut CrateState, mode: u32) -> Result<(), Self::Error>;
    fn probe_f8(&mut self, position: GroundPosition) -> Result<bool, Self::Error>;
    fn draw_113c(&mut self) -> u32;
    fn water_effect(&mut self, position: GroundPosition, count: u32) -> Result<(), Self::Error>;
    fn breakup(&mut self, state: &mut CrateState) -> Result<(), Self::Error>;
    fn remove(&mut self) -> Result<(), Self::Error>;
}

///Run after413e50's physical prefix, preserving rank -> wet -> breakup ->
///boundary -> state chronology. A surrounding staged tick owns rollback.
pub fn advance_crate<H: CrateUpdateHost>(
    state: &mut CrateState,
    removal_y: i32,
    host: &mut H,
) -> Result<(), H::Error> {
    let saved = host.position();
    if host.physically_active_f0()? {
        host.refresh_rank_and_activity(saved)?;
    }
    if host.wet_f4()? && state.mode != 0x66 {
        host.enter_mode(state, 0x66)?;
    }
    if state.mode == 0x67 {
        host.breakup(state)?;
        return host.remove();
    }
    if saved.y >> 16 >= removal_y {
        return host.remove();
    }
    match state.mode {
        0x64 => {
            state.opening = state.opening.wrapping_add(0x51e);
            if (state.opening as u32 & 0xffff0000) as i32 >= 65536 {
                let hit = probe_down(host, 180)?;
                host.enter_mode(state, if hit { 0x68 } else { 0x65 })?;
            }
        }
        0x65 => {
            if probe_down(host, 100)? {
                host.enter_mode(state, 0x68)?;
            }
        }
        0x66 => {
            state.water_phase = state.water_phase.wrapping_add(0x4000);
            while state.water_phase >= 65536 {
                state.water_phase = state.water_phase.wrapping_sub(65536);
                //The crate takes LOW two bits; Oil40ae80 takes bits16..17.
                let count = (host.draw_113c() & 3) + 1;
                host.water_effect(saved, count)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn probe_down<H: CrateUpdateHost>(host: &mut H, limit: i32) -> Result<bool, H::Error> {
    let position = host.position();
    let mut offset = 0;
    while offset < limit {
        if host.probe_f8(GroundPosition::new(
            position.x,
            position.y.wrapping_add(offset << 16),
        ))? {
            return Ok(true);
        }
        offset += 16;
    }
    Ok(false)
}
