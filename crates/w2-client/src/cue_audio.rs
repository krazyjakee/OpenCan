//! Checked presentation consumer for recovered movement cue requests.
//! Caller supplies a committed action identity; immutable movement/RNG state is
//! never borrowed mutably or changed in response to playback success/failure.

mod catalogue;
mod environment;
pub mod music;
pub mod producer;
#[cfg(test)]
mod tests;
pub use crate::hotseat_match::common_audio::{CommonCue, CommonCueDelivery, CommonCueSource};
pub use environment::EnvironmentPlayback;

use crate::StringErr;
use crate::bank_library::BankAudioResolver;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};
use w2_assets::{AssetPath, native::NativeDirectory};
use w2_platform::audio::{
    AudioBackend, AudioFormat, AudioInput, AudioService, MAX_CUE_BYTES, validate_cue_input,
};
use w2_platform::audio_settings::AudioChannel;
use w2_platform::original_audio::{OriginalAudio, RegisteredCue};
use w2_platform::sound_plan::SoundRequestWords;
use w2_sim::{TickIndex, worm_movement::PreparedMovement};

const MAX_ACTORS: usize = 128;
const MAX_REGISTRY: usize = 360;
const FIRST_SPEECH_SAMPLE: u16 = 87;
const MAX_CUE_CACHE_BYTES: usize = 32 * 1024 * 1024;

/// One retained asset mapping for both actual playback and non-audio
/// descriptions. File labels identify cues; they are not spoken transcripts.
pub(crate) fn registered_cue_filename(cue: u32, banked: bool) -> Option<&'static str> {
    if cue & !0x1ffff != 0
        || (cue & 0x10000 != 0
            && (banked
                || !matches!(cue & 0xffff, 0x15 | 0x1d..=0x1e | 0x21..=0x22 | 0x2d..=0x2f | 0x34)))
    {
        return None;
    }
    catalogue::filename(cue & 0xffff, banked)
}

