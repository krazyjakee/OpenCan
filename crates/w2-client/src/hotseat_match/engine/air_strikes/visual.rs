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
}

impl StrikeRenderCache {
    pub fn retain_live(&mut self, mut live: impl FnMut(u64) -> bool) {
        self.phases.retain(|(key, _)| live(*key));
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
