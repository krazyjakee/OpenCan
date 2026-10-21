//! Bounded retained scene instances initialized by cached `45af30`.
//! This random state belongs to the visual entity, not any gameplay stream.

use w2_sim::fixed_word::fixed_mul;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SceneRandom(u32);

impl Default for SceneRandom {
    fn default() -> Self {
        Self(0x8765_4321)
    }
}

impl SceneRandom {
    pub(super) fn next_word(&mut self) -> u32 {
        let value = self.0;
        self.0 = value.wrapping_mul(0x19660d).wrapping_add(0x3c6ef35f);
        value
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DetailInstance {
    /// The seven retained words at scene144..15c. Draw uses words0/1 for
    /// position and word5 for resource6 phase. The updater owns their changes.
    pub(super) words: [i32; 7],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SceneEmission {
    ///Exact45b1b0->45c120 arguments: X,Y,zero,zero,kind. These are caller
    ///words, not an invented lifetime, frame, velocity or particle owner.
    pub(super) words: [i32; 5],
}

///The cached base-event caller consumes these two PRIVATE words on visits
///0,8,16,... BEFORE45b050, even at low detail. Constructor45a700 supplies
///scene width1920; the X modulus is therefore1920+512, not world bounds.
///The caller admits this chronology only with a supplied checked GAME detail
///profile; its display override is not the original optional-updater control.
pub(super) fn begin_emission(
    random: &mut SceneRandom,
    base_visits: u32,
    removal_y: i32,
) -> Option<SceneEmission> {
    if base_visits & 7 != 0 {
        return None;
    }
    let x = ((random.next_word() & 0xffff) % (1920 + 512)) as i32 - 256;
    let kind = (random.next_word() & 3) as i32 + 1;
    Some(SceneEmission {
        words: [x.wrapping_shl(16), removal_y.wrapping_shl(16), 0, 0, kind],
    })
}

pub(super) fn initialize(
    random: &mut SceneRandom,
    bordered: bool,
    left: i32,
    right: i32,
    waterline: i32,
) -> Result<Vec<DetailInstance>, String> {
    let count = if bordered { 66 } else { 200 };
    let height = waterline
        .checked_add(256)
        .filter(|height| *height > 0)
        .ok_or("The scene detail water extent is unavailable.")?;
    if right <= left || right.wrapping_sub(left) <= 0 {
        return Err("The scene detail horizontal extent is unavailable.".to_owned());
    }
    let width = right.wrapping_sub(left) >> 16;
    let mut result = Vec::new();
    result
        .try_reserve_exact(count as usize)
        .map_err(|_| "The bounded scene detail cache could not be allocated.".to_owned())?;
    // All output and the private seed are prepared together. Invalid extents
    // or allocation failure cannot partially replace the retained visual seed.
    let mut staged_random = *random;
    for ordinal in 0..count {
        let x = (width.wrapping_mul(ordinal) / count)
            .wrapping_mul(65536)
            .wrapping_add(left & !0xffff);
        let y = ((staged_random.next_word() & 0xfff) as i32 % height - 256).wrapping_mul(65536);
        let tail = (staged_random.next_word() & 0xffff) / 200 + 0x106;
        result.push(DetailInstance {
            words: [x, y, 0, 0, (ordinal % 3 + 1) * 65536 / 3, 0, tail as i32],
        });
    }
    *random = staged_random;
    Ok(result)
}

///Exact `45b050` visit, enabled only by detail>3 at the caller. Each retained
///instance consumes two private words after its position visit and before the
///damping/wrap/phase suffix. A single wrap is intentional, not a modulo loop.
pub(super) fn advance(
    instances: &mut [DetailInstance],
    random: &mut SceneRandom,
    current_wind: i32,
    left: i32,
    right: i32,
    waterline: i32,
) {
    for instance in instances {
        let words = &mut instance.words;
        words[0] = words[0].wrapping_add(fixed_mul(words[2], words[4]));
        words[1] = words[1].wrapping_add(words[3]);
        words[2] = words[2].wrapping_add(current_wind.wrapping_mul(10));
        words[3] = words[3].wrapping_add(words[6].wrapping_mul(50));
        words[2] = words[2].wrapping_add((random.next_word() & 0xffff) as i32 - 0x8000);
        words[3] = words[3].wrapping_add((random.next_word() & 0xffff) as i32 - 0x8000);
        words[2] = fixed_mul(words[2], 0xcccc);
        words[3] = fixed_mul(words[3], 0xcccc);
        if waterline <= words[1] >> 16 {
            words[1] = -256 << 16;
        }
        if words[0] < left {
            words[0] = words[0].wrapping_add(right.wrapping_sub(left));
        }
        if words[0] > right {
            words[0] = words[0].wrapping_add(left.wrapping_sub(right));
        }
        words[5] = words[5].wrapping_add(words[6]);
    }
}
