//! Exact4700c0 punctuation, over borrowed source bytes and actual teamA8.
//! Formatting consults no host language, UTF8 rewrite or wall clock.
use super::{BANNER_BYTES, PreActionBanner, bounded_text};

const MAX_COMPONENT_BYTES: usize = 128;

///Checked suffix bytes for an explicitly admitted GAME presentation profile.
///Unknown profiles stay absent. The initial47f160 pointer alone is not proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreparedPreActionSuffix(Vec<u8>);

impl PreparedPreActionSuffix {
    ///The observed original English default new-game TEAM banner renders Sec.
    ///This behavioral profile is independent of frontend label locale; it does
    ///not claim another language, a global pointer writer or ABI lifetime.
    pub(crate) fn from_verified_english_game_profile() -> Self {
        Self(b"Sec".to_vec())
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

///Actual ADD999 wraps before signedIDIV1000. Raw name/suffix follow C-string
///termination and retain their source glyph bytes, including nonASCII bytes.
pub(crate) fn format_pre_action(
    team_name: &[u8],
    remaining_a8: i32,
    suffix: &PreparedPreActionSuffix,
) -> Result<Vec<u8>, &'static str> {
    let team_name = bounded_text(team_name, MAX_COMPONENT_BYTES)?;
    let seconds = PreActionBanner {
        raw_team: 0,
        remaining_a8,
        outer_counter_9dd8: 0,
        text: &[],
    }
    .seconds()
    .to_string();
    //Independently NUL-bounded4700c0 is exactly%s : %d %s.
    let length = team_name.len() + 3 + seconds.len() + 1 + suffix.bytes().len();
    if length > BANNER_BYTES {
        return Err("Formatted pre-action text exceeds its original cache bound.");
    }
    let mut output = Vec::with_capacity(length);
    output.extend_from_slice(team_name);
    output.extend_from_slice(b" : ");
    output.extend_from_slice(seconds.as_bytes());
    output.push(b' ');
    output.extend_from_slice(suffix.bytes());
    Ok(output)
}
