//! Source/roster projection attached to the sole authoritative host owner.
use super::super::*;
use super::commit::{ActorBankBinding, ActorEmission, Binding, Emission, MovementAudioCommit};
use std::sync::Arc;
use w2_sim::worm_movement::{MovementTickReport, PreparedMovementSession};

/// Source/roster projection attached to the sole authoritative host owner.
/// It retains no duplicate simulation, RNG or pose.
#[derive(Clone)]
pub struct MovementAudioProjection {
    binding: Arc<Binding>,
    /// Admission records raw identities by physical slot. A match retains its
    /// holes after removal, so final committed cues still have their actual
    /// source identity after the actor itself leaves the registry.
    physical_actors: Vec<(usize, ActorAudioIdentity)>,
}

/// Borrow the existing successful receipt; do not duplicate its sidecar bytes.
pub(crate) struct MatchCueSidecars<'a> {
    pub fire_effects: &'a [[u32; 5]],
    pub entity_effects: &'a [(usize, u64, [u32; 2], [u32; 5])],
    pub entity_sources: &'a [(usize, u64, bool)],
    pub common_cues: &'a [CommonCue],
}
impl MovementAudioProjection {
    pub fn new<const N: usize>(
        session: w2_app::SessionId,
        movement: &PreparedMovementSession<N>,
        source: Arc<NativeDirectory>,
        actors: Vec<ActorBankBinding>,
    ) -> Result<Self, String> {
        if actors.len() > MAX_ACTORS
            || actors
                .iter()
                .enumerate()
                .any(|(i, actor)| actors[..i].iter().any(|prior| prior.actor == actor.actor))
        {
            return Err("Audio roster identities are ambiguous or exceed capacity.".to_owned());
        }
        let mut initialized = Vec::new();
        let mut physical_actors = Vec::new();
        for (slot, actor) in movement.actors().iter().enumerate() {
            let Some(actor) = actor else { continue };
            let raw = identity(actor.movement());
            if initialized.contains(&raw) {
                return Err("Movement actors share an ambiguous raw audio identity.".to_owned());
            }
            initialized.push(raw);
            physical_actors.push((slot, raw));
            if !actors.iter().any(|binding| binding.actor == raw) {
                return Err("A movement actor has no explicit speech bank binding.".to_owned());
            }
        }
        Ok(Self {
            physical_actors,
            binding: Arc::new(Binding {
                session,
                source,
                actors,
            }),
        })
    }
    /// Called on successful app activation before the first engine tick.
    pub(crate) fn activate(&mut self, session: w2_app::SessionId) {
        self.binding = Arc::new(Binding {
            session,
            source: Arc::clone(&self.binding.source),
            actors: self.binding.actors.clone(),
        });
    }

    fn validate_common_source(&self, cue: &CommonCue) -> Result<(), String> {
        if cue.source == CommonCueSource::Environment && cue.banked {
            return Err("The environment has no speech bank.".to_owned());
        }
        let admitted = match cue.source {
            CommonCueSource::Actor { team, worm } => self
                .physical_actors
                .iter()
                .any(|(_, actor)| *actor == ActorAudioIdentity { team, worm }),
            CommonCueSource::Team(team) => self
                .physical_actors
                .iter()
                .any(|(_, actor)| actor.team == team),
            CommonCueSource::Environment => !cue.banked,
            //Entity queues must enter through the checked tag21 appearance
            //sidecar, never an arbitrary controller/tag19 source claim.
            CommonCueSource::Entity { .. } => false,
        };
        if !admitted {
            return Err("The common cue has no admitted physical or team source.".to_owned());
        }
        self.binding.common_bank(cue)?;
        Ok(())
    }

