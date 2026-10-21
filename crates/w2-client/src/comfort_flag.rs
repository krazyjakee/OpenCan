//! The published Reduce flashing choice for the drawing thread.
//!
//! Presentation selectors (clock, banners, team labels, triggered mines and
//! palette whiteouts) read it while drawing; simulation never does, so the
//! flag cannot change a tick, a command or a replay. It is per thread, so
//! one test's choice never leaks into another's.
use std::cell::Cell;

thread_local! {
    static FLASHING_REDUCED: Cell<bool> = const { Cell::new(false) };
}

/// Whether alternating flashes and whiteouts are reduced while drawing.
pub(crate) fn flashing_reduced() -> bool {
    FLASHING_REDUCED.with(Cell::get)
}

/// Set by the desktop each frame from the saved comfort choices.
pub(crate) fn set_flashing_reduced(reduced: bool) {
    FLASHING_REDUCED.with(|flag| flag.set(reduced));
}
