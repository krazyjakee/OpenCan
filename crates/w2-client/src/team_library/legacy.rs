//! Read-only fields consumed by the original frontend outside its edit dialog.
//!
//! Cached frontend 46ad69/46af5e/45d6d5 read these words. Their addresses and
//! ordering are proved; assigning a particular score/counter name to each word
//! requires a separate control/label binding. Never turn one into a colour ID.

use super::LibraryTeam;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyTeamHistoryWord {
    /// Offset in the original ST1 record, not an editable runtime identifier.
    pub offset: usize,
    pub raw: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyTeamDetails {
    /// Writer 41d68f serializes a record when this full word is nonzero.
    pub activity_raw: u32,
    /// Writer 41d68f temporarily zeros this word. It cannot identify a team.
    pub serialized_index_raw: u32,
    /// Ascending record order, independent of frontend display/sort order.
    pub history: [LegacyTeamHistoryWord; 9],
}

impl LibraryTeam {
    /// Inspect imported frontend history without normalizing or editing it.
    /// New teams start with zero history; unrelated edits preserve every bit.
    pub fn legacy_details(&self) -> LegacyTeamDetails {
        let word = |offset: usize| {
            u32::from_le_bytes(
                self.bytes[offset..offset + 4]
                    .try_into()
                    .expect("record word"),
            )
        };
        LegacyTeamDetails {
            activity_raw: word(0x188),
            serialized_index_raw: word(0x18c),
            history: [
                0x168, 0x16c, 0x170, 0x174, 0x178, 0x17c, 0x190, 0x194, 0x198,
            ]
            .map(|offset| LegacyTeamHistoryWord {
                offset,
                raw: word(offset),
            }),
        }
    }
}