    fn capture_at_tick<const N: usize>(
        &self,
        owner: &PreparedMovementSession<N>,
        tick: w2_sim::TickIndex,
        requests: &[(usize, w2_sim::worm_movement::MovementRequest)],
    ) -> MovementAudioCommit {
        let emissions = requests
            .iter()
            .filter(|(_, request)| matches!(request.tag, 9 | 11 | 12 | 20 | 25 | 26))
            .map(|(slot, request)| {
                let actor = owner
                    .actors()
                    .get(*slot)
                    .and_then(Option::as_ref)
                    .map(|actor| identity(actor.movement()))
                    .or_else(|| {
                        self.physical_actors
                            .iter()
                            .find_map(|(physical, actor)| (*physical == *slot).then_some(*actor))
                    });
                let Some(actor) = actor else {
                    return Emission::RejectedCommon {
                        source: None,
                        cue: if request.tag == 20 {
                            request.words[0]
                        } else {
                            request.words[1]
                        },
                        error: "The committed cue has no admitted physical source.".to_owned(),
                    };
                };
                if matches!(request.tag, 25 | 26) {
                    let cue = request.words[1];
                    if request.words[0] != actor.team
                        || request.words[2] != 0
                        || (request.tag == 26 && cue != 0)
                    {
                        return Emission::RejectedCommon {
                            source: None,
                            cue,
                            error: "The committed tool sound words are unsupported.".to_owned(),
                        };
                    }
                    if request.tag == 26 {
                        return Emission::StopTool(actor);
                    }
                    //41d050: 45bf60(cue,3,10000,10000,0), replacing314.
                    return Emission::Actor(ActorEmission {
                        actor,
                        entity: None,
                        words: [actor.team, cue, 3],
                        water_scalar: None,
                        effect_kind: Some(3),
                        raw_effect: Some([cue, 3, 0x10000, 0x10000, 0]),
                    });
                }
                if request.tag == 20 {
                    if request.words[2] > 1 {
                        return Emission::RejectedCommon {
                            source: Some(CommonCueSource::Actor {
                                team: actor.team,
                                worm: actor.worm,
                            }),
                            cue: request.words[0],
                            error: "The committed queued cue bank selector is unsupported."
                                .to_owned(),
                        };
                    }
                    let cue = CommonCue {
                        source: CommonCueSource::Actor {
                            team: actor.team,
                            worm: actor.worm,
                        },
                        banked: request.words[2] == 1,
                        delivery: CommonCueDelivery::Queued,
                        words: [request.words[0], request.words[1], 0x10000, 0x10000, 0],
                    };
                    return match self.validate_common_source(&cue) {
                        Ok(()) => Emission::Common(cue),
                        Err(error) => Emission::RejectedCommon {
                            source: None,
                            cue: request.words[0],
                            error,
                        },
                    };
                }
                if matches!(request.tag, 11 | 12) {
                    let kind = if request.tag == 11 {
                        0
                    } else {
                        request.words[2]
                    };
                    let cue = request.words[1];
                    if request.words[0] != actor.team
                        || (request.tag == 11 && !matches!(cue, 0x19 | 0x1a))
                        || (request.tag == 12 && !matches!(kind, 1 | 3 | 5))
                    {
                        return Emission::RejectedCommon {
                            source: None,
                            cue,
                            error: "The committed queued effect parameters are unsupported."
                                .to_owned(),
                        };
                    }
                    return Emission::Common(CommonCue {
                        source: CommonCueSource::Actor {
                            team: actor.team,
                            worm: actor.worm,
                        },
                        banked: false,
                        delivery: CommonCueDelivery::Queued,
                        words: [
                            cue,
                            kind,
                            if kind == 5 && cue == 0x17 {
                                0x20000
                            } else {
                                0x10000
                            },
                            if request.tag == 11 {
                                request.words[2]
                            } else {
                                0x10000
                            },
                            0,
                        ],
                    });
                }
                Emission::Actor(ActorEmission {
                    actor,
                    entity: None,
                    words: request.words,
                    water_scalar: (request.tag == 11).then_some(request.words[2]),
                    effect_kind: (request.tag == 12).then_some(request.words[2]),
                    raw_effect: None,
                })
            })
            .collect();
        MovementAudioCommit {
            binding: Arc::clone(&self.binding),
            tick,
            serial: tick.0,
            emissions,
            visual_requests: requests
                .iter()
                .copied()
                .filter(|(_, request)| matches!(request.tag, 23 | 24))
                .collect(),
            effect_loops: None,
            tool_loop_coefficients: Vec::new(),
            entity_sources: None,
            environment: None,
            gameplay: Vec::new(),
        }
    }

