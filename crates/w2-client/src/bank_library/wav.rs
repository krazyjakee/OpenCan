//! Checked native user-sound profile: complete integer PCM WAV, no codec port.
use super::MAX_SOUND_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcmInfo {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub frames: u64,
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

pub fn validate_pcm_wav(bytes: &[u8]) -> Result<PcmInfo, String> {
    if bytes.len() > MAX_SOUND_BYTES
        || bytes.len() < 44
        || &bytes[..4] != b"RIFF"
        || &bytes[8..12] != b"WAVE"
    {
        return Err("Choose a complete integer PCM WAV no larger than 16 MiB.".to_owned());
    }
    if u64::from(u32_at(bytes, 4)) + 8 != bytes.len() as u64 {
        return Err("The WAV length is truncated or has trailing bytes.".to_owned());
    }
    let mut at = 12usize;
    let mut format = None;
    let mut data = None;
    let mut chunks = 0;
    while at < bytes.len() {
        chunks += 1;
        if chunks > 1024 || bytes.len() - at < 8 {
            return Err("Invalid or excessive WAV chunks.".to_owned());
        }
        let length = u32_at(bytes, at + 4) as usize;
        let start = at + 8;
        let end = start.checked_add(length).ok_or("WAV chunk overflow.")?;
        if end > bytes.len() {
            return Err("A WAV chunk is truncated.".to_owned());
        }
        match &bytes[at..at + 4] {
            b"fmt " => {
                if format.is_some() || length < 16 || u16_at(bytes, start) != 1 {
                    return Err(
                        "User sounds support one integer PCM format chunk (8/16/24/32 bit)."
                            .to_owned(),
                    );
                }
                let channels = u16_at(bytes, start + 2);
                let rate = u32_at(bytes, start + 4);
                let byte_rate = u32_at(bytes, start + 8);
                let block = u16_at(bytes, start + 12);
                let bits = u16_at(bytes, start + 14);
                if !(1..=8).contains(&channels)
                    || !(1..=192_000).contains(&rate)
                    || !matches!(bits, 8 | 16 | 24 | 32)
                    || block != channels * (bits / 8)
                    || byte_rate != rate * u32::from(block)
                {
                    return Err("The PCM channel/rate/block alignment is invalid.".to_owned());
                }
                format = Some((channels, rate, bits, block));
            }
            b"data" if data.replace(length).is_some() => {
                return Err("User WAVs need one data chunk.".to_owned());
            }
            _ => {}
        }
        at = end.checked_add(length & 1).ok_or("WAV padding overflow.")?;
        if at > bytes.len() {
            return Err("The WAV chunk padding is truncated.".to_owned());
        }
    }
    let (channels, sample_rate, bits_per_sample, block) =
        format.ok_or("The WAV format chunk is missing.")?;
    let length = data.ok_or("The WAV sound data is missing.")?;
    if length == 0 || length % usize::from(block) != 0 {
        return Err("The WAV contains empty or incomplete PCM frames.".to_owned());
    }
    let frames = (length / usize::from(block)) as u64;
    if frames > u64::from(sample_rate) * 120 {
        return Err("User phrase audio must be at most 120 seconds.".to_owned());
    }
    Ok(PcmInfo {
        channels,
        sample_rate,
        bits_per_sample,
        frames,
    })
}
