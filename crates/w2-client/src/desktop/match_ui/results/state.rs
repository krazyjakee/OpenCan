//! Bounded presentation state only. Session/report identity guards every request.
use w2_app::{RematchSeed, ReportId, SessionId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct ResultsOwner {
    pub session: SessionId,
    pub report: ReportId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) enum ResultsCommand {
    Continue(RematchSeed),
    ContinueOriginal,
    BackToSetup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::desktop) struct ResultsRequest {
    pub owner: ResultsOwner,
    pub command: ResultsCommand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SeedSelection {
    Reuse,
    Explicit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Focus {
    Original,
    Roster,
    Same,
    Seed,
    Explicit,
    Retry,
    Cancel,
    Back,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Ready,
    Preparing(RematchSeed),
    PreparingOriginal,
    FailedOriginal {
        message: String,
    },
    Failed {
        attempted: Option<RematchSeed>,
        message: String,
    },
    Completed,
}

#[derive(Clone, Debug)]
pub(super) struct State {
    pub owner: ResultsOwner,
    pub between_round: bool,
    pub continuation_team: Option<w2_app::TeamId>,
    pub selection: SeedSelection,
    pub phase: Phase,
    pub focus: Option<Focus>,
    pub last_dispatch_frame: Option<u64>,
    pub dismissed_owner_message: String,
}

pub(super) fn bounded_message(message: &str) -> String {
    message.chars().take(w2_app::MAX_MESSAGE_CHARS).collect()
}

pub(super) fn explicit_seed(text: &str) -> Result<u32, &'static str> {
    text.trim()
        .parse::<u32>()
        .map_err(|_| "Enter a decimal rematch seed from 0 through 4294967295.")
}

impl State {
    pub fn new(owner: ResultsOwner) -> Self {
        Self {
            owner,
            between_round: true,
            continuation_team: None,
            selection: SeedSelection::Reuse,
            phase: Phase::Ready,
            focus: Some(Focus::Same),
            last_dispatch_frame: None,
            dismissed_owner_message: String::new(),
        }
    }

    pub fn preparing(&self) -> bool {
        matches!(self.phase, Phase::Preparing(_) | Phase::PreparingOriginal)
    }

    pub fn cancel_proposal(&mut self, seed_text: &mut String, completed_seed: u32, message: &str) {
        // The synchronous factory cannot be cancelled after dispatch. This
        // abandons only the uncommitted seed/error proposal on Results.
        if self.preparing() || matches!(self.phase, Phase::Completed) {
            return;
        }
        *seed_text = completed_seed.to_string();
        self.selection = SeedSelection::Reuse;
        self.phase = Phase::Ready;
        self.focus = Some(Focus::Same);
        self.dismissed_owner_message = bounded_message(message);
    }

    pub fn request(&mut self, command: ResultsCommand, frame: u64) -> Option<ResultsRequest> {
        if self.last_dispatch_frame == Some(frame)
            || self.preparing()
            || matches!(self.phase, Phase::Completed)
        {
            return None;
        }
        self.last_dispatch_frame = Some(frame);
        self.phase = match command {
            ResultsCommand::Continue(seed) => Phase::Preparing(seed),
            ResultsCommand::ContinueOriginal => Phase::PreparingOriginal,
            ResultsCommand::BackToSetup => Phase::Completed,
        };
        Some(ResultsRequest {
            owner: self.owner,
            command,
        })
    }

    pub fn finish(&mut self, request: ResultsRequest, error: Option<&str>) {
        if request.owner != self.owner {
            return;
        }
        if request.command == ResultsCommand::ContinueOriginal {
            if self.phase == Phase::PreparingOriginal {
                self.phase = if let Some(error) = error {
                    self.focus = Some(Focus::Retry);
                    self.dismissed_owner_message.clear();
                    Phase::FailedOriginal {
                        message: bounded_message(error),
                    }
                } else {
                    Phase::Completed
                };
            }
            return;
        }
        let ResultsCommand::Continue(choice) = request.command else {
            return;
        };
        if self.phase != Phase::Preparing(choice) {
            return;
        }
        self.phase = if let Some(error) = error {
            self.focus = Some(Focus::Retry);
            self.dismissed_owner_message.clear();
            Phase::Failed {
                attempted: Some(choice),
                message: bounded_message(error),
            }
        } else {
            Phase::Completed
        };
    }
}
