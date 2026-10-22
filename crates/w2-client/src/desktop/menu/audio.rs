//! Menu sound effects and speech, read from the player's own WAV files.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, mpsc};

use w2_assets::{AssetSource, NativeDirectory};
use w2_platform::audio::{AudioBackend, AudioFormat, AudioInput, AudioService};
use w2_platform::audio_settings::AudioChannel;

use super::widgets::Cue;

impl Cue {
    /// The effect sample for this cue.
    fn sample(self) -> &'static str {
        match self {
            Self::Move => "CursorSelect",
            Self::Confirm => "WormSelect",
            Self::Back => "TeamBounce",
            Self::Tab => "KeyClick",
            Self::Adjust => "TimerTick",
            Self::Toggle => "CrateImpact",
            Self::Denied => "WarningBeep",
            Self::Open => "Communicator",
            Self::Start => "Teleport",
            Self::Pop => "WormPop",
            Self::Boom => "Explosion1",
            Self::Splash => "Splash",
        }
    }

    /// Loudness relative to the sample as recorded.
    fn gain(self) -> f32 {
        match self {
            // Focus moves often; the hover tick sits under everything else.
            Self::Move => 0.5,
            _ => 1.0,
        }
    }

    const ALL: [Self; 12] = [
        Self::Move,
        Self::Confirm,
        Self::Back,
        Self::Tab,
        Self::Adjust,
        Self::Toggle,
        Self::Denied,
        Self::Open,
        Self::Start,
        Self::Pop,
        Self::Boom,
        Self::Splash,
    ];
}

/// A spoken line from the menu's voice bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    Hello,
    ComeOnThen,
    YesSir,
    Excellent,
    WatchThis,
    Hmm,
    Laugh,
    ByeBye,
    Incoming,
    Oops,
    Perfect,
}

impl Line {
    fn file(self) -> &'static str {
        match self {
            Self::Hello => "Hello",
            Self::ComeOnThen => "Comeonthen",
            Self::YesSir => "Yessir",
            Self::Excellent => "Excellent",
            Self::WatchThis => "Watchthis",
            Self::Hmm => "hmm",
            Self::Laugh => "Laugh",
            Self::ByeBye => "Byebye",
            Self::Incoming => "incoming",
            Self::Oops => "oops",
            Self::Perfect => "Perfect",
        }
    }

    const ALL: [Self; 11] = [
        Self::Hello,
        Self::ComeOnThen,
        Self::YesSir,
        Self::Excellent,
        Self::WatchThis,
        Self::Hmm,
        Self::Laugh,
        Self::ByeBye,
        Self::Incoming,
        Self::Oops,
        Self::Perfect,
    ];
}

/// The bank the menu speaks with.
const MENU_BANK: &str = "Cockney Wideboy";

type Samples = (HashMap<Cue, Arc<[u8]>>, HashMap<Line, Arc<[u8]>>);

#[derive(Default)]
pub(in crate::desktop) struct MenuAudio {
    source: Option<Arc<NativeDirectory>>,
    receiver: Option<mpsc::Receiver<Samples>>,
    effects: HashMap<Cue, Arc<[u8]>>,
    lines: HashMap<Line, Arc<[u8]>>,
    last_line: Option<std::time::Instant>,
    pub muted: bool,
    /// The menu's music is playing; cleared when a match or a preview takes
    /// over the music channel, so the menu restarts it on return.
    pub music_on: bool,
}

impl MenuAudio {
    pub fn set_source(&mut self, source: Option<Arc<NativeDirectory>>) {
        let same = match (&self.source, &source) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.source = source.clone();
        // A new data folder stops every channel; start the music again.
        self.music_on = false;
        self.effects.clear();
        self.lines.clear();
        self.receiver = source.map(|source| {
            let (sender, receiver) = mpsc::channel();
            let _ = std::thread::Builder::new()
                .name("menu-audio".into())
                .spawn(move || {
                    let read = |path: String| -> Option<Arc<[u8]>> {
                        source.read(&path).ok().map(|data| Arc::from(data.bytes))
                    };
                    let effects = Cue::ALL
                        .iter()
                        .filter_map(|cue| {
                            let bytes = read(format!("Data/Wav/Effects/{}.wav", cue.sample()))?;
                            let bytes = match cue.gain() {
                                1.0 => bytes,
                                gain => scale_wav(&bytes, gain).map_or(bytes, Arc::from),
                            };
                            Some((*cue, bytes))
                        })
                        .collect();
                    let lines = Line::ALL
                        .iter()
                        .filter_map(|line| {
                            let bytes =
                                read(format!("Data/Wav/Speech/{MENU_BANK}/{}.wav", line.file()))
                                    .or_else(|| {
                                        read(format!("Data/Wav/Speech/{}.wav", line.file()))
                                    })?;
                            Some((*line, bytes))
                        })
                        .collect();
                    let _ = sender.send((effects, lines));
                });
            receiver
        });
    }

