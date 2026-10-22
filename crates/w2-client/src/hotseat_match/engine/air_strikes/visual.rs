//! Readonly selected mode2/3 packet projection. No draw advances a task/RNG.
use super::StrikeVisual;
use w2_sim::air_strikes::StrikeSpriteState;
use w2_sim::hotseat_match::{BallisticBody, vector_phase};

fn selected_phase(
    visual: StrikeVisual,
    state: StrikeSpriteState,
    body: &BallisticBody,
) -> Result<i32, String> {
    Ok(match visual.sprite_kind {
        4..=6 => state.phase,
        //Actual436b98 table1 ->436a98 ->class9VT104/40a9b0 copies d4.
        1 => body.angular_phase,
        //Table2 ->436aae uses signed42c710(vx,-vy), retaining the seeded
        //phase for a stationary freshly constructed body. The normal
        //presentation owns any later last-shown orientation, not physics.
        2 => vector_phase(body.velocity.x, body.velocity.y.wrapping_neg())
            .map_or(state.phase, i32::from),
        _ => return Err("The selected strike sprite kind is unsupported.".to_owned()),
    })
}

fn packet_with_static(
    visual: StrikeVisual,
    body: &BallisticBody,
    order: u32,
    phase: i32,
    resolve_static: impl FnOnce(u32) -> Result<u32, String>,
) -> Result<[u32; 6], String> {
    let (resource, phase) = if body.wet_word != 0 || body.guard_ec != 0 {
        (resolve_static(visual.sprite)?, 0)
    } else {
        (visual.sprite, phase)
    };
    Ok([
        order,
        body.position.x as u32,
        body.position.y as u32,
        0,
        resource,
        phase as u32,
    ])
}

///436830 retains the last *drawn* direction when kind2 becomes stationary.
///This small viewport cache mirrors that presentation behavior without feeding
///a render-rate-dependent word into the task's canonical/physics state. Keys
///are the existing registry appearance sequences, never a second task registry.
#[derive(Default)]
pub(in crate::hotseat_match) struct StrikeRenderCache {
    phases: Vec<(u64, i32)>,
    /// Kind3 flap phases: appearance key, last accepted frame and phase.
    flaps: Vec<(u64, u32, i32)>,
}

impl StrikeRenderCache {
    pub fn retain_live(&mut self, mut live: impl FnMut(u64) -> bool) {
        self.phases.retain(|(key, _)| live(*key));
        self.flaps.retain(|(key, ..)| live(*key));
    }

    ///436ada (kind3, the Homing Pigeon). `(|vx| / 2) >> 16`, at most3, picks
    ///one of four consecutive frame rows; a leftward body is mirrored; and
    ///the flap phase gains `|vx| / 100 + 0xccc` on every visit. The phase is
    ///kept per appearance and advanced once per accepted frame, so the draw
    ///rate never changes it. Wet/EC bodies show the static row at phase0.
    #[allow(clippy::too_many_arguments)]
    pub fn render_flapping_words(
        &mut self,
        key: u64,
        visual: StrikeVisual,
        state: StrikeSpriteState,
        body: &BallisticBody,
        order: u32,
        frame: u32,
        resolve_static: impl FnOnce(u32) -> Result<u32, String>,
    ) -> Result<[u32; 6], String> {
        let speed = body.velocity.x.wrapping_abs();
        let step = |phase: i32| (phase.wrapping_add(speed / 100).wrapping_add(0xccc)) & 0xffff;
        let phase = match self.flaps.iter_mut().find(|(id, ..)| *id == key) {
            Some((_, last, phase)) => {
                // Bounded so a replay rewind cannot spin; the phase is cosmetic.
                for _ in 0..frame.wrapping_sub(*last).min(64) {
                    *phase = step(*phase);
                }
                *last = frame;
                *phase
            }
            None => {
                let phase = step(state.phase);
                self.flaps.push((key, frame, phase));
                phase
            }
        };
        let row = ((speed / 2) >> 16).clamp(0, 3) as u32;
        let visual = StrikeVisual {
            sprite: visual.sprite + row,
            ..visual
        };
        let mut words = packet_with_static(visual, body, order, phase, resolve_static)?;
        if body.velocity.x < 0 {
            words[4] |= 0x40000;
        }
        Ok(words)
    }

    pub fn render_words(
        &mut self,
        key: u64,
        visual: StrikeVisual,
        state: StrikeSpriteState,
        body: &BallisticBody,
        order: u32,
    ) -> Result<[u32; 6], String> {
        self.render_words_with_static(
            key,
            visual,
            state,
            body,
            order,
            super::resources::static_resource,
        )
    }

    pub fn render_words_with_static(
        &mut self,
        key: u64,
        visual: StrikeVisual,
        mut state: StrikeSpriteState,
        body: &BallisticBody,
        order: u32,
        resolve_static: impl FnOnce(u32) -> Result<u32, String>,
    ) -> Result<[u32; 6], String> {
        if visual.sprite_kind == 2
            && body.velocity.x == 0
            && body.velocity.y == 0
            && let Some((_, phase)) = self.phases.iter().find(|(id, _)| *id == key)
        {
            state.phase = *phase;
        }
        //The original computes/stores the dry direction BEFORE the wet/EC
        //display override, so a temporary static sprite does not erase it.
        let phase = selected_phase(visual, state, body)?;
        let words = packet_with_static(visual, body, order, phase, resolve_static)?;
        if let Some((_, stored)) = self.phases.iter_mut().find(|(id, _)| *id == key) {
            *stored = phase;
        } else {
            self.phases.push((key, phase));
        }
        Ok(words)
    }
}