//4580f0/458af0/458680 queue these exact world sounds with priority2.
//44e1d0/query220 establishes each global registration. Forward the actual
//priority into the SAME allocator; no family-specific audio backend exists.
fn supported_raw_effect_kind(cue: u32, kind: u32) -> bool {
    matches!(kind, 0 | 1 | 3 | 4 | 5)
        || (kind == 2
            && matches!(
                cue,
                0x11 | 0x12 | 0x13 | 0x14 | 0x1b | 0x1d | 0x21 | 0x23 | 0x45 | 0x47
            ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorAudioIdentity {
    pub team: u32,
    pub worm: u32,
}
///Logical existing registry appearance, independent from roster speech IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityAudioIdentity {
    pub slot: usize,
    pub appearance: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CuePlayback {
    pub tick: TickIndex,
    pub actor: ActorAudioIdentity,
    pub entity: Option<EntityAudioIdentity>,
    pub cue: u32,
    pub banked: bool,
    pub sample: u16,
    pub handle: u32,
    pub path: AssetPath,
    pub used_default: bool,
}

/// Queue admission has a voice slot but no retained actor handle. Direct
/// admission keeps the existing actor handle; neither enters match state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonCuePlayback {
    pub tick: TickIndex,
    pub source: CommonCueSource,
    pub words: [u32; 5],
    pub banked: bool,
    pub sample: u16,
    pub handle: Option<u32>,
    pub voice_slot: Option<usize>,
    pub path: AssetPath,
    pub used_default: bool,
}
pub struct CueRequest<'a> {
    pub tick: TickIndex,
    pub actor: ActorAudioIdentity,
    pub cue: u32,
    pub banked: bool,
    pub bank: &'a str,
}
#[derive(Clone)]
struct SpeechSample {
    key: String,
    sample: u16,
}
struct ActorVoice {
    actor: ActorAudioIdentity,
    entity: Option<EntityAudioIdentity>,
    handle: u32,
    looping: bool,
    ///The actor's retained314 tool handle (41d050), distinct from its318
    ///voice: every loop, and one-shot41d050 sounds such as the powerups.
    tool: bool,
    source_bound: bool,
}

#[derive(Default)]
pub struct CueAudio {
    original: OriginalAudio,
    registry: Vec<SpeechSample>,
    actors: Vec<ActorVoice>,
    bank_resolver: Option<Arc<BankAudioResolver>>,
    environment_handles: [Option<u32>; 4],
    byte_cache: CueByteCache,
}
impl CueAudio {
    /// Only the host installs a durably saved library snapshot. Replacing it
    /// changes future byte resolution, never cue identities or active voices.
    pub fn set_bank_resolver(&mut self, resolver: Option<Arc<BankAudioResolver>>) {
        self.bank_resolver = resolver;
    }

    /// Pin the cue byte cache to a live `NativeDirectory` allocation so cache
    /// lookups cannot alias a dropped directory reused at the same address.
    pub fn bind_source(&mut self, source: &Arc<NativeDirectory>) {
        self.byte_cache.bind_source(source);
    }

    /// Resolve selected/default speech before releasing the previous actor cue.
    /// Supported IDs come from original44ea00/44e1d0, never WDB list ordinals.
    pub fn play<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        request: CueRequest<'_>,
    ) -> Result<CuePlayback, String> {
        self.play_with_parameters(audio, source, request, 3, 65536, 65536)
    }

    /// Original414980 forwards these exact five request words through45c000.
    /// Keep its priority/scalar words separate from ordinary bank speech.
    pub(crate) fn play_water_change<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        request: CueRequest<'_>,
        scalar_word_4: u32,
    ) -> Result<CuePlayback, String> {
        if request.banked || !matches!(request.cue, 0x19 | 0x1a) {
            return Err("The committed water sound parameters are unsupported.".to_owned());
        }
        self.play_with_parameters(audio, source, request, 0, 65536, scalar_word_4)
    }

    /// Selected45c000 request emitted by the committed normal melee owner.
    /// Kind and scale remain actual request words, not new gameplay state.
    pub(crate) fn play_match_effect<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        request: CueRequest<'_>,
        kind: u32,
    ) -> Result<CuePlayback, String> {
        if request.banked || !matches!(kind, 1 | 3 | 5) {
            return Err("The committed effect kind is unsupported.".to_owned());
        }
        let scale = if kind == 5 && request.cue == 0x17 {
            0x20000
        } else {
            0x10000
        };
        self.play_with_parameters(audio, source, request, kind, scale, 0x10000)
    }

    /// The fire producer preserves all45c000 queue words. Its retirement kind1
    /// is unity frequency; it never inherits the distinct melee kind5/23 scale.
    pub(crate) fn play_raw_match_effect<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        request: CueRequest<'_>,
        words: [u32; 5],
    ) -> Result<CuePlayback, String> {
        //43d620 never reads the fifth word: every voice starts at SetPan(0)
        //with no position, so it is forwarded and ignored, never guessed.
        if request.banked
            || request.cue != words[0]
            || !supported_raw_effect_kind(words[0], words[1])
        {
            return Err("The committed raw match effect is unsupported.".to_owned());
        }
        //41d050 releases the actor's prior314 BEFORE45bf60 tries the new
        //resource. A missing replacement must not leave the old tool running.
        self.stop_tool(audio, request.actor)?;
        self.play_with_entity(
            audio, source, request, words[1], words[2], words[3], None, true,
        )
    }

    ///Original41d090 (and41d050's prefix): stop and clear the actor's
    ///retained314 tool sound, looping or one-shot. Absent is not an error.
    pub(crate) fn stop_tool<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        actor: ActorAudioIdentity,
    ) -> Result<(), String> {
        if let Some(index) = self
            .actors
            .iter()
            .position(|voice| voice.actor == actor && voice.entity.is_none() && voice.tool)
        {
            let prior = self.actors.remove(index);
            self.original.release(audio, prior.handle).string_err()?;
        }
        Ok(())
    }

    fn play_with_parameters<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        request: CueRequest<'_>,
        word_2: u32,
        word_3: u32,
        word_4: u32,
    ) -> Result<CuePlayback, String> {
        self.play_with_entity(audio, source, request, word_2, word_3, word_4, None, false)
    }

    fn play_entity_raw<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        request: CueRequest<'_>,
        words: [u32; 5],
        entity: EntityAudioIdentity,
    ) -> Result<CuePlayback, String> {
        if request.banked
            || request.cue != words[0]
            || !supported_raw_effect_kind(words[0], words[1])
        {
            return Err("The entity sound producer is unsupported.".to_owned());
        }
        //413c00/flight start releases its old source channel BEFORE trying
        //the replacement resource. Failure cannot leave the old128 playing.
        let looping = words[0] & 0x10000 != 0;
        if matches!(words[1], 0 | 4)
            && let Some(index) = self.actors.iter().position(|voice| {
                voice.entity == Some(entity) && voice.source_bound && voice.looping == looping
            })
        {
            let old = self.actors.remove(index);
            self.original.release(audio, old.handle).string_err()?;
        }
        self.play_with_entity(
            audio,
            source,
            request,
            words[1],
            words[2],
            words[3],
            Some(entity),
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn play_with_entity<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        request: CueRequest<'_>,
        word_2: u32,
        word_3: u32,
        word_4: u32,
        entity: Option<EntityAudioIdentity>,
        tool_314: bool,
    ) -> Result<CuePlayback, String> {
        let CueRequest {
            tick,
            actor,
            cue,
            banked,
            bank,
        } = request;
        // Original firing stores its loop handle separately from actor speech.
        // A hurt/charge voice must not steal a running Uzi/Minigun loop.
        let looping = !banked && cue & 0x10000 != 0;
        let tool = looping || tool_314;
        if cue & !0x1ffff != 0
            || (cue & 0x10000 != 0
                && (banked
                    || !matches!(cue & 0xffff, 0x15 | 0x1d..=0x1e | 0x21..=0x22 | 0x2d..=0x2f | 0x34)))
        {
            return Err("The committed cue has unsupported playback flags.".to_owned());
        }
        let source_bound = entity.is_some() && matches!(word_2, 0 | 4);
        let replace = entity.is_none() || source_bound;
        if !(replace
            && self.actors.iter().any(|voice| {
                voice.actor == actor
                    && voice.entity == entity
                    && voice.source_bound == source_bound
                    && voice.tool == tool
            }))
            && self.actors.len() >= MAX_ACTORS * 2
        {
            return Err("Presentation actor voice capacity exceeded.".to_owned());
        }
        self.actors.try_reserve(1).string_err()?;
        let (sample, channel, path, input, used_default) =
            self.resolve_sample(source, cue, banked, bank)?;
        self.original.update(audio);
        if replace
            && let Some(index) = self.actors.iter().position(|voice| {
                voice.actor == actor
                    && voice.entity == entity
                    && voice.source_bound == source_bound
                    && voice.tool == tool
            })
        {
            let prior = self.actors.remove(index);
            self.original.release(audio, prior.handle).string_err()?;
        }
        let words = SoundRequestWords {
            flags_and_id: u32::from(sample) | if looping { 0x10000 } else { 0 },
            word_2,
            word_3,
            word_4,
            word_5: 0,
        };
        let handle = self
            .original
            .play_handle(
                audio,
                words,
                RegisteredCue {
                    sample,
                    channel,
                    input,
                },
            )
            .string_err()?;
        self.actors.push(ActorVoice {
            actor,
            entity,
            handle,
            looping,
            tool,
            source_bound,
        });
        Ok(CuePlayback {
            tick,
            actor,
            entity,
            cue,
            banked,
            sample,
            handle,
            path,
            used_default,
        })
    }

    fn resolve_sample(
        &mut self,
        source: &NativeDirectory,
        cue: u32,
        banked: bool,
        bank: &str,
    ) -> Result<(u16, AudioChannel, AssetPath, AudioInput, bool), String> {
        if banked {
            let filename = registered_cue_filename(cue, banked)
                .ok_or_else(|| format!("Unsupported original speech cue {cue:#x}."))?;
            let (sample, path, input, fallback) = self.speech(source, bank, filename)?;
            Ok((sample, AudioChannel::Speech, path, input, fallback))
        } else {
            let filename = registered_cue_filename(cue, banked)
                .ok_or_else(|| format!("Unsupported original effect cue {cue:#x}."))?;
            let path = AssetPath::parse(&format!("Data/Wav/Effects/{filename}")).string_err()?;
            let (path, input) = match self
                .bank_resolver
                .as_ref()
                .map(|resolver| resolver.resolve(source, AudioChannel::Effects, bank, filename))
                .transpose()?
                .flatten()
            {
                Some(resolved) => (
                    resolved.path,
                    validate_cue_input(AudioChannel::Effects, resolved.input).string_err()?,
                ),
                None => {
                    let input =
                        self.byte_cache
                            .validated_input(source, &path, AudioChannel::Effects)?;
                    (path, input)
                }
            };
            Ok((cue as u16, AudioChannel::Effects, path, input, false))
        }
    }

    fn play_common<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        source: &NativeDirectory,
        tick: TickIndex,
        cue: CommonCue,
        bank: &str,
    ) -> Result<CommonCuePlayback, String> {
        //The fifth word reaches43d620 unread (centre pan, no attenuation).
        if cue.delivery == CommonCueDelivery::Direct {
            let CommonCueSource::Actor { team, worm } = cue.source else {
                return Err("Direct speech needs an actual actor source.".to_owned());
            };
            let played = self.play_with_parameters(
                audio,
                source,
                CueRequest {
                    tick,
                    actor: ActorAudioIdentity { team, worm },
                    cue: cue.words[0],
                    banked: cue.banked,
                    bank,
                },
                cue.words[1],
                cue.words[2],
                cue.words[3],
            )?;
            return Ok(CommonCuePlayback {
                tick,
                source: cue.source,
                words: cue.words,
                banked: cue.banked,
                sample: played.sample,
                handle: Some(played.handle),
                voice_slot: None,
                path: played.path,
                used_default: played.used_default,
            });
        }
        // The queued45c000 wrapper clears the loop bit and owns no318/314
        // actor handle. A queued announcement must not interrupt direct speech.
        registered_cue_filename(cue.words[0], cue.banked)
            .ok_or("The common cue identity or playback flags are unsupported.")?;
        let (sample, channel, path, input, used_default) =
            self.resolve_sample(source, cue.words[0], cue.banked, bank)?;
        let words = w2_platform::sound_plan::sound_play_request(SoundRequestWords {
            flags_and_id: u32::from(sample) | (cue.words[0] & 0x10000),
            word_2: cue.words[1],
            word_3: cue.words[2],
            word_4: cue.words[3],
            word_5: cue.words[4],
        });
        let slot = self
            .original
            .play(
                audio,
                words,
                RegisteredCue {
                    sample,
                    channel,
                    input,
                },
            )
            .string_err()?;
        Ok(CommonCuePlayback {
            tick,
            source: cue.source,
            words: cue.words,
            banked: cue.banked,
            sample,
            handle: None,
            voice_slot: Some(slot),
            path,
            used_default,
        })
    }

    fn speech(
        &mut self,
        source: &NativeDirectory,
        bank: &str,
        filename: &str,
    ) -> Result<(u16, AssetPath, AudioInput, bool), String> {
        let selected = if bank.is_empty() {
            None
        } else {
            let checked = AssetPath::parse(bank).string_err()?;
            if checked.as_str().contains('/') {
                return Err("Choose one speech bank folder.".to_owned());
            }
            Some((
                format!("{bank}\\\\{filename}"),
                AssetPath::parse(&format!("Data/Wav/Speech/{bank}/{filename}")).string_err()?,
            ))
        };
        let mut first_error = None;
        if let Some((key, path)) = selected {
            let resolved = match self.bank_resolver.as_ref() {
                Some(resolver) => resolver.resolve(source, AudioChannel::Speech, bank, filename),
                None => Ok(None),
            };
            let registration = match resolved {
                Ok(Some(resolved)) => validate_cue_input(AudioChannel::Speech, resolved.input)
                    .string_err()
                    .and_then(|input| self.register_input(key, resolved.path, input)),
                Ok(None) => self.register(source, key, path),
                Err(error) => Err(error),
            };
            match registration {
                Ok((sample, path, input)) => return Ok((sample, path, input, false)),
                Err(error) => first_error = Some(error),
            }
        }
        let path = AssetPath::parse(&format!("Data/Wav/Speech/{filename}")).string_err()?;
        self.register(source, filename.to_owned(), path)
            .map(|(sample, path, input)| (sample, path, input, !bank.is_empty()))
            .map_err(|error| {
                first_error.map_or_else(
                    || error.clone(),
                    |selected| format!("Selected bank: {selected}; default bank: {error}"),
                )
            })
    }

    fn register(
        &mut self,
        source: &NativeDirectory,
        key: String,
        path: AssetPath,
    ) -> Result<(u16, AssetPath, AudioInput), String> {
        let input = self
            .byte_cache
            .validated_input(source, &path, AudioChannel::Speech)?;
        self.register_input(key, path, input)
    }

    fn register_input(
        &mut self,
        key: String,
        path: AssetPath,
        input: AudioInput,
    ) -> Result<(u16, AssetPath, AudioInput), String> {
        // The original key combines narrow bank bytes and an ASCII filename.
        // Count that encoding, not the expanded UTF8 used by native paths.
        let encoded = w2_formats::legacy_text::encode_windows1252(&key).string_err()?;
        if encoded.len() > 63 {
            return Err("Speech key exceeds its supported 63-byte profile.".to_owned());
        }
        if let Some(sample) = self.registry.iter_mut().find(|sample| sample.key == key) {
            return Ok((sample.sample, path, input));
        }
        if self.registry.len() >= MAX_REGISTRY {
            return Err("Speech registration capacity exceeded.".to_owned());
        }
        self.registry.try_reserve(1).string_err()?;
        let sample = FIRST_SPEECH_SAMPLE + self.registry.len() as u16;
        self.registry.push(SpeechSample { key, sample });
        Ok((sample, path, input))
    }

    ///Each worm visit (41d5f7..41d663) releases its retained314/318 sound
    ///once45bfc0 reports it finished. Until then a finished handled buffer
    ///keeps one of the eight voices, and a full set makes every new sound
    ///steal the same last slot, cutting off the one before it.
    fn release_finished_actor_voices<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
    ) -> Result<(), String> {
        let mut index = 0;
        while index < self.actors.len() {
            let voice = &self.actors[index];
            if voice.entity.is_none()
                && !voice.looping
                && self.original.finished(audio, voice.handle).string_err()?
            {
                let voice = self.actors.remove(index);
                self.original.release(audio, voice.handle).string_err()?;
            } else {
                index += 1;
            }
        }
        Ok(())
    }

    /// Projected after a successful normal-match tick. A failed or retried
    /// tick cannot stop a voice; native handles never enter authoritative state.
    fn retain_effect_loops<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        active: &[ActorAudioIdentity],
    ) -> Result<(), String> {
        let mut index = 0;
        while index < self.actors.len() {
            let voice = &self.actors[index];
            if voice.entity.is_none() && voice.looping && !active.contains(&voice.actor) {
                let voice = self.actors.remove(index);
                self.original.release(audio, voice.handle).string_err()?;
            } else {
                index += 1;
            }
        }
        Ok(())
    }

    fn retain_entity_sources<B: AudioBackend>(
        &mut self,
        audio: &mut AudioService<B>,
        alive: &[EntityAudioIdentity],
        loops: &[EntityAudioIdentity],
    ) -> Result<(), String> {
        let mut index = 0;
        while index < self.actors.len() {
            let voice = &self.actors[index];
            // Every object's 3ea reaches 413e50, which releases its handle12c
            // once 45bfc0 reports it finished (413e98..413ec4). Holding a
            // finished contact sound until its crate, mine, drum or grave is
            // removed ran out of handles and silenced the match (#95).
            let ended = voice.entity.is_some()
                && self.original.finished(audio, voice.handle).string_err()?;
            if ended
                || voice.entity.is_some_and(|entity| {
                    voice.source_bound
                        && (!alive.contains(&entity) || (voice.looping && !loops.contains(&entity)))
                })
            {
                let voice = self.actors.remove(index);
                self.original.release(audio, voice.handle).string_err()?;
            } else {
                index += 1;
            }
        }
        Ok(())
    }

    pub fn stop<B: AudioBackend>(&mut self, audio: &mut AudioService<B>) {
        self.original.stop_all(audio);
        self.actors.clear();
        self.environment_handles.fill(None);
        self.byte_cache.clear_entries();
    }
}

