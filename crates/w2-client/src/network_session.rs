//! Modern session consumer of the sole normal match runtime.
//!
//! An ENet/lobby/connection owner supplies authenticated peer identities. This
//! adapter has no sockets, asset transfer, UI input or wall-clock scheduling.
//! It advances only upon a complete, ordered hosting-client tick batch.
mod identity;
mod normal;
pub use identity::{
    LocalMatchIdentity, NORMAL_NETWORK_RULES_VERSION, OfferParameters, PreparedNetworkMatch,
};
pub use normal::{CommandDecision, NetworkMatch, NetworkTickReport};
const _: () = assert!(w2_replay::Action::MAX_PACKET_BYTES == w2_net::MAX_ACTION_BYTES);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NetworkError {
    Protocol(w2_net::Error),
    Command(String),
    ForbiddenAction,
    Configuration(String),
    Presentation(String),
    Simulation(String),
}
impl From<w2_net::Error> for NetworkError {
    fn from(error: w2_net::Error) -> Self {
        Self::Protocol(error)
    }
}
impl core::fmt::Display for NetworkError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Protocol(error) => error.fmt(f),
            Self::ForbiddenAction => f.write_str("Presentation/base visits and local pause/Draw/Sudden Death cannot be peer gameplay commands."),
            Self::Command(error) | Self::Configuration(error) | Self::Presentation(error) | Self::Simulation(error) => f.write_str(error),
        }
    }
}

fn checked_action(bytes: &[u8]) -> Result<w2_replay::Action, NetworkError> {
    use w2_replay::{Action, Control};
    let action = Action::decode_packet(bytes).map_err(|e| NetworkError::Command(e.to_string()))?;
    if matches!(
        action,
        Action::EnvironmentBase(_)
            | Action::ForceDraw
            | Action::RequestSuddenDeath
            | Action::SetPaused(_)
            | Action::Press(Control::Pause)
            | Action::Release(Control::Pause)
    ) {
        return Err(NetworkError::ForbiddenAction);
    }
    Ok(action)
}

impl core::error::Error for NetworkError {}
