//! Committed movement audio and read-only description snapshots.
use super::super::*;
use crate::StringErr;
use std::sync::Arc;
use w2_formats::team::TeamRecord;

#[derive(Clone)]
pub struct ActorBankBinding {
    pub(super) actor: ActorAudioIdentity,
    pub(super) bank: String,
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

pub(super) struct Binding {
    pub(super) session: w2_app::SessionId,
    pub(super) source: Arc<NativeDirectory>,
    pub(super) actors: Vec<ActorBankBinding>,
}
impl Binding {
    pub(super) fn common_bank(&self, cue: &CommonCue) -> Result<&str, String> {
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
pub(super) struct ActorEmission {
    pub(super) actor: ActorAudioIdentity,
    pub(super) entity: Option<EntityAudioIdentity>,
    pub(super) words: [u32; 3],
    pub(super) water_scalar: Option<u32>,
    pub(super) effect_kind: Option<u32>,
    pub(super) raw_effect: Option<[u32; 5]>,
}

#[derive(Clone)]
pub(super) enum Emission {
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
    pub(super) binding: Arc<Binding>,
    pub(super) tick: TickIndex,
    pub(super) serial: u64,
    pub(super) emissions: Vec<Emission>,
    pub(super) visual_requests: Vec<(usize, w2_sim::worm_movement::MovementRequest)>,
    /// Normal match's committed logical loop owners. None preserves the
    /// standalone movement producer's existing one-shot-only projection.
    pub(super) effect_loops: Option<Vec<ActorAudioIdentity>>,
    ///41d050/45bfa0: committed coefficients of the SAME actor314 handles.
    ///No audio handle or playback result participates in simulation state.
    pub(super) tool_loop_coefficients: Vec<(ActorAudioIdentity, i32)>,
    pub(super) entity_sources: Option<(Vec<EntityAudioIdentity>, Vec<EntityAudioIdentity>)>,
    pub(super) environment: Option<super::super::environment::EnvironmentAudioSnapshot>,
    /// Read-only normal state transitions delivered with the same committed
    /// session/tick envelope. Audio playback never consumes or changes these.
    pub(super) gameplay: Vec<crate::desktop::match_ui::GameplayNotice>,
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
                        .then(|| super::super::registered_cue_filename(emission.words[1], banked))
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
                        asset: super::super::environment::registered_environment_filename(*words),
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
        self.environment = Some(super::super::environment::EnvironmentAudioSnapshot {
            gain,
            effects: effects.to_vec(),
            crowd,
        });
    }
}
