//! Calculated gain lookup equivalent and portable amplitude conversion.
//! No original table bytes or playback/authoritative state are retained here.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GainIndexError(pub i32);

/// Calculated equivalence of the observed 65-entry signed lookup. Other signed
/// indices remain diagnostics; they are never saturated to an endpoint.
pub fn attenuation(index: i32) -> Result<i16, GainIndexError> {
    match index {
        0 => Ok(-10000),
        1..=64 => Ok((1000.0 * (f64::from(index) / 64.0).log2()).trunc() as i16),
        _ => Err(GainIndexError(index)),
    }
}

/// Original hundredths-of-decibels requests become linear presentation gain.
pub fn linear_gain(attenuation: i16) -> f32 {
    if attenuation <= -10000 {
        0.0
    } else {
        10.0_f32.powf(f32::from(attenuation) / 2000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decibels_convert_to_amplitude_with_silence_and_explicit_index_domain() {
        for (index, value) in [(0, -10000), (64, 0), (32, -1000), (16, -2000), (1, -6000)] {
            assert_eq!(attenuation(index), Ok(value));
        }
        for index in [i32::MIN, -1, 65, i32::MAX] {
            assert_eq!(attenuation(index), Err(GainIndexError(index)));
        }
        assert_eq!(linear_gain(-10000), 0.0);
        assert_eq!(linear_gain(0), 1.0);
        assert!((linear_gain(-2000) - 0.1).abs() < 0.000001);
    }
}
