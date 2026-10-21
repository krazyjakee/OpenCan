//! Assembled private helper for bounded desktop data-root onboarding.
//!
//! The caller supplies at most eight roots and runs this operation through its
//! existing single source worker. The callback must validate the complete
//! supported terrain/worm preview profile before returning retained data. A
//! directory index alone is insufficient; preview readiness is not playable
//! minimum-content acceptance. This module performs no I/O, spawning or scans.
//!
//! The desktop supplies fixed per-platform candidates through the existing source worker.
//! Completion must call `Discovery::installable` with CURRENT caller state before
//! replacing any retained source. Cancellation discards a completion; it does
//! not promise to interrupt a callback already executing.

use std::fmt::{self, Write};
use std::path::{Path, PathBuf};

pub(super) const MAX_CANDIDATES: usize = 8;
pub(super) const MAX_ROOT_CHARS: usize = 4096;
pub(super) const MAX_DIAGNOSTIC_CHARS: usize = 512;
/// Diagnostic for a candidate folder that does not exist; not worth reporting.
pub(super) const ABSENT_ROOT: &str = "Folder not present.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PlanError {
    TooManyCandidates { count: usize },
    EmptyRoot { index: usize },
    NonUnicodeRoot { index: usize },
    EmbeddedNulRoot { index: usize },
    RootTooLong { index: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CandidatePlan {
    roots: Vec<PathBuf>,
}

impl CandidatePlan {
    fn checked(roots: &[PathBuf]) -> Result<Self, PlanError> {
        // Check the raw budget before duplicate suppression; callers cannot
        // hide an over-budget input behind a repeated root.
        if roots.len() > MAX_CANDIDATES {
            return Err(PlanError::TooManyCandidates { count: roots.len() });
        }
        let mut unique: Vec<PathBuf> = Vec::with_capacity(roots.len());
        for (index, root) in roots.iter().enumerate() {
            let text = root.to_str().ok_or(PlanError::NonUnicodeRoot { index })?;
            if text.is_empty() {
                return Err(PlanError::EmptyRoot { index });
            }
            if text.contains('\0') {
                return Err(PlanError::EmbeddedNulRoot { index });
            }
            if text.chars().take(MAX_ROOT_CHARS + 1).count() > MAX_ROOT_CHARS {
                return Err(PlanError::RootTooLong { index });
            }
            // Path equality normalizes some lexical components. Compare the
            // exact supplied spelling instead: no case or component guesses.
            if !unique
                .iter()
                .any(|prior| prior.as_os_str() == root.as_os_str())
            {
                unique.push(root.clone());
            }
        }
        Ok(Self { roots: unique })
    }
}

/// Snapshot of caller-owned state. R can be any opaque equality revision token.
/// The caller must advance it for replacement/cancellation operations and must
/// supply current explicit-selection/cancellation flags on completion.
pub(super) struct Gate<'a, R> {
    pub(super) revision: &'a R,
    pub(super) explicit_selection: bool,
    pub(super) cancelled: bool,
}

#[derive(Debug)]
struct Ticket<R> {
    revision: R,
}

impl<R: Clone + Eq> Ticket<R> {
    fn capture(gate: &Gate<'_, R>) -> Option<Self> {
        (!gate.explicit_selection && !gate.cancelled).then(|| Self {
            revision: gate.revision.clone(),
        })
    }

    fn matches(&self, current: &Gate<'_, R>) -> bool {
        self.revision == *current.revision && !current.explicit_selection && !current.cancelled
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Failure {
    pub(super) root: PathBuf,
    pub(super) diagnostic: String,
}

#[derive(Debug)]
pub(super) struct Ready<T> {
    pub(super) root: PathBuf,
    pub(super) value: T,
}

/// Both successful data and failure status stay private until the current
/// caller state authorizes the asynchronous completion.
#[derive(Debug)]
pub(super) struct Completion<T, R> {
    ticket: Ticket<R>,
    outcome: Outcome<T>,
}

#[derive(Debug)]
pub(super) enum Outcome<T> {
    Found(Ready<T>),
    Failed(Vec<Failure>),
    InvalidPlan(PlanError),
}

#[derive(Debug)]
pub(super) enum Discovery<T, R> {
    Completed(Completion<T, R>),
    Suppressed,
}

impl<T, R: Clone + Eq> Discovery<T, R> {
    /// Check current state before changing either retained resources or status.
    pub(super) fn installable(self, current: &Gate<'_, R>) -> Option<Outcome<T>> {
        match self {
            Self::Completed(completion) => completion
                .ticket
                .matches(current)
                .then_some(completion.outcome),
            Self::Suppressed => None,
        }
    }
}

struct DiagnosticWriter {
    text: String,
    remaining: usize,
}

impl Write for DiagnosticWriter {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for character in text.chars() {
            if self.remaining == 0 {
                // Stop formatting rather than first allocating an unbounded
                // error string and truncating it afterwards.
                return Err(fmt::Error);
            }
            self.text.push(character);
            self.remaining -= 1;
        }
        Ok(())
    }
}

fn diagnostic(error: &impl fmt::Display) -> String {
    let mut writer = DiagnosticWriter {
        text: String::new(),
        remaining: MAX_DIAGNOSTIC_CHARS,
    };
    let _ = write!(&mut writer, "{error}");
    writer.text
}

/// Explicit selection/cancellation suppresses an unused automatic provider.
/// Preflight the complete ACTIVE plan before the first callback invocation.
/// Process candidates in retained order and stop at the first complete preview
/// validation success. T and E have no prescribed filesystem/UI ownership.
pub(super) fn discover<T, E: fmt::Display, R: Clone + Eq>(
    roots: &[PathBuf],
    gate: &Gate<'_, R>,
    mut validate_supported_preview: impl FnMut(&Path) -> Result<T, E>,
) -> Discovery<T, R> {
    let Some(ticket) = Ticket::capture(gate) else {
        return Discovery::Suppressed;
    };
    let plan = match CandidatePlan::checked(roots) {
        Ok(plan) => plan,
        Err(error) => {
            return Discovery::Completed(Completion {
                ticket,
                outcome: Outcome::InvalidPlan(error),
            });
        }
    };
    let mut failures = Vec::with_capacity(plan.roots.len());
    for root in plan.roots {
        match validate_supported_preview(&root) {
            Ok(value) => {
                return Discovery::Completed(Completion {
                    ticket,
                    outcome: Outcome::Found(Ready { root, value }),
                });
            }
            Err(error) => failures.push(Failure {
                root,
                diagnostic: diagnostic(&error),
            }),
        }
    }
    Discovery::Completed(Completion {
        ticket,
        outcome: Outcome::Failed(failures),
    })
}
