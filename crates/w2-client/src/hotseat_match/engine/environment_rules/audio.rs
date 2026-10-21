//! Actual426c80 audio-handle lifecycle at the ordinary committed presentation
//! consumer. Handles belong to its existing backend scope, never MatchCore.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnvironmentLoop {
    First,
    Second,
    ///426e10's victory/replay crowd loops (+460/+464), priority9.
    CrowdFirst,
    CrowdSecond,
}
impl EnvironmentLoop {
    pub const fn effect(self) -> u32 {
        match self {
            Self::First => 0x10003,
            Self::Second => 0x10004,
            Self::CrowdFirst => 0x10001,
            Self::CrowdSecond => 0x10002,
        }
    }
}

/// Borrow the normal audio scope. Each start may fail independently; retain
/// backend errors in its existing presentation error channel and return None.
/// Updating/stopping one loop must not suppress the other or alter simulation.
pub(crate) trait EnvelopeAudioHost {
    type Handle: Copy;
    fn handle(&self, which: EnvironmentLoop) -> Option<Self::Handle>;
    fn set_handle(&mut self, which: EnvironmentLoop, handle: Option<Self::Handle>);
    fn start_loop(
        &mut self,
        effect: u32,
        kind: u32,
        left: u32,
        right: u32,
        final_word: u32,
    ) -> Option<Self::Handle>;
    fn set_gain(&mut self, handle: Self::Handle, gain: u32);
    fn stop_loop(&mut self, handle: Self::Handle);
}

pub(crate) fn synchronize_envelope_audio<H: EnvelopeAudioHost>(gain: i32, host: &mut H) {
    synchronize_loops(
        [EnvironmentLoop::First, EnvironmentLoop::Second],
        10,
        gain,
        host,
    );
}

///426e10: a nonzero crowd volume starts each missing loop at priority9 or
///updates its gain through45bfa0; zero stops both handles and clears them.
pub(crate) fn synchronize_crowd_audio<H: EnvelopeAudioHost>(volume: i32, host: &mut H) {
    synchronize_loops(
        [EnvironmentLoop::CrowdFirst, EnvironmentLoop::CrowdSecond],
        9,
        volume,
        host,
    );
}

fn synchronize_loops<H: EnvelopeAudioHost>(
    loops: [EnvironmentLoop; 2],
    kind: u32,
    gain: i32,
    host: &mut H,
) {
    for which in loops {
        let handle = host.handle(which);
        if gain != 0 {
            if let Some(handle) = handle {
                host.set_gain(handle, gain as u32);
            } else {
                let handle = host.start_loop(which.effect(), kind, 0x10000, gain as u32, 0);
                host.set_handle(which, handle);
            }
        } else {
            if let Some(handle) = handle {
                host.stop_loop(handle);
            }
            host.set_handle(which, None);
        }
    }
}
