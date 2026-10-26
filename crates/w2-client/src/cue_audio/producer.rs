//! Success-qualified projection of the selected accepted movement drain.
//! Raw roster identities are supplied by initialization, never HUD team IDs.

use super::*;
use crate::StringErr;
use std::sync::Arc;
use w2_formats::team::TeamRecord;
#[cfg(test)]
use w2_sim::worm_movement::{MovementCommand, MovementSessionError, MovementTerrain};
use w2_sim::worm_movement::{MovementTickReport, PreparedMovementSession};

#[derive(Clone)]
pub struct ActorBankBinding {
    actor: ActorAudioIdentity,
    bank: String,
}
impl ActorBankBinding {
    /// Initialization supplies the actual raw actor and its selected ST1 record.
    /// Decode the original narrow folder with the explicit Windows-1252
    /// profile. Its32-byte limit applies before Unicode conversion.
    pub fn from_team(actor: ActorAudioIdentity, team: TeamRecord<'_>) -> Result<Self, String> {
        Self::from_bank(actor, team.speech_bank().string_err()?)
    }
    pub(crate) fn from_bank(actor: ActorAudioIdentity, raw: &[u8]) -> Result<Self, String> {
        if raw.len() > 32 {
            return Err("The speech bank name exceeds 32 bytes.".to_owned());
        }
        let bank = w2_formats::legacy_text::decode_windows1252(raw).string_err()?;
        if !bank.is_empty() && AssetPath::parse(&bank).string_err()?.as_str().contains('/') {
            return Err("Choose one speech bank folder.".to_owned());
        }
        Ok(Self { actor, bank })
    }
}

struct Binding {
    session: w2_app::SessionId,
    source: Arc<NativeDirectory>,
    actors: Vec<ActorBankBinding>,
}
impl Binding {
    fn common_bank(&self, cue: &CommonCue) -> Result<&str, String> {
        match cue.source {
            CommonCueSource::Actor { team, worm } => self
                .actors
                .iter()
                .find(|binding| binding.actor == ActorAudioIdentity { team, worm })
                .map(|binding| binding.bank.as_str())
                .ok_or_else(|| "Committed common cue has no admitted actor source.".to_owned()),
            CommonCueSource::Team(team) => {
                let mut matches = self
                    .actors
                    .iter()
                    .filter(|binding| binding.actor.team == team);
                let first = matches
                    .next()
                    .ok_or("Committed common cue has no admitted team source.")?;
                if matches.any(|binding| binding.bank != first.bank) {
                    return Err("Committed common speech has ambiguous team banks.".to_owned());
                }
                Ok(&first.bank)
            }
            CommonCueSource::Environment | CommonCueSource::Entity { .. } if !cue.banked => Ok(""),
            CommonCueSource::Environment | CommonCueSource::Entity { .. } => {
                Err("The non-roster cue has no speech bank.".to_owned())
            }
        }
    }
}
#[derive(Clone)]
struct ActorEmission {
    actor: ActorAudioIdentity,
    entity: Option<EntityAudioIdentity>,
    words: [u32; 3],
    water_scalar: Option<u32>,
    effect_kind: Option<u32>,
    raw_effect: Option<[u32; 5]>,
}

#[derive(Clone)]
enum Emission {
    Actor(ActorEmission),
    Common(CommonCue),
    ///Original41d090: stop and clear the actor's retained314 sound.
    StopTool(ActorAudioIdentity),
    RejectedCommon {
        source: Option<CommonCueSource>,
        cue: u32,
        error: String,
    },
}

fn common_caption_origin(source: CommonCueSource) -> crate::desktop::match_ui::CaptionOrigin {
    use crate::desktop::match_ui::CaptionOrigin;
    match source {
        CommonCueSource::Actor { team, worm } => {
            CaptionOrigin::Actor(ActorAudioIdentity { team, worm })
        }
        CommonCueSource::Team(team) => CaptionOrigin::Team(team),
        CommonCueSource::Environment => CaptionOrigin::Environment,
        CommonCueSource::Entity { slot, appearance } => {
            CaptionOrigin::Entity(EntityAudioIdentity { slot, appearance })
        }
    }
}

