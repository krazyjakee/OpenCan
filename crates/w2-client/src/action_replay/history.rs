use super::{ActionMetrics, ReplaySettings};
use crate::desktop::hotseat::HotseatAction;
use crate::desktop::{Control, GameInput};
use crate::hotseat_match::{AcceptedMatchAction, AcceptedMatchCommand, MatchTickReceipt};
use w2_sim::hotseat_match::{TurnEffect, TurnPhase};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompletedAction {
    pub start: u64,
    pub end: u64,
}

#[derive(Clone, Copy)]
struct Candidate {
    start: u64,
    saved_counter: Option<u32>,
}

/// Immutable accepted observations only. Original metrics reset at turn entry;
/// action completion comes from the actual controller boundary, not revision.
#[derive(Default)]
pub(crate) struct ActionHistory {
    candidate: Option<Candidate>,
    confirmed: bool,
    previous_actor: [u32; 2],
    pub(super) metrics: ActionMetrics,
    pub(super) last_completed_metrics: Option<ActionMetrics>,
    settings: Option<ReplaySettings>,
    pub(super) manual_requested: bool,
    automatic_pending: bool,
    pub(crate) clip: Option<super::ReplayClip>,
    pub(crate) error: Option<String>,
}
impl ActionHistory {
    pub(crate) fn candidate_start(&self) -> Option<u64> {
        self.candidate.map(|candidate| candidate.start)
    }

    pub(crate) fn configure(&mut self, settings: ReplaySettings) {
        self.settings = Some(settings);
    }
    pub(super) fn manual_available(&self, counter: u32) -> bool {
        self.settings.is_some_and(|settings| settings.enabled)
            && self.candidate.is_some_and(|candidate| {
                candidate
                    .saved_counter
                    .is_some_and(|saved| !super::policy::recording_expired(counter, saved))
            })
    }
    pub(super) fn request_manual(&mut self, counter: u32) -> Result<(), String> {
        if !self.manual_available(counter) {
            return Err(
                "No eligible current action is available under the selected replay rules.".into(),
            );
        }
        self.manual_requested = true;
        Ok(())
    }
    pub(crate) fn has_automatic_request(&self) -> bool {
        self.automatic_pending
    }
    pub(super) fn take_automatic_request(&mut self) -> bool {
        std::mem::take(&mut self.automatic_pending)
    }
    pub(crate) fn capture_failed(&mut self) {
        self.clip = None;
        self.automatic_pending = false;
    }
    pub(crate) fn accepted(&mut self, command: AcceptedMatchCommand, _revision: u64) {
        if command.action == AcceptedMatchAction::Input(GameInput::Cancel) && !self.confirmed {
            self.candidate = None;
            self.manual_requested = false;
        }
        if matches!(
            command.action,
            AcceptedMatchAction::Input(GameInput::Press(Control::Fire))
                | AcceptedMatchAction::Hud(HotseatAction::BeginCharge)
        ) && self.candidate.is_none()
        {
            self.candidate = Some(Candidate {
                start: command.tick.0,
                saved_counter: None,
            });
            self.confirmed = false;
        }
    }
    pub(crate) fn committed(
        &mut self,
        receipt: &MatchTickReceipt,
        next_tick: u64,
        _revision: u64,
        phase: TurnPhase,
        action_armed: bool,
    ) -> Option<CompletedAction> {
        //43aa40/45bf10 also arm a snapshot for pending health/death work.
        //Only real committed notices can arm this path; no health-delta guess.
        if self.candidate.is_none()
            && !receipt.health_requests.is_empty()
            && self.previous_actor[0] != 0
            && self.previous_actor[1] != 0
        {
            self.candidate = Some(Candidate {
                start: next_tick.saturating_sub(1),
                saved_counter: None,
            });
        }
        let acknowledged = !receipt.launches.is_empty()
            || receipt
                .requests
                .iter()
                .any(|(_, request)| request.tag == 0x425)
            || !receipt.health_requests.is_empty();
        self.confirmed |= acknowledged;
        //445d40 saves the accepted counter AFTER the arming visit commits;
        //the replay range still starts before that visit's accepted commands.
        if (action_armed
            || acknowledged
            || receipt
                .requests
                .iter()
                .any(|(_, request)| request.tag == 0x424))
            && let Some(candidate) = &mut self.candidate
        {
            candidate.saved_counter.get_or_insert(next_tick as u32);
        }
        if self.candidate.is_some_and(|candidate| {
            candidate
                .saved_counter
                .is_some_and(|saved| super::policy::recording_expired(next_tick as u32, saved))
        }) {
            self.candidate = None;
            self.confirmed = false;
            //445d40 expiry clears availability/request-to-restore, but not
            //the30c4 manual latch. Admission or the next turn clears that.
        }
        let mut completed = None;
        // Each marker names its own prefix. The predicate can precede a
        // health acknowledgement; only the later43b430 boundary clears prior
        // attribution. Observe intervening notices with the current identity.
        for index in 0..=receipt.health_requests.len() {
            if let Some((prefix, living_teams)) = receipt.action_replay_boundary
                && prefix == index
            {
                if let Some(candidate) = self.candidate
                    && self.confirmed
                    && next_tick > candidate.start
                    && next_tick - candidate.start <= super::MAX_ACTION_TICKS
                {
                    completed = Some(CompletedAction {
                        start: candidate.start,
                        end: next_tick,
                    });
                    self.last_completed_metrics = Some(self.metrics);
                    self.automatic_pending = self.settings.is_some_and(|settings| {
                        self.metrics
                            .requests_replay(settings, self.manual_requested, living_teams)
                    });
                }
                // Below-threshold43a930 returns without consuming a780/30c4.
                // Keep the same snapshot until admission, expiry or new turn.
                if self.settings.is_none_or(|settings| {
                    self.metrics
                        .admits_action(settings, self.manual_requested, living_teams)
                }) {
                    self.candidate = None;
                    self.confirmed = false;
                    self.manual_requested = false;
                }
            }
            if receipt.action_replay_metrics_reset == Some(index) {
                self.metrics = ActionMetrics::default();
            }
            //Manual41e refreshes the same controller48c/490 identity at its
            //ordered notice boundary, without438fd0's metrics/latch reset.
            for (_, owner) in receipt.actor_switches.iter().filter(|(at, _)| *at == index) {
                self.previous_actor = *owner;
            }
            if receipt.action_attribution_end == Some(index) {
                // Environment/supply health after this prefix has no prior
                // actor. Preserve totals; only the proved reset clears them.
                self.previous_actor = [0, 0];
            }
            if let Some((_, request)) = receipt.health_requests.get(index) {
                self.metrics
                    .observe(self.previous_actor, request.notification);
            }
        }
        if let TurnEffect::Started { team, worm } = receipt.turn {
            //438fd0 runs AFTER the preceding action's43a930 decision and
            //resets both full metrics, previous identity and manual state.
            self.previous_actor = [u32::from(team), u32::from(worm)];
            self.metrics = ActionMetrics::default();
            self.candidate = None;
            self.confirmed = false;
            self.manual_requested = false;
        } else if phase == TurnPhase::Complete {
            self.candidate = None;
            self.confirmed = false;
            self.manual_requested = false;
        }
        completed
    }
}
