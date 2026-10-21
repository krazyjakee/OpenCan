//! Ordinary fast-fall chronology from 41d3c0 and 418f60. Health belongs to
//! explicit roster cells; damage requests remain owned observations.

use super::{MovementPreparedError, MovementPreparedServices};
use crate::motion_step::MotionVelocity;
use crate::movement_contact::{
    MovementContactContext, MovementContactOutcome, movement_contact_base,
};
use crate::random::{GameRandomStream, GameRandomStreams};
use crate::worm_damage::{
    WormDamageNotification, WormDamageWords, WormImpactWords, worm_impact_damage,
};
use crate::worm_movement::WormMovementWords;

/// Explicit current/pending roster cells and the raw ordinary impact state.
/// Identities and mode are always read from the sole authoritative actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementHealth {
    pub current: i32,
    pub pending: i32,
    pub word_178: u32,
    pub word_17c: u32,
    pub word_190: u32,
    pub word_1fc: i32,
    pub word_200: i32,
    pub context_1150: u32,
    pub context_1154: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovementHealthRequest {
    /// Position in the same actor's ordered movement request log.
    pub request_index: u32,
    pub notification: WormDamageNotification,
}

pub(super) fn fall_prefix(
    words: &mut WormMovementWords,
    health: &mut MovementHealth,
    services: &mut MovementPreparedServices<'_, '_>,
) -> Result<(), MovementPreparedError> {
    fall_prefix_inner(words, health, services, false)
}

pub(super) fn fall_prefix_for_tools(
    words: &mut WormMovementWords,
    health: &mut MovementHealth,
    services: &mut MovementPreparedServices<'_, '_>,
) -> Result<(), MovementPreparedError> {
    fall_prefix_inner(words, health, services, true)
}

fn fall_prefix_inner(
    words: &mut WormMovementWords,
    health: &mut MovementHealth,
    services: &mut MovementPreparedServices<'_, '_>,
    tools_installed: bool,
) -> Result<(), MovementPreparedError> {
    // Ordinary profile has no descriptor/action ownership (13c=0), proving
    // 422470's guarded launch is a no-op. Never silently enter special mode7a.
    if words.control.word_13c != 0 && !tools_installed {
        return Err(MovementPreparedError::UnsupportedProfile(
            "active fall action",
        ));
    }
    if words.body.word_f8 != 0 {
        health.word_1fc = 0;
    } else {
        health.word_1fc = health.word_1fc.wrapping_add(health.word_200 / 4);
        while health.word_1fc >= 0x10000 {
            health.word_1fc -= 0x10000;
            services.fall_effect(
                words.body.contact.landing.position,
                0x299,
                health.word_200,
                health.word_200 / 20,
            )?;
        }
        health.word_200 = if health.word_200 > 0x1999 {
            health.word_200 - 0x1999
        } else {
            0
        };
    }
    if health.word_190 != 0 {
        health.word_190 = health.word_190.wrapping_sub(1);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn fall_contact(
    words: &mut WormMovementWords,
    contact_velocity: &mut MotionVelocity,
    context: MovementContactContext,
    health: &mut MovementHealth,
    requests: &mut [Option<MovementHealthRequest>; 2],
    random: &mut GameRandomStreams,
    slot10: &mut impl crate::movement_contact::ContactedSlot10<MovementPreparedError>,
    services: &mut MovementPreparedServices<'_, '_>,
) -> Result<MovementContactOutcome, MovementPreparedError> {
    let saved = words.body.contact.landing;
    if !matches!(saved.entry.word_8c, 0x7c..=0x7e) || !matches!(context.raw_edge, 1..=4) {
        return Err(MovementPreparedError::UnsupportedProfile("fall contact"));
    }
    words.body.contact.landing.word_224 = 0;
    words.body.contact.landing.word_228 = 0;
    words.body.contact.landing.entry.word_22c = 0;
    let velocity = saved.velocity();
    let result = worm_impact_damage(
        WormImpactWords {
            word_200: health.word_200,
            word_214: words.control.word_214,
            word_218: words.control.word_218,
        },
        WormDamageWords {
            current_word: health.current,
            pending_word: health.pending,
            word_178: health.word_178,
            word_17c: health.word_17c,
            identity_134: saved.entry.word_134,
            identity_138: saved.entry.word_138,
            mode_8c: saved.entry.word_8c,
        },
        velocity,
        context.raw_edge,
        saved.entry.word_154,
        health.context_1150,
    )
    .map_err(|_| MovementPreparedError::UnsupportedProfile("impact mode"))?;
    health.word_200 = result.impact.word_200;
    words.control.word_214 = result.impact.word_214;
    words.control.word_218 = result.impact.word_218;
    if let Some(damage) = result.damage {
        health.current = damage.words.current_word;
        health.pending = damage.words.pending_word;
        health.word_178 = damage.words.word_178;
        if let Some(notification) = damage.notification {
            let slot = requests
                .iter_mut()
                .find(|slot| slot.is_none())
                .ok_or(MovementPreparedError::RequestsFull)?;
            *slot = Some(MovementHealthRequest {
                request_index: services.owner.request_count as u32,
                notification,
            });
            // Portable ordered marker, with the complete four-word payload
            // retained separately. No original uninitialized stack is copied.
            services.owner.emit(
                0x423,
                [
                    saved.entry.word_134,
                    saved.entry.word_138,
                    damage.removed as u32,
                ],
            )?;
        }
        services.fall_effect(
            saved.position,
            if health.context_1154 == 0 {
                0x297
            } else {
                0x298
            },
            0x10000,
            0x1999,
        )?;
    }
    if context.contacted_class == 18
        && (velocity.y / 20).wrapping_abs() > words.control.word_214
        && velocity.y >= 0x80000
    {
        words.body.contact.landing.entry.word_210 = 1;
        words.body.contact.landing.angular_velocity_e0 = 0;
        words.body.contact.landing.velocity_x = 0;
        words.body.contact.landing.entry.velocity_y = 0;
        services.enter_fall(words, 0x74, random)?;
        return Ok(MovementContactOutcome::Landed);
    }
    if velocity
        .x
        .wrapping_abs()
        .wrapping_add(velocity.y.wrapping_abs())
        > 0x30000
        && health.word_190 == 0
    {
        let cue = (random.next_u32(GameRandomStream::State1138) & 0xff) % 6 + 0x23;
        crate::movement_contact::MovementContactServices::ceiling_voice(services, words, cue)?;
        health.word_190 = 12;
    }
    let result = movement_contact_base(words, contact_velocity, context, random, slot10, services)
        .map_err(|error| match error {
            crate::movement_contact::MovementContactError::Base(
                crate::body_contact::BodyPositionError::Position(error),
            )
            | crate::movement_contact::MovementContactError::Contacted(error) => error,
            _ => MovementPreparedError::UnsupportedProfile("fall base response"),
        })?;
    if context.raw_edge != 1 {
        let mode = if words.body.contact.landing.velocity_x.wrapping_abs() >= 0x40000 {
            0x7d
        } else {
            0x7c
        };
        if words.body.contact.landing.entry.word_8c != mode {
            services.enter_fall(words, mode, random)?;
        }
    }
    crate::movement_contact::movement_contact_facing(words, context);
    Ok(result)
}