/// Bounded read-only descriptions of a successful normal tick. Presentation
/// delivery survives deliberate replay audio discard; no backend is retained.
pub struct MatchDescriptionCommit {
    binding: Arc<Binding>,
    serial: u64,
    sounds: Vec<crate::desktop::match_ui::CaptionEvent>,
    visual_requests: Vec<(usize, w2_sim::worm_movement::MovementRequest)>,
    gameplay: Vec<crate::desktop::match_ui::GameplayNotice>,
}

impl MatchDescriptionCommit {
    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }
    pub(crate) fn belongs_to_session(&self, session: w2_app::SessionId) -> bool {
        self.binding.session == session
    }
    pub(crate) fn belongs_to_source(&self, source: &Arc<NativeDirectory>) -> bool {
        Arc::ptr_eq(&self.binding.source, source)
    }
    pub(crate) fn sounds(
        &self,
    ) -> impl Iterator<Item = crate::desktop::match_ui::CaptionEvent> + '_ {
        self.sounds.iter().copied()
    }
    ///Unrendered fall parameters remain explicit, ordered diagnostics.
    pub(crate) fn visual_requests(&self) -> &[(usize, w2_sim::worm_movement::MovementRequest)] {
        &self.visual_requests
    }
    pub(crate) fn gameplay(&self) -> &[crate::desktop::match_ui::GameplayNotice] {
        &self.gameplay
    }
    ///Presentation-only field mapping keeps the successful envelope and every
    ///notice's position. In particular a private stock suffix can be removed
    ///without hiding the public weapon/fuse/bounce/quantity status itself.
    pub(crate) fn map_gameplay(
        &self,
        map: impl FnMut(
            crate::desktop::match_ui::GameplayNotice,
        ) -> crate::desktop::match_ui::GameplayNotice,
    ) -> Self {
        Self {
            binding: Arc::clone(&self.binding),
            serial: self.serial,
            sounds: self.sounds.clone(),
            visual_requests: self.visual_requests.clone(),
            gameplay: self.gameplay.iter().copied().map(map).collect(),
        }
    }
    /// Borrowed presentation may hide a private notice after the authoritative
    /// receipt was committed. Keep the same source/session/serial and sounds.
    pub(crate) fn filtered_gameplay(
        &self,
        mut visible: impl FnMut(&crate::desktop::match_ui::GameplayNotice) -> bool,
    ) -> Self {
        Self {
            binding: Arc::clone(&self.binding),
            serial: self.serial,
            sounds: self.sounds.clone(),
            visual_requests: self.visual_requests.clone(),
            gameplay: self
                .gameplay
                .iter()
                .copied()
                .filter(|notice| visible(notice))
                .collect(),
        }
    }
}

