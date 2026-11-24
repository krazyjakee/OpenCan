//! Command admission, base audio publication and match-menu pause transitions.
use super::*;

impl NormalHotseatRuntime {
    pub(super) fn accept(
        &mut self,
        action: AcceptedMatchAction,
        input_ordinal: Option<u64>,
    ) -> Result<(), String> {
        self.accept_impl(action, input_ordinal, true).map(|_| ())
    }

    pub(super) fn accept_impl(
        &mut self,
        action: AcceptedMatchAction,
        input_ordinal: Option<u64>,
        record: bool,
    ) -> Result<Option<super::super::engine::BaseEventReceipt>, String> {
        // A failed owner admits no further commands, including local Draw or
        // pause requests. Keep its original failure for the Quit/restart path.
        if let Some(error) = &self.fault {
            return Err(error.clone());
        }
        debug_assert!(record || matches!(action, AcceptedMatchAction::EnvironmentBase(_)));
        let human_only = match action {
            AcceptedMatchAction::Input(
                GameInput::Cancel
                | GameInput::Release(_)
                | GameInput::ClassicFire(false)
                | GameInput::PointerAim(0)
                | GameInput::Press(Control::Pause),
            ) => false,
            AcceptedMatchAction::Input(GameInput::Shortcut(shortcut)) => shortcut.gameplay(),
            AcceptedMatchAction::Input(_) => true,
            //444270 reads typed words whoever owns the turn.
            AcceptedMatchAction::Hud(
                HotseatAction::ForceDraw
                | HotseatAction::RequestSuddenDeath
                | HotseatAction::SetPaused(_)
                | HotseatAction::ActivateCheat(_),
            )
            | AcceptedMatchAction::EnvironmentBase(_) => false,
            AcceptedMatchAction::Hud(_) => true,
        };
        //A controller3fa Fire is not the outgoing computer worm's control.
        let controller_fire = self.core.parachute_release_available()
            && matches!(
                action,
                AcceptedMatchAction::Input(GameInput::Press(Control::Fire))
                    | AcceptedMatchAction::Input(GameInput::ClassicFire(true))
                    | AcceptedMatchAction::Hud(HotseatAction::BeginCharge)
            );
        if self.computer_turn() && human_only && !controller_fire {
            return Err(
                "This team is computer-controlled. Gameplay controls resume on a human turn."
                    .into(),
            );
        }
        //447460 rejects both requests when311c is nonzero. Enforce this at
        //the shared command ingress, including recorded/forged commands; UI
        //disabled states cannot grant local authority to a network client.
        if !self.core.configuration.match_menu_scope.local_commands()
            && matches!(
                action,
                AcceptedMatchAction::Hud(
                    HotseatAction::ForceDraw
                        | HotseatAction::RequestSuddenDeath
                        | HotseatAction::SetPaused(_)
                ) | AcceptedMatchAction::Input(
                    GameInput::Press(Control::Pause) | GameInput::Release(Control::Pause)
                )
            )
        {
            return Err(
                "Local draw, sudden death and pause commands are unavailable in network play."
                    .into(),
            );
        }
        let cancel = action == AcceptedMatchAction::Input(GameInput::Cancel);
        let queue_cost = |action| match action {
            AcceptedMatchAction::EnvironmentBase(_) => 0,
            AcceptedMatchAction::Input(GameInput::Shortcut(
                crate::desktop::Shortcut::AttachedWeapon,
            ))
            | AcceptedMatchAction::Input(GameInput::Press(Control::Skip))
            | AcceptedMatchAction::Hud(HotseatAction::Skip | HotseatAction::Surrender) => 2,
            _ => 1,
        };
        let queued: usize = self
            .pending
            .iter()
            .map(|command| queue_cost(command.action))
            .sum();
        if !cancel && queued + queue_cost(action) > MAX_MOVEMENT_ACTIONS - 3 {
            return Err("The match command capacity has been reached.".to_owned());
        }
        let next = self
            .next_receipt
            .checked_add(1)
            .ok_or("Match receipt order exhausted.")?;
        let base_serial = if matches!(action, AcceptedMatchAction::EnvironmentBase(_)) {
            Some(
                self.core
                    .movement()
                    .next_tick()
                    .0
                    .checked_add(next)
                    .ok_or("The base presentation serial is exhausted.")?,
            )
        } else {
            None
        };
        let command = AcceptedMatchCommand {
            tick: self.core.movement().next_tick(),
            receipt: self.next_receipt,
            input_ordinal,
            epoch: self.epoch,
            action,
        };
        let mut base_receipt = None;
        match action {
            AcceptedMatchAction::EnvironmentBase(emission) => {
                if input_ordinal.is_some() {
                    return Err("Environment base events have no input router ordinal.".to_owned());
                }
                let expected = self.presentation.environment_next_emission(&self.core);
                if emission.is_some() != expected.is_some()
                    || emission.is_some_and(|[x, kind]| {
                        x & 0xffff != 0
                            || !(-256..=2175).contains(&(x >> 16))
                            || !(1..=4).contains(&kind)
                    })
                {
                    return Err(
                        "Environment base record is outside its checked scene caller.".to_owned(),
                    );
                }
                if !self.environment_replay_driven && emission != expected {
                    return Err(
                        "Environment base emission does not match its retained scene caller."
                            .to_owned(),
                    );
                }
                base_receipt = Some(self.presentation.environment_base_visit(
                    &mut self.core,
                    !self.environment_replay_driven,
                    emission,
                )?);
            }
            AcceptedMatchAction::Hud(HotseatAction::ForceDraw) => {
                if input_ordinal.is_some() {
                    return Err("Match menu actions have no input ordinal.".into());
                }
                self.core.force_draw()?;
                self.presentation.snap_motion();
                self.pending.clear();
                self.held.fill(false);
                self.pointer_aim = 0;
            }
            AcceptedMatchAction::Hud(HotseatAction::RequestSuddenDeath) => {
                if input_ordinal.is_some() {
                    return Err("Match menu actions have no input ordinal.".into());
                }
                self.core.request_sudden_death()?;
            }
            AcceptedMatchAction::Hud(HotseatAction::ActivateCheat(code)) => {
                if input_ordinal.is_some() {
                    return Err("Typed cheat words have no input ordinal.".into());
                }
                self.core.activate_cheat(code)?;
            }
            AcceptedMatchAction::Hud(HotseatAction::SetPaused(paused)) => self.set_paused(paused),
            AcceptedMatchAction::Input(GameInput::Press(Control::Pause)) => {
                self.set_paused(!self.requested_pause)
            }
            AcceptedMatchAction::Input(GameInput::Release(Control::Pause)) => {}
            _ => {
                if cancel {
                    // Abandon gameplay gestures and queued firing, while
                    // retaining already admitted nonfiring HUD choices. Pad
                    // acquisition/focus cancellation must not erase the human
                    // target immediately before the same runtime's Fire.
                    self.pending.retain(|command| {
                        matches!(
                            command.action,
                            AcceptedMatchAction::Hud(
                                HotseatAction::SelectWeapon(_)
                                    | HotseatAction::SetTarget(_)
                                    | HotseatAction::SetStrikeDirection(_)
                                    | HotseatAction::SetGirderVariant(_)
                                    | HotseatAction::SetBounce(_)
                            )
                        ) || matches!(command.action,
                            AcceptedMatchAction::Input(GameInput::Shortcut(shortcut))
                                if shortcut.fuse().is_some() || shortcut.category().is_some())
                    });
                }
                self.pending.push(command);
            }
        }
        self.next_receipt = next;
        self.accepted.push(command);
        //The router order belongs to the same acceptance: the action replay
        //anchor below copies it, and a stale value diverged every playback.
        if input_ordinal.is_some() {
            self.input_ordinal = input_ordinal;
        }
        if record && !matches!(action, AcceptedMatchAction::EnvironmentBase(_)) {
            if matches!(
                action,
                AcceptedMatchAction::Hud(HotseatAction::SetPaused(_))
                    | AcceptedMatchAction::Input(GameInput::Press(Control::Pause))
            ) {
                //The accepted control can be followed by a draw in this same
                //frame, before the next host logic call samples its pause.
                self.presentation.snap_motion();
            }
            self.presentation.input_time(self.origin.elapsed());
        }
        if record {
            self.record_accepted(command);
            let mut history_command = command;
            //History observes the same contextual producer; the recorded
            //command keeps its original classic identity for full playback.
            if matches!(
                command.action,
                AcceptedMatchAction::Input(GameInput::ClassicFire(true))
            ) && !self.classic_attached()
                || matches!(
                    command.action,
                    AcceptedMatchAction::Input(GameInput::Shortcut(
                        crate::desktop::Shortcut::AttachedWeapon
                    ))
                ) && self.classic_attached()
            {
                history_command.action = AcceptedMatchAction::Hud(HotseatAction::BeginCharge);
            }
            let previous = self.action_history.candidate_start();
            self.action_history
                .accepted(history_command, self.core.turn.revision);
            if self.action_history.candidate_start() != previous {
                self.action_replay_anchor = if self.recording.is_some()
                    && self.action_history.candidate_start() == Some(command.tick.0)
                {
                    self.capture_action_replay_anchor()
                        .ok()
                        .map(std::sync::Arc::new)
                } else {
                    None
                };
            }
        }
        if record && let (Some(receipt), Some(serial)) = (&base_receipt, base_serial) {
            self.publish_base_audio(receipt, serial);
        }
        Ok(base_receipt)
    }