    fn poll(&mut self) {
        if let Some(receiver) = &self.receiver
            && let Ok((effects, lines)) = receiver.try_recv()
        {
            self.effects = effects;
            self.lines = lines;
            self.receiver = None;
        }
    }

    pub fn cue<B: AudioBackend>(&mut self, service: &mut AudioService<B>, cue: Cue) {
        self.poll();
        if self.muted {
            return;
        }
        if let Some(bytes) = self.effects.get(&cue) {
            play(service, AudioChannel::Effects, bytes.clone());
        }
    }

    /// Speak a line, at most once every 600 ms.
    pub fn say<B: AudioBackend>(&mut self, service: &mut AudioService<B>, line: Line) {
        self.poll();
        if self.muted {
            return;
        }
        let now = std::time::Instant::now();
        if self
            .last_line
            .is_some_and(|last| now.duration_since(last).as_millis() < 600)
        {
            return;
        }
        if let Some(bytes) = self.lines.get(&line) {
            self.last_line = Some(now);
            play(service, AudioChannel::Speech, bytes.clone());
        }
    }
}

impl MenuAudio {
    /// Loop the menu music (Track 03) on the music channel.
    pub fn start_music<B: AudioBackend>(
        &mut self,
        service: &mut AudioService<B>,
        path: &w2_assets::AssetPath,
    ) {
        // The device opens shortly after launch; try again next frame.
        if service.status().device != w2_platform::audio::DeviceStatus::Ready {
            return;
        }
        self.music_on = true;
        let Some(source) = &self.source else {
            return;
        };
        let Ok(stream) = source.open_stream(path.as_str(), w2_platform::audio::MAX_INPUT_BYTES)
        else {
            return;
        };
        let bytes = stream.info().bytes;
        let format = if path.as_str().to_ascii_lowercase().ends_with(".wav") {
            AudioFormat::Wav
        } else {
            AudioFormat::Vorbis
        };
        if let Ok(input) = AudioInput::new(stream, bytes, format) {
            let _ = service.replace_looped(AudioChannel::Music, input);
        }
    }
}

fn play<B: AudioBackend>(service: &mut AudioService<B>, channel: AudioChannel, bytes: Arc<[u8]>) {
    let length = bytes.len() as u64;
    if let Ok(input) = AudioInput::new(Cursor::new(bytes), length, AudioFormat::Wav) {
        let _ = service.play(channel, input);
    }
}

/// A copy of a PCM WAV with every sample scaled by `gain`; `None` for any
/// other layout (the sample then plays as recorded).
fn scale_wav(bytes: &[u8], gain: f32) -> Option<Vec<u8>> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut out = bytes.to_vec();
    let mut bits = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = at + 8;
        let end = body.checked_add(size)?.min(bytes.len());
        if id == b"fmt " {
            if u16::from_le_bytes(bytes.get(body..body + 2)?.try_into().ok()?) != 1 {
                return None;
            }
            bits = Some(u16::from_le_bytes(
                bytes.get(body + 14..body + 16)?.try_into().ok()?,
            ));
        } else if id == b"data" {
            let data = &mut out[body..end];
            match bits? {
                8 => {
                    for sample in data.iter_mut() {
                        let centred = f32::from(*sample) - 128.0;
                        *sample = (centred * gain + 128.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
                16 => {
                    for pair in data.as_chunks_mut::<2>().0 {
                        let value = f32::from(i16::from_le_bytes(*pair)) * gain;
                        *pair = (value.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes();
                    }
                }
                _ => return None,
            }
            return Some(out);
        }
        at = body + size + (size & 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::scale_wav;

    fn wav(bits: u16, data: &[u8]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&22050u32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&bits.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(data);
        bytes
    }

    #[test]
    fn halves_sixteen_and_eight_bit_samples() {
        let loud = wav(16, &[0x00, 0x40, 0x00, 0xc0]);
        let quiet = scale_wav(&loud, 0.5).unwrap();
        assert_eq!(&quiet[quiet.len() - 4..], &[0x00, 0x20, 0x00, 0xe0]);
        let loud = wav(8, &[255, 128, 0]);
        let quiet = scale_wav(&loud, 0.5).unwrap();
        assert_eq!(&quiet[quiet.len() - 3..], &[192, 128, 64]);
        assert!(scale_wav(b"not a wav", 0.5).is_none());
    }
}