/// Immutable presentation snapshot, constructible only after a successful tick.
/// Owns its checked source and ordered raw requests; contains no mutable engine.
#[derive(Clone)]
pub struct MovementAudioCommit {
    binding: Arc<Binding>,
    tick: TickIndex,
    serial: u64,
    emissions: Vec<Emission>,
    visual_requests: Vec<(usize, w2_sim::worm_movement::MovementRequest)>,
    /// Normal match's committed logical loop owners. None preserves the
    /// standalone movement producer's existing one-shot-only projection.
    effect_loops: Option<Vec<ActorAudioIdentity>>,
    ///41d050/45bfa0: committed coefficients of the SAME actor314 handles.
    ///No audio handle or playback result participates in simulation state.
    tool_loop_coefficients: Vec<(ActorAudioIdentity, i32)>,
    entity_sources: Option<(Vec<EntityAudioIdentity>, Vec<EntityAudioIdentity>)>,
    environment: Option<super::environment::EnvironmentAudioSnapshot>,
    /// Read-only normal state transitions delivered with the same committed
    /// session/tick envelope. Audio playback never consumes or changes these.
    gameplay: Vec<crate::desktop::match_ui::GameplayNotice>,
}
impl MovementAudioCommit {
    ///Standalone movement retains tick order; the normal host stamps its
    ///checked accepted-receipt/work boundary without changing the actual tick.
    #[cfg(test)]
    pub fn serial(&self) -> u64 {
        self.serial
    }
    pub(crate) fn set_presentation_serial(&mut self, serial: u64) {
        self.serial = serial;
    }
    /// Immutable committed requests, independent of mute/volume, decoding,
    /// backend success or playback stealing. No asset access occurs here.
    pub(crate) fn caption_events(
        &self,
    ) -> impl Iterator<Item = crate::desktop::match_ui::CaptionEvent> + '_ {
        use crate::desktop::match_ui::{CaptionEvent, CaptionOrigin};
        self.emissions
            .iter()
            .filter_map(|emission| {
                if let Emission::RejectedCommon { source, cue, .. } = emission {
                    let source = (*source)?;
                    return Some(CaptionEvent {
                        origin: common_caption_origin(source),
                        cue: *cue,
                        banked: false,
                        asset: None,
                    });
                }
                if let Emission::StopTool(_) = emission {
                    return None;
                }
                let Emission::Actor(emission) = emission else {
                    let Emission::Common(cue) = emission else {
                        unreachable!()
                    };
                    return Some(CaptionEvent {
                        origin: common_caption_origin(cue.source),
                        cue: cue.words[0],
                        banked: cue.banked,
                        asset: registered_cue_filename(cue.words[0], cue.banked),
                    });
                };
                let banked = emission.effect_kind.is_none()
                    && emission.water_scalar.is_none()
                    && emission.words[2] == 1;
                Some(CaptionEvent {
                    origin: emission
                        .entity
                        .map_or(CaptionOrigin::Actor(emission.actor), CaptionOrigin::Entity),
                    cue: emission.words[1],
                    banked,
                    asset: (emission.entity.is_some()
                        || (emission.words[0] == emission.actor.team
                            && self
                                .binding
                                .actors
                                .iter()
                                .any(|binding| binding.actor == emission.actor)
                            && (emission.effect_kind.is_some()
                                || emission.water_scalar.is_some()
                                || emission.words[2] <= 1)))
                        .then(|| super::registered_cue_filename(emission.words[1], banked))
                        .flatten(),
                })
            })
            .chain(
                self.environment
                    .iter()
                    .flat_map(|snapshot| &snapshot.effects)
                    .map(|words| CaptionEvent {
                        origin: CaptionOrigin::Environment,
                        cue: words[0],
                        banked: false,
                        asset: super::environment::registered_environment_filename(*words),
                    }),
            )
    }
    pub fn belongs_to_source(&self, source: &Arc<NativeDirectory>) -> bool {
        Arc::ptr_eq(&self.binding.source, source)
    }
    pub(crate) fn descriptions(&self) -> MatchDescriptionCommit {
        let mut sounds = std::collections::VecDeque::with_capacity(8);
        for event in self.caption_events() {
            if sounds.len() == 8 {
                sounds.pop_front();
            }
            sounds.push_back(event);
        }
        MatchDescriptionCommit {
            binding: Arc::clone(&self.binding),
            serial: self.serial,
            sounds: sounds.into_iter().collect(),
            visual_requests: self.visual_requests.clone(),
            gameplay: self.gameplay.clone(),
        }
    }
    pub(crate) fn capture_gameplay(
        &mut self,
        receipt: &crate::hotseat_match::MatchTickReceipt,
        removed_actors: &[[u32; 2]],
    ) {
        self.gameplay = crate::desktop::match_ui::project_gameplay_notices(receipt, removed_actors);
    }
    pub fn belongs_to_session(&self, session: w2_app::SessionId) -> bool {
        self.binding.session == session
    }
    ///Called only with an accepted MatchTickReceipt and the committed envelope.
    ///This retains no mutable rule owner and cannot publish provisional cues.
    pub(crate) fn capture_environment(&mut self, gain: i32, effects: &[[u32; 5]], crowd: i32) {
        self.environment = Some(super::environment::EnvironmentAudioSnapshot {
            gain,
            effects: effects.to_vec(),
            crowd,
        });
    }
}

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
    /// Only the client's actual successful tick callpoints construct snapshots.
    #[cfg(test)]
    pub(crate) fn capture<const N: usize>(
        &self,
        owner: &PreparedMovementSession<N>,
        report: &MovementTickReport,
        requests: &[(usize, w2_sim::worm_movement::MovementRequest)],
    ) -> MovementAudioCommit {
        self.capture_at_tick(owner, report.tick, requests)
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

/// Direct supported movement producer. The normal fixed-step runtime instead
/// attaches MovementAudioProjection to its existing authoritative session.
#[cfg(test)]
pub struct PreparedAudioProducer<const N: usize> {
    movement: PreparedMovementSession<N>,
    projection: MovementAudioProjection,
}
#[cfg(test)]
impl<const N: usize> PreparedAudioProducer<N> {
    pub fn new(
        session: w2_app::SessionId,
        movement: PreparedMovementSession<N>,
        source: Arc<NativeDirectory>,
        actors: Vec<ActorBankBinding>,
    ) -> Result<Self, String> {
        let projection = MovementAudioProjection::new(session, &movement, source, actors)?;
        Ok(Self {
            movement,
            projection,
        })
    }
    pub fn movement(&self) -> &PreparedMovementSession<N> {
        &self.movement
    }
    pub fn tick(
        &mut self,
        terrain: MovementTerrain<'_>,
        commands: &[MovementCommand],
    ) -> Result<(MovementTickReport, MovementAudioCommit), MovementSessionError> {
        let mut requests = Vec::new();
        let report = self
            .movement
            .tick_with_requests(terrain, commands, |slot, emitted| {
                requests.extend(emitted.iter().flatten().map(|request| (slot, *request)));
            })?;
        let commit = self.projection.capture(&self.movement, &report, &requests);
        Ok((report, commit))
    }
}

fn identity(owner: &PreparedMovement) -> ActorAudioIdentity {
    let entry = owner.words().body.contact.landing.entry;
    ActorAudioIdentity {
        team: entry.word_134,
        worm: entry.word_138,
    }
}

/// Session-local consumer; each committed admission is acknowledged once, including
/// failed presentation. A different producer cannot replay into this owner.
#[derive(Default)]
pub struct CommittedCueAudio {
    cues: CueAudio,
    binding: Option<Arc<Binding>>,
    last_serial: Option<u64>,
    environment_results: Vec<Result<super::EnvironmentPlayback, String>>,
    common_results: Vec<Result<super::CommonCuePlayback, String>>,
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
        self.last_serial = Some(commit.serial);
        self.common_results.clear();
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
                    let result = commit.binding.common_bank(cue).and_then(|bank| {
                        self.cues.play_common(
                            audio,
                            &commit.binding.source,
                            commit.tick,
                            *cue,
                            bank,
                        )
                    });
                    let error = result.as_ref().err().cloned();
                    self.common_results.push(result);
                    // Queued successes have no actor handle. Keep their typed
                    // receipt separate, like controller/environment playback.
                    return error.map_or(Ok(None), Err);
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
        self.environment_results.clear();
        if let Some(environment) = &commit.environment {
            self.environment_results = self.cues.present_environment(
                audio,
                &commit.binding.source,
                commit.tick,
                environment,
            );
            results.extend(
                self.environment_results
                    .iter()
                    .filter_map(|result| result.as_ref().err().map(|error| Err(error.clone()))),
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
    ) -> Vec<Result<super::EnvironmentPlayback, String>> {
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

    #[cfg(test)]
    pub fn environment_results(&self) -> &[Result<super::EnvironmentPlayback, String>] {
        &self.environment_results
    }
    #[cfg(test)]
    pub fn common_results(&self) -> &[Result<super::CommonCuePlayback, String>] {
        &self.common_results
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
