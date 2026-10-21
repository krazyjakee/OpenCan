use crate::motion_step::MotionVelocity;

///Actual common inputs in1c4/1c8/1cc/1d0 order; nonzero means held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HangInputs(pub [u32; 4]);
impl HangInputs {
    pub fn normalized(mut self) -> Self {
        if self.0[0] != 0 && self.0[1] != 0 {
            self.0[0] = 0;
            self.0[1] = 0;
        }
        if self.0[2] != 0 && self.0[3] != 0 {
            self.0[2] = 0;
            self.0[3] = 0;
        }
        self
    }
}

///Borrow the SAME body's impulse, raw inputs and104 attachment services.
///D0/D4 are constraint operations, never bodyY. The caller's existing outer
///transaction retains all these operations together on an error.
pub trait HangSteeringWorld {
    type Error;
    fn velocity_60(&mut self) -> Result<MotionVelocity, Self::Error>;
    fn mode(&self) -> Result<u32, Self::Error>;
    fn inputs(&self) -> Result<HangInputs, Self::Error>;
    fn write_inputs(&mut self, inputs: HangInputs) -> Result<(), Self::Error>;
    fn impulse_114(&mut self, x: i32, y: i32, third: u32) -> Result<(), Self::Error>;
    fn word_2ac(&mut self, value: u32) -> Result<(), Self::Error>;
    fn limit_234(&self) -> Result<i32, Self::Error>;
    fn value_d0(&mut self) -> Result<i32, Self::Error>;
    fn update_d4(&mut self, value: i32) -> Result<bool, Self::Error>;
    fn value_1d8(&self) -> Result<i32, Self::Error>;
    fn update_1d8(&mut self, value: i32) -> Result<(), Self::Error>;
}

///Complete41c710, shared by78/79. The two mode reads and repeated D0 read
///are deliberate: the prior immediate primitive is not replaced by a stale
///snapshot. The initial velocity read is present even though its outputs are
///unused. No force, constraint solver, random draw or physics tick is added.
pub fn steer_hang<W: HangSteeringWorld>(world: &mut W) -> Result<(), W::Error> {
    let _ = world.velocity_60()?;
    let horizontal = world.inputs()?.0;
    let direction = -i32::from(horizontal[2] != 0) + i32::from(horizontal[3] != 0);
    if direction != 0 {
        let rope = world.mode()? == 0x78;
        let x = direction.wrapping_shl(16) / if rope { 10 } else { 20 };
        let y = if rope {
            direction.wrapping_abs().wrapping_shl(16) / 10
        } else {
            0
        };
        world.impulse_114(x, y, 0)?;
        world.word_2ac(1)?;
    } else {
        world.word_2ac(0)?;
    }
    let mode = world.mode()?;
    let vertical = world.inputs()?.0;
    if mode == 0x78 {
        if vertical[0] != 0 {
            let value = world.value_d0()?.wrapping_sub(0x40000);
            let _ = world.update_d4(value)?;
        } else if vertical[1] != 0 {
            let value = world.value_d0()?;
            if value < world.limit_234()?.wrapping_shl(16) {
                let value = world.value_d0()?.wrapping_add(0x40000);
                let _ = world.update_d4(value)?;
            }
        }
    } else if vertical[0] != 0 {
        let value = world.value_1d8()?.wrapping_sub(0xccc);
        world.update_1d8(value)?;
    } else if vertical[1] != 0 {
        let value = world.value_1d8()?.wrapping_add(0xccc);
        world.update_1d8(value)?;
    }
    Ok(())
}

///41cd40's78/79 branch: normalize opposing raw pairs, call shared41c710,
///clear four flags once, return BEFORE the ordinary signed control timers.
pub fn control_hang<W: HangSteeringWorld>(world: &mut W) -> Result<bool, W::Error> {
    if !matches!(world.mode()?, 0x78 | 0x79) {
        return Ok(false);
    }
    let raw = world.inputs()?;
    let normalized = raw.normalized();
    if normalized != raw {
        world.write_inputs(normalized)?;
    }
    steer_hang(world)?;
    world.write_inputs(HangInputs::default())?;
    Ok(true)
}

#[cfg(test)]
mod tests;
