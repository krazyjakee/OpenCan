//! Exact synchronous common primitives lent to the installed normal adapter.
//! These are body/registry/roster operations, never a queued family algorithm.

use w2_sim::provider_phase::ProviderPhaseEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// Other virtual leaves are installed by the common entry plan; the family
// principal calls only virtualA8.
pub(in crate::hotseat_match::engine) enum MobilityCoefficient {
    VirtualA8,
}

///Read from the SAME actor/control/constructor source. No physical ID is used
///as a substitute for the original nonzero168 control gate or raw198 value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct MobilityAux {
    pub word_140: u32,
    pub word_168: u32,
    pub word_198: i32,
    pub angle_104: i32,
}

///423490 checks these actual admission operands before entering67 or writing
///any launch cells. Stock/turn readiness alone does not establish this gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) struct MobilityFireGate {
    pub word_168: u32,
    pub word_260: u32,
    pub blocked_415ed0: bool,
}

impl MobilityFireGate {
    pub const fn admitted(self) -> bool {
        self.word_168 != 0 && self.word_260 != 0 && !self.blocked_415ed0
    }
}

///The family supplies this exact entry-body plan. The common4194f0 adapter
///applies its before/provider/after operations between the existing category
///preamble and mode/roster tail. It does not choose family behavior or resources.
pub(in crate::hotseat_match::engine) struct NormalMobilityEntry<'a> {
    pub mode: u32,
    pub clear: bool,
    pub poses: &'a [ProviderPhaseEntry],
    pub roster_before_provider: Option<u32>,
    pub coefficient_a8_after_provider: Option<i32>,
}
