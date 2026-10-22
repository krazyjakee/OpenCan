//! Gentle menu interaction sounds, synthesised at startup.
//!
//! Each cue is a few sine partials with a soft attack and an exponential
//! decay, quiet enough to sit under music and speech. Nothing is read from
//! the game or shipped as a file; the bytes are a 16-bit mono PCM WAV built in
//! memory.

use super::widgets::Cue;

const RATE: u32 = 44_100;

/// One tone: a pitch glide over its length, with harmonics and a decay.
#[derive(Clone, Copy)]
struct Tone {
    /// Start time in seconds.
    at: f32,
    length: f32,
    /// Pitch at the start and end, in hertz (glides exponentially).
    from: f32,
    to: f32,
    /// Peak amplitude, 0..1.
    level: f32,
    /// Attack in seconds.
    attack: f32,
    /// Decay rate: the envelope falls by e every `1 / decay` seconds.
    decay: f32,
    /// Relative levels of the 2nd and 3rd harmonics.
    harmonics: (f32, f32),
}

impl Tone {
    const fn new(at: f32, length: f32, from: f32, to: f32, level: f32) -> Self {
        Self {
            at,
            length,
            from,
            to,
            level,
            attack: 0.004,
            decay: 30.0,
            harmonics: (0.0, 0.0),
        }
    }
    const fn decay(mut self, decay: f32) -> Self {
        self.decay = decay;
        self
    }
    const fn attack(mut self, attack: f32) -> Self {
        self.attack = attack;
        self
    }
    const fn harmonics(mut self, second: f32, third: f32) -> Self {
        self.harmonics = (second, third);
        self
    }
}

/// The tones that make up a cue, or `None` for cues that keep the game's
/// own sample (explosions, splashes, the battle start).
fn recipe(cue: Cue) -> Option<Vec<Tone>> {
    Some(match cue {
        // A soft, high wooden tick for every focus move.
        Cue::Move => vec![
            Tone::new(0.0, 0.05, 1320.0, 1180.0, 0.10)
                .decay(70.0)
                .harmonics(0.15, 0.0),
        ],
        // Two rising notes, a fifth apart: a small "yes".
        Cue::Confirm => vec![
            Tone::new(0.0, 0.12, 660.0, 660.0, 0.16)
                .decay(28.0)
                .harmonics(0.25, 0.08),
            Tone::new(0.06, 0.18, 990.0, 990.0, 0.14)
                .decay(22.0)
                .harmonics(0.2, 0.05),
        ],
        // The same, falling: going back.
        Cue::Back => vec![
            Tone::new(0.0, 0.12, 740.0, 740.0, 0.13)
                .decay(30.0)
                .harmonics(0.2, 0.05),
            Tone::new(0.055, 0.16, 494.0, 494.0, 0.12)
                .decay(26.0)
                .harmonics(0.2, 0.05),
        ],
        // A light pluck for switching tabs.
        Cue::Tab => vec![
            Tone::new(0.0, 0.10, 880.0, 870.0, 0.12)
                .decay(40.0)
                .harmonics(0.3, 0.1),
        ],
        // The quietest click, for stepping values.
        Cue::Adjust => vec![Tone::new(0.0, 0.035, 1600.0, 1500.0, 0.07).decay(90.0)],
        // A rounded "bloop" up for switches and choices.
        Cue::Toggle => vec![
            Tone::new(0.0, 0.11, 520.0, 820.0, 0.14)
                .decay(26.0)
                .harmonics(0.15, 0.0),
        ],
        // Two low, soft bumps: not allowed.
        Cue::Denied => vec![
            Tone::new(0.0, 0.09, 230.0, 210.0, 0.16)
                .decay(35.0)
                .harmonics(0.3, 0.1),
            Tone::new(0.11, 0.10, 210.0, 190.0, 0.14)
                .decay(35.0)
                .harmonics(0.3, 0.1),
        ],
        // An airy rising sweep as a dialog opens.
        Cue::Open => vec![
            Tone::new(0.0, 0.22, 420.0, 900.0, 0.10)
                .attack(0.03)
                .decay(12.0)
                .harmonics(0.1, 0.0),
            Tone::new(0.03, 0.22, 630.0, 1350.0, 0.05)
                .attack(0.03)
                .decay(14.0),
        ],
        // A bubble for new and random things.
        Cue::Pop => vec![Tone::new(0.0, 0.08, 300.0, 1100.0, 0.13).decay(30.0)],
        Cue::Start | Cue::Boom | Cue::Splash => return None,
    })
}