    /// Parent validates each tag19 sidecar marker before committing the tick.
    /// Insert at its original FIFO position, without manufacturing an actor for
    /// team/controller speech or inferring delivery from numeric priority.
    pub(crate) fn capture_match_with_common_cues<const N: usize>(
        &self,
        owner: &PreparedMovementSession<N>,
        report: &MovementTickReport,
        requests: &[(usize, w2_sim::worm_movement::MovementRequest)],
        loops: &[bool; N],
        sidecars: MatchCueSidecars<'_>,
    ) -> MovementAudioCommit {
        let mut commit = self.capture_cues_at_tick(owner, report.tick, requests, sidecars);
        commit.effect_loops = Some(
            self.physical_actors
                .iter()
                .filter_map(|(slot, actor)| {
                    (loops[*slot] && owner.actors()[*slot].is_some()).then_some(*actor)
                })
                .collect(),
        );
        commit
    }

    ///A genuine committed3ed drain uses its existing tick boundary, not a
    ///fabricated MovementTickReport. Base-only cues do not rewrite work loops.
    pub(crate) fn capture_base_with_common_cues<const N: usize>(
        &self,
        owner: &PreparedMovementSession<N>,
        tick: w2_sim::TickIndex,
        requests: &[(usize, w2_sim::worm_movement::MovementRequest)],
        sidecars: MatchCueSidecars<'_>,
    ) -> MovementAudioCommit {
        let mut commit = self.capture_cues_at_tick(owner, tick, requests, sidecars);
        commit.entity_sources = None;
        commit
    }

