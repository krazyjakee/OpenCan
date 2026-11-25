//! Bounded desktop data-root onboarding helper.
//!
//! The caller supplies at most sixteen roots and runs this operation through its
//! existing single source worker. The callback validates the supported preview
//! profile before returning retained data. This module performs no I/O or
//! spawning.

use crate::source::ValidatedRoot;
use std::path::{Path, PathBuf};

pub(crate) const MAX_CANDIDATES: usize = 16;
pub(crate) const MAX_ROOT_CHARS: usize = 4096;
pub(crate) const MAX_DIAGNOSTIC_CHARS: usize = 512;
/// Diagnostic for a candidate folder that does not exist; not worth reporting.
pub(crate) const ABSENT_ROOT: &str = "Folder not present.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PlanError {
    TooManyCandidates { count: usize },
    EmptyRoot { index: usize },
    NonUnicodeRoot { index: usize },
    EmbeddedNulRoot { index: usize },
    RootTooLong { index: usize },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) root: PathBuf,
    pub(crate) diagnostic: String,
}

pub(crate) enum Outcome {
    Found { root: PathBuf, value: ValidatedRoot },
    Failed(Vec<Failure>),
    InvalidPlan(PlanError),
}

fn check_plan(roots: &[PathBuf]) -> Result<Vec<PathBuf>, PlanError> {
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
    Ok(unique)
}

fn truncate_diagnostic(mut text: String) -> String {
    if let Some((index, _)) = text.char_indices().nth(MAX_DIAGNOSTIC_CHARS) {
        text.truncate(index);
    }
    text
}

/// Preflight the complete candidate plan before the first callback invocation.
/// Process candidates in retained order and stop at the first complete preview
/// validation success.
pub(crate) fn discover(
    roots: &[PathBuf],
    mut validate_supported_preview: impl FnMut(&Path) -> Result<ValidatedRoot, String>,
) -> Outcome {
    let plan = match check_plan(roots) {
        Ok(plan) => plan,
        Err(error) => return Outcome::InvalidPlan(error),
    };
    let mut failures = Vec::with_capacity(plan.len());
    for root in plan {
        match validate_supported_preview(&root) {
            Ok(value) => return Outcome::Found { root, value },
            Err(error) => failures.push(Failure {
                root,
                diagnostic: truncate_diagnostic(error),
            }),
        }
    }
    Outcome::Failed(failures)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_accepts_up_to_max_candidates_and_rejects_overflow() {
        let within: Vec<PathBuf> = (0..MAX_CANDIDATES)
            .map(|index| PathBuf::from(format!("/candidate/{index}")))
            .collect();
        assert!(matches!(
            discover(&within, |_| Err(ABSENT_ROOT.to_owned())),
            Outcome::Failed(failures) if failures.len() == MAX_CANDIDATES
        ));

        let mut overflow = within;
        overflow.push(PathBuf::from("/candidate/overflow"));
        assert!(matches!(
            discover(&overflow, |_| Err(ABSENT_ROOT.to_owned())),
            Outcome::InvalidPlan(PlanError::TooManyCandidates { count }) if count == MAX_CANDIDATES + 1
        ));
    }
}
