//! The original's unbroken winning run, which picks the final dialog's art.
use super::MissionId;

///4753e2 counts wins since the campaign started. Only the next mission in
///sequence extends the run; anything else restarts it.
pub fn unbroken_wins(previous: u8, won: MissionId) -> u8 {
    if won.value() == previous.saturating_add(1) {
        won.value()
    } else {
        0
    }
}
