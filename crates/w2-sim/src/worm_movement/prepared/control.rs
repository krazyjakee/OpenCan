//! Staged selected provider/common/principal/reconciliation actor consumer.
//! Complete 41d3c0 prefix/suffix and accepted-work scheduling remain separate.

use super::{MovementPreparedError, PreparedMovement};
use crate::control_reconcile::{ReconcileError, ReconcileWords, control_reconcile};
use crate::movement_common::{CommonControlError, CommonControlWords, worm_common_control};
use crate::provider_phase::{ProviderPhaseError, provider_phase_step};
use crate::session_encoding::{Encoder, EncodingError};
use crate::worm_movement::{
    CONTROL_PHASE_DELTA, MovementTerrain, WormMovementError, WormMovementWords,
    worm_movement_control_after_phase, worm_movement_event,
};
use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreparedControlError {
    EventsFull,
    UnsupportedEvent(u32),
    Movement(WormMovementError<MovementPreparedError>),
    Provider(ProviderPhaseError),
    Common(CommonControlError<MovementPreparedError>),
    Reconcile(ReconcileError<MovementPreparedError>),
    Physics(crate::dry_motion_update::DryMotionError<MovementPreparedError>),
    UnavailableContact(u32),
}
impl From<MovementPreparedError> for PreparedControlError {
    fn from(error: MovementPreparedError) -> Self {
        Self::Movement(WormMovementError::Service(error))
    }
}
impl PreparedControlError {
    pub(crate) fn unsupported(name: &'static str) -> Self {
        MovementPreparedError::UnsupportedProfile(name).into()
    }
}
impl fmt::Display for PreparedControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventsFull => f.write_str("prepared control input capacity exceeded"),
            Self::UnsupportedEvent(tag) => write!(f, "unavailable prepared control input {tag:#x}"),
            Self::Movement(e) => e.fmt(f),
            Self::Provider(e) => e.fmt(f),
            Self::Common(e) => e.fmt(f),
            Self::Reconcile(e) => e.fmt(f),
            Self::Physics(e) => e.fmt(f),
            Self::UnavailableContact(edge) => {
                write!(f, "unavailable prepared contact edge {edge:#x}")
            }
        }
    }
}
impl core::error::Error for PreparedControlError {}

/// One authoritative actor plus all concrete services, raw common words and
/// post-control slope words. There is no second retained pose/provider owner.
/// Explicit input tags select recovered branches, not host keys or impulses.
/// This consumer covers the selected control stages; it is not a complete
/// original entity dispatcher or the accepted-work owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparedControl {
    pub(super) movement: PreparedMovement,
    pub(super) common: CommonControlWords,
    pub(super) reconcile: ReconcileWords,
    pub(super) health: Option<super::MovementHealth>,
    pub(super) combat: super::match_combat::MatchCombatState,
    ///The sole retained108/10c/110/114 and bounded130 numeric storage.
    ///Existing movement104/130 words retain activation/allocation presence.
    pub(super) constraint: crate::mobility_tools::constraint::ConstraintState,
    pub(super) tools: super::MatchToolWords,
    pub(super) health_requests: [Option<super::MovementHealthRequest>; 2],
}
impl PreparedControl {
    pub const fn new(
        movement: PreparedMovement,
        common: CommonControlWords,
        reconcile: ReconcileWords,
    ) -> Self {
        Self {
            movement,
            common,
            reconcile,
            health: None,
            combat: super::match_combat::MatchCombatState::new(),
            constraint: crate::mobility_tools::constraint::ConstraintState {
                anchor_108: crate::ground_step::GroundPosition { x: 0, y: 0 },
                length_110: 0,
                count_114: 0,
                segments_130: [crate::mobility_tools::constraint::ConstraintSegment {
                    word_0: 0,
                    angle_delta_4: 0,
                };
                    crate::mobility_tools::constraint::CONSTRAINT_SEGMENTS],
            },
            tools: super::MatchToolWords::new(),
            health_requests: [None; 2],
        }
    }
    pub const fn movement(&self) -> &PreparedMovement {
        &self.movement
    }
    /// Bind actual roster cells and raw fall state; no spawn health is inferred.
    pub const fn with_health(mut self, health: super::MovementHealth) -> Self {
        self.health = Some(health);
        self
    }
    pub const fn combat(&self) -> &super::match_combat::MatchCombatState {
        &self.combat
    }
    pub const fn constraint(&self) -> &crate::mobility_tools::constraint::ConstraintState {
        &self.constraint
    }
    pub const fn tools(&self) -> &super::MatchToolWords {
        &self.tools
    }
    pub const fn health(&self) -> Option<&super::MovementHealth> {
        self.health.as_ref()
    }
    pub const fn health_requests(&self) -> &[Option<super::MovementHealthRequest>; 2] {
        &self.health_requests
    }
    pub const fn words(&self) -> &WormMovementWords {
        self.movement.words()
    }
    pub const fn common(&self) -> &CommonControlWords {
        &self.common
    }
    pub const fn reconcile(&self) -> &ReconcileWords {
        &self.reconcile
    }