/// A cue's synthesised WAV, or `None` when it keeps the game's sample.
pub(super) fn wav(cue: Cue) -> Option<Vec<u8>> {
    let tones = recipe(cue)?;
    let end = tones
        .iter()
        .map(|tone| tone.at + tone.length)
        .fold(0.0, f32::max);
    // A short tail so the last decay never cuts off abruptly.
    let frames = ((end + 0.01) * RATE as f32).ceil() as usize;
    let mut mix = vec![0.0f32; frames];
    for tone in &tones {
        render(tone, &mut mix);
    }
    Some(encode(&mix))
}

fn render(tone: &Tone, mix: &mut [f32]) {
    let start = (tone.at * RATE as f32) as usize;
    let count = (tone.length * RATE as f32) as usize;
    let ratio = tone.to / tone.from;
    let mut phase = 0.0f32;
    for i in 0..count {
        let Some(out) = mix.get_mut(start + i) else {
            break;
        };
        let t = i as f32 / RATE as f32;
        let progress = t / tone.length;
        let frequency = tone.from * ratio.powf(progress);
        phase = (phase + frequency / RATE as f32).fract();
        let angle = phase * std::f32::consts::TAU;
        let wave = angle.sin()
            + tone.harmonics.0 * (2.0 * angle).sin()
            + tone.harmonics.1 * (3.0 * angle).sin();
        let attack = (t / tone.attack).min(1.0);
        // Raised-cosine fade over the last 15% so every tone ends at zero.
        let tail = ((1.0 - progress) / 0.15).clamp(0.0, 1.0);
        let release = 0.5 - 0.5 * (std::f32::consts::PI * tail).cos();
        let envelope = attack * (-tone.decay * t).exp() * release;
        *out += wave * envelope * tone.level;
    }
}

/// 16-bit mono PCM WAV bytes.
fn encode(samples: &[f32]) -> Vec<u8> {
    let data = samples.len() * 2;
    let mut bytes = Vec::with_capacity(44 + data);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data as u32).to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHESISED: [Cue; 9] = [
        Cue::Move,
        Cue::Confirm,
        Cue::Back,
        Cue::Tab,
        Cue::Adjust,
        Cue::Toggle,
        Cue::Denied,
        Cue::Open,
        Cue::Pop,
    ];

    fn samples(bytes: &[u8]) -> Vec<i16> {
        bytes[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair))
            .collect()
    }

    #[test]
    fn cues_are_short_quiet_and_end_in_silence() {
        for cue in SYNTHESISED {
            let bytes = wav(cue).unwrap();
            assert_eq!(&bytes[..4], b"RIFF");
            let pcm = samples(&bytes);
            let seconds = pcm.len() as f32 / RATE as f32;
            assert!(seconds < 0.3, "{cue:?} lasts {seconds}s");
            let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap();
            // Well below full scale: gentle beside the game's samples.
            assert!(peak < 32767 / 3, "{cue:?} peaks at {peak}");
            assert!(peak > 1000, "{cue:?} is silent");
            // No click at either end.
            assert!(pcm[0].unsigned_abs() < 200, "{cue:?} starts with a click");
            assert!(
                pcm[pcm.len() - 1].unsigned_abs() < 50,
                "{cue:?} ends with a click"
            );
        }
    }

    #[test]
    fn game_sounds_stay_samples() {
        for cue in [Cue::Start, Cue::Boom, Cue::Splash] {
            assert!(wav(cue).is_none());
        }
    }

    /// `W2_MENU_SOUNDS_OUT=/tmp/menu-sounds cargo test -p w2-client --lib
    /// write_menu_sounds -- --ignored` writes each cue for listening.
    #[test]
    #[ignore = "writes listening copies to a local folder"]
    fn write_menu_sounds() {
        let out = std::path::PathBuf::from(std::env::var_os("W2_MENU_SOUNDS_OUT").expect("out"));
        std::fs::create_dir_all(&out).unwrap();
        for cue in SYNTHESISED {
            std::fs::write(out.join(format!("{cue:?}.wav")), wav(cue).unwrap()).unwrap();
        }
    }
}
