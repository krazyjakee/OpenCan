//! Exact 438e00 choice over the caller's authoritative manager observations.
//! The turn-start owner supplies the same staged damage counters and health;
//! this policy retains no roster, statistics, actor state or random stream.
use core::fmt;
use w2_sim::fixed_word::{FixedDivError, checked_fixed_div};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct WormWords {
    ///415a50, manager worm-relative2c. Eligibility is literally nonzero.
    pub current_health: i32,
    ///415a80, manager worm-relative28; caller must bind its real producer.
    pub initial_health: i32,
    ///415c20, manager worm-relative3c.
    pub same_team_removed: i32,
    ///415c50, manager worm-relative34.
    pub other_team_removed: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum SelectionError {
    WormCount,
    MissingObservation(u8),
    Division(FixedDivError),
    NoEligibleWorm,
    UncoveredDraw(u16),
}

impl From<FixedDivError> for SelectionError {
    fn from(error: FixedDivError) -> Self {
        Self::Division(error)
    }
}

impl fmt::Display for SelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WormCount => {
                formatter.write_str("Intelligent selection supports at most eight physical worms.")
            }
            Self::MissingObservation(worm) => write!(
                formatter,
                "Intelligent selection requires authoritative manager words for physical worm {worm}."
            ),
            Self::Division(error) => write!(formatter, "Intelligent selection: {error}."),
            Self::NoEligibleWorm => formatter
                .write_str("Intelligent selection has no eligible worm after its scheduled draw."),
            Self::UncoveredDraw(draw) => write!(
                formatter,
                "Intelligent selection has no defined physical worm for draw {draw}."
            ),
        }
    }
}

fn shifted_offset(word: i32, offset: i32) -> i32 {
    word.wrapping_add(offset).wrapping_shl(16)
}

///Preserve each signed40240d call and wrapped x86 word operation. No score
///sorting, saturation, floating point or positive-health substitution belongs
///to438e00. Original undefined destinations are explicit portable diagnostics.
pub(in crate::hotseat_match) fn select_worm(
    count: u8,
    mut observe: impl FnMut(u8) -> Option<WormWords>,
    draw_1138: impl FnOnce() -> u32,
) -> Result<u8, SelectionError> {
    if count > 8 {
        return Err(SelectionError::WormCount);
    }
    let mut worms = [0; 8];
    let mut weights = [0_i32; 8];
    let mut length = 0;
    let mut total = 0_i32;
    for worm in 1..=count {
        let words = observe(worm).ok_or(SelectionError::MissingObservation(worm))?;
        if words.current_health == 0 {
            continue;
        }
        let damage = checked_fixed_div(
            shifted_offset(words.same_team_removed, 50),
            shifted_offset(words.other_team_removed, 50),
        )?;
        let health = checked_fixed_div(
            shifted_offset(words.initial_health, 25),
            shifted_offset(words.current_health, 25),
        )?;
        let weight = damage.wrapping_add(health.wrapping_mul(3));
        worms[length] = worm;
        weights[length] = weight;
        length += 1;
        total = total.wrapping_add(weight);
    }
    let mut upper = [0_i32; 8];
    let mut cumulative = 0_i32;
    for index in 0..length {
        //The original builds BOTH endpoints before its one unconditional
        //draw. Keep the lower division's possible trap and operation order.
        let _lower = checked_fixed_div(cumulative, total)?;
        cumulative = cumulative.wrapping_add(weights[index]);
        upper[index] = checked_fixed_div(cumulative, total)?;
    }
    let draw = draw_1138() as u16;
    if length == 0 {
        return Err(SelectionError::NoEligibleWorm);
    }
    (0..length)
        .find(|&index| upper[index] > i32::from(draw))
        .map(|index| worms[index])
        .ok_or(SelectionError::UncoveredDraw(draw))
}

impl core::error::Error for SelectionError {}