    /// Selected event branches -> provider51e -> fast guard/runtime byte ->
    /// common input -> saved pose -> principal arm -> dynamic reconciliation.
    /// Provider phase advances exactly once. Every error retains the complete
    /// owner and request log, including effects of earlier inputs in this call.
    /// Input prefixes outside these selected branches remain unclaimed.
    pub fn step(
        &mut self,
        terrain: MovementTerrain<'_>,
        events: &[u32],
    ) -> Result<(), PreparedControlError> {
        self.step_inner(terrain, events, None, true, true)
    }

    pub(super) fn step_with_random(
        &mut self,
        terrain: MovementTerrain<'_>,
        random: &mut crate::random::GameRandomStreams,
    ) -> Result<(), PreparedControlError> {
        let mut staged_random = *random;
        self.step_inner(terrain, &[], Some(&mut staged_random), true, true)?;
        *random = staged_random;
        Ok(())
    }

    /// The normal match must inspect off-world/wet state after the original
    /// prefix and before choosing its principal. Reuse the ordinary prefix;
    /// action/death modes retain their existing scalar/provider implementation.
    pub fn advance_match_prefix(
        &mut self,
        terrain: MovementTerrain<'_>,
    ) -> Result<(), PreparedControlError> {
        //41d3c0 clears158 at the actual physical actor prefix, not per
        //hit, per ray, or per global tick. Later actor visits can reset it.
        let mut staged = *self;
        staged.combat.hit_latch_158 = 0;
        if matches!(staged.words().body.contact.landing.entry.word_8c,
            0x67..=0x6e | 0x71 | 0x73 | 0x81..=0x83)
        {
            staged.advance_match_provider_with_health(terrain)?;
        } else {
            staged.step_inner(terrain, &[], None, true, false)?;
        }
        *self = staged;
        Ok(())
    }

    /// Principal/reconciliation after a successful `advance_match_prefix` at
    /// the same accepted entity visit. No second provider/common step occurs.
    /// Observe the actual reconciled suffix only after this finish succeeds.
    /// The same actor transaction and staged random copy are retained; no
    /// provider prefix, principal or reconciliation is repeated for observation.
    /// The borrow is read-only. External observations remain provisional until
    /// the enclosing match tick succeeds and must be discarded on later error.
    pub fn finish_match_control_observed(
        &mut self,
        terrain: MovementTerrain<'_>,
        random: &mut crate::random::GameRandomStreams,
        observed: impl FnOnce(&Self),
    ) -> Result<(), PreparedControlError> {
        let mut staged_random = *random;
        self.step_inner(terrain, &[], Some(&mut staged_random), false, true)?;
        *random = staged_random;
        observed(self);
        Ok(())
    }

