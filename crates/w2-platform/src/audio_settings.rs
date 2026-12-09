//! Retained presentation settings; these are not original game mixing rules.

use std::fmt;

const MAGIC: [u8; 4] = *b"W2AS";
const VERSION: u8 = 1;

/// Exact size of the application's version-one settings record.
pub const RECORD_BYTES: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioChannel {
    Music,
    Effects,
    Speech,
}

impl AudioChannel {
    pub const ALL: [Self; 3] = [Self::Music, Self::Effects, Self::Speech];

    pub const fn index(self) -> usize {
        match self {
            Self::Music => 0,
            Self::Effects => 1,
            Self::Speech => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelSettings {
    volume: u8,
    muted: bool,
}

impl ChannelSettings {
    pub const fn new(volume: u8, muted: bool) -> Result<Self, SettingsError> {
        if volume > 100 {
            return Err(SettingsError::InvalidVolume(volume));
        }
        Ok(Self { volume, muted })
    }

    pub const fn volume(self) -> u8 {
        self.volume
    }

    pub const fn muted(self) -> bool {
        self.muted
    }

    /// Perceptual quadratic amplitude gain (`(volume / 100)^2`), preserving
    /// exact `0.0` silence, `1.0` unity, and the stored `W2AS` v1 `0..=100`
    /// slider scale.
    pub fn gain(self) -> f32 {
        if self.muted {
            0.0
        } else {
            let normalized = f32::from(self.volume) / 100.0;
            normalized * normalized
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioSettings {
    channels: [ChannelSettings; 3],
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            channels: [ChannelSettings {
                volume: 100,
                muted: false,
            }; 3],
        }
    }
}

impl AudioSettings {
    pub const fn channel(self, channel: AudioChannel) -> ChannelSettings {
        self.channels[channel.index()]
    }

    pub const fn with_channel(mut self, channel: AudioChannel, settings: ChannelSettings) -> Self {
        self.channels[channel.index()] = settings;
        self
    }

    /// Encode a fixed-size, application-owned record in channel order.
    pub fn encode(self) -> [u8; RECORD_BYTES] {
        let mut bytes = [0; RECORD_BYTES];
        bytes[..MAGIC.len()].copy_from_slice(&MAGIC);
        bytes[4] = VERSION;
        for channel in AudioChannel::ALL {
            let offset = 5 + channel.index() * 2;
            let settings = self.channel(channel);
            bytes[offset] = settings.volume;
            bytes[offset + 1] = u8::from(settings.muted);
        }
        bytes
    }

    /// The version byte of a stored record newer than this build writes.
    pub(crate) fn newer_version(bytes: &[u8]) -> Option<u8> {
        if bytes.len() > 4 && bytes[..4] == MAGIC && bytes[4] > VERSION {
            Some(bytes[4])
        } else {
            None
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, SettingsError> {
        if bytes.len() != RECORD_BYTES {
            return Err(SettingsError::InvalidLength {
                expected: RECORD_BYTES,
                actual: bytes.len(),
            });
        }
        if bytes[..4] != MAGIC {
            return Err(SettingsError::InvalidMagic);
        }
        if bytes[4] != VERSION {
            return Err(SettingsError::UnsupportedVersion(bytes[4]));
        }
        let mut settings = Self::default();
        for channel in AudioChannel::ALL {
            let offset = 5 + channel.index() * 2;
            let muted = match bytes[offset + 1] {
                0 => false,
                1 => true,
                flags => return Err(SettingsError::InvalidFlags(flags)),
            };
            settings = settings.with_channel(channel, ChannelSettings::new(bytes[offset], muted)?);
        }
        Ok(settings)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsError {
    InvalidLength { expected: usize, actual: usize },
    InvalidMagic,
    UnsupportedVersion(u8),
    InvalidVolume(u8),
    InvalidFlags(u8),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { expected, actual } => {
                write!(
                    formatter,
                    "audio settings require {expected} bytes, received {actual}"
                )
            }
            Self::InvalidMagic => formatter.write_str("invalid audio settings record signature"),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "unsupported audio settings version {version}")
            }
            Self::InvalidVolume(volume) => {
                write!(formatter, "audio volume {volume} is outside 0..=100")
            }
            Self::InvalidFlags(flags) => write!(formatter, "invalid audio mute flags {flags}"),
        }
    }
}

impl std::error::Error for SettingsError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_edits_preserve_other_channels_and_prior_settings() {
        let original = AudioSettings::default();
        let music = ChannelSettings::new(37, true).unwrap();
        let changed = original.with_channel(AudioChannel::Music, music);
        assert_eq!(changed.channel(AudioChannel::Music), music);
        assert_eq!(changed.channel(AudioChannel::Effects).volume(), 100);
        assert_eq!(changed.channel(AudioChannel::Speech).volume(), 100);
        assert_eq!(original.channel(AudioChannel::Music).volume(), 100);
        assert!(!original.channel(AudioChannel::Music).muted());
        assert_eq!(music.gain(), 0.0);
        assert!(
            (ChannelSettings::new(37, false).unwrap().gain() - 0.37_f32 * 0.37_f32).abs() < 1e-6
        );
    }

    #[test]
    fn perceptual_volume_curve_is_strictly_monotonic_with_quiet_midpoint() {
        assert_eq!(ChannelSettings::new(0, false).unwrap().gain(), 0.0);
        assert_eq!(ChannelSettings::new(50, false).unwrap().gain(), 0.25);
        assert_eq!(ChannelSettings::new(100, false).unwrap().gain(), 1.0);
        let mut previous = -1.0_f32;
        for volume in 0..=100 {
            let gain = ChannelSettings::new(volume, false).unwrap().gain();
            assert!(gain > previous, "volume {volume} not monotonic");
            previous = gain;
        }
    }

    #[test]
    fn volume_bounds_and_mute_preserve_the_retained_volume() {
        assert_eq!(ChannelSettings::new(0, false).unwrap().gain(), 0.0);
        assert_eq!(ChannelSettings::new(100, false).unwrap().gain(), 1.0);
        for volume in 101..=u8::MAX {
            assert_eq!(
                ChannelSettings::new(volume, false),
                Err(SettingsError::InvalidVolume(volume))
            );
        }
        let muted = ChannelSettings::new(81, true).unwrap();
        assert_eq!(muted.volume(), 81);
        assert_eq!(muted.gain(), 0.0);
    }

    #[test]
    fn distinct_channels_round_trip_in_declared_order() {
        let settings = AudioSettings::default()
            .with_channel(AudioChannel::Music, ChannelSettings::new(12, true).unwrap())
            .with_channel(
                AudioChannel::Effects,
                ChannelSettings::new(34, false).unwrap(),
            )
            .with_channel(
                AudioChannel::Speech,
                ChannelSettings::new(56, true).unwrap(),
            );
        assert_eq!(settings.encode(), *b"W2AS\x01\x0c\x01\x22\x00\x38\x01");
        assert_eq!(AudioSettings::decode(&settings.encode()), Ok(settings));
        assert_eq!(AudioChannel::ALL.map(AudioChannel::index), [0, 1, 2]);
    }

    #[test]
    fn every_truncation_and_trailing_bytes_are_rejected() {
        let bytes = AudioSettings::default().encode();
        for length in 0..RECORD_BYTES {
            assert_eq!(
                AudioSettings::decode(&bytes[..length]),
                Err(SettingsError::InvalidLength {
                    expected: RECORD_BYTES,
                    actual: length,
                })
            );
        }
        let mut trailing = bytes.to_vec();
        trailing.push(0);
        assert_eq!(
            AudioSettings::decode(&trailing),
            Err(SettingsError::InvalidLength {
                expected: RECORD_BYTES,
                actual: RECORD_BYTES + 1,
            })
        );
    }

    #[test]
    fn invalid_signature_versions_volumes_and_flags_are_typed() {
        let mut bytes = AudioSettings::default().encode();
        bytes[0] = b'X';
        assert_eq!(
            AudioSettings::decode(&bytes),
            Err(SettingsError::InvalidMagic)
        );
        bytes[0] = b'W';
        for version in [0, 2, 255] {
            bytes[4] = version;
            assert_eq!(
                AudioSettings::decode(&bytes),
                Err(SettingsError::UnsupportedVersion(version))
            );
        }
        bytes[4] = VERSION;
        for channel in AudioChannel::ALL {
            let offset = 5 + channel.index() * 2;
            bytes[offset] = 101;
            assert_eq!(
                AudioSettings::decode(&bytes),
                Err(SettingsError::InvalidVolume(101))
            );
            bytes[offset] = 100;
            bytes[offset + 1] = 2;
            assert_eq!(
                AudioSettings::decode(&bytes),
                Err(SettingsError::InvalidFlags(2))
            );
            bytes[offset + 1] = 0;
        }
    }
}
