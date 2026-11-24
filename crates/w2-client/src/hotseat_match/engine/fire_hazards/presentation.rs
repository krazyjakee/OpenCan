//! Normal-match presentation choices; the simulation never reads this value.
use w2_sim::fire_hazards::FlameState;
use w2_ui as ui;

/// Local viewport preferences. Default retains ordinary animated fire. These
/// do not create a GAME setting, change its seed, or own general profile IO.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::hotseat_match) struct FirePresentation {
    pub reduced_motion: bool,
    pub reduced_effects: bool,
}

impl FirePresentation {
    const STORAGE_KEY: &'static str = "w2-normal-fire-presentation";

    /// Session-local UI state uses the existing w2-ui context. No new desktop
    /// constructor field or generic profile/IO ownership is required.
    pub fn load(ctx: &ui::Context) -> Self {
        ctx.data(|data| data.get_temp::<Self>(ui::Id::new(Self::STORAGE_KEY)))
            .unwrap_or_default()
    }

    pub fn store(self, ctx: &ui::Context) {
        ctx.data_mut(|data| data.insert_temp(ui::Id::new(Self::STORAGE_KEY), self));
    }

    /// The actual normal-view draw calls this and consumes its returned value
    /// for flame packets and optional spark admission in the same frame.
    pub fn for_ui(ui: &mut ui::Ui) -> Self {
        let mut value = Self::load(ui.ctx());
        value.controls(ui);
        value.store(ui.ctx());
        value
    }

    /// Adopt in the actual normal viewport beside its presentation controls.
    /// Stable IDs are additive; existing game/controller IDs remain the owner’s.
    pub fn controls(&mut self, ui: &mut ui::Ui) {
        ui.push_id("normal-fire-presentation", |ui| {
            let motion = ui
                .checkbox(&mut self.reduced_motion, "Reduce fire animation")
                .on_hover_text(
                    "Keep live flames visible with steady sprites; omit decorative moving sparks.",
                );
            if motion.gained_focus()
                || (motion.has_focus() && !ui.clip_rect().contains_rect(motion.rect))
            {
                motion.scroll_to_me(Some(ui::Align::Center));
            }
            let effects = ui
                .checkbox(&mut self.reduced_effects, "Reduce fire effects")
                .on_hover_text(
                    "Hide decorative fire sparks; live hazards and damage stay visible.",
                );
            if effects.gained_focus()
                || (effects.has_focus() && !ui.clip_rect().contains_rect(effects.rect))
            {
                effects.scroll_to_me(Some(ui::Align::Center));
            }
        });
    }

    /// Always retain the live hazard's true world position, strength resource
    /// and original order. Only animation and presentation jitter are reduced.
    /// Original phase/offset updates and their draws have already happened in
    /// the authoritative visit; no presentation preference is passed to it.
    pub fn flame_packet(self, state: &FlameState) -> [i32; 6] {
        let mut packet = state.presentation_words();
        if self.reduced_motion {
            packet[1] = state.position.x;
            packet[2] = state.position.y;
            packet[5] = 0;
        }
        packet
    }

    /// Draw admission only, AFTER retained construction and every required
    ///113c/30c8 draw. Never use this to skip a spark's shared-registry visit.
    pub fn admit_decorative_particle(self) -> bool {
        !self.reduced_effects && !self.reduced_motion
    }
}
