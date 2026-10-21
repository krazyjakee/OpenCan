//! Integrated root-widget acceptance with checked, synthetic native files.
//! No alternate UI, factory, engine, worker completion or native frame is used.

use super::*;
use std::time::Instant;
use w2_platform::controller::{MenuButton, PadEvent};

mod harness;

mod root_journey;

use harness::{Harness, Route};

const NOTES: &str = "Integrated shell retained setup";

fn finish(
    harness: &mut Harness,
    desktop: &mut DesktopShell,
    ready: impl Fn(&DesktopShell) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        harness.frame(desktop, vec![]);
        if !desktop.worker.busy() && ready(desktop) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "real worker did not finish: {}",
            desktop.data_message
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}
