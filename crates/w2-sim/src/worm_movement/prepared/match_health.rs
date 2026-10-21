//! The existing419f60 receiver shared by match events and entity death entry.

use super::{MovementHealthRequest, MovementPreparedError, PreparedControl, PreparedControlError};
use crate::worm_damage::{WormDamageWords, worm_damage};

impl PreparedControl {
    /// Stage the actual health/request owner. Used by the event services and
    /// original83 principal entry, without a second mutable roster or timer.
    pub fn apply_match_damage(
        &mut self,
        amount: i32,
        force: u32,
    ) -> Result<i32, PreparedControlError> {
        let mut actor = *self;
        let health = actor
            .health
            .as_mut()
            .ok_or_else(|| PreparedControlError::unsupported("match health binding"))?;
        let entry = actor.movement.words.body.contact.landing.entry;
        let outcome = worm_damage(
            WormDamageWords {
                current_word: health.current,
                pending_word: health.pending,
                word_178: health.word_178,
                word_17c: health.word_17c,
                identity_134: entry.word_134,
                identity_138: entry.word_138,
                mode_8c: entry.word_8c,
            },
            health.context_1150,
            amount,
            force,
        );
        if let Some(notification) = outcome.notification {
            let target = actor
                .health_requests
                .iter_mut()
                .find(|row| row.is_none())
                .ok_or_else(|| PreparedControlError::from(MovementPreparedError::RequestsFull))?;
            *target = Some(MovementHealthRequest {
                request_index: actor.movement.request_count as u32,
                notification,
            });
            actor.movement.emit(
                crate::worm_damage::DAMAGE_EVENT_TAG,
                [entry.word_134, entry.word_138, outcome.removed as u32],
            )?;
        }
        health.current = outcome.words.current_word;
        health.pending = outcome.words.pending_word;
        health.word_178 = outcome.words.word_178;
        health.word_17c = outcome.words.word_17c;
        *self = actor;
        Ok(outcome.removed)
    }
}