#[derive(Default)]
struct CueByteCache {
    bound_source: Option<Weak<NativeDirectory>>,
    entries: HashMap<String, (u64, Arc<[u8]>)>,
    order: VecDeque<String>,
    bytes: usize,
}

impl CueByteCache {
    fn bind_source(&mut self, source: &Arc<NativeDirectory>) {
        let same = self
            .bound_source
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|bound| Arc::ptr_eq(&bound, source));
        if !same {
            self.clear_entries();
            self.bound_source = Some(Arc::downgrade(source));
        }
    }

    fn clear_entries(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.bytes = 0;
    }

    fn remove(&mut self, key: &str) {
        if let Some((_, previous)) = self.entries.remove(key) {
            self.bytes = self.bytes.saturating_sub(previous.len());
            self.order.retain(|existing| existing != key);
        }
    }

    fn matches_bound(&mut self, source: &NativeDirectory) -> bool {
        let Some(weak) = &self.bound_source else {
            return false;
        };
        let Some(bound) = weak.upgrade() else {
            self.bound_source = None;
            self.clear_entries();
            return false;
        };
        std::ptr::eq(bound.as_ref(), source)
    }

    fn validated_input(
        &mut self,
        source: &NativeDirectory,
        path: &AssetPath,
        channel: AudioChannel,
    ) -> Result<AudioInput, String> {
        if !self.matches_bound(source) {
            let stream = source
                .open_stream(path.as_str(), MAX_CUE_BYTES)
                .string_err()?;
            let bytes = stream.info().bytes;
            let input = AudioInput::new(stream, bytes, AudioFormat::Wav).string_err()?;
            return validate_cue_input(channel, input).string_err();
        }
        let info = source.info(path.as_str()).string_err()?;
        let cached = self
            .entries
            .get(&info.path)
            .filter(|(cached_bytes, _)| *cached_bytes == info.bytes)
            .map(|(_, data)| Arc::clone(data));
        if let Some(data) = cached {
            if let Err(error) = source.validate(path.as_str()) {
                self.remove(&info.path);
                return Err(error.to_string());
            }
            let input = AudioInput::new(std::io::Cursor::new(data), info.bytes, AudioFormat::Wav)
                .string_err()?;
            return validate_cue_input(channel, input).string_err();
        }
        let mut stream = source
            .open_stream(path.as_str(), MAX_CUE_BYTES)
            .string_err()?;
        let key = stream.info().path.clone();
        let bytes = stream.info().bytes;
        let len = usize::try_from(bytes).map_err(|_| "Audio cue exceeds memory capacity.")?;
        let mut raw = Vec::new();
        raw.try_reserve_exact(len).string_err()?;
        std::io::Read::read_to_end(&mut stream, &mut raw).string_err()?;
        if raw.len() as u64 != bytes {
            return Err(
                "The audio file length changed. Inspect your data folder again.".to_owned(),
            );
        }
        let data: Arc<[u8]> = Arc::from(raw);
        let input = AudioInput::new(
            std::io::Cursor::new(Arc::clone(&data)),
            bytes,
            AudioFormat::Wav,
        )
        .string_err()?;
        let validated = validate_cue_input(channel, input).string_err()?;
        self.insert(key, bytes, data);
        Ok(validated)
    }

    fn insert(&mut self, key: String, size: u64, data: Arc<[u8]>) {
        if data.len() > MAX_CUE_CACHE_BYTES {
            return;
        }
        self.remove(&key);
        while self.bytes + data.len() > MAX_CUE_CACHE_BYTES {
            let Some(oldest) = self.order.pop_front() else {
                self.entries.clear();
                self.bytes = 0;
                break;
            };
            if let Some((_, removed)) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.len());
            }
        }
        self.bytes += data.len();
        self.order.push_back(key.clone());
        self.entries.insert(key, (size, data));
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use std::io::{Read, Seek};

    fn read_audio_bytes(input: AudioInput) -> Vec<u8> {
        let (mut reader, _, _) = input.into_parts();
        reader.rewind().unwrap();
        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();
        out
    }

    #[test]
    fn cached_wav_is_revalidated_and_rejects_on_disk_modification() {
        let wav_path = "Data/Wav/Effects/CrateImpact.wav";
        let root = crate::test_support::TestDirectory::with_files(
            "w2-cue-cache-validate",
            &[(wav_path, crate::bank_library::tests::pcm(1000))],
        );
        let source = Arc::new(NativeDirectory::open(&root).unwrap());
        let asset_path = AssetPath::parse(wav_path).unwrap();
        let mut cache = CueByteCache::default();
        cache.bind_source(&source);

        cache
            .validated_input(&source, &asset_path, AudioChannel::Effects)
            .unwrap();
        assert_eq!(cache.entries.len(), 1);
        cache
            .validated_input(&source, &asset_path, AudioChannel::Effects)
            .unwrap();

        let mut modified = crate::bank_library::tests::pcm(1000);
        modified.extend_from_slice(&[0_u8; 4]);
        std::fs::write(root.join(wav_path), modified).unwrap();

        let error = cache
            .validated_input(&source, &asset_path, AudioChannel::Effects)
            .err()
            .expect("modified file on disk must not be served from cache");
        assert!(
            error.contains("changed"),
            "expected source-changed error, got: {error}"
        );
        assert!(cache.entries.is_empty());
        assert!(cache.order.is_empty());
        assert_eq!(cache.bytes, 0);
    }

    #[test]
    fn dropped_bound_source_cannot_alias_replacement_directory() {
        let wav_path = "Data/Wav/Effects/CrateImpact.wav";
        let bytes_a = crate::bank_library::tests::pcm(1000);
        let bytes_b = crate::bank_library::tests::pcm(2000);
        assert_eq!(bytes_a.len(), bytes_b.len());
        assert_ne!(bytes_a, bytes_b);

        let dir_a = crate::test_support::TestDirectory::with_files(
            "w2-cue-cache-aba-a",
            &[(wav_path, bytes_a.clone())],
        );
        let dir_b = crate::test_support::TestDirectory::with_files(
            "w2-cue-cache-aba-b",
            &[(wav_path, bytes_b.clone())],
        );
        let asset_path = AssetPath::parse(wav_path).unwrap();
        let mut cache = CueByteCache::default();

        {
            let source_a = Arc::new(NativeDirectory::open(&dir_a).unwrap());
            cache.bind_source(&source_a);
            let input_a = cache
                .validated_input(&source_a, &asset_path, AudioChannel::Effects)
                .unwrap();
            assert_eq!(read_audio_bytes(input_a), bytes_a);
            assert_eq!(cache.entries.len(), 1);
        }

        let source_b = Arc::new(NativeDirectory::open(&dir_b).unwrap());
        let input_b = cache
            .validated_input(&source_b, &asset_path, AudioChannel::Effects)
            .unwrap();
        assert_eq!(read_audio_bytes(input_b), bytes_b);
        assert!(cache.entries.is_empty());

        cache.bind_source(&source_b);
        let input_b_cached = cache
            .validated_input(&source_b, &asset_path, AudioChannel::Effects)
            .unwrap();
        assert_eq!(read_audio_bytes(input_b_cached), bytes_b);
        assert_eq!(cache.entries.len(), 1);
    }

    #[test]
    fn reinserting_existing_key_deduplicates_fifo_order() {
        let mut cache = CueByteCache::default();
        cache.insert("a".to_owned(), 4, Arc::from(vec![1_u8; 4]));
        cache.insert("b".to_owned(), 4, Arc::from(vec![2_u8; 4]));
        cache.insert("a".to_owned(), 6, Arc::from(vec![3_u8; 6]));

        assert_eq!(cache.entries.len(), 2);
        assert_eq!(cache.order.len(), 2);
        assert_eq!(cache.order[0], "b");
        assert_eq!(cache.order[1], "a");
        assert_eq!(cache.bytes, 10);
    }
}