    ///Publish only a committed base journal, in FIFO order before its work
    ///receipt. A failed provisional base/work pair never reaches this owner.
    pub(super) fn publish_base_audio(
        &mut self,
        receipt: &super::super::engine::BaseEventReceipt,
        serial: u64,
    ) {
        if let Some(projection) = &self.audio_projection {
            let mut commit = projection.capture_base_with_common_cues(
                self.core.movement(),
                receipt.tick,
                &receipt.requests,
                crate::cue_audio::producer::MatchCueSidecars {
                    fire_effects: &receipt.fire_effects,
                    entity_effects: &receipt.entity_effects,
                    entity_sources: &[],
                    common_cues: &receipt.common_cues,
                },
            );
            //The base visit advanced426e10's crowd; the envelope gain is
            //unchanged authoritative state, re-synchronized idempotently.
            let effects = core::mem::take(&mut self.cursor_effects);
            commit.capture_environment(
                self.core.environment_envelope.gain,
                &effects,
                self.presentation.crowd_volume(),
            );
            commit.set_presentation_serial(serial);
            if self.description_commits.len() == 64 {
                self.description_commits.pop_front();
            }
            self.description_commits.push_back(commit.descriptions());
            self.audio_commits.push_back(commit);
        }
    }

    pub(super) fn change_match_menu(&mut self, open: bool) -> Result<(), String> {
        if self.fault.is_some() {
            // Keep the read-only menu/Quit path available when no further
            // command can be admitted. A faulted runtime must not cancel,
            // pause, resume or clear its failed transaction through this UI.
            if open {
                self.menu_pause.get_or_insert(self.requested_pause);
            } else {
                self.menu_pause = None;
            }
            return Ok(());
        }
        let local = self.core.configuration.match_menu_scope.local_commands();
        if open {
            if self.menu_pause.is_none() {
                let previous = self.requested_pause;
                //Both overlays abandon held charge. Only local play pauses. Router
                //capture is excluded independently while either menu is open.
                self.accept(AcceptedMatchAction::Input(GameInput::Cancel), None)?;
                if local {
                    self.accept(
                        AcceptedMatchAction::Hud(HotseatAction::SetPaused(true)),
                        None,
                    )?;
                }
                self.menu_pause = Some(previous);
            }
        } else if let Some(previous) = self.menu_pause {
            if local {
                self.accept(
                    AcceptedMatchAction::Hud(HotseatAction::SetPaused(previous)),
                    None,
                )?;
            }
            self.menu_pause = None;
        }
        Ok(())
    }

    fn set_paused(&mut self, paused: bool) {
        // Account for time already active before changing effective pause.
        self.sample(self.origin.elapsed());
        self.requested_pause = paused;
    }
}
