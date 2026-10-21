use super::{TerrainToolId, TerrainToolProfileError};
use crate::movement_common::CommonControlWords;

fn quantize(aim: i32) -> i32 {
    (aim.wrapping_shl(7) >> 16).wrapping_mul(65536) / 128
}

fn torch_step(aim: i32) -> i32 {
    let step = (aim.wrapping_mul(6).wrapping_add(0x8000) >> 16).clamp(2, 4);
    step.wrapping_shl(16) / 6
}

impl TerrainToolId {
    ///420060 subkind11 clamps to three sixth-turn positions, followed by the
    ///same common512-unit quantization. Drill/Girder retain common input aim.
    pub fn prepared_aim(
        self,
        aim: i32,
        actor_selection: u32,
    ) -> Result<i32, TerrainToolProfileError> {
        if !(0..=0x10000).contains(&aim) {
            return Err(TerrainToolProfileError::Aim);
        }
        let mut result = if self == Self::BlowTorch {
            torch_step(aim)
        } else {
            aim
        };
        if actor_selection == 3 {
            result = result.clamp(0, 0xfc00);
        }
        Ok(quantize(result))
    }

    ///424460 uses the existing1a8/1ac repeat gates. Down has priority when its
    ///gate is zero; otherwise Up may run, including when both keys are held.
    ///The ordinary prefix, not this delegate, decrements those counters.
    pub fn adjust_aim(
        self,
        aim: i32,
        up: bool,
        down: bool,
        actor_selection: u32,
        common: &mut CommonControlWords,
    ) -> Result<i32, TerrainToolProfileError> {
        if !(0..=0x10000).contains(&aim) {
            return Err(TerrainToolProfileError::Aim);
        }
        if self != Self::BlowTorch {
            return Ok(aim);
        }
        let mut result = aim;
        if down && common.word_1ac == 0 {
            common.word_1ac = 16;
            result = result.wrapping_sub(0x2aaa);
        } else if up && common.word_1a8 == 0 {
            common.word_1a8 = 16;
            result = result.wrapping_add(0x3333);
        }
        result = torch_step(result);
        if actor_selection == 3 {
            result = result.clamp(0, 0xfc00);
        }
        Ok(quantize(result).clamp(0, 0x10000))
    }
}