    fn step_inner(
        &mut self,
        terrain: MovementTerrain<'_>,
        events: &[u32],
        random: Option<&mut crate::random::GameRandomStreams>,
        run_prefix: bool,
        run_principal: bool,
    ) -> Result<(), PreparedControlError> {
        if events.len() > super::MAX_MOVEMENT_ACTIONS {
            return Err(PreparedControlError::EventsFull);
        }
        for tag in events {
            if !matches!(*tag, 0x3ff..=0x406) {
                return Err(PreparedControlError::UnsupportedEvent(*tag));
            }
        }
        let mut staged = *self;
        for tag in events {
            staged.apply_input(terrain, *tag)?;
        }
        let mut words = *staged.words();
        let context = staged.movement.context;
        let fall_byte = staged.movement.context_9d1d;
        staged
            .movement
            .transact(&mut words, terrain, |words, services| {
                let entry_mode = words.body.contact.landing.entry.word_8c;
                if !matches!(entry_mode, 0x65..=0x7e) {
                    return Err(PreparedControlError::Movement(
                        WormMovementError::UnsupportedMode(entry_mode),
                    ));
                }
                if run_prefix {
                    provider_phase_step(&mut words.provider, CONTROL_PHASE_DELTA)
                        .map_err(PreparedControlError::Provider)?;
                    let saved_velocity_y = words.body.contact.landing.entry.velocity_y;
                    if let Some(health) = &mut staged.health {
                        super::fall::fall_prefix(words, health, services)?;
                    }
                    if matches!(entry_mode, 0x76 | 0x7b | 0x7c) {
                        words.body.contact.landing.entry.word_154 = u32::from(fall_byte);
                        if saved_velocity_y >= 0x80000 {
                            if staged.health.is_none() || words.control.word_13c != 0 {
                                return Err(PreparedControlError::Movement(
                                    WormMovementError::FastFallContinuation,
                                ));
                            }
                            crate::worm_movement::WormMovementServices::enter(
                                services, words, 0x7d,
                            )?;
                        }
                    }
                    worm_common_control(words, &mut staged.common, services)
                        .map_err(PreparedControlError::Common)?;
                }
                if !run_principal {
                    return Ok(());
                }
                let saved_pose = words.body.contact.landing.position;
                match words.body.contact.landing.entry.word_8c {
                    //Their principal already ran at the same staged actor
                    //visit. This call supplies only the shared suffix.
                    0x67..=0x71 | 0x73 | 0x78..=0x7a => {}
                    0x72 | 0x7d
                        if words.provider.current.resource_8 == 0x17
                            && words.provider.current.rate_10 == 0 =>
                    {
                        words.provider.current.phase_c = (words.body.contact.word_1a0 as i32)
                            .wrapping_mul((words.body.contact.landing.angle_d4 & 0xffff) as i32)
                            as u32;
                    }
                    0x72 | 0x7d => {}
                    0x7e => {
                        let body = words.body.contact.landing;
                        if body.velocity_x < -0x6666 {
                            words.body.contact.word_1a0 = u32::MAX;
                        }
                        if body.velocity_x > 0x6666 {
                            words.body.contact.word_1a0 = 1;
                        }
                        if words.provider.current.resource_8 == 0x12
                            && let Some(phase) = crate::hotseat_match::vector_phase(
                                body.velocity_x,
                                body.entry.velocity_y.wrapping_neg(),
                            )
                        {
                            let doubled = i32::from(phase) * 2;
                            let folded = if doubled > 0x10000 {
                                0x20000 - doubled
                            } else {
                                doubled
                            };
                            if words.provider.current.rate_10 == 0 {
                                words.provider.current.phase_c =
                                    crate::fixed_word::fixed_mul(folded, 0xffff) as u32;
                            }
                        }
                    }
                    0x7c => {
                        use crate::control_reconcile::ReconcileServices;
                        if !services.active(words)? {
                            services.enter_fall(
                                words,
                                0x74,
                                random.ok_or(PreparedControlError::Movement(
                                    WormMovementError::FastFallContinuation,
                                ))?,
                            )?;
                        }
                    }
                    0x74 => {
                        if words.body.contact.landing.entry.word_210 != 0
                            && (words.provider.current.phase_c as i32) >= 0xac68
                        {
                            crate::movement_entry::MovementEntryServices::jump_voice(
                                services, words, 0x16, false,
                            )?;
                            words.body.contact.landing.entry.word_210 = 0;
                        }
                        if (words.provider.current.phase_c as i32) >= 0x10000 {
                            crate::worm_movement::WormMovementServices::enter(
                                services, words, 0x65,
                            )?;
                        }
                    }
                    _ => worm_movement_control_after_phase(words, context, services)
                        .map_err(PreparedControlError::Movement)?,
                }
                control_reconcile(words, &mut staged.reconcile, saved_pose, services)
                    .map_err(PreparedControlError::Reconcile)
            })?;
        *self = staged;
        Ok(())
    }

