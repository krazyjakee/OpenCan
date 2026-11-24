//! Session-local presentation consumer and match pause guard.
use super::super::*;
use super::commit::{Binding, Emission, MovementAudioCommit};
use std::sync::Arc;

/// Session-local consumer; each committed admission is acknowledged once, including
/// failed presentation. A different producer cannot replay into this owner.
#[derive(Default)]
pub struct CommittedCueAudio {
    cues: CueAudio,
    binding: Option<Arc<Binding>>,
    last_serial: Option<u64>,
}
impl CommittedCueAudio {
    /// Presentation-only resolver selection; committed order and acknowledgement
    /// remain owned by the existing session consumer.
    pub fn set_bank_resolver(&mut self, resolver: Option<Arc<BankAudioResolver>>) {
        self.cues.set_bank_resolver(resolver);
    }

    pub fn present<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        commit: &MovementAudioCommit,
    ) -> Vec<Result<CuePlayback, String>> {
        if self
            .binding
            .as_ref()
            .is_some_and(|binding| !Arc::ptr_eq(binding, &commit.binding))
        {
            return vec![Err(
                "The audio commit belongs to a different movement owner.".to_owned(),
            )];
        }
        if self
            .last_serial
            .is_some_and(|serial| commit.serial <= serial)
        {
            return vec![];
        }
        self.binding = Some(Arc::clone(&commit.binding));
        self.cues.bind_source(&commit.binding.source);
        self.last_serial = Some(commit.serial);
        let released = self.cues.release_finished_actor_voices(audio);
        let mut results: Vec<_> = commit
            .emissions
            .iter()
            .map(|emission| {
                if let Emission::RejectedCommon { error, .. } = emission {
                    return Err(error.clone());
                }
                if let Emission::StopTool(actor) = emission {
                    return self.cues.stop_tool(audio, *actor).map(|()| None);
                }
                let Emission::Actor(emission) = emission else {
                    let Emission::Common(cue) = emission else {
                        unreachable!()
                    };
                    // Queued successes have no actor handle; only propagate failures.
                    return commit
                        .binding
                        .common_bank(cue)
                        .and_then(|bank| {
                            self.cues.play_common(
                                audio,
                                &commit.binding.source,
                                commit.tick,
                                *cue,
                                bank,
                            )
                        })
                        .map(|_| None);
                };
                if let Some(entity) = emission.entity {
                    let words = emission
                        .raw_effect
                        .ok_or("The entity cue has no raw producer words.")?;
                    return self
                        .cues
                        .play_entity_raw(
                            audio,
                            &commit.binding.source,
                            CueRequest {
                                tick: commit.tick,
                                actor: emission.actor,
                                cue: words[0],
                                banked: false,
                                bank: "",
                            },
                            words,
                            entity,
                        )
                        .map(Some);
                }
                let actor = commit
                    .binding
                    .actors
                    .iter()
                    .find(|actor| actor.actor == emission.actor)
                    .ok_or_else(|| "Committed actor has no speech bank binding.".to_owned())?;
                if emission.words[0] != actor.actor.team
                    || (emission.water_scalar.is_none()
                        && emission.effect_kind.is_none()
                        && emission.words[2] > 1)
                {
                    return Err("Committed movement cue identity is unsupported.".to_owned());
                }
                let request = CueRequest {
                    tick: commit.tick,
                    actor: actor.actor,
                    cue: emission.words[1],
                    banked: emission.water_scalar.is_none()
                        && emission.effect_kind.is_none()
                        && emission.words[2] == 1,
                    bank: &actor.bank,
                };
                let result = if let Some(raw) = emission.raw_effect {
                    self.cues
                        .play_raw_match_effect(audio, &commit.binding.source, request, raw)
                } else if let Some(kind) = emission.effect_kind {
                    self.cues
                        .play_match_effect(audio, &commit.binding.source, request, kind)
                } else if let Some(scalar) = emission.water_scalar {
                    self.cues
                        .play_water_change(audio, &commit.binding.source, request, scalar)
                } else {
                    self.cues.play(audio, &commit.binding.source, request)
                };
                result.map(Some)
            })
            .filter_map(|result| result.transpose())
            .collect();
        if let Err(error) = released {
            results.push(Err(error));
        }
        if let Some(active) = &commit.effect_loops
            && let Err(error) = self.cues.retain_effect_loops(audio, active)
        {
            results.push(Err(error));
        }
        for (actor, coefficient) in &commit.tool_loop_coefficients {
            if let Some(voice) = self
                .cues
                .actors
                .iter()
                .find(|voice| voice.actor == *actor && voice.entity.is_none() && voice.looping)
                && let Err(error) =
                    self.cues
                        .original
                        .set_handle_coefficient(audio, voice.handle, *coefficient)
            {
                results.push(Err(error.to_string()));
            }
        }
        if let Some((alive, loops)) = &commit.entity_sources
            && let Err(error) = self.cues.retain_entity_sources(audio, alive, loops)
        {
            results.push(Err(error));
        }
        if let Some(environment) = &commit.environment {
            let environment_results = self.cues.present_environment(
                audio,
                &commit.binding.source,
                commit.tick,
                environment,
            );
            results.extend(
                environment_results
                    .into_iter()
                    .filter_map(|result| result.err().map(Err)),
            );
        }
        results
    }
    pub(crate) fn synchronize_crowd<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        tick: TickIndex,
        gain: i32,
    ) -> Vec<Result<super::super::EnvironmentPlayback, String>> {
        let Some(binding) = &self.binding else {
            return Vec::new();
        };
        if !std::ptr::eq(binding.source.as_ref(), source) {
            return vec![Err(
                "The crowd observation belongs to another match resource source.".into(),
            )];
        }
        self.cues.present_crowd(audio, source, tick, gain)
    }

    pub fn stop<B: AudioBackend>(&mut self, audio: &mut AudioService<B>) {
        self.cues.stop(audio);
        *self = Self::default();
    }
}

/// Applies only acknowledged effective engine pause. Device retry is explicit;
/// a resumed engine cannot reopen a lost device or undo another owner's pause.
#[derive(Default)]
pub struct MatchAudioPause {
    held: bool,
}
impl MatchAudioPause {
    /// Pause, lost focus and action replay hold match cues only. worms2.exe
    /// never pauses its CD music: only 438720 start, 438fd0 turn-start
    /// advance and 4345ff stop after the game loop touch it.
    pub fn apply<B: AudioBackend>(&mut self, audio: &mut AudioService<B>, paused: Option<bool>) {
        match paused {
            Some(true) => {
                if !self.held {
                    audio.hold_cues();
                    self.held = true;
                }
            }
            Some(false) => self.release(audio),
            None => {}
        }
    }
    pub fn release<B: AudioBackend>(&mut self, audio: &mut AudioService<B>) {
        if std::mem::take(&mut self.held) {
            audio.release_cues();
        }
    }
}
