//! Animal branch of437cc0 after shared physics/trail/force work.
//!
//! The primary/secondary counters are borrowed from the authoritative body;
//! this helper does not create a second timer, registry or random stream.

use super::AnimalPhase;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnimalFuseAction {
    #[default]
    None,
    RetireFlight,
    Detonate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnimalFuseOutcome {
    pub action: AnimalFuseAction,
    pub stop_primary_loop: bool,
    pub start_secondary_cue: bool,
}

/// Selected animals have descriptor78=0, so no nearest-worm notice or1138
/// notice draw is present. Shared force perturbations precede this branch.
/// Expiring a counter never also runs its zero-counter branch on that visit.
#[allow(clippy::too_many_arguments)]
pub fn advance_animal_fuse(
    phase: AnimalPhase,
    flight_available: bool,
    wet: bool,
    body_active: bool,
    secondary_requires_rest: bool,
    primary: &mut i32,
    secondary: &mut i32,
    secondary_cue_started: &mut bool,
) -> AnimalFuseOutcome {
    let mut outcome = AnimalFuseOutcome::default();
    if wet {
        return outcome;
    }
    if *primary != 0 {
        *primary = primary.wrapping_sub(20).max(0);
        outcome.stop_primary_loop = *primary == 0;
    } else if *secondary != 0 {
        if !secondary_requires_rest || !body_active {
            *secondary = secondary.wrapping_sub(20).max(0);
            outcome.start_secondary_cue = !*secondary_cue_started;
            *secondary_cue_started = true;
        }
    } else if flight_available {
        if phase == AnimalPhase::Flight {
            outcome.action = AnimalFuseAction::RetireFlight;
        }
    } else {
        outcome.action = AnimalFuseAction::Detonate;
    }
    outcome
}
