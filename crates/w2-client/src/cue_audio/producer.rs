//! Success-qualified projection of the selected accepted movement drain.
//! Raw roster identities are supplied by initialization, never HUD team IDs.

mod commit;
mod present;
mod projection;

pub use commit::{ActorBankBinding, MatchDescriptionCommit, MovementAudioCommit};
pub use present::{CommittedCueAudio, MatchAudioPause};
pub(crate) use projection::MatchCueSidecars;
pub use projection::MovementAudioProjection;
