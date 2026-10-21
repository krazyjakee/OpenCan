//! Readonly mode4 projection from436830. The original3eb presentation writes
//! to3b8 become a derived packet; polling cannot mutate canonical state/RNG.
use super::AnimalSettings;
use w2_sim::animal_weapons::{AnimalPhase, AnimalState};
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::{BallisticBody, vector_phase};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum AnimalSpriteSelection {
    Animated(u32),
    ///The exact404130 caller is proved; its resource conversion is a shared
    ///graphics primitive. This source ID must not masquerade as its result.
    StaticOf(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct AnimalPresentation {
    pub sprite: AnimalSpriteSelection,
    pub phase: i32,
    pub position: GroundPosition,
    pub mirrored: bool,
}

impl AnimalPresentation {
    ///The existing renderer owns resolved static resources. Dry/flight output
    ///does not invoke this resolver. An unresolved static selection is an error,
    ///rather than a guessed resource ID or mutation of the committed body.
    pub fn render_words(
        self,
        resolve_static: impl FnOnce(u32) -> Result<u32, String>,
    ) -> Result<[i32; 6], String> {
        let resource = match self.sprite {
            AnimalSpriteSelection::Animated(resource) => resource,
            AnimalSpriteSelection::StaticOf(resource) => resolve_static(resource)?,
        };
        Ok([
            0,
            self.position.x,
            self.position.y,
            0,
            (resource | if self.mirrored { 0x40000 } else { 0 }) as i32,
            self.phase,
        ])
    }
}

///Committed mode4 primary only. The Salvation secondary and39 bouncing
///payload use the existing common mode3 renderer. Counter is actual shared268,
///not wall time, frame number, interpolation or an independent animation clock.
pub(in crate::hotseat_match) fn animal_presentation(
    settings: &AnimalSettings,
    state: &AnimalState,
    body: &BallisticBody,
    accepted_counter: u32,
) -> Result<AnimalPresentation, String> {
    //43694a tests wet BEFORE the flight branch and ground370 offset. Wet
    //animation uses signed division of the wrapped counter<<16 by50.
    if body.wet_word != 0 {
        return Ok(AnimalPresentation {
            sprite: AnimalSpriteSelection::StaticOf(settings.sprite),
            phase: (accepted_counter.wrapping_shl(16) as i32) / 50,
            position: body.position,
            mirrored: false,
        });
    }
    if state.phase == AnimalPhase::Flight {
        let resource = settings.flight_words[if (accepted_counter / 5) & 1 != 0 {
            0
        } else {
            1
        }];
        if resource == 0 {
            return Err("The committed flying animal has no checked flight sprite.".into());
        }
        // Original42c710 returns the normalized low16 phase as a positive
        // word, including the left half-circle. Do not sign-extend it.
        let phase = vector_phase(body.velocity.x, body.velocity.y.wrapping_neg())
            .map_or(state.animation_phase, i32::from);
        return Ok(AnimalPresentation {
            sprite: AnimalSpriteSelection::Animated(resource),
            phase,
            position: body.position,
            mirrored: false,
        });
    }
    //All six checked direct profiles retain kind6; other kind dispatches are
    //common projectile obligations and cannot silently use this family branch.
    if settings.sprite_kind != 6 {
        return Err("The animal animation kind is unsupported.".into());
    }
    let position = GroundPosition {
        x: body.position.x,
        y: body
            .position
            .y
            .wrapping_add(settings.mode4_words[8].wrapping_shl(16)),
    };
    Ok(AnimalPresentation {
        sprite: if body.guard_ec != 0 {
            AnimalSpriteSelection::StaticOf(settings.sprite)
        } else {
            AnimalSpriteSelection::Animated(settings.sprite)
        },
        phase: if body.guard_ec != 0 {
            0
        } else {
            state.animation_phase
        },
        position,
        mirrored: state.facing < 0,
    })
}