    fn capture_cues_at_tick<const N: usize>(
        &self,
        owner: &PreparedMovementSession<N>,
        tick: w2_sim::TickIndex,
        requests: &[(usize, w2_sim::worm_movement::MovementRequest)],
        sidecars: MatchCueSidecars<'_>,
    ) -> MovementAudioCommit {
        let MatchCueSidecars {
            fire_effects: effects,
            entity_effects: entities,
            entity_sources: live,
            common_cues,
        } = sidecars;
        let mut commit = self.capture_at_tick(owner, tick, &[]);
        {
            //The same already-bounded journal retains all six visual words/order.
            commit.visual_requests = requests
                .iter()
                .copied()
                .filter(|(_, request)| matches!(request.tag, 23 | 24))
                .collect();
        }
        let mut common_index = 0;
        let mut entity_index = 0;
        let mut fire_index = 0;
        for record in requests {
            let (slot, request) = record;
            if request.tag == 19 {
                let result = (|| {
                    if common_cues.len() > 8192 {
                        return Err("Committed common cue capacity exceeded.".to_owned());
                    }
                    if *slot != usize::MAX || request.words[1..] != [0, 0] {
                        return Err(
                            "Committed common cue marker source or words are invalid.".to_owned()
                        );
                    }
                    if request.words[0] as usize != common_index {
                        return Err(
                            "Committed common cue markers are duplicated or out of order."
                                .to_owned(),
                        );
                    }
                    let cue = common_cues
                        .get(common_index)
                        .copied()
                        .ok_or("Committed common cue marker exceeds its sidecar.")?;
                    common_index += 1;
                    self.validate_common_source(&cue)?;
                    if cue.delivery == CommonCueDelivery::Direct
                        && !matches!(cue.source, CommonCueSource::Actor { .. })
                    {
                        return Err("Direct common cues need an admitted actor source.".to_owned());
                    }
                    Ok(cue)
                })();
                commit.emissions.push(match result {
                    Ok(cue) => Emission::Common(cue),
                    Err(error) => Emission::RejectedCommon {
                        source: None,
                        cue: 0,
                        error,
                    },
                });
            } else if matches!(request.tag, 17 | 21) {
                let result = (|| {
                    if entities.len() > 8192 || request.words[0] as usize != entity_index {
                        return Err(
                            "Committed entity cue markers are out of order or exceed capacity."
                                .to_owned(),
                        );
                    }
                    let (entity, appearance, raw_owner, raw) = entities
                        .get(entity_index)
                        .copied()
                        .ok_or("Committed entity cue marker exceeds its sidecar.")?;
                    entity_index += 1;
                    if entity != *slot
                        || !crate::hotseat_match::is_audio_entity_key(entity)
                        || request.words[1..] != [appearance as u32, (appearance >> 32) as u32]
                        || (raw_owner != [0, 0]
                            && !self
                                .physical_actors
                                .iter()
                                .any(|(_, actor)| [actor.team, actor.worm] == raw_owner))
                    {
                        return Err(
                            "Committed entity cue appearance or source is invalid.".to_owned()
                        );
                    }
                    let identity = EntityAudioIdentity {
                        slot: entity,
                        appearance,
                    };
                    if request.tag == 21 {
                        Ok(Emission::Common(CommonCue {
                            source: CommonCueSource::Entity {
                                slot: entity,
                                appearance,
                            },
                            banked: false,
                            delivery: CommonCueDelivery::Queued,
                            words: raw,
                        }))
                    } else {
                        Ok(Emission::Actor(ActorEmission {
                            actor: ActorAudioIdentity {
                                team: raw_owner[0],
                                worm: raw_owner[1],
                            },
                            entity: Some(identity),
                            words: [raw_owner[0], raw[0], raw[1]],
                            water_scalar: None,
                            effect_kind: Some(raw[1]),
                            raw_effect: Some(raw),
                        }))
                    }
                })();
                commit
                    .emissions
                    .push(result.unwrap_or_else(|error| Emission::RejectedCommon {
                        source: None,
                        cue: 0,
                        error,
                    }));
            } else if matches!(request.tag, 13 | 22) {
                let result = (|| {
                    if effects.len() > 8192 || request.words[2] as usize != fire_index {
                        return Err(
                            "Committed raw actor cue markers are out of order or exceed capacity."
                                .to_owned(),
                        );
                    }
                    let actor = self
                        .physical_actors
                        .iter()
                        .find_map(|(physical, actor)| (*physical == *slot).then_some(*actor))
                        .ok_or("Committed raw actor cue has no admitted physical source.")?;
                    let raw = *effects
                        .get(fire_index)
                        .ok_or("Committed raw actor cue marker exceeds its sidecar.")?;
                    fire_index += 1;
                    if request.words[..2] != [actor.team, raw[0]] {
                        return Err(
                            "Committed raw actor cue source or words are invalid.".to_owned()
                        );
                    }
                    if request.tag == 13 {
                        Ok(Emission::Common(CommonCue {
                            source: CommonCueSource::Actor {
                                team: actor.team,
                                worm: actor.worm,
                            },
                            banked: false,
                            delivery: CommonCueDelivery::Queued,
                            words: raw,
                        }))
                    } else {
                        Ok(Emission::Actor(ActorEmission {
                            actor,
                            entity: None,
                            words: [actor.team, raw[0], raw[1]],
                            water_scalar: None,
                            effect_kind: Some(raw[1]),
                            raw_effect: Some(raw),
                        }))
                    }
                })();
                commit
                    .emissions
                    .push(result.unwrap_or_else(|error| Emission::RejectedCommon {
                        source: None,
                        cue: 0,
                        error,
                    }));
            } else {
                commit.emissions.extend(
                    self.capture_at_tick(owner, tick, std::slice::from_ref(record))
                        .emissions,
                );
            }
        }
        if common_index != common_cues.len()
            || entity_index != entities.len()
            || fire_index != effects.len()
        {
            commit.emissions.push(Emission::RejectedCommon {
                source: None,
                cue: 0,
                error: "Committed cue sidecars have missing or unconsumed FIFO markers.".to_owned(),
            });
        }
        commit.entity_sources = Some((
            live.iter()
                .map(|(slot, appearance, _)| EntityAudioIdentity {
                    slot: *slot,
                    appearance: *appearance,
                })
                .collect(),
            live.iter()
                .filter(|(_, _, looping)| *looping)
                .map(|(slot, appearance, _)| EntityAudioIdentity {
                    slot: *slot,
                    appearance: *appearance,
                })
                .collect(),
        ));
        commit
    }

    ///The normal runtime supplies only currently owned tool loops, including
    ///their last synchronous45bfa0 coefficient. Source identity survives holes.
    pub(crate) fn capture_tool_loop_coefficients<const N: usize>(
        &self,
        commit: &mut MovementAudioCommit,
        coefficients: &[Option<i32>; N],
    ) {
        commit.tool_loop_coefficients = self
            .physical_actors
            .iter()
            .filter_map(|(slot, actor)| {
                coefficients
                    .get(*slot)
                    .copied()
                    .flatten()
                    .map(|value| (*actor, value))
            })
            .collect();
    }
}

fn identity(owner: &PreparedMovement) -> ActorAudioIdentity {
    let entry = owner.words().body.contact.landing.entry;
    ActorAudioIdentity {
        team: entry.word_134,
        worm: entry.word_138,
    }
}
