//! Frontend41f99f's selected filenames, through the sole bounded audio reader.
use super::*;
use crate::StringErr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontendWaveformCue {
    YesSir,
    OhDear,
    ByeBye,
    Laugh,
    Hello,
    Nooo,
    TeamDrop,
    PlayerHighlight,
    CowMoo,
    PlayerJoined,
    PlayerLeft,
    SnotPlop,
    SuddenDeath,
    KeyClick,
    Communicator,
    Teleport,
    SheepBaa,
    CrossImpact,
    CrateImpact,
    WormDie,
    BlowTorch,
    SpeechOhDear,
    SpeechLaugh,
    ShotgunReload,
    ShotgunFire,
    Ricochet,
    FirePunchImpact,
    Explosion,
}

impl FrontendWaveformCue {
    pub fn from_event(event: u32) -> Option<Self> {
        match event {
            0 => Some(Self::YesSir),
            1 => Some(Self::OhDear),
            2 => Some(Self::ByeBye),
            3 => Some(Self::Laugh),
            4 => Some(Self::Hello),
            5 | 6 | 8 | 21 | 22 | 25 => Some(Self::CrateImpact),
            7 | 19 => Some(Self::Nooo),
            9 => Some(Self::TeamDrop),
            10 => Some(Self::PlayerHighlight),
            11 => Some(Self::CowMoo),
            12 => Some(Self::PlayerJoined),
            13 => Some(Self::PlayerLeft),
            14 => Some(Self::SnotPlop),
            15 => Some(Self::SuddenDeath),
            16 => Some(Self::KeyClick),
            17 => Some(Self::Communicator),
            18 => Some(Self::Teleport),
            23 => Some(Self::SheepBaa),
            24 => Some(Self::CrossImpact),
            26 => Some(Self::WormDie),
            27 => Some(Self::BlowTorch),
            _ => None,
        }
    }

    pub fn from_variant(
        event: u32,
        variant: Option<w2_content::frontend_waveform::WaveformVariant>,
    ) -> Option<Self> {
        use w2_content::frontend_waveform::{VariantKind, WaveformVariant};
        match (event, variant) {
            (
                20,
                Some(WaveformVariant {
                    kind: VariantKind::Speech,
                    ordinal,
                }),
            ) => match ordinal {
                0 => Some(Self::SpeechOhDear),
                1 => Some(Self::SpeechLaugh),
                2 => Some(Self::ByeBye),
                3 => Some(Self::Nooo),
                _ => None,
            },
            (
                28,
                Some(WaveformVariant {
                    kind: VariantKind::Effects,
                    ordinal,
                }),
            ) => match ordinal {
                0 => Some(Self::ShotgunReload),
                1 => Some(Self::ShotgunFire),
                2 => Some(Self::Ricochet),
                3 => Some(Self::FirePunchImpact),
                4 => Some(Self::Explosion),
                _ => None,
            },
            (_, None) => Self::from_event(event),
            _ => None,
        }
    }

    pub fn path(self) -> &'static str {
        match self {
            Self::YesSir => "Data/Wav/Speech/YesSir.wav",
            Self::OhDear => "Data/Wav/Effects/OhDear.wav",
            Self::ByeBye => "Data/Wav/Speech/ByeBye.wav",
            Self::Laugh => "Data/Wav/Effects/Laugh.wav",
            Self::Hello => "Data/Wav/Speech/Hello.wav",
            Self::Nooo => "Data/Wav/Speech/Nooo.wav",
            Self::TeamDrop => "Data/Wav/Effects/TeamDrop.wav",
            Self::PlayerHighlight => "Data/Wav/Effects/WormImpact.wav",
            Self::CowMoo => "Data/Wav/Effects/CowMoo.wav",
            Self::PlayerJoined => "Data/Wav/Effects/OldWoman.wav",
            Self::PlayerLeft => "Data/Wav/Effects/PigeonCoo.wav",
            Self::SnotPlop => "Data/Wav/Effects/SnotPlop.wav",
            Self::SuddenDeath => "Data/Wav/Effects/SuddenDeath.wav",
            Self::KeyClick => "Data/Wav/Effects/KeyClick.wav",
            Self::Communicator => "Data/Wav/Effects/Communicator.wav",
            Self::Teleport => "Data/Wav/Effects/Teleport.wav",
            Self::SheepBaa => "Data/Wav/Effects/SheepBaa.wav",
            Self::CrossImpact => "Data/Wav/Effects/CrossImpact.wav",
            Self::CrateImpact => "Data/Wav/Effects/CrateImpact.wav",
            Self::WormDie => "Data/Wav/Effects/WormDiePart3.wav",
            Self::BlowTorch => "Data/Wav/Effects/BlowTorch.wav",
            Self::SpeechOhDear => "Data/Wav/Speech/OhDear.wav",
            Self::SpeechLaugh => "Data/Wav/Speech/Laugh.wav",
            Self::ShotgunReload => "Data/Wav/Effects/ShotgunReload.wav",
            Self::ShotgunFire => "Data/Wav/Effects/ShotgunFire.wav",
            Self::Ricochet => "Data/Wav/Effects/Ricochet.wav",
            Self::FirePunchImpact => "Data/Wav/Effects/FirePunchImpact.wav",
            Self::Explosion => "Data/Wav/Effects/Explosion3.wav",
        }
    }
}

impl SourceWorker {
    pub fn frontend_waveform(
        &mut self,
        source: Arc<NativeDirectory>,
        cue: FrontendWaveformCue,
        request: u64,
    ) -> Result<(), String> {
        self.start_context(move |context| {
            context.checkpoint()?;
            let Inspection::Audio { input, info, .. } =
                inspect_audio(&source, cue.path(), AudioChannel::Effects)?
            else {
                unreachable!("audio reader returns audio")
            };
            // Decode admission runs off the UI thread even if no output device
            // exists. Validation returns the same bounded streaming input.
            let input = w2_platform::audio::validate_cue_input(AudioChannel::Effects, input)
                .string_err()?;
            context.checkpoint()?;
            Ok(Inspection::FrontendWaveform {
                cue,
                request,
                input,
                info,
            })
        })
    }
}
