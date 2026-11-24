//! Host clock sampling, environment base visits and single-tick advancement.
use super::*;

impl NormalHotseatRuntime {
    pub(super) fn sample(&mut self, now: Duration) {
        // Focus, graphics and pause callbacks share this sampling boundary.
        // None may queue another environment visit after a failed transaction.
        if self.fault.is_some() {
            return;
        }
        self.presentation
            .observe_outer_counter_profile(&self.core, self.environment_replay_driven);
        if let Some(elapsed) = now.checked_sub(self.last_sample) {
            // One gap this long is a system suspension or a stopped process,
            // not an overload stall: resume where play stopped rather than
            // fast-forwarding minutes of debt and scene visits. Ordinary
            // stalls below it keep their full debt (#99, handheld suspend).
            const SUSPEND_GAP: Duration = Duration::from_secs(5);
            if elapsed > SUSPEND_GAP {
                self.last_sample = now;
                return;
            }
            // Playback admits the recorded base packets. Sampling a pause or
            // focus transition must not queue a second, unrecorded RNG visit.
            if !self.environment_replay_driven && self.available && !self.graphics_failed {
                self.presentation.environment_elapsed(elapsed);
            }
            if !self.paused() {
                self.elapsed_debt = self.elapsed_debt.saturating_add(elapsed);
            }
            self.last_sample = now;
            //446de4's natural result is274=3:442ef0 still dispatches3ed
            //and446a60 after ordinary work has finished. Confirmed Draw is
            //274=2:the same base admission continues, without446a60's INC.
            //Use these actual outcome producers, not a TurnPhase alias.
            if self.core.turn.outcome.is_some()
                && let Err(error) = self.environment_without_work()
            {
                self.fault = Some(error);
            }
        }
    }

    ///442ef0 tests the signed shared9dd8 word BEFORE dispatching the next
    ///outer visit.600 < word/50 first holds at30050; work ticks are unrelated.
    pub(super) fn frontend_demo_expired(&self) -> bool {
        self.frontend_demo_seconds != 0
            && self.core.turn.outcome.is_none()
            && self
                .presentation
                .outer_presentation_counter(&self.core)
                .is_ok_and(|word| i32::from(self.frontend_demo_seconds) < (word as i32) / 50)
    }

    fn environment_before_work(&mut self) -> Result<(), String> {
        if self.presentation.has_environment_base_visit() {
            let emission = self.presentation.environment_next_emission(&self.core);
            self.accept(AcceptedMatchAction::EnvironmentBase(emission), None)?;
            self.presentation.consume_environment_base_visit();
        }
        Ok(())
    }

    pub(super) fn environment_without_work(&mut self) -> Result<(), String> {
        if let Some(error) = &self.fault {
            return Err(error.clone());
        }
        //The same host debt/cap is used for menu time. Recording these visits
        //lets the ordinary replay driver reproduce30c8 without a second clock.
        for _ in 0..12 {
            if self.frontend_demo_expired() || !self.presentation.has_environment_base_visit() {
                break;
            }
            self.environment_before_work()?;
        }
        Ok(())
    }

    /// Deterministic acceptance entry point. It samples no host clock and uses
    /// the same command processor and commit path as `logic`.
    pub fn advance_ticks(&mut self, ticks: u32) -> Result<u32, String> {
        self.advance_ticks_inner(ticks, true)
    }

    pub(super) fn advance_ticks_inner(
        &mut self,
        ticks: u32,
        fixed_presentation_time: bool,
    ) -> Result<u32, String> {
        if let Some(error) = &self.fault {
            return Err(error.clone());
        }
        if ticks > 10_000 {
            return Err("The requested match step batch is too large.".to_owned());
        }
        let mut completed = 0;
        for _ in 0..ticks {
            if self.frontend_demo_expired()
                || self.paused()
                || self.core.turn.phase == TurnPhase::Complete
            {
                break;
            }
            if fixed_presentation_time {
                self.presentation.queue_environment_base_visit();
            }
            self.advance_one()?;
            completed += 1;
            if self.presentation_replay_owned && self.action_history.has_automatic_request() {
                break;
            }
        }
        Ok(completed)
    }

