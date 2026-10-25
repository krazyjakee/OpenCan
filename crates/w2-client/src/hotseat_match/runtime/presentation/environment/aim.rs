//! Presentation shadow of the worm's aim words 23c/240/244 for ordinary
//! weapons (#184).
//!
//! The original keeps these three words on the worm actor:
//!
//! - **23c, aim style.** 422ae0 (weapon selection) and 420580 (entry to mode
//!   69) clear it. The mode switch 4194f0 calls 420060 only when entering aim
//!   mode 67, passing the previous mode. Unless that was 6b, it clears 240 and
//!   then sets 23c from the selected descriptor: class(+64) 1 gives 1; class 4
//!   gives 1 for kind(+68) 2, 5 or b, and 2 for kind 4; anything else gives 0.
//!   Entering charge mode 68 (420530) touches neither word.
//! - **240, crosshair extension**, and **244, the smoothed aim angle.** The
//!   actor visit 424330 advances both once per committed work tick while 23c
//!   is nonzero and a weapon is selected (168):
//!   `240 = 240*0.cccc + 1.0*0.3333` and `244 = 220*0.3333 + 244*0.cccc`.
//!
//! 4247e0 then draws the team crosshair at 80 × 240 along 244, and the charge
//! dots while charging. The port's canonical owner already maintains these
//! words where a family needs them (the rope, for example), and those words
//! stay authoritative. For every other weapon this shadow supplies them
//! outside the canonical projection, so commands, charge, canonical state and
//! replays are unchanged.
use crate::hotseat_match::MatchCore;
use w2_sim::fixed_word::fixed_mul;

const SLOTS: usize = 48;
const AIM_MODE: u32 = 0x67;
const CHARGE_MODE: u32 = 0x68;
/// 420580's entry clears 23c.
const FIREARM_ENTRY_MODE: u32 = 0x69;
/// The melee factory replaces 420580's 69 with these actor modes (Fire Punch
/// 6c, Kamikaze 6d) within the same action, so the shadow sees only the
/// replacement, after 23c was already cleared (#70).
const MELEE_ACTOR_MODES: [u32; 2] = [0x6c, 0x6d];
/// 420060 returns before its resets when entered from this mode.
const UNRESET_PREVIOUS: u32 = 0x6b;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SlotAim {
    mode: Option<u32>,
    weapon: Option<usize>,
    style: i32,
    extension: i32,
    aim: Option<i32>,
}

/// The aim words one frame draws for one actor slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct AimWords {
    pub style: i32,
    pub extension: i32,
    pub aim: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct AimShadow {
    slots: [SlotAim; SLOTS],
    /// #101 comfort: draw the crosshair settled, without slide or glide.
    reduced_motion: bool,
}

impl Default for AimShadow {
    fn default() -> Self {
        Self {
            slots: [SlotAim::default(); SLOTS],
            reduced_motion: false,
        }
    }
}

/// 420060's 23c from the selected descriptor discriminators.
pub(in crate::hotseat_match) fn aim_style(class: u32, kind: u32) -> i32 {
    match (class, kind) {
        (1, _) => 1,
        (4, 2 | 5 | 0xb) => 1,
        (4, 4) => 2,
        _ => 0,
    }
}

/// 424330's two fixed-point approaches, each multiply flooring before the sum.
fn approach(extension: i32, aim: i32, aim_220: i32) -> (i32, i32) {
    (
        fixed_mul(extension, 0xcccc).wrapping_add(fixed_mul(0x10000, 0x3333)),
        fixed_mul(aim_220, 0x3333).wrapping_add(fixed_mul(aim, 0xcccc)),
    )
}

impl AimShadow {
    /// One committed work visit (3ea), after the tick's mode changes.
    pub(in crate::hotseat_match) fn work_visit(&mut self, core: &MatchCore) {
        let controls = &core.controls;
        for (slot, state) in self.slots.iter_mut().enumerate() {
            let Some(actor) = core.movement().actors().get(slot).and_then(Option::as_ref) else {
                *state = SlotAim::default();
                continue;
            };
            let weapon =
                controls.selection_present[slot].then_some(controls.selected_weapons[slot]);
            let mode = actor.words().body.contact.landing.entry.word_8c;
            // 422ae0: a new selection clears 23c until the next mode entry.
            // Picked while already aiming, 422c04 re-enters67 through aim_pose
            // (not for rope, Bungee or Parachute), and that entry sets 23c.
            let mut reentered = false;
            if weapon != state.weapon {
                state.weapon = weapon;
                state.style = 0;
                reentered = mode == AIM_MODE
                    && state.mode == Some(AIM_MODE)
                    && weapon
                        .and_then(|index| core.configuration.weapons.get(index))
                        .is_some_and(|entry| {
                            entry.rope.is_none() && !matches!(entry.id.value(), 30 | 31)
                        });
            }
            let previous = state.mode.replace(mode);
            if previous != Some(mode) || reentered {
                // Charging from any other mode first enters 67 inside the same
                // action (aim_pose), so that entry is applied as well.
                let enters_aim =
                    mode == AIM_MODE || (mode == CHARGE_MODE && previous != Some(AIM_MODE));
                if enters_aim && previous != Some(UNRESET_PREVIOUS) {
                    state.extension = 0;
                    state.style = weapon
                        .and_then(|index| core.configuration.weapons.get(index))
                        .map_or(0, |entry| {
                            let [class, kind, _] =
                                core.configuration.weapon_discriminators[entry.id.index()];
                            aim_style(class, kind)
                        });
                } else if mode == FIREARM_ENTRY_MODE || MELEE_ACTOR_MODES.contains(&mode) {
                    state.style = 0;
                }
            }
            let aim_220 = controls.shooting[slot].aim;
            let aim = state.aim.unwrap_or(aim_220);
            state.aim = Some(aim);
            if state.style != 0 && controls.animal_actor[slot].selected_168 != 0 {
                let (extension, aim) = approach(state.extension, aim, aim_220);
                state.extension = extension;
                state.aim = Some(aim);
            }
        }
    }

    /// The words 4247e0 reads for this slot. The canonical owner's 23c wins
    /// wherever a family maintains it; otherwise the shadow supplies them.
    pub(in crate::hotseat_match) fn words(&self, core: &MatchCore, slot: usize) -> AimWords {
        let rope = core.controls.rope[slot];
        if rope.word_23c != 0 {
            return AimWords {
                style: rope.word_23c,
                extension: rope.word_240 as i32,
                aim: core.controls.actor_draw[slot].aim_244,
            };
        }
        let state = self.slots.get(slot).copied().unwrap_or_default();
        let live = core.controls.shooting[slot].aim;
        if self.reduced_motion {
            // The same crosshair and dots, at their settled extension and the
            // live aim: no slide-out, spin or glide.
            return AimWords {
                style: state.style,
                extension: 0x10000,
                aim: live,
            };
        }
        AimWords {
            style: state.style,
            extension: state.extension,
            aim: state.aim.unwrap_or(live),
        }
    }

    pub(in crate::hotseat_match) fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }
}
