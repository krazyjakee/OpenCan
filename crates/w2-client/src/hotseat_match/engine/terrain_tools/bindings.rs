//! Common primitives only. ROOT supplies no family principal or placement
//! algorithm and introduces no deferred action queue.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
///Holder is terrain38c4+18, the SAME collision38c0 pointer retained by
///45d300 (cached048/011); Primary is indexed38bc. Destination identities do
///not by themselves prove placement admission. Cached43eef0/43ef30 bind
///the two mode1 nonzero-source operators independently of that gate.
pub(in crate::hotseat_match::engine) enum GirderPlane {
    Holder,
    Primary,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match::engine) enum ToolRosterOperation {
    Mark416080,
    Acknowledge4160c0,
}