    ///413200 reads the team's current worm through the415af0 mode mirror.
    fn backflip_suppressed_413200(&self, active: Option<usize>) -> bool {
        active
            .and_then(|slot| self.core.movement().actors()[slot].as_ref())
            .is_some_and(|actor| {
                super::super::engine::cheats::backflip_suppressed_413200(
                    actor.words().body.contact.landing.entry.word_8c,
                    self.core.controls.cheat_shared,
                )
            })
    }

    fn advance_one(&mut self) -> Result<(), String> {
        self.presentation
            .observe_outer_counter_profile(&self.core, self.environment_replay_driven);
        let next_epoch = self
            .epoch
            .checked_add(1)
            .ok_or("Match input owner exhausted.")?;
        // Resolving retains the outgoing turn identity until its mandatory
        // work finishes. A removed worm's held controls cannot target its hole.
        let active = self.core.turn.active.map(physical_slot).filter(|slot| {
            self.core.movement().actors()[*slot].is_some()
                && !self.core.configuration.cpu_team((*slot / 8 + 1) as u8)
        });
        let mut held = self.held;
        let mut pointer_aim = self.pointer_aim;
        let mut commands = Vec::new();
        let mut release_parachutes = false;
        for accepted in &self.pending {
            if accepted.epoch != self.epoch {
                continue;
            }
            let mut action = None;
            let mut attached_release = false;
            match accepted.action {
                AcceptedMatchAction::EnvironmentBase(_) => {
                    unreachable!("base dispatch is immediate, not a pending input")
                }
                AcceptedMatchAction::Input(input) => match input {
                    GameInput::Shortcut(shortcut) => {
                        if shortcut == crate::desktop::Shortcut::AttachedWeapon
                            && self.classic_attached()
                        {
                            action = Some(MatchAction::BeginCharge);
                            attached_release = true;
                        } else {
                            action = self.classic_action(shortcut, accepted.receipt)?;
                        }
                    }
                    GameInput::ClassicFire(pressed) => {
                        let was_held = held[index(Control::Fire)];
                        held[index(Control::Fire)] = pressed && !self.classic_attached();
                        action = if pressed && !was_held {
                            Some(if self.classic_attached() {
                                MatchAction::Movement(0x405)
                            } else {
                                MatchAction::BeginCharge
                            })
                        } else if !pressed && was_held {
                            Some(MatchAction::ReleaseFire)
                        } else {
                            None
                        };
                    }
                    GameInput::Press(control) => {
                        // The router emits fresh Press-only edges for one-shot
                        // controls. Only continuous controls retain a Release
                        // lifecycle; suppressing repeated discrete Press edges
                        // loses real double taps and repeated menu choices.
                        let continuous = matches!(
                            control,
                            Control::WalkLeft
                                | Control::WalkRight
                                | Control::AimUp
                                | Control::AimDown
                                | Control::Fire
                        );
                        let was_held = continuous && held[index(control)];
                        if continuous {
                            held[index(control)] = true;
                        }
                        if !was_held {
                            action = match control {
                                Control::WalkLeft => Some(MatchAction::Movement(0x403)),
                                Control::WalkRight => Some(MatchAction::Movement(0x404)),
                                Control::Jump => Some(MatchAction::Movement(0x405)),
                                Control::Backflip => (!self.backflip_suppressed_413200(active))
                                    .then_some(MatchAction::Movement(0x406)),
                                Control::PreviousWeapon | Control::NextWeapon => {
                                    Some(MatchAction::CycleWeapon)
                                }
                                Control::Fuse => Some(MatchAction::CycleFuse),
                                Control::LowBounce => Some(MatchAction::SetBounce(false)),
                                Control::HighBounce => Some(MatchAction::SetBounce(true)),
                                Control::Fire => Some(MatchAction::BeginCharge),
                                Control::Skip => Some(MatchAction::Skip),
                                Control::AimUp | Control::AimDown | Control::Pause => None,
                            };
                        }
                    }
                    GameInput::Release(control) => {
                        //Discrete choices never own held state. Keep the
                        //published twelve-slot canonical held projection;
                        //new bounce controls have no synthetic Release effect.
                        let was_held = control.held() && held[index(control)];
                        if control.held() {
                            held[index(control)] = false;
                        }
                        if control == Control::Fire && was_held {
                            action = Some(MatchAction::ReleaseFire);
                        }
                    }
                    GameInput::Cancel => {
                        held.fill(false);
                        pointer_aim = 0;
                        action = Some(MatchAction::Cancel);
                    }
                    GameInput::PointerAim(direction) => pointer_aim = direction,
                },
                AcceptedMatchAction::Hud(hud) => {
                    action = match hud {
                        HotseatAction::SelectWeapon(id) => self
                            .core
                            .configuration
                            .weapons
                            .iter()
                            .position(|weapon| weapon.id == id)
                            .map(MatchAction::SelectWeapon),
                        HotseatAction::SetTarget(request) => self
                            .core
                            .checked_human_target(request.position)
                            .map(MatchAction::SetTarget),
                        HotseatAction::SetStrikeDirection(direction) => {
                            Some(MatchAction::SetStrikeDirection(direction))
                        }
                        HotseatAction::SetGirderVariant(variant) => {
                            Some(MatchAction::SetGirderVariant(variant))
                        }
                        HotseatAction::AimUp => Some(MatchAction::Aim {
                            up: true,
                            down: false,
                        }),
                        HotseatAction::AimDown => Some(MatchAction::Aim {
                            up: false,
                            down: true,
                        }),
                        HotseatAction::CycleWorm => Some(MatchAction::CycleWorm),
                        HotseatAction::CycleFuse => Some(MatchAction::CycleFuse),
                        HotseatAction::SetBounce(high) => Some(MatchAction::SetBounce(high)),
                        HotseatAction::BeginCharge => Some(MatchAction::BeginCharge),
                        HotseatAction::ReleaseFire => Some(MatchAction::ReleaseFire),
                        HotseatAction::Skip => Some(MatchAction::Skip),
                        HotseatAction::Surrender => Some(MatchAction::Surrender),
                        HotseatAction::SetPaused(_)
                        | HotseatAction::ForceDraw
                        | HotseatAction::RequestSuddenDeath
                        | HotseatAction::ActivateCheat(_) => None,
                    }
                }
            }
            //439c80/3ec turns this SAME Fire edge into3fa and consumes the
            //key while the controller, not a worm, holds turn-crate input.
            if action == Some(MatchAction::BeginCharge)
                && !attached_release
                && self.core.parachute_release_available()
            {
                release_parachutes = true;
                held[index(Control::Fire)] = false;
                action = None;
            }
            if let (Some(actor_slot), Some(action)) = (active, action) {
                // Modern abandonment first releases the old owner's charge.
                // This is the same explicit Cancel operation used for focus
                // loss; it cannot synthesize a Fire release for the next worm.
                if matches!(action, MatchAction::Skip | MatchAction::Surrender) {
                    commands.push(MatchCommand {
                        actor_slot,
                        action: MatchAction::Cancel,
                    });
                    held.fill(false);
                    pointer_aim = 0;
                }
                commands.push(MatchCommand { actor_slot, action });
                if attached_release {
                    commands.push(MatchCommand {
                        actor_slot,
                        action: MatchAction::ReleaseFire,
                    });
                }
            }
        }
        if let Some(actor_slot) = active {
            if held[index(Control::WalkLeft)] {
                commands.push(MatchCommand {
                    actor_slot,
                    action: MatchAction::Movement(0x3ff),
                });
            }
            if held[index(Control::WalkRight)] {
                commands.push(MatchCommand {
                    actor_slot,
                    action: MatchAction::Movement(0x400),
                });
            }
            if held[index(Control::AimUp)] || held[index(Control::AimDown)] {
                commands.push(MatchCommand {
                    actor_slot,
                    action: MatchAction::Aim {
                        up: held[index(Control::AimUp)],
                        down: held[index(Control::AimDown)],
                    },
                });
            } else if pointer_aim != 0 {
                commands.push(MatchCommand {
                    actor_slot,
                    action: MatchAction::PointerAim {
                        up: pointer_aim > 0,
                        down: pointer_aim < 0,
                    },
                });
            }
        }
        //Ephemeral identities, not retained actor/health state. Only a later
        //successful commit can publish a removal description; failed work
        //drops this observation without an event, RNG draw or canonical write.
        let presentation_presence: [Option<[u32; 2]>; 48] = core::array::from_fn(|slot| {
            self.core.movement().actors()[slot].as_ref().map(|actor| {
                let entry = actor.words().body.contact.landing.entry;
                [entry.word_134, entry.word_138]
            })
        });
        let previous_owner = self.core.turn.active;
        //A live before-work base visit and its RNG/history are provisional
        //until this ordinary work transaction succeeds. Menu-only visits are
        //independent admissions. A failed work call must retain every owner.
        let resulting_receipt = self
            .next_receipt
            .checked_add(u64::from(self.presentation.has_environment_base_visit()))
            .ok_or("The work presentation receipt is exhausted.")?;
        let work_serial = self
            .core
            .movement()
            .next_tick()
            .0
            .checked_add(1)
            .and_then(|tick| tick.checked_add(resulting_receipt))
            .ok_or("The work presentation serial is exhausted.")?;
        let base_serial = work_serial - 1;
        let staged_base = if self.presentation.has_environment_base_visit() {
            let core = self.core.environment_base_checkpoint();
            let scene = self.presentation.environment_base_checkpoint();
            let history = self.accepted.checkpoint();
            let next = self.next_receipt;
            let revision = self.core.turn.revision;
            let emission = self.presentation.environment_next_emission(&self.core);
            let base_receipt =
                self.accept_impl(AcceptedMatchAction::EnvironmentBase(emission), None, false)?;
            Some((core, scene, history, next, revision, base_receipt))
        } else {
            None
        };
        let replay_checkpoint = self.prepare_replay_checkpoint();
        //The queued3fa is delivered before this tick's live3ea dispatch.
        if release_parachutes {
            self.core.release_crate_parachutes();
        }
        let receipt = match self
            .core
            .advance_commands_with_camera(&commands, self.presentation.replay_scene_exposed())
        {
            Ok(receipt) => receipt,
            Err(error) => {
                if let Some((core, scene, history, next, _, _)) = staged_base {
                    self.core.restore_environment_base_checkpoint(core);
                    self.presentation.restore_environment_base_checkpoint(scene);
                    self.accepted.restore(history);
                    self.next_receipt = next;
                }
                return Err(error);
            }
        };
        if let Some((_, _, _, _, revision, base_receipt)) = staged_base {
            let command = self
                .accepted
                .last
                .ok_or("The base visit has no accepted command.")?;
            self.record_accepted(command);
            self.action_history.accepted(command, revision);
            if let Some(receipt) = &base_receipt {
                self.publish_base_audio(receipt, base_serial);
            }
            self.presentation.consume_environment_base_visit();
        }
        self.presentation.committed_motion(&self.core, &receipt);
        self.presentation.work_time(self.origin.elapsed());
        self.presentation.environment_work_visit(&self.core);
        self.presentation.clock_work_visit(receipt.clock);
        self.presentation
            .observe_outer_counter_profile(&self.core, self.environment_replay_driven);
        self.commit_replay_checkpoint(replay_checkpoint);
        self.pending.clear();
        self.held = held;
        self.pointer_aim = pointer_aim;
        if self.core.turn.active != previous_owner {
            self.epoch = next_epoch;
            self.held.fill(false);
            self.pointer_aim = 0;
        }
        let action_replay_armed = self
            .core
            .turn
            .active
            .map(physical_slot)
            .is_some_and(|slot| {
                matches!(
                    self.core.controls.shooting[slot].phase,
                    w2_sim::hotseat_match::ShotPhase::Charging
                        | w2_sim::hotseat_match::ShotPhase::BeforeLaunch
                ) || (
                    //0x43ad14: with turn time4d8 remaining, 43aa40 asks
                    //0x415d90/0x403c60 for the retained owner; true calls the
                    //same45bf10 arming as a charged shot.
                    self.core.turn.turn_ms != 0
                        && self.core.movement().actors()[slot]
                            .as_ref()
                            .is_some_and(|actor| {
                                w2_sim::hotseat_match::owner_mode_ends_control(
                                    actor.words().body.contact.landing.entry.word_8c,
                                )
                            })
                )
            });
        if let Some(range) = self.action_history.committed(
            &receipt,
            self.core.movement().next_tick().0,
            self.core.turn.revision,
            self.core.turn.phase,
            action_replay_armed,
        ) && self.recording.is_some()
        {
            match crate::action_replay::ReplayClip::capture(range, self) {
                Ok(clip) => {
                    self.action_history.clip = Some(clip);
                    self.action_history.error = None;
                }
                Err(error) => {
                    self.action_history.capture_failed();
                    self.action_history.error = Some(error);
                }
            }
        }
        //After any clip capture: a turn ending on this same commit must still
        //resume from the previous turn's anchor, at or before its start.
        //The first activation (no previous owner) is no closer than origin.
        if previous_owner.is_some()
            && self.core.turn.active != previous_owner
            && self.recording.is_some()
        {
            self.turn_replay_anchor = self
                .capture_action_replay_anchor()
                .ok()
                .map(std::sync::Arc::new);
            if let (Some(anchor), Some(recording)) = (&self.turn_replay_anchor, &mut self.recording)
            {
                recording.forget_checkpoints_before(anchor.tick());
            }
        }
        if let Some(projection) = &self.audio_projection {
            let entity_sources: Vec<_> = self
                .core
                .projectiles()
                .iter()
                .enumerate()
                .filter_map(|(slot, entry)| {
                    //Every live registry body owns its virtual48/413c00 handle12c
                    //(crate, mine, oil drum and mode3 contact cues) until it is
                    //removed. Animals' movement loops and the descriptor primary
                    //loops (436210) also keep a committed looping handle.
                    entry.map(|entry| {
                        (
                            super::super::engine::projectile_key(slot),
                            entry.order,
                            entry.animal_loop.is_some(),
                        )
                    })
                })
                .chain(
                    self.core
                        .graves()
                        .iter()
                        .enumerate()
                        .filter(|(_, grave)| grave.is_some())
                        .map(|(slot, _)| (super::super::engine::grave_key(slot), 0, false)),
                )
                .collect();
            let mut audio_commit = projection.capture_match_with_common_cues(
                self.core.movement(),
                &receipt.movement,
                &receipt.requests,
                &self.core.controls.firearm_loop,
                crate::cue_audio::producer::MatchCueSidecars {
                    fire_effects: &receipt.fire_effects,
                    entity_effects: &receipt.entity_effects,
                    entity_sources: &entity_sources,
                    common_cues: &receipt.common_cues,
                },
            );
            audio_commit.set_presentation_serial(work_serial);
            let tool_coefficients: [Option<i32>; 48] = core::array::from_fn(|slot| {
                (self.core.controls.selection_present[slot]
                    && self.core.controls.firearm_loop[slot]
                    && self.core.configuration.weapons[self.core.controls.selected_weapons[slot]]
                        .terrain_tool
                        .is_some()
                    && matches!(
                        self.core.controls.tool_loop_words[slot][0],
                        0x10015 | 0x10034
                    ))
                .then_some(self.core.controls.tool_loop_volume[slot])
            });
            projection.capture_tool_loop_coefficients(&mut audio_commit, &tool_coefficients);
            let mut effects = receipt.environment_effects.clone();
            effects.append(&mut self.cursor_effects);
            audio_commit.capture_environment(
                self.core.environment_envelope.gain,
                &effects,
                self.presentation.crowd_volume(),
            );
            let removed_actors = presentation_presence
                .iter()
                .enumerate()
                .filter_map(|(slot, identity)| {
                    self.core.movement().actors()[slot]
                        .is_none()
                        .then_some(*identity)
                        .flatten()
                })
                .collect::<Vec<_>>();
            audio_commit.capture_gameplay(&receipt, &removed_actors);
            // Bounded UI observations survive deliberate audio discard when
            // action replay opens. They never enter canonical state/replay.
            if self.description_commits.len() == 64 {
                self.description_commits.pop_front();
            }
            self.description_commits
                .push_back(audio_commit.descriptions());
            self.audio_commits.push_back(audio_commit);
        }
        if receipt.terrain_changed {
            self.presentation.terrain_changed();
        }
        if matches!(
            receipt.turn,
            w2_sim::hotseat_match::TurnEffect::Started { .. }
        ) {
            self.music_status_pending = true;
        }
        self.last_receipt = Some(receipt);
        Ok(())
    }
}

fn index(control: Control) -> usize {
    match control {
        Control::WalkLeft => 0,
        Control::WalkRight => 1,
        Control::Jump => 2,
        Control::Backflip => 3,
        Control::AimUp => 4,
        Control::AimDown => 5,
        Control::PreviousWeapon => 6,
        Control::NextWeapon => 7,
        Control::Fuse => 8,
        Control::Fire => 9,
        Control::Skip => 10,
        Control::Pause => 11,
        Control::LowBounce => 12,
        Control::HighBounce => 13,
    }
}