    /// Dispatch selected input branches without advancing the provider or
    /// running control. The enclosing drain invokes these in FIFO order before
    /// its synthetic control event. A failed input retains this complete owner.
    pub fn apply_input(
        &mut self,
        terrain: MovementTerrain<'_>,
        tag: u32,
    ) -> Result<(), PreparedControlError> {
        if !matches!(tag, 0x3ff..=0x406) {
            return Err(PreparedControlError::UnsupportedEvent(tag));
        }
        let mut staged = *self;
        match tag {
            0x3ff => staged.movement.words.control.word_1cc = 1,
            0x400 => staged.common.word_1d0 = 1,
            0x401 => staged.common.word_1c4 = 1,
            0x402 => staged.common.word_1c8 = 1,
            tag => {
                let mut words = *staged.words();
                let context = staged.movement.context;
                staged
                    .movement
                    .transact(&mut words, terrain, |words, services| {
                        worm_movement_event(words, context, tag, services)
                            .map_err(PreparedControlError::Movement)
                    })?;
            }
        }
        *self = staged;
        Ok(())
    }

    /// Complete selected owner bytes: header, nested movement owner and seven
    /// raw additional words and the complete retained constraint buffer.
    /// Geometry is an immutable input, not retained state.
    pub const fn canonical_len(&self) -> usize {
        8 + self.movement.canonical_len()
            + 7 * 4
            + super::match_combat::MatchCombatState::WORDS * 4
            + 516 * 4
            + super::MatchToolWords::WORDS * 4
            + 4
            + if self.health.is_some() {
                9 * 4 + 2 * 24
            } else {
                0
            }
    }
    pub fn encode_canonical(&self, output: &mut [u8]) -> Result<usize, EncodingError> {
        Encoder::new(output).ensure_capacity(self.canonical_len())?;
        output[..4].copy_from_slice(b"W2PC");
        output[4..8].copy_from_slice(&5_u32.to_le_bytes());
        let size = self.movement.encode_canonical(&mut output[8..])?;
        let mut e = Encoder::new(&mut output[8 + size..]);
        for word in [
            self.common.word_1a8 as u32,
            self.common.word_1ac as u32,
            self.common.word_1c4,
            self.common.word_1c8,
            self.common.word_1d0,
            self.reconcile.word_188 as u32,
            self.reconcile.word_1a4 as u32,
        ] {
            e.write_u32(word)?;
        }
        for word in self.combat.words() {
            e.write_u32(word)?;
        }
        let crate::mobility_tools::constraint::ConstraintState {
            anchor_108,
            length_110,
            count_114,
            segments_130,
        } = self.constraint;
        for word in [anchor_108.x, anchor_108.y, length_110, count_114] {
            e.write_u32(word as u32)?;
        }
        for segment in segments_130 {
            e.write_u32(segment.word_0)?;
            e.write_u32(segment.angle_delta_4 as u32)?;
        }
        for word in self.tools.canonical_words() {
            e.write_u32(word)?;
        }
        e.write_u32(u32::from(self.health.is_some()))?;
        if let Some(h) = self.health {
            for word in [
                h.current as u32,
                h.pending as u32,
                h.word_178,
                h.word_17c,
                h.word_190,
                h.word_1fc as u32,
                h.word_200 as u32,
                h.context_1150,
                h.context_1154,
            ] {
                e.write_u32(word)?;
            }
            for request in self.health_requests {
                e.write_u32(u32::from(request.is_some()))?;
                e.write_u32(request.map_or(0, |request| request.request_index))?;
                for word in request.map_or([0; 4], |request| *request.notification.payload_words())
                {
                    e.write_u32(word)?;
                }
            }
        }
        Ok(8 + size + e.position())
    }
}
